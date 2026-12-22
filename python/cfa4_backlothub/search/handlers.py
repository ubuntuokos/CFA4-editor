"""Command handlers of Search: ``(engine, actor, params) -> result``; the registry (``commands.py``) binds them to ids."""

from __future__ import annotations

from collections.abc import Mapping
from typing import Any

from sqlalchemy import Engine

from ..db.uow import Actor
from . import saved
from . import service as sv

Params = Mapping[str, Any]


def query(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return sv.query(engine, p, actor)


def types(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return {"types": sv.types()}


def related(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return sv.related(engine, p["type"], p["id"], actor)


def saved_list(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return {"searches": saved.list_saved(engine, p.get("production_id"), actor)}


def saved_save(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return saved.save(engine, p, actor)


def saved_delete(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return saved.delete_saved(engine, p["id"], actor)


def saved_run(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return saved.run_saved(engine, p["id"], p, actor)
