"""Persons (G2-05 section 2, #53): who a task can be given to. A common table the Crew (18th) and Cast (19th) steps extend.

M1 (#42): any operating-system user may keep the person list, like the production types. The audit trail never holds a
name (SEC-06): a person event records which fields changed, and the subject id.
"""

from __future__ import annotations

import uuid
from collections.abc import Mapping
from typing import Any

from sqlalchemy import Connection, Engine, and_, func, insert, select, text, update
from sqlalchemy.exc import DBAPIError, IntegrityError

from cfa4_audit import uuid7

from ..db import schema as t
from ..db.uow import Actor, Uow, os_actor, uow
from ..errors import ConflictStaleVersion, InvalidInput, PersonInUse, PersonNotFound
from ..production.service import _guard_db, _int, _jsonable, _text

_UPDATABLE = ("display_name", "os_user_ref")
_NAME_MAX = 200
_PAGE_MAX = 500


def view(row: Mapping[Any, Any]) -> dict[str, Any]:
    keys = ("display_name", "os_user_ref", "anonymized_at", "retired_at", "created_at", "updated_at", "row_version")
    out: dict[str, Any] = {"id": str(row["id"])}
    out.update({k: _jsonable(row[k]) for k in keys})
    return out


def _row(conn: Connection, person_id: uuid.UUID, *, lock: bool = False) -> Mapping[Any, Any]:
    q = select(t.person).where(t.person.c.id == person_id)
    row = conn.execute(q.with_for_update() if lock else q).mappings().first()
    if row is None:
        raise PersonNotFound(str(person_id))
    return row


def _ref(value: Any) -> str | None:
    if value is None:
        return None
    return _text("os_user_ref", value, max_len=_NAME_MAX)


def create(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.person.create``: ``display_name`` (+ ``os_user_ref`` to bind an operating-system user)."""
    actor = actor or os_actor()
    name = _text("display_name", params.get("display_name"), max_len=_NAME_MAX)
    ref = _ref(params.get("os_user_ref"))
    try:
        with uow(engine, actor) as u:
            return _insert(u, name, ref)
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def _insert(u: Uow, name: str, ref: str | None) -> dict[str, Any]:
    pid, now = uuid7(), func.now()
    if ref is not None and u.conn.execute(select(t.person.c.id).where(t.person.c.os_user_ref == ref)).first() is not None:
        raise InvalidInput("that operating-system user is already bound to a person")
    u.conn.execute(
        insert(t.person).values(
            id=pid, display_name=name, os_user_ref=ref, created_at=now, updated_at=now, created_by=u.actor.ref, updated_by=u.actor.ref, row_version=1
        )
    )
    u.audit("person.created", "person", pid, change={"display_name": {"redacted": True}}, command_id="backlot.person.create")  # SEC-06
    return view(_row(u.conn, pid))


def for_actor(u: Uow) -> uuid.UUID:
    """The person of the acting operating-system user; created on first use (so every comment has an author)."""
    row = u.conn.execute(select(t.person.c.id, t.person.c.retired_at).where(t.person.c.os_user_ref == u.actor.ref)).first()
    if row is not None:
        return uuid.UUID(str(row[0]))
    name = u.actor.ref.rsplit("/", 1)[-1] or u.actor.ref
    return uuid.UUID(_insert(u, name[:_NAME_MAX], u.actor.ref)["id"])


def update_person(engine: Engine, person_id: uuid.UUID, row_version: int, changes: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.person.update``: the display name and the operating-system user binding."""
    actor = actor or os_actor()
    _int("row_version", row_version, low=1)
    bad = sorted(set(changes) - set(_UPDATABLE))
    if bad or not changes:
        raise InvalidInput(f"cannot change: {', '.join(bad)}" if bad else "nothing to change")
    values: dict[str, Any] = {}
    if "display_name" in changes:
        values["display_name"] = _text("display_name", changes["display_name"], max_len=_NAME_MAX)
    if "os_user_ref" in changes:
        values["os_user_ref"] = _ref(changes["os_user_ref"])
    try:
        with uow(engine, actor) as u:
            row = _row(u.conn, person_id, lock=True)
            if row["row_version"] != row_version:
                raise ConflictStaleVersion(f"current version is {row['row_version']}")
            if values.get("os_user_ref") and u.conn.execute(
                select(t.person.c.id).where(and_(t.person.c.os_user_ref == values["os_user_ref"], t.person.c.id != person_id))
            ).first():
                raise InvalidInput("that operating-system user is already bound to a person")
            u.conn.execute(
                update(t.person).where(t.person.c.id == person_id)
                .values(**values, updated_at=func.now(), updated_by=actor.ref, row_version=row_version + 1)
            )  # fmt: skip
            change = {k: ({"redacted": True} if k == "display_name" else {"old": row[k], "new": v}) for k, v in values.items() if v != row[k]}
            if change:
                u.audit("person.updated", "person", person_id, change=change, command_id="backlot.person.update")
            return view(_row(u.conn, person_id))
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def retire(engine: Engine, person_id: uuid.UUID, retired: bool = True, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.person.retire``: hide a person from new assignments (or bring them back). Refused while an unfinished task is
    still assigned to them (``PERSON_IN_USE``)."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            row = _row(u.conn, person_id, lock=True)
            if retired and row["retired_at"] is None:
                busy = u.conn.execute(
                    text(
                        "SELECT count(*) FROM backlot.task_assignment a JOIN backlot.task k ON k.id = a.task_id "
                        "JOIN backlot.status s ON s.id = k.status_id "
                        "WHERE a.person_id = :p AND k.retired_at IS NULL AND s.category NOT IN ('closed', 'cancelled')"
                    ),
                    {"p": person_id},
                ).scalar_one()
                if busy:
                    raise PersonInUse(f"{busy} unfinished task(s) are assigned to this person")
            if retired != (row["retired_at"] is not None):
                u.conn.execute(
                    update(t.person).where(t.person.c.id == person_id)
                    .values(retired_at=func.now() if retired else None, updated_at=func.now(), updated_by=actor.ref, row_version=row["row_version"] + 1)
                )  # fmt: skip
                u.audit("person.retired" if retired else "person.restored", "person", person_id, command_id="backlot.person.retire")
            return view(_row(u.conn, person_id))
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def list_persons(engine: Engine, params: Mapping[str, Any] | None = None) -> list[dict[str, Any]]:
    """``backlot.person.list``: ``query`` (part of the name), ``include_retired``, ``limit``, ``offset``."""
    p = dict(params or {})
    limit = _int("limit", p.get("limit", 100), low=1)
    offset = _int("offset", p.get("offset", 0), low=0)
    if limit > _PAGE_MAX:
        raise InvalidInput(f"limit is at most {_PAGE_MAX}")
    q = select(t.person).order_by(func.lower(t.person.c.display_name), t.person.c.id).limit(limit).offset(offset)
    if not p.get("include_retired"):
        q = q.where(t.person.c.retired_at.is_(None))
    if p.get("query"):
        needle = str(p["query"]).replace("\\", "\\\\").replace("%", "\\%").replace("_", "\\_")
        q = q.where(t.person.c.display_name.ilike(f"%{needle}%", escape="\\"))
    try:
        with engine.connect() as conn:
            return [view(r) for r in conn.execute(q).mappings()]
    except DBAPIError as exc:
        raise _guard_db(exc) from exc
