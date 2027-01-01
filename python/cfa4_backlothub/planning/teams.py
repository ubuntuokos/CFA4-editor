"""Teams and departments (G2-15 3.1) with dated membership. A team of no production (``production_id`` null) is shared."""

from __future__ import annotations

import uuid
from collections.abc import Mapping
from datetime import date
from typing import Any

from sqlalchemy import Connection, Engine, and_, func, insert, select, update
from sqlalchemy.exc import DBAPIError, IntegrityError

from cfa4_audit import uuid7

from ..db import schema as t
from ..db.uow import Actor, os_actor, uow
from ..errors import InvalidInput, ProductionNotFound, ResourceNotFound, TeamMemberNotFound, TeamNotFound
from ..production.service import _date, _guard_db, _int, _jsonable, _text

_PAGE_MAX = 500


def view(row: Mapping[Any, Any]) -> dict[str, Any]:
    out: dict[str, Any] = {"id": str(row["id"])}
    for key in ("code", "name", "label_key", "kind", "production_id", "retired_at", "row_version"):
        out[key] = _jsonable(row[key])
    return out


def _team(conn: Connection, team_id: uuid.UUID) -> Mapping[Any, Any]:
    row = conn.execute(select(t.team).where(t.team.c.id == team_id)).mappings().first()
    if row is None:
        raise TeamNotFound(str(team_id))
    return row


def create(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.team.create``: ``code``, ``name``, ``kind`` (department or team), optional ``production_id``, ``label_key``."""
    actor = actor or os_actor()
    code = _text("code", params.get("code"), max_len=64)
    name = _text("name", params.get("name"), max_len=200)
    kind = params.get("kind", "team")
    if kind not in ("department", "team"):
        raise InvalidInput("kind must be department or team")
    production_id = params.get("production_id")
    label_key = None if params.get("label_key") is None else _text("label_key", params["label_key"], max_len=200)
    try:
        with uow(engine, actor) as u:
            if production_id is not None and u.conn.execute(select(t.production.c.id).where(t.production.c.id == production_id)).first() is None:
                raise ProductionNotFound(str(production_id))
            tid, now = uuid7(), func.now()
            u.conn.execute(
                insert(t.team).values(
                    id=tid, code=code, name=name, label_key=label_key, kind=kind, production_id=production_id, created_at=now,
                    updated_at=now, created_by=actor.ref, updated_by=actor.ref, row_version=1,
                )
            )  # fmt: skip
            u.audit("team.created", "team", tid, production_id=production_id, change={"code": code, "kind": kind}, command_id="backlot.team.create")
            return view(_team(u.conn, tid))
    except IntegrityError as exc:
        if "team_code_key" in str(exc.orig):
            raise InvalidInput("that team code is already used") from exc
        raise _guard_db(exc) from exc
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


def list_teams(engine: Engine, params: Mapping[str, Any] | None = None) -> list[dict[str, Any]]:
    """``backlot.team.list``: ``production_id`` (that production's teams and the shared ones), ``include_retired``, ``limit``, ``offset``."""
    p = dict(params or {})
    limit = _int("limit", p.get("limit", 100), low=1)
    offset = _int("offset", p.get("offset", 0), low=0)
    if limit > _PAGE_MAX:
        raise InvalidInput(f"limit is at most {_PAGE_MAX}")
    q = select(t.team).order_by(func.lower(t.team.c.name), t.team.c.id).limit(limit).offset(offset)
    if not p.get("include_retired"):
        q = q.where(t.team.c.retired_at.is_(None))
    if p.get("production_id") is not None:
        q = q.where((t.team.c.production_id == p["production_id"]) | t.team.c.production_id.is_(None))
    try:
        with engine.connect() as conn:
            return [view(r) for r in conn.execute(q).mappings()]
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


def _members(conn: Connection, team_id: uuid.UUID) -> list[dict[str, Any]]:
    m = t.team_member
    rows = conn.execute(select(m).where(m.c.team_id == team_id).order_by(m.c.valid_from, m.c.resource_id)).mappings()
    return [
        {"resource_id": str(r["resource_id"]), "valid_from": r["valid_from"].isoformat(), "valid_until": _jsonable(r["valid_until"])} for r in rows
    ]


def add_member(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.team.member.add``: ``team_id``, ``resource_id``, ``valid_from`` (default today), ``valid_until`` (optional)."""
    actor = actor or os_actor()
    team_id, resource_id = params.get("team_id"), params.get("resource_id")
    if not isinstance(team_id, uuid.UUID) or not isinstance(resource_id, uuid.UUID):
        raise InvalidInput("team_id and resource_id must be uuids")
    valid_from = _date("valid_from", params.get("valid_from", date.today()))
    valid_until = None if params.get("valid_until") is None else _date("valid_until", params["valid_until"])
    if valid_until is not None and valid_until < valid_from:
        raise InvalidInput("valid_until must not be before valid_from")
    m = t.team_member
    try:
        with uow(engine, actor) as u:
            _team(u.conn, team_id)
            if u.conn.execute(select(t.resource.c.id).where(t.resource.c.id == resource_id)).first() is None:
                raise ResourceNotFound(str(resource_id))
            open_member = u.conn.execute(
                select(m.c.valid_from).where(and_(m.c.team_id == team_id, m.c.resource_id == resource_id, m.c.valid_until.is_(None)))
            ).first()
            if open_member is not None:
                raise InvalidInput("the resource is already a member of the team (end that membership first)")
            u.conn.execute(
                insert(m).values(team_id=team_id, resource_id=resource_id, valid_from=valid_from, valid_until=valid_until, created_at=func.now(), created_by=actor.ref)
            )
            u.audit(
                "team.member_added", "team", team_id,
                change={"resource_id": str(resource_id), "valid_from": valid_from.isoformat()}, command_id="backlot.team.member.add",
            )  # fmt: skip
            return {"team_id": str(team_id), "members": _members(u.conn, team_id)}
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def remove_member(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.team.member.remove``: end the open membership of ``resource_id`` in ``team_id`` on ``valid_until`` (default today)."""
    actor = actor or os_actor()
    team_id, resource_id = params.get("team_id"), params.get("resource_id")
    if not isinstance(team_id, uuid.UUID) or not isinstance(resource_id, uuid.UUID):
        raise InvalidInput("team_id and resource_id must be uuids")
    until = _date("valid_until", params.get("valid_until", date.today()))
    m = t.team_member
    try:
        with uow(engine, actor) as u:
            _team(u.conn, team_id)
            row = u.conn.execute(
                select(m.c.valid_from).where(and_(m.c.team_id == team_id, m.c.resource_id == resource_id, m.c.valid_until.is_(None))).with_for_update()
            ).first()
            if row is None:
                raise TeamMemberNotFound(f"{resource_id} in {team_id}")
            if until < row[0]:
                raise InvalidInput("valid_until must not be before the membership started")
            u.conn.execute(
                update(m).where(and_(m.c.team_id == team_id, m.c.resource_id == resource_id, m.c.valid_from == row[0])).values(valid_until=until)
            )
            u.audit(
                "team.member_removed", "team", team_id,
                change={"resource_id": str(resource_id), "valid_until": until.isoformat()}, command_id="backlot.team.member.remove",
            )  # fmt: skip
            return {"team_id": str(team_id), "members": _members(u.conn, team_id)}
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc
