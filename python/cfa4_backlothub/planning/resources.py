"""Resources (G2-15 2.1): the planning identity of a person; M1 holds only ``kind = 'person'``. Not tied to a production."""

from __future__ import annotations

import uuid
from collections.abc import Mapping
from typing import Any

from sqlalchemy import Connection, Engine, any_, func, insert, literal, select, update
from sqlalchemy.exc import DBAPIError, IntegrityError

from cfa4_audit import uuid7

from ..db import schema as t
from ..db.uow import Actor, os_actor, uow
from ..errors import ConflictStaleVersion, InvalidInput, PersonNotFound, ResourceNotFound, ResourcePersonInUse
from ..production.service import _guard_db, _int, _jsonable, _text

_PAGE_MAX = 500
_ROLES_MAX = 20
_ROLE_LEN = 64
_NOTE_MAX = 2000


def view(row: Mapping[Any, Any]) -> dict[str, Any]:
    out: dict[str, Any] = {"id": str(row["id"])}
    for key in ("kind", "person_id", "roles", "note", "retired_at", "created_at", "updated_at", "row_version"):
        out[key] = _jsonable(row[key])
    return out


def _row(conn: Connection, resource_id: uuid.UUID, *, lock: bool = False) -> Mapping[Any, Any]:
    q = select(t.resource).where(t.resource.c.id == resource_id)
    row = conn.execute(q.with_for_update() if lock else q).mappings().first()
    if row is None:
        raise ResourceNotFound(str(resource_id))
    return row


def roles_param(value: Any) -> list[str]:
    """A list of role names (animator, compositor, ...); trimmed, no empty, no duplicate."""
    if not isinstance(value, list) or len(value) > _ROLES_MAX:
        raise InvalidInput(f"roles must be a list of at most {_ROLES_MAX} texts")
    out: list[str] = []
    for item in value:
        role = _text("role", item, max_len=_ROLE_LEN).strip()
        if role not in out:
            out.append(role)
    return out


def create(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.resource.create``: a resource of a person (``person_id``; ``roles``, ``note``). A person has one resource."""
    actor = actor or os_actor()
    person_id = params.get("person_id")
    if not isinstance(person_id, uuid.UUID):
        raise InvalidInput("person_id must be a uuid")
    roles = roles_param(params.get("roles", []))
    note = None if params.get("note") is None else _text("note", params["note"], max_len=_NOTE_MAX)
    try:
        with uow(engine, actor) as u:
            person = u.conn.execute(select(t.person.c.id, t.person.c.retired_at).where(t.person.c.id == person_id)).first()
            if person is None or person[1] is not None:
                raise PersonNotFound(str(person_id))
            rid, now = uuid7(), func.now()
            if u.conn.execute(select(t.resource.c.id).where(t.resource.c.person_id == person_id)).first() is not None:
                raise ResourcePersonInUse(str(person_id))
            u.conn.execute(
                insert(t.resource).values(
                    id=rid, kind="person", person_id=person_id, roles=roles, note=note, created_at=now, updated_at=now,
                    created_by=actor.ref, updated_by=actor.ref, row_version=1,
                )
            )  # fmt: skip
            u.audit("resource.created", "resource", rid, change={"person_id": str(person_id), "roles": roles}, command_id="backlot.resource.create")
            return view(_row(u.conn, rid))
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def update_resource(engine: Engine, resource_id: uuid.UUID, row_version: int, changes: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.resource.update``: the roles and the note."""
    actor = actor or os_actor()
    _int("row_version", row_version, low=1)
    bad = sorted(set(changes) - {"roles", "note"})
    if bad or not changes:
        raise InvalidInput(f"cannot change: {', '.join(bad)}" if bad else "nothing to change")
    values: dict[str, Any] = {}
    if "roles" in changes:
        values["roles"] = roles_param(changes["roles"])
    if "note" in changes:
        values["note"] = None if changes["note"] is None else _text("note", changes["note"], max_len=_NOTE_MAX)
    try:
        with uow(engine, actor) as u:
            row = _row(u.conn, resource_id, lock=True)
            if row["row_version"] != row_version:
                raise ConflictStaleVersion(f"current version is {row['row_version']}")
            u.conn.execute(
                update(t.resource).where(t.resource.c.id == resource_id)
                .values(**values, updated_at=func.now(), updated_by=actor.ref, row_version=row_version + 1)
            )  # fmt: skip
            change = {k: ({"redacted": True} if k == "note" else {"old": list(row[k]), "new": v}) for k, v in values.items() if v != row[k]}
            if change:
                u.audit("resource.updated", "resource", resource_id, change=change, command_id="backlot.resource.update")
            return view(_row(u.conn, resource_id))
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def retire(engine: Engine, resource_id: uuid.UUID, retired: bool = True, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.resource.retire``: hide a resource from new planning (or bring it back). Nothing is deleted."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            row = _row(u.conn, resource_id, lock=True)
            if (row["retired_at"] is not None) != retired:
                u.conn.execute(
                    update(t.resource).where(t.resource.c.id == resource_id)
                    .values(retired_at=func.now() if retired else None, updated_at=func.now(), updated_by=actor.ref, row_version=row["row_version"] + 1)
                )  # fmt: skip
                u.audit("resource.retired" if retired else "resource.restored", "resource", resource_id, command_id="backlot.resource.retire")
            return view(_row(u.conn, resource_id))
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def get(engine: Engine, resource_id: uuid.UUID) -> dict[str, Any]:
    """``backlot.resource.get``."""
    try:
        with engine.connect() as conn:
            return view(_row(conn, resource_id))
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


def list_resources(engine: Engine, params: Mapping[str, Any] | None = None) -> list[dict[str, Any]]:
    """``backlot.resource.list``: ``include_retired``, ``role`` (has this role), ``limit``, ``offset``; by the person's name."""
    p = dict(params or {})
    limit = _int("limit", p.get("limit", 100), low=1)
    offset = _int("offset", p.get("offset", 0), low=0)
    if limit > _PAGE_MAX:
        raise InvalidInput(f"limit is at most {_PAGE_MAX}")
    q = (
        select(t.resource, t.person.c.display_name).join(t.person, t.person.c.id == t.resource.c.person_id)
        .order_by(func.lower(t.person.c.display_name), t.resource.c.id).limit(limit).offset(offset)
    )  # fmt: skip
    if not p.get("include_retired"):
        q = q.where(t.resource.c.retired_at.is_(None))
    if p.get("role") is not None:
        q = q.where(literal(_text("role", p["role"], max_len=_ROLE_LEN)) == any_(t.resource.c.roles))
    try:
        with engine.connect() as conn:
            return [view(r) | {"display_name": r["display_name"]} for r in conn.execute(q).mappings()]  # the name is the person's, for lists
    except DBAPIError as exc:
        raise _guard_db(exc) from exc
