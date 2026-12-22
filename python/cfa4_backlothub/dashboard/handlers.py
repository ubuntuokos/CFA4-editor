"""Command handlers of the Dashboard: ``(engine, actor, params) -> result``; the registry (``commands.py``) binds them to ids."""

from __future__ import annotations

from collections.abc import Mapping
from typing import Any

from sqlalchemy import Engine

from ..db.uow import Actor
from . import service as sv

Params = Mapping[str, Any]


def tiles(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return {"tiles": sv.list_tiles()}


def tile(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return sv.tile(engine, p["tile_id"], p.get("production_id"), p.get("params"), actor)


def summary(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return sv.summary(engine, p["production_id"], actor)


def changed(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return sv.changed(engine, p.get("since_seq"))


def layout_list(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return sv.list_layouts(engine, p.get("production_id"), actor)


def layout_save(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return sv.save_layout(engine, p, actor)


def layout_delete(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return sv.delete_layout(engine, p["id"], actor)


def layout_set_default(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return sv.set_default(engine, p["id"], actor)
