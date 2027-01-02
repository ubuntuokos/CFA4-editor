"""BacklotHub step 15 (G2-15, RP-4): schedule scenarios: differences only, compare, accept all or nothing."""

from __future__ import annotations

import uuid
from datetime import date, timedelta
from typing import Any

import pytest

pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")

from sqlalchemy import Engine, text  # noqa: E402

from backlot_helpers import OTHER, add_member, backlot_events, count, make_production  # noqa: E402
from test_backlothub_planning import err, ok, resource  # noqa: E402
from test_backlothub_planning_load import person_of, task  # noqa: E402

MON = date(2027, 3, 1)


def d(n: int) -> date:
    return MON + timedelta(days=n)


def scenario(engine: Engine, pid: uuid.UUID, name: str = "what if") -> str:
    return str(ok(engine, "backlot.schedule.scenario.create", {"production_id": str(pid), "name": name})["id"])


def row(engine: Engine, tid: uuid.UUID) -> tuple[Any, ...]:
    with engine.connect() as conn:
        return tuple(conn.execute(text("SELECT start_date, due_date, estimate_minutes, row_version FROM backlot.task WHERE id = :t"), {"t": tid}).one())


def test_a_scenario_keeps_only_the_differences(engine: Engine) -> None:
    pid = make_production(engine)
    tid = task(engine, pid, 100, MON, d(1), [])
    before = row(engine, tid)
    sid = scenario(engine, pid)
    out = ok(engine, "backlot.schedule.scenario.set_task", {"scenario_id": sid, "task_id": str(tid), "due_date": d(4).isoformat()})
    assert out["base_row_version"] == before[3] and out["due_date"] == d(4).isoformat()
    assert row(engine, tid) == before  # the live plan did not move
    assert count(engine, "schedule_scenario_task") == 1
    ok(engine, "backlot.schedule.scenario.set_task", {"scenario_id": sid, "task_id": str(tid), "estimate_minutes": 300})
    assert count(engine, "schedule_scenario_task") == 1  # the same row, now with two differences
    assert [s["name"] for s in ok(engine, "backlot.schedule.scenario.list", {"production_id": str(pid)})] == ["what if"]


def test_scenario_input_is_checked(engine: Engine) -> None:
    pid, other = make_production(engine), make_production(engine, "OTHER-1")
    tid = task(engine, pid, 100, MON, d(1), [])
    foreign = task(engine, other, 100, MON, d(1), [])
    sid = scenario(engine, pid)
    assert err(engine, "backlot.schedule.scenario.create", {"production_id": str(pid), "name": "what if"}) == "INPUT_INVALID"  # the name is unique
    assert err(engine, "backlot.schedule.scenario.set_task", {"scenario_id": sid, "task_id": str(tid)}) == "INPUT_INVALID"  # nothing to change
    assert err(engine, "backlot.schedule.scenario.set_task", {"scenario_id": sid, "task_id": str(foreign), "due_date": d(2).isoformat()}) == "TASK_NOT_FOUND"
    assert err(engine, "backlot.schedule.scenario.set_task", {"scenario_id": sid, "task_id": str(tid), "due_date": (MON - timedelta(days=2)).isoformat()}) == "TASK_DATES_INVALID"
    assert err(engine, "backlot.schedule.scenario.set_task", {"scenario_id": str(uuid.uuid4()), "task_id": str(tid), "due_date": d(2).isoformat()}) == "SCHEDULE_SCENARIO_NOT_FOUND"
    assert err(engine, "backlot.schedule.scenario.set_assignment", {"scenario_id": sid, "task_id": str(tid), "person_id": str(uuid.uuid4()), "op": "add"}) == "PERSON_NOT_FOUND"
    assert err(engine, "backlot.schedule.scenario.set_assignment", {"scenario_id": sid, "task_id": str(tid), "person_id": str(uuid.uuid4()), "op": "swap"}) == "INPUT_INVALID"
    assert err(engine, "backlot.schedule.scenario.create", {"production_id": str(pid), "name": "x"}, OTHER) == "PERMISSION_DENIED"


def test_the_load_can_be_asked_of_the_scenario(engine: Engine) -> None:
    rid = resource(engine)
    pid = make_production(engine)
    tid = task(engine, pid, 960, MON, MON, [person_of(engine, rid)])  # 960 minutes on one 480-minute day: overloaded
    sid = scenario(engine, pid)
    ok(engine, "backlot.schedule.scenario.set_task", {"scenario_id": sid, "task_id": str(tid), "due_date": d(1).isoformat()})
    win: dict[str, object] = {"resource_id": str(rid), "date_from": MON.isoformat(), "date_to": d(1).isoformat(), "as_of": MON.isoformat()}
    live = ok(engine, "backlot.resource.load", win)["resources"][0]["days"]
    scen = ok(engine, "backlot.resource.load", {**win, "scenario": sid})["resources"][0]["days"]
    assert [x["load_minutes"] for x in live] == [960, 0] and [x["load_minutes"] for x in scen] == [480, 480]
    assert [x["overloaded"] for x in scen] == [False, False]
    cmp = ok(engine, "backlot.schedule.scenario.compare", {"scenario_id": sid, **{k: v for k, v in win.items() if k != "resource_id"}})
    assert [c["kind"] for c in cmp["resolved_conflicts"]] == ["overload"] and cmp["new_conflicts"] == [] and cmp["tasks"][0]["new_due"] == d(1).isoformat()
    assert err(engine, "backlot.resource.load", {**win, "scenario": str(uuid.uuid4())}) == "SCHEDULE_SCENARIO_NOT_FOUND"
    assert err(engine, "backlot.resource.load", {**win, "scenario": sid, "production_id": str(make_production(engine, "OTHER-1"))}) == "INPUT_INVALID"
    assert err(engine, "backlot.resource.load", {**win, "scenario": sid}, OTHER) == "PERMISSION_DENIED"


