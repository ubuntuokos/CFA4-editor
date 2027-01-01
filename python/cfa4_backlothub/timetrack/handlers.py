"""Command handlers of the TimeTracker (step 16): ``(engine, actor, params) -> result``; ``commands.py`` binds them to ids."""

from __future__ import annotations

from collections.abc import Mapping
from typing import Any

from sqlalchemy import Engine

from ..db.uow import Actor
from . import categories, entries, export, report, timer, timesheets

Params = Mapping[str, Any]


def _rest(p: Params, *skip: str) -> dict[str, Any]:
    return {k: v for k, v in p.items() if k not in skip}


def time_start(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return timer.start(engine, p, actor)


def time_stop(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return timer.stop(engine, p, actor)


def timer_get(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return timer.get(engine, p, actor)


def timer_discard(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return timer.discard(engine, p, actor)


def entry_add(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return entries.add(engine, p, actor)


def entry_update(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return entries.update_entry(engine, p["id"], p["row_version"], _rest(p, "id", "row_version"), actor)


def entry_delete(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return entries.delete_entry(engine, p["id"], actor)


def entry_correct(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return entries.correct(engine, p, actor)


def entry_get(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return entries.get(engine, p["id"], actor)


def entry_list(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return entries.list_entries(engine, p, actor)


def category_create(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return categories.create(engine, p, actor)


def category_update(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return categories.update_category(engine, p["id"], p["row_version"], _rest(p, "id", "row_version"), actor)


def category_retire(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return categories.retire(engine, p["id"], bool(p.get("retired", True)), actor)


def category_list(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return categories.list_categories(engine, p)


def timesheet_get(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return timesheets.get(engine, p, actor)


def timesheet_list(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return timesheets.list_timesheets(engine, p, actor)


def time_report(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return report.report(engine, p, actor)


def time_export(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return export.export(engine, p, actor)
