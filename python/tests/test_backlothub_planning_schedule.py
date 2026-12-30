"""BacklotHub step 15 (G2-15, RP-3): dependencies on work days, critical path, shift with consequences, Gantt data."""

from __future__ import annotations

import uuid
from datetime import date, timedelta
from typing import Any

import pytest

pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")

from sqlalchemy import Engine, text  # noqa: E402

from cfa4_backlothub.planning import schedcalc as sc  # noqa: E402
from backlot_helpers import OTHER, add_member, make_production, sql_task  # noqa: E402
from test_backlothub_planning import err, ok  # noqa: E402

MON = date(2027, 3, 1)
CAL = sc.WorkCalendar((480, 480, 480, 480, 480, 0, 0))


def d(n: int) -> date:
    return MON + timedelta(days=n)


def tk(i: str, a: int | None, b: int | None, closed: bool = False) -> sc.T:
    return sc.T(i, d(a) if a is not None else None, d(b) if b is not None else None, closed)


# ---- the work-day arithmetic

def test_add_and_count_skip_weekends_and_holidays() -> None:
    assert CAL.add(d(4), 1) == d(7)  # Fri + 1 = Mon
    assert CAL.add(d(5), 0) == d(7)  # a Saturday starts on Monday
    assert CAL.add(d(7), -1) == d(4)
    assert CAL.count(d(0), d(6)) == 5
    holiday = sc.WorkCalendar(CAL.weekly, frozenset({d(7)}))
    assert holiday.add(d(4), 1) == d(8)
    worked = sc.WorkCalendar(CAL.weekly, extra=frozenset({d(5)}))
    assert worked.add(d(4), 1) == d(5)


def test_a_calendar_without_a_work_day_raises() -> None:
    empty = sc.WorkCalendar((0,) * 7)
    with pytest.raises(sc.NoWorkDay):
        empty.add(MON, 1)


def test_finish_to_start_and_start_to_start_violations() -> None:
    tasks = {"a": tk("a", 0, 4), "b": tk("b", 2, 6), "c": tk("c", 7, 9)}
    bad = sc.violations(CAL, tasks, [sc.Dep("a", "b", "finish_to_start"), sc.Dep("a", "c", "finish_to_start"), sc.Dep("a", "b", "start_to_start", 3)])
    assert [(v["successor_id"], v["kind"]) for v in bad] == [("b", "finish_to_start"), ("b", "start_to_start")]
    assert bad[0]["earliest_start"] == d(7).isoformat()  # the next work day after Friday
    assert sc.violations(CAL, {"a": tk("a", None, None), "b": tk("b", 0, 1)}, [sc.Dep("a", "b", "finish_to_start")]) == []  # no dates: skipped


def test_lag_counts_work_days_and_a_negative_lag_counts_as_zero() -> None:
    tasks = {"a": tk("a", 0, 0), "b": tk("b", 2, 3)}
    assert sc.violations(CAL, tasks, [sc.Dep("a", "b", "finish_to_start", 2)])[0]["earliest_start"] == d(3).isoformat()
    assert sc.violations(CAL, tasks, [sc.Dep("a", "b", "finish_to_start", -5)]) == []


def test_critical_path_slack() -> None:
    # a(Mon-Tue) -> b(Wed-Thu) -> end; c(Mon) -> end has slack; the project ends Thu
    tasks = {"a": tk("a", 0, 1), "b": tk("b", 2, 3), "c": tk("c", 0, 0)}
    res = sc.critical_path(CAL, tasks, [sc.Dep("a", "b", "finish_to_start")])
    assert res.project_end == d(3) and res.critical == ["a", "b"] and res.slack["c"] == 3
    assert res.slack == {"a": 0, "b": 0, "c": 3}


