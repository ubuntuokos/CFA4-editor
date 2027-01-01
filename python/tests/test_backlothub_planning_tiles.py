"""BacklotHub step 15 (G2-15, RP-5): the capacity tiles; a tile's number equals the length of the list its drill-down opens."""

from __future__ import annotations

from datetime import date, timedelta
from typing import Any

import pytest

pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")

from sqlalchemy import Engine  # noqa: E402

from backlot_helpers import make_production  # noqa: E402
from test_backlothub_planning import err, ok, resource  # noqa: E402
from test_backlothub_planning_load import person_of, task  # noqa: E402


def monday() -> date:
    today = date.today()
    return today - timedelta(days=today.weekday())


def tile(engine: Engine, tile_id: str, params: dict[str, object] | None = None) -> Any:
    return ok(engine, "backlot.dashboard.tile", {"tile_id": tile_id, "params": params or {}})


def test_the_tiles_are_listed(engine: Engine) -> None:
    listed = ok(engine, "backlot.dashboard.tiles")
    ids = {x["tile_id"] for x in (listed["tiles"] if isinstance(listed, dict) else listed)}
    assert {"capacity.overloaded_resources", "capacity.utilization"} <= ids


def test_the_overload_tile_matches_its_drill_down(engine: Engine) -> None:
    a, b = resource(engine, "A"), resource(engine, "B")
    pid = make_production(engine)
    day = date.today() + timedelta(days=1)
    while day.weekday() > 4:  # a working day
        day += timedelta(days=1)
    task(engine, pid, 1000, day, day, [person_of(engine, a)])
    task(engine, pid, 100, day, day, [person_of(engine, b)])
    out = tile(engine, "capacity.overloaded_resources")
    assert out["data"]["total"] == 1 and out["data"]["resources"][0]["resource_id"] == str(a)
    drill = out["drill"]
    assert drill["command"] == "backlot.resource.conflicts"
    listed = ok(engine, drill["command"], drill["params"])
    assert listed["overloaded_resources"] == out["data"]["total"] == len({c["resource_id"] for c in listed["conflicts"] if c["kind"] == "overload"})
    assert tile(engine, "capacity.overloaded_resources", {"production_id": str(make_production(engine, "NONE-1"))})["data"]["total"] == 0


def test_the_utilization_tile_is_load_over_capacity(engine: Engine) -> None:
    rid = resource(engine)
    pid = make_production(engine)
    start = monday() + timedelta(days=7)
    task(engine, pid, 2400, start, start + timedelta(days=4), [person_of(engine, rid)])  # a whole week of a 28-day window
    out = tile(engine, "capacity.utilization")["data"]
    assert out["resources"] == 1 and out["days"] == 28 and out["load_minutes"] == 2400
    assert out["capacity_minutes"] > 0 and out["percent"] == round(100.0 * 2400 / out["capacity_minutes"], 1)
    assert err(engine, "backlot.dashboard.tile", {"tile_id": "capacity.utilization", "params": {"team_id": "00000000-0000-0000-0000-000000000000"}}) == "TEAM_NOT_FOUND"


def test_bad_tile_parameters_are_refused(engine: Engine) -> None:
    assert err(engine, "backlot.dashboard.tile", {"tile_id": "capacity.utilization", "params": {"production_id": "nope"}}) == "INPUT_INVALID"
    assert err(engine, "backlot.dashboard.tile", {"tile_id": "capacity.utilization", "params": {"limit": 3}}) == "INPUT_INVALID"


def test_a_team_is_found_by_search(engine: Engine) -> None:
    ok(engine, "backlot.team.create", {"code": "anim", "name": "Animációs csapat"})
    ok(engine, "backlot.team.create", {"code": "comp", "name": "Compositing"})
    hit = ok(engine, "backlot.search.query", {"text": "animacios", "types": ["team"]})
    assert [h["title"] for h in hit["hits"]] == ["Animációs csapat"]
    typo = ok(engine, "backlot.search.query", {"text": "composting", "types": ["team"]})
    assert [h["title"] for h in typo["hits"]] == ["Compositing"]
