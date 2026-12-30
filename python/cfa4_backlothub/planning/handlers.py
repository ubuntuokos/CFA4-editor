"""Command handlers of Resource Planning (step 15 preparation): ``(engine, actor, params) -> result``; ``commands.py`` binds them to ids."""

from __future__ import annotations

from collections.abc import Mapping
from typing import Any

from sqlalchemy import Engine

from ..db.uow import Actor
from . import calendars, load, resources, scenarios, schedule, teams

Params = Mapping[str, Any]


def _rest(p: Params, *skip: str) -> dict[str, Any]:
    return {k: v for k, v in p.items() if k not in skip}


def resource_create(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return resources.create(engine, p, actor)


def resource_update(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return resources.update_resource(engine, p["id"], p["row_version"], _rest(p, "id", "row_version"), actor)


def resource_retire(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return resources.retire(engine, p["id"], bool(p.get("retired", True)), actor)


def resource_get(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return resources.get(engine, p["id"])


def resource_list(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return resources.list_resources(engine, p)


def resource_calendar_set(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return calendars.set_period(engine, p, actor)


def calendar_create(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return calendars.create_calendar(engine, p, actor)


def calendar_get(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return calendars.get_calendar(engine, p["id"])


def calendar_list(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return calendars.list_calendars(engine)


def exception_add(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return calendars.add_exception(engine, p, actor)


def exception_remove(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return calendars.remove_exception(engine, p["id"], actor)


def exception_list(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return calendars.list_exceptions(engine, p, actor)


def team_create(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return teams.create(engine, p, actor)


def team_list(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return teams.list_teams(engine, p)


def team_member_add(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return teams.add_member(engine, p, actor)


def team_member_remove(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return teams.remove_member(engine, p, actor)


def resource_load(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return load.load(engine, p, actor)


def resource_conflicts(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return load.conflicts(engine, p, actor)


def schedule_forecast(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return load.forecast(engine, p, actor)


def schedule_gantt(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return schedule.gantt(engine, p, actor)


def schedule_critical_path(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return schedule.critical_path(engine, p, actor)


def schedule_shift(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return schedule.shift(engine, p, actor)


def schedule_check(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return schedule.dependency_check(engine, p, actor)


def production_calendar_set(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return schedule.set_production_calendar(engine, p, actor)


def holidays_generate(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return calendars.generate_holidays(engine, p, actor)


def scenario_create(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return scenarios.create(engine, p, actor)


def scenario_set_task(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return scenarios.set_task(engine, p, actor)


def scenario_set_assignment(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return scenarios.set_assignment(engine, p, actor)


def scenario_compare(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return scenarios.compare(engine, p, actor)


def scenario_accept(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return scenarios.accept(engine, p, actor)


def scenario_discard(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return scenarios.discard(engine, p, actor)


def scenario_list(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return scenarios.list_scenarios(engine, p, actor)
