"""Saved searches (G2-07 section 6): a person's own, or shared with the members of a production.

A saved search is a display preference, so changing a private one is not audited; creating, changing or deleting a *shared* one is
(the others see it). A search whose field has been removed by a later version is still listed (with a warning) and stays editable;
running it answers ``SEARCH_FIELD_UNKNOWN`` (G2-07 section 6).
"""

from __future__ import annotations

import uuid
from collections.abc import Mapping
from typing import Any

from sqlalchemy import Connection, Engine, and_, delete, func, insert, or_, select, update
from sqlalchemy.exc import DBAPIError, IntegrityError

from cfa4_audit import uuid7

from ..db import schema as t
from ..db.uow import Actor, os_actor, uow
from ..errors import BacklotError, ConflictStaleVersion, InvalidInput, SavedSearchNotFound, SearchQueryInvalid
from ..production.service import _guard_db, _int, _require_member, _text
from ..task import person as persons
from ..task.tasks import WRITE_ROLES
from . import service as sv

_NAME_MAX = 200


def _warnings(query: Mapping[str, Any]) -> list[dict[str, str]]:
    try:
        sv.parse_query(query)
        sv.stored_form(query)
    except BacklotError as exc:
        return [{"code": exc.code, "detail": exc.detail}]
    return []


def _view(row: Mapping[Any, Any], me: uuid.UUID | None) -> dict[str, Any]:
    out = {
        "id": str(row["id"]), "name": row["name"], "production_id": str(row["production_id"]) if row["production_id"] else None,
        "shared": bool(row["shared"]), "mine": row["person_id"] == me, "query": row["query"], "row_version": row["row_version"],
    }  # fmt: skip
    warnings = _warnings(row["query"])
    if warnings:
        out["warnings"] = warnings
    return out


def _me(conn: Connection, actor: Actor) -> uuid.UUID | None:
    row = conn.execute(select(t.person.c.id).where(t.person.c.os_user_ref == actor.ref)).first()
    return uuid.UUID(str(row[0])) if row else None


def _visible(conn: Connection, saved_id: uuid.UUID, actor: Actor) -> Mapping[Any, Any]:
    """The row if the actor owns it or it is shared in a production the actor belongs to."""
    row = conn.execute(select(t.saved_search).where(t.saved_search.c.id == saved_id)).mappings().first()
    if row is None:
        raise SavedSearchNotFound(str(saved_id))
    me = _me(conn, actor)
    if row["person_id"] != me:
        member = row["shared"] and row["production_id"] is not None
        if member:
            try:
                _require_member(conn, row["production_id"], actor, None)
            except BacklotError:
                member = False
        if not member:
            raise SavedSearchNotFound(str(saved_id))  # someone else's private search does not exist for this person
    return row


def list_saved(engine: Engine, production_id: uuid.UUID | None, actor: Actor | None = None) -> list[dict[str, Any]]:
    """``backlot.search.saved.list``: the person's own searches of this scope plus the ones shared in the production."""
    actor = actor or os_actor()
    try:
        with engine.connect() as conn:
            me = _me(conn, actor)
            s = t.saved_search
            if production_id is not None:
                _require_member(conn, production_id, actor, None)
                visible = or_(s.c.person_id == me, s.c.shared.is_(True)) if me else s.c.shared.is_(True)
                cond = and_(s.c.production_id == production_id, visible)
            else:
                cond = and_(s.c.production_id.is_(None), s.c.person_id == me) if me else s.c.id.is_(None)
            rows = conn.execute(select(s).where(cond).order_by(s.c.name, s.c.id)).mappings().all()
            return [_view(r, me) for r in rows]
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


def save(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.search.saved.save``: a new search (no ``id``) or a change of one's own (``id`` + ``row_version``)."""
    actor = actor or os_actor()
    name = _text("name", params.get("name"), max_len=_NAME_MAX)
    raw = params.get("query")
    if not isinstance(raw, Mapping):
        raise SearchQueryInvalid("query is an object")
    query = sv.stored_form(raw)  # compiled once here: a search that cannot run is not saved
    production_id = params.get("production_id")
    shared = bool(params.get("shared", False))
    if shared and production_id is None:
        raise InvalidInput("a shared search belongs to a production")
    try:
        with uow(engine, actor) as u:
            if production_id is not None:
                _require_member(u.conn, production_id, actor, WRITE_ROLES if shared else None)
            person = persons.for_actor(u)
            s = t.saved_search
            if params.get("id") is None:
                sid = uuid7()
                u.conn.execute(
                    insert(s).values(
                        id=sid, person_id=person, production_id=production_id, name=name, query=query, shared=shared,
                        created_at=func.now(), updated_at=func.now(), created_by=actor.ref, updated_by=actor.ref, row_version=1,
                    )
                )  # fmt: skip
                was_shared = False
            else:
                sid = params["id"]
                version = _int("row_version", params.get("row_version"), low=1)
                old = u.conn.execute(select(s).where(and_(s.c.id == sid, s.c.person_id == person))).mappings().first()
                if old is None:
                    raise SavedSearchNotFound(str(sid))
                if old["production_id"] != production_id:
                    raise InvalidInput("a saved search stays in its scope")
                done = u.conn.execute(
                    update(s).where(and_(s.c.id == sid, s.c.row_version == version))
                    .values(name=name, query=query, shared=shared, updated_at=func.now(), updated_by=actor.ref, row_version=version + 1)
                )  # fmt: skip
                if done.rowcount == 0:
                    raise ConflictStaleVersion("the search was changed meanwhile")
                was_shared = bool(old["shared"])
            if shared or was_shared:
                u.audit(
                    "search.saved.shared_changed" if params.get("id") is not None else "search.saved.shared_created", "saved_search", sid,
                    production_id=production_id, change={"saved_search": {"old": None, "new": {"name": name, "shared": shared}}},
                    command_id="backlot.search.saved.save",
                )  # fmt: skip
            return _view(u.conn.execute(select(s).where(s.c.id == sid)).mappings().one(), person)
    except IntegrityError as exc:
        if "saved_search_name_idx" in str(exc.orig):
            raise InvalidInput("a saved search with this name exists in this scope") from exc
        raise _guard_db(exc) from exc
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


def delete_saved(engine: Engine, saved_id: uuid.UUID, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.search.saved.delete``: one's own search."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            person = persons.for_actor(u)
            s = t.saved_search
            row = u.conn.execute(select(s.c.production_id, s.c.shared, s.c.name).where(and_(s.c.id == saved_id, s.c.person_id == person)).with_for_update()).first()
            if row is None:
                raise SavedSearchNotFound(str(saved_id))
            u.conn.execute(delete(s).where(s.c.id == saved_id))
            if row[1]:
                u.audit(
                    "search.saved.shared_deleted", "saved_search", saved_id, production_id=row[0],
                    change={"saved_search": {"old": {"name": row[2], "shared": True}, "new": None}}, command_id="backlot.search.saved.delete",
                )  # fmt: skip
            return {"id": str(saved_id), "deleted": True}
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


def run_saved(engine: Engine, saved_id: uuid.UUID, paging: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.search.saved.run``: the stored query as it is today (a removed field answers ``SEARCH_FIELD_UNKNOWN``)."""
    actor = actor or os_actor()
    try:
        with engine.connect() as conn:
            row = _visible(conn, saved_id, actor)
    except DBAPIError as exc:
        raise _guard_db(exc) from exc
    params: dict[str, Any] = {**row["query"], "production_id": row["production_id"]}
    params.update({k: paging[k] for k in ("limit", "after", "facets") if paging.get(k) is not None})
    return sv.query(engine, params, actor)