def test_a_scenario_assignee_moves_the_load(engine: Engine) -> None:
    a, b = resource(engine, "A"), resource(engine, "B")
    pid = make_production(engine)
    tid = task(engine, pid, 400, MON, MON, [person_of(engine, a)])
    sid = scenario(engine, pid)
    ok(engine, "backlot.schedule.scenario.set_assignment", {"scenario_id": sid, "task_id": str(tid), "person_id": str(person_of(engine, a)), "op": "remove"})
    ok(engine, "backlot.schedule.scenario.set_assignment", {"scenario_id": sid, "task_id": str(tid), "person_id": str(person_of(engine, b)), "op": "add"})
    win: dict[str, object] = {"date_from": MON.isoformat(), "date_to": MON.isoformat(), "as_of": MON.isoformat(), "scenario": sid}
    loads = {r["resource_id"]: r["days"][0]["load_minutes"] for r in ok(engine, "backlot.resource.load", win)["resources"]}
    assert loads == {str(a): 0, str(b): 400}


def test_accept_writes_the_live_plan_in_one_go(engine: Engine) -> None:
    a, b = resource(engine, "A"), resource(engine, "B")
    pid = make_production(engine)
    t1 = task(engine, pid, 100, MON, d(1), [person_of(engine, a)])
    t2 = task(engine, pid, 100, MON, d(1), [])
    sid = scenario(engine, pid)
    ok(engine, "backlot.schedule.scenario.set_task", {"scenario_id": sid, "task_id": str(t1), "due_date": d(3).isoformat(), "estimate_minutes": 250})
    ok(engine, "backlot.schedule.scenario.set_task", {"scenario_id": sid, "task_id": str(t2), "start_date": d(1).isoformat()})
    ok(engine, "backlot.schedule.scenario.set_assignment", {"scenario_id": sid, "task_id": str(t1), "person_id": str(person_of(engine, a)), "op": "remove"})
    ok(engine, "backlot.schedule.scenario.set_assignment", {"scenario_id": sid, "task_id": str(t2), "person_id": str(person_of(engine, b)), "op": "add"})
    v1 = row(engine, t1)[3]
    done = ok(engine, "backlot.schedule.scenario.accept", {"scenario_id": sid})
    assert done["state"] == "accepted" and done["applied_tasks"] == 2
    assert row(engine, t1) == (MON, d(3), 250, v1 + 1) and row(engine, t2)[0] == d(1)
    with engine.connect() as conn:
        who = {(str(r[0]), str(r[1])) for r in conn.execute(text("SELECT task_id, person_id FROM backlot.task_assignment WHERE role = 'assignee'"))}
    assert who == {(str(t2), str(person_of(engine, b)))}
    via = [e for e in backlot_events(engine) if "scenario" in str(e.get("change", e)) and e["action"] in ("task.updated", "task.unassigned", "task.assigned")]
    assert len(via) == 4
    assert err(engine, "backlot.schedule.scenario.accept", {"scenario_id": sid}) == "SCHEDULE_SCENARIO_NOT_OPEN"
    assert err(engine, "backlot.schedule.scenario.set_task", {"scenario_id": sid, "task_id": str(t1), "estimate_minutes": 1}) == "SCHEDULE_SCENARIO_NOT_OPEN"


def test_a_changed_task_stops_the_whole_accept(engine: Engine) -> None:
    pid = make_production(engine)
    t1 = task(engine, pid, 100, MON, d(1), [])
    t2 = task(engine, pid, 100, MON, d(1), [])
    sid = scenario(engine, pid)
    for t in (t1, t2):
        ok(engine, "backlot.schedule.scenario.set_task", {"scenario_id": sid, "task_id": str(t), "due_date": d(4).isoformat()})
    ok(engine, "backlot.task.update", {"id": str(t2), "row_version": row(engine, t2)[3], "title": "changed meanwhile"})
    out = ok(engine, "backlot.schedule.scenario.compare", {"scenario_id": sid, "as_of": MON.isoformat()})
    assert [x["stale"] for x in out["tasks"]].count(True) == 1
    assert err(engine, "backlot.schedule.scenario.accept", {"scenario_id": sid}) == "SCHEDULE_SCENARIO_STALE"
    assert row(engine, t1)[1] == d(1) and row(engine, t2)[1] == d(1)  # nothing was applied, not even the fresh one
    assert ok(engine, "backlot.schedule.scenario.list", {"production_id": str(pid), "state": "open"})[0]["id"] == sid


def test_discard_and_membership(engine: Engine) -> None:
    pid = make_production(engine)
    sid = scenario(engine, pid)
    assert err(engine, "backlot.schedule.scenario.list", {"production_id": str(pid)}, OTHER) == "PERMISSION_DENIED"
    add_member(engine, pid, OTHER, "viewer")
    assert len(ok(engine, "backlot.schedule.scenario.list", {"production_id": str(pid)}, OTHER)) == 1
    assert err(engine, "backlot.schedule.scenario.discard", {"scenario_id": sid}, OTHER) == "PERMISSION_DENIED"
    assert ok(engine, "backlot.schedule.scenario.discard", {"scenario_id": sid})["state"] == "discarded"
    assert err(engine, "backlot.schedule.scenario.discard", {"scenario_id": sid}) == "SCHEDULE_SCENARIO_NOT_OPEN"
    assert ok(engine, "backlot.schedule.scenario.list", {"production_id": str(pid), "state": "open"}) == []