def test_critical_path_is_deterministic_and_skips_undated_tasks() -> None:
    tasks = {"a": tk("a", 0, 1), "b": tk("b", 2, 3), "x": tk("x", None, 4)}
    deps = [sc.Dep("a", "b", "finish_to_start")]
    assert sc.critical_path(CAL, tasks, deps).skipped == ["x"]
    assert sc.critical_path(CAL, tasks, deps) == sc.critical_path(CAL, dict(reversed(list(tasks.items()))), deps)
    assert sc.critical_path(CAL, {}, []).critical == []


def test_a_dependency_cycle_does_not_hang() -> None:
    tasks = {"a": tk("a", 0, 1), "b": tk("b", 2, 3)}
    sc.critical_path(CAL, tasks, [sc.Dep("a", "b", "finish_to_start"), sc.Dep("b", "a", "finish_to_start")])


def test_shift_cascades_by_the_least_needed_and_stops_at_closed_tasks() -> None:
    tasks = {"a": tk("a", 0, 1), "b": tk("b", 2, 3), "c": tk("c", 4, 4), "z": tk("z", 7, 7, closed=True)}
    deps = [sc.Dep("a", "b", "finish_to_start"), sc.Dep("b", "c", "finish_to_start"), sc.Dep("c", "z", "finish_to_start")]
    out = sc.shift(CAL, tasks, deps, "a", 1, True)
    moved = {m.task_id: (m.days, m.start, m.due) for m in out.moves}
    assert moved["a"] == (1, d(1), d(2)) and moved["b"] == (1, d(3), d(4)) and moved["c"][1] == d(7)
    assert out.blocked == ["z"] and "z" not in moved
    assert sc.shift(CAL, tasks, deps, "a", 1, False).moves[0].task_id == "a" and len(sc.shift(CAL, tasks, deps, "a", 1, False).moves) == 1
    assert sc.shift(CAL, {"a": tk("a", 0, 1, closed=True)}, [], "a", 1, True).blocked == ["a"]


# ---- the commands

def two_tasks(engine: Engine) -> tuple[uuid.UUID, uuid.UUID, uuid.UUID]:
    pid = make_production(engine)
    a = sql_task(engine, pid, "A", start_date=MON, due_date=d(1))
    b = sql_task(engine, pid, "B", start_date=d(2), due_date=d(3))
    ok(engine, "backlot.task.dependency.add", {"predecessor_id": str(a), "successor_id": str(b)})
    return pid, a, b


def test_gantt_and_critical_path_commands(engine: Engine) -> None:
    pid, a, b = two_tasks(engine)
    g = ok(engine, "backlot.schedule.gantt", {"production_id": str(pid)})
    assert [x["task_id"] for x in g["tasks"]] == [str(a), str(b)] and all(x["critical"] for x in g["tasks"])
    assert g["violations"] == [] and g["non_working_days"] == [] and len(g["dependencies"]) == 1
    wide = ok(engine, "backlot.schedule.gantt", {"production_id": str(pid), "date_from": MON.isoformat(), "date_to": d(6).isoformat()})
    assert wide["non_working_days"] == [d(5).isoformat(), d(6).isoformat()]
    cp = ok(engine, "backlot.schedule.critical_path", {"production_id": str(pid)})
    assert cp["critical"] == sorted([str(a), str(b)]) and cp["project_end"] == d(3).isoformat()
    assert err(engine, "backlot.schedule.gantt", {"production_id": str(uuid.uuid4())}) == "PRODUCTION_NOT_FOUND"
    assert err(engine, "backlot.schedule.gantt", {"production_id": str(pid), "date_from": "2027-03-05", "date_to": "2027-03-01"}) == "INPUT_INVALID"


def test_an_empty_production_has_an_empty_gantt(engine: Engine) -> None:
    pid = make_production(engine)
    sql_task(engine, pid, "no dates")
    g = ok(engine, "backlot.schedule.gantt", {"production_id": str(pid)})
    assert g["tasks"] == [] and len(g["skipped_no_dates"]) == 1


