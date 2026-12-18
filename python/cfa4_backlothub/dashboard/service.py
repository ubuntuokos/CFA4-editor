"""Dashboard service (G2-06 sections 6, 7): tiles, the all-in-one summary, the cheap change signal, saved layouts.

A layout is a display preference, not business data, so it is not audited (G2-06 section 5). One tile's failure never takes the
others down: ``summary`` reports it under that tile with its code.
"""

from __future__ import annotations

import uuid
from collections.abc import Mapping
from typing import Any

from sqlalchemy import Connection, Engine, and_, delete, func, insert, select, text, update
from sqlalchemy.exc import DBAPIError, IntegrityError

from cfa4_audit import uuid7

from ..db import schema as t
from ..db.uow import Actor, os_actor, uow
from ..errors import (
    BacklotError, ConflictStaleVersion, DashboardLayoutInvalid, DashboardLayoutNotFound, DashboardTileFailed, DashboardTileUnknown, InvalidInput,
)
from ..production.service import _guard_db, _int, _require_member, _text
from ..task import person as persons
from . import tiles as tl

MAX_TILES = 60
GRID_W, GRID_H = 24, 200
_TILE_KEYS = {"tile_id", "x", "y", "w", "h", "params"}

# the two built-in views (G2-06 section 5: shown until the person saves their own)
_OVERVIEW = [{"tile_id": "production.overview", "x": 0, "y": 0, "w": 24, "h": 10, "params": {}}]
_PRODUCTION = [
    {"tile_id": "production.status", "x": 0, "y": 0, "w": 12, "h": 6, "params": {}},
    {"tile_id": "milestones.upcoming", "x": 12, "y": 0, "w": 12, "h": 6, "params": {}},
    {"tile_id": "tasks.matrix", "x": 0, "y": 6, "w": 24, "h": 8, "params": {}},
    {"tile_id": "tasks.overdue", "x": 0, "y": 14, "w": 8, "h": 8, "params": {}},
    {"tile_id": "tasks.due_soon", "x": 8, "y": 14, "w": 8, "h": 8, "params": {}},
    {"tile_id": "tasks.mine", "x": 16, "y": 14, "w": 8, "h": 8, "params": {}},
    {"tile_id": "entities.progress", "x": 0, "y": 22, "w": 12, "h": 8, "params": {}},
    {"tile_id": "changes.recent", "x": 12, "y": 22, "w": 12, "h": 8, "params": {}},
]


def list_tiles() -> list[dict[str, Any]]:
    """``backlot.dashboard.tiles``: what can be shown."""
    return [t.describe() for t in tl.TILES.values()]


def _tile(engine: Engine, tile_id: str, production_id: uuid.UUID | None, params: Mapping[str, Any], actor: Actor) -> dict[str, Any]:
    tile = tl.TILES.get(tile_id)
    if tile is None:
        raise DashboardTileUnknown(tile_id)
    if not isinstance(params, Mapping):
        raise InvalidInput("params must be an object")
    allowed = {n for n, _ in tile.params}
    bad = sorted(set(params) - allowed)
    if bad:
        raise InvalidInput(f"unknown tile parameter(s): {', '.join(bad)}")
    try:
        with engine.connect() as conn:
            conn.execute(text("SET TRANSACTION READ ONLY"))
            out = tile.run(conn, actor, production_id, params)
    except BacklotError:
        raise
    except DBAPIError as exc:
        raise _guard_db(exc) from exc
    return {"tile_id": tile_id, **out}


def tile(engine: Engine, tile_id: str, production_id: uuid.UUID | None, params: Mapping[str, Any] | None, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.dashboard.tile``: one tile's data and its drill-down."""
    return _tile(engine, tile_id, production_id, params or {}, actor or os_actor())


def head_seq(conn: Connection) -> int:
    return int(conn.execute(text("SELECT coalesce(max(seq), 0) FROM cfa4_audit.chain_head")).scalar_one())


def changed(engine: Engine, since_seq: int | None) -> dict[str, Any]:
    """``backlot.dashboard.changed``: the end of the audit chain. Every business change writes an audit event, so an unchanged
    ``seq`` means nothing needs recomputing (one row read)."""
    try:
        with engine.connect() as conn:
            seq = head_seq(conn)
    except DBAPIError as exc:
        raise _guard_db(exc) from exc
    return {"seq": seq, "changed": since_seq is None or seq != since_seq}


def summary(engine: Engine, production_id: uuid.UUID, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.dashboard.summary``: all the per-production tiles; a failing tile shows ``{"ok": false, "code": ...}`` only."""
    actor = actor or os_actor()
    try:
        with engine.connect() as conn:
            _require_member(conn, production_id, actor, None)  # an unknown or foreign production fails as a whole
            seq = head_seq(conn)
    except DBAPIError as exc:
        raise _guard_db(exc) from exc
    out: dict[str, Any] = {}
    for tile_id in tl.SUMMARY_TILES:
        try:
            out[tile_id] = {"ok": True, **_tile(engine, tile_id, production_id, {}, actor)}
        except BacklotError as exc:
            out[tile_id] = {"ok": False, "code": exc.code, "detail": exc.detail}
        except Exception as exc:  # one tile never takes the others down (never-crash R2.5)
            out[tile_id] = {"ok": False, "code": DashboardTileFailed.code, "detail": type(exc).__name__}
    return {"production_id": str(production_id), "seq": seq, "tiles": out}


# ---------------------------------------------------------------- layouts


def validate_layout(raw: Any) -> list[dict[str, Any]]:
    """The layout as a clean list; ``DASHBOARD_LAYOUT_INVALID`` for a wrong shape, ``DASHBOARD_TILE_UNKNOWN`` for a tile that does not exist."""
    if not isinstance(raw, list) or len(raw) > MAX_TILES:
        raise DashboardLayoutInvalid(f"the layout must be a list of at most {MAX_TILES} tiles")
    out: list[dict[str, Any]] = []
    for item in raw:
        if not isinstance(item, dict) or set(item) - _TILE_KEYS or "tile_id" not in item:
            raise DashboardLayoutInvalid("a tile needs tile_id and may have x, y, w, h, params")
        if item["tile_id"] not in tl.TILES:
            raise DashboardTileUnknown(str(item["tile_id"])[:100])
        cell: dict[str, Any] = {"tile_id": item["tile_id"]}
        for key, low, high in (("x", 0, GRID_W - 1), ("y", 0, GRID_H), ("w", 1, GRID_W), ("h", 1, GRID_H)):
            value = item.get(key, 0 if key in "xy" else 6)
            if isinstance(value, bool) or not isinstance(value, int) or not low <= value <= high:
                raise DashboardLayoutInvalid(f"{key} must be {low}..{high}")
            cell[key] = value
        if cell["x"] + cell["w"] > GRID_W:
            raise DashboardLayoutInvalid("a tile sticks out of the grid")
        params = item.get("params", {})
        if not isinstance(params, dict) or len(str(params)) > 2000:
            raise DashboardLayoutInvalid("params must be a small object")
        cell["params"] = params
        out.append(cell)
    return out


def _view(row: Mapping[Any, Any]) -> dict[str, Any]:
    cleaned: list[Any] = []
    dropped: list[Any] = []
    for cell in row["layout"]:
        (cleaned if cell.get("tile_id") in tl.TILES else dropped).append(cell)  # a tile that no longer exists is left out, with a warning
    out = {
        "id": str(row["id"]), "production_id": str(row["production_id"]) if row["production_id"] else None, "name": row["name"], "layout": cleaned,
        "is_default": bool(row["is_default"]), "row_version": row["row_version"], "builtin": False,
    }  # fmt: skip
    if dropped:
        out["warnings"] = [{"code": DashboardTileUnknown.code, "tile_id": str(c.get("tile_id"))[:100]} for c in dropped]
    return out


def _builtin(production_id: uuid.UUID | None) -> dict[str, Any]:
    return {"id": None, "production_id": str(production_id) if production_id else None, "name": "builtin", "layout": _PRODUCTION if production_id else _OVERVIEW,
            "is_default": True, "row_version": 0, "builtin": True}  # fmt: skip


def _scope(conn: Connection, production_id: uuid.UUID | None, actor: Actor) -> None:
    if production_id is not None:
        _require_member(conn, production_id, actor, None)


def list_layouts(engine: Engine, production_id: uuid.UUID | None, actor: Actor | None = None) -> list[dict[str, Any]]:
    """``backlot.dashboard.layout.list``: the person's views of the overview (no ``production_id``) or of a production; the built-in view when they have none."""
    actor = actor or os_actor()
    try:
        with engine.connect() as conn:
            _scope(conn, production_id, actor)
            col = t.dashboard_layout.c.production_id
            q = (
                select(t.dashboard_layout)
                .join(t.person, t.person.c.id == t.dashboard_layout.c.person_id)
                .where(and_(t.person.c.os_user_ref == actor.ref, col.is_(None) if production_id is None else col == production_id))
                .order_by(t.dashboard_layout.c.is_default.desc(), t.dashboard_layout.c.name)
            )
            rows = [_view(r) for r in conn.execute(q).mappings()]
    except DBAPIError as exc:
        raise _guard_db(exc) from exc
    return rows or [_builtin(production_id)]


def save_layout(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.dashboard.layout.save``: a new view (no ``id``) or a change of one's own (``id`` + ``row_version``)."""
    actor = actor or os_actor()
    layout = validate_layout(params.get("layout"))
    name = _text("name", params.get("name"), max_len=200)
    production_id = params.get("production_id")
    try:
        with uow(engine, actor) as u:
            _scope(u.conn, production_id, actor)
            person = persons.for_actor(u)
            if params.get("id") is None:
                lid = uuid7()
                u.conn.execute(
                    insert(t.dashboard_layout).values(
                        id=lid, person_id=person, production_id=production_id, name=name, layout=layout, is_default=False,
                        created_at=func.now(), updated_at=func.now(), created_by=actor.ref, updated_by=actor.ref, row_version=1,
                    )
                )
            else:
                lid = params["id"]
                version = _int("row_version", params.get("row_version"), low=1)
                done = u.conn.execute(
                    update(t.dashboard_layout)
                    .where(and_(t.dashboard_layout.c.id == lid, t.dashboard_layout.c.person_id == person, t.dashboard_layout.c.row_version == version))
                    .values(name=name, layout=layout, updated_at=func.now(), updated_by=actor.ref, row_version=version + 1)
                )
                if done.rowcount == 0:
                    _missing_or_stale(u.conn, lid, person)
            return _view(u.conn.execute(select(t.dashboard_layout).where(t.dashboard_layout.c.id == lid)).mappings().one())
    except IntegrityError as exc:
        if "dashboard_layout_name_idx" in str(exc.orig):
            raise DashboardLayoutInvalid("a view with this name already exists") from exc
        raise _guard_db(exc) from exc
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


def _missing_or_stale(conn: Connection, layout_id: uuid.UUID, person: uuid.UUID) -> None:
    row = conn.execute(select(t.dashboard_layout.c.id).where(and_(t.dashboard_layout.c.id == layout_id, t.dashboard_layout.c.person_id == person))).first()
    if row is None:
        raise DashboardLayoutNotFound(str(layout_id))
    raise ConflictStaleVersion("the view was changed meanwhile")


def delete_layout(engine: Engine, layout_id: uuid.UUID, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.dashboard.layout.delete``: one's own view; the built-in view cannot be deleted (it is not stored)."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            person = persons.for_actor(u)
            done = u.conn.execute(delete(t.dashboard_layout).where(and_(t.dashboard_layout.c.id == layout_id, t.dashboard_layout.c.person_id == person)))
            if done.rowcount == 0:
                raise DashboardLayoutNotFound(str(layout_id))
            return {"id": str(layout_id), "deleted": True}
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


def set_default(engine: Engine, layout_id: uuid.UUID, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.dashboard.layout.set_default``: the view to open first for its scope (the previous default is released in the same step)."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            person = persons.for_actor(u)
            row = u.conn.execute(
                select(t.dashboard_layout.c.production_id).where(and_(t.dashboard_layout.c.id == layout_id, t.dashboard_layout.c.person_id == person)).with_for_update()
            ).first()
            if row is None:
                raise DashboardLayoutNotFound(str(layout_id))
            col = t.dashboard_layout.c.production_id
            same = col.is_(None) if row[0] is None else col == row[0]
            u.conn.execute(
                update(t.dashboard_layout).where(and_(t.dashboard_layout.c.person_id == person, same, t.dashboard_layout.c.is_default.is_(True)))
                .values(is_default=False, updated_at=func.now(), updated_by=actor.ref)
            )  # fmt: skip
            u.conn.execute(update(t.dashboard_layout).where(t.dashboard_layout.c.id == layout_id).values(is_default=True, updated_at=func.now(), updated_by=actor.ref))
            return _view(u.conn.execute(select(t.dashboard_layout).where(t.dashboard_layout.c.id == layout_id)).mappings().one())
    except DBAPIError as exc:
        raise _guard_db(exc) from exc