def test_the_shift_previews_and_then_writes_in_one_go(engine: Engine) -> None:
    pid, a, b = two_tasks(engine)
    prev = ok(engine, "backlot.schedule.shift", {"production_id": str(pid), "task_id": str(a), "working_days": 3})
    assert prev["dry_run"] is True and {m["task_id"] for m in prev["moves"]} == {str(a), str(b)} and prev["violations_after"] == []
    with engine.connect() as conn:
        assert str(conn.execute(text("SELECT start_date FROM backlot.task WHERE id = :t"), {"t": a}).scalar_one()) == MON.isoformat()  # nothing written
    done = ok(engine, "backlot.schedule.shift", {"production_id": str(pid), "task_id": str(a), "working_days": 3, "dry_run": False})
    assert done["dry_run"] is False
    with engine.connect() as conn:
        rows = {r[0]: (r[1], r[2], r[3]) for r in conn.execute(text("SELECT id, start_date, due_date, row_version FROM backlot.task WHERE production_id = :p"), {"p": pid})}
    assert rows[a][0] == d(3) and rows[a][1] == d(4) and rows[a][2] == 2  # Thu-Fri
    assert rows[b][0] == d(7) and rows[b][1] == d(8)  # Mon-Tue: after the weekend
    ev = [e for e in __import__("backlot_helpers").backlot_events(engine) if e["action"] == "task.updated" and "schedule.shift" in str(e)]
    assert len(ev) == 2


def test_the_shift_refuses_what_it_must(engine: Engine) -> None:
    pid, a, b = two_tasks(engine)
    undated = sql_task(engine, pid, "U")
    assert err(engine, "backlot.schedule.shift", {"production_id": str(pid), "task_id": str(undated), "working_days": 1}) == "SCHEDULE_NO_DATES"
    assert err(engine, "backlot.schedule.shift", {"production_id": str(pid), "task_id": str(uuid.uuid4()), "working_days": 1}) == "TASK_NOT_FOUND"
    assert err(engine, "backlot.schedule.shift", {"production_id": str(pid), "task_id": str(a), "working_days": 0}) == "INPUT_INVALID"
    assert err(engine, "backlot.schedule.shift", {"production_id": str(pid), "task_id": str(a), "working_days": 1, "dry_run": "yes"}) == "INPUT_INVALID"
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.task SET status_id = (SELECT id FROM backlot.status WHERE category = 'closed' LIMIT 1) WHERE id = :t"), {"t": a})
    assert err(engine, "backlot.schedule.shift", {"production_id": str(pid), "task_id": str(a), "working_days": 1}) == "SCHEDULE_SHIFT_BLOCKED"


def test_writing_needs_a_write_role_and_reading_needs_membership(engine: Engine) -> None:
    pid, a, _ = two_tasks(engine)
    assert err(engine, "backlot.schedule.gantt", {"production_id": str(pid)}, OTHER) == "PERMISSION_DENIED"
    add_member(engine, pid, OTHER, "viewer")
    assert ok(engine, "backlot.schedule.critical_path", {"production_id": str(pid)}, OTHER)["critical"]
    ok(engine, "backlot.schedule.shift", {"production_id": str(pid), "task_id": str(a), "working_days": 1}, OTHER)  # a preview only
    assert err(engine, "backlot.schedule.shift", {"production_id": str(pid), "task_id": str(a), "working_days": 1, "dry_run": False}, OTHER) == "PERMISSION_DENIED"


def test_the_production_calendar_changes_the_work_days(engine: Engine) -> None:
    pid, a, b = two_tasks(engine)
    six = ok(engine, "backlot.calendar.create", {"code": "six", "name": "six", "weekly_minutes": [480, 480, 480, 480, 480, 480, 0]})
    ok(engine, "backlot.calendar.production.set", {"production_id": str(pid), "calendar_id": six["id"]})
    out = ok(engine, "backlot.schedule.shift", {"production_id": str(pid), "task_id": str(a), "working_days": 3})
    assert next(m for m in out["moves"] if m["task_id"] == str(b))["start"] == d(5).isoformat()
    g = ok(engine, "backlot.schedule.gantt", {"production_id": str(pid), "date_from": MON.isoformat(), "date_to": d(6).isoformat()})
    assert g["non_working_days"] == [d(6).isoformat()]
    ok(engine, "backlot.calendar.production.set", {"production_id": str(pid)})  # back to the default
    assert ok(engine, "backlot.schedule.gantt", {"production_id": str(pid), "date_from": MON.isoformat(), "date_to": d(6).isoformat()})["non_working_days"] == [d(5).isoformat(), d(6).isoformat()]
    assert err(engine, "backlot.calendar.production.set", {"production_id": str(pid), "calendar_id": str(uuid.uuid4())}) == "CALENDAR_NOT_FOUND"


def test_a_holiday_moves_the_shift(engine: Engine) -> None:
    pid, a, b = two_tasks(engine)
    cal = ok(engine, "backlot.calendar.create", {"code": "hol", "name": "hol", "weekly_minutes": [480, 480, 480, 480, 480, 0, 0]})
    ok(engine, "backlot.calendar.exception.add", {"calendar_id": cal["id"], "kind": "holiday", "date_from": d(7).isoformat(), "date_to": d(7).isoformat()})
    ok(engine, "backlot.calendar.production.set", {"production_id": str(pid), "calendar_id": cal["id"]})
    out: Any = ok(engine, "backlot.schedule.shift", {"production_id": str(pid), "task_id": str(a), "working_days": 3})
    assert next(m for m in out["moves"] if m["task_id"] == str(b))["start"] == d(8).isoformat()  # Monday is a holiday


# ---- holidays

def test_holidays_are_generated_once_and_change_the_capacity(engine: Engine) -> None:
    pytest.importorskip("holidays")
    cal = ok(engine, "backlot.calendar.create", {"code": "hu", "name": "HU", "weekly_minutes": [480, 480, 480, 480, 480, 0, 0], "country": "HU"})
    prev = ok(engine, "backlot.calendar.holidays.generate", {"calendar_id": cal["id"], "years": [2027]})
    assert prev["dry_run"] is True and "2027-03-15" in [x["date"] for x in prev["added"]]
    assert ok(engine, "backlot.calendar.exception.list", {"calendar_id": cal["id"], "date_from": "2027-01-01", "date_to": "2027-12-31"}) == []
    done = ok(engine, "backlot.calendar.holidays.generate", {"calendar_id": cal["id"], "years": [2027], "dry_run": False})
    again = ok(engine, "backlot.calendar.holidays.generate", {"calendar_id": cal["id"], "years": [2027], "dry_run": False})
    assert len(done["added"]) > 5 and again["added"] == [] and again["already_present"] == len(done["added"])
    got = ok(engine, "backlot.calendar.exception.list", {"calendar_id": cal["id"], "date_from": "2027-03-15", "date_to": "2027-03-15"})
    assert got[0]["kind"] == "holiday" and got[0]["source"] == "generated"


def test_holidays_refuse_bad_input(engine: Engine) -> None:
    pytest.importorskip("holidays")
    cal = ok(engine, "backlot.calendar.create", {"code": "xx", "name": "XX", "weekly_minutes": [480] * 5 + [0, 0]})["id"]
    assert err(engine, "backlot.calendar.holidays.generate", {"calendar_id": cal, "years": [2027]}) == "CALENDAR_COUNTRY_UNKNOWN"  # no country at all
    assert err(engine, "backlot.calendar.holidays.generate", {"calendar_id": cal, "years": [2027], "country": "ZZ"}) == "CALENDAR_COUNTRY_UNKNOWN"
    assert err(engine, "backlot.calendar.holidays.generate", {"calendar_id": cal, "years": [], "country": "HU"}) == "INPUT_INVALID"
    assert err(engine, "backlot.calendar.holidays.generate", {"calendar_id": cal, "years": [1500], "country": "HU"}) == "INPUT_INVALID"
    assert err(engine, "backlot.calendar.holidays.generate", {"calendar_id": cal, "years": list(range(2000, 2012)), "country": "HU"}) == "INPUT_INVALID"
