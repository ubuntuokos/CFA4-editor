"""BacklotHub step 15 (G2-15, RP-2): load, conflicts and forecast, computed on read."""

from __future__ import annotations

import uuid
from datetime import date, timedelta
from typing import Any

import pytest

pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")

from sqlalchemy import Engine, text  # noqa: E402

from cfa4_backlothub.planning import calc  # noqa: E402
from backlot_helpers import ME, OTHER, add_member, make_production, sql_task  # noqa: E402
from test_backlothub_planning import calendar, err, ok, resource  # noqa: E402

MON = date(2027, 3, 1)  # a Monday


def task(engine: Engine, pid: uuid.UUID, minutes: int | None, start: date | None, due: date | None, people: list[uuid.UUID], *,
         role: str = "assignee", priority: str = "normal", closed: bool = False) -> uuid.UUID:
    tid = sql_task(engine, pid, "T", start_date=start, due_date=due)
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.task SET estimate_minutes = :m, priority = :p WHERE id = :t"), {"m": minutes, "p": priority, "t": tid})
        if closed:
            conn.execute(text("UPDATE backlot.task SET status_id = (SELECT s.id FROM backlot.status s WHERE s.category = 'closed' LIMIT 1) WHERE id = :t"), {"t": tid})
        for person in people:
            conn.execute(text("INSERT INTO backlot.task_assignment (task_id, person_id, role, created_by) VALUES (:t, :p, :r, 'x')"), {"t": tid, "p": person, "r": role})
    return tid


def person_of(engine: Engine, rid: uuid.UUID) -> uuid.UUID:
    with engine.connect() as conn:
        return uuid.UUID(str(conn.execute(text("SELECT person_id FROM backlot.resource WHERE id = :r"), {"r": rid}).scalar_one()))


def days(out: dict[str, Any], rid: uuid.UUID) -> dict[str, tuple[int, int, bool]]:
    r = next(x for x in out["resources"] if x["resource_id"] == str(rid))
    return {d["date"]: (d["capacity_minutes"], d["load_minutes"], d["overloaded"]) for d in r["days"]}


# ---- the pure arithmetic

def test_split_evenly_gives_the_rest_to_the_first_parts() -> None:
    assert [calc.split_evenly(10, 3, i) for i in range(3)] == [4, 3, 3]
    assert calc.split_evenly(5, 0, 0) == 0 and calc.split_evenly(-1, 2, 0) == 0 and calc.split_evenly(5, 2, 2) == 0


@pytest.mark.parametrize("minutes", [0, 1, 7, 479, 480, 481, 2400, 99991])
def test_a_placed_task_always_sums_to_its_minutes(minutes: int) -> None:
    cap = {MON + timedelta(days=i): (480 if i % 7 < 5 else 0) for i in range(30)}
    share = calc.Share("t", "p", "r", minutes, MON, MON + timedelta(days=20))
    placed = calc.place(share, MON, cap)
    assert sum(placed.days.values()) == minutes
    assert all(cap[d] > 0 for d in placed.days)


def test_place_covers_the_special_cases() -> None:
    cap = {MON + timedelta(days=i): 480 for i in range(5)}
    assert calc.place(calc.Share("t", "p", "r", 100, None, None), MON, cap).kind == "unscheduled"
    assert calc.place(calc.Share("t", "p", "r", 100, None, MON - timedelta(days=3)), MON, cap).days == {MON: 100}  # overdue: due now
    assert calc.place(calc.Share("t", "p", "r", 100, MON, MON), MON, {MON: 0}).kind == "no_working_day"
    assert calc.place(calc.Share("t", "p", "r", 0, MON, MON), MON, cap).days == {}


def test_overload_ranges_are_folded() -> None:
    d = [MON + timedelta(days=i) for i in range(5)]
    load = dict(zip(d, [500, 600, 100, 700, 480], strict=True))
    out = calc.overloads("r", load, {x: 480 for x in d})
    assert [(o.first, o.last, o.peak_minutes, o.days) for o in out] == [(d[0], d[1], 600, 2), (d[3], d[3], 700, 1)]
    assert calc.overloads("r", load, {x: 480 for x in d}, 150) == []  # 150 %: 600 < 720


# ---- load

def test_the_load_is_spread_over_the_working_days(engine: Engine) -> None:
    rid = resource(engine)
    pid = make_production(engine)
    task(engine, pid, 960, MON, MON + timedelta(days=4), [person_of(engine, rid)])  # Mon..Fri, 5 x 480
    out = ok(engine, "backlot.resource.load", {"resource_id": str(rid), "date_from": MON.isoformat(), "date_to": (MON + timedelta(days=6)).isoformat(), "as_of": MON.isoformat()})
    d = days(out, rid)
    assert [d[(MON + timedelta(days=i)).isoformat()][1] for i in range(7)] == [192, 192, 192, 192, 192, 0, 0]
    assert sum(v[1] for v in d.values()) == 960


def test_an_assignee_pair_shares_and_a_reviewer_does_not_load(engine: Engine) -> None:
    a, b, c = resource(engine, "A"), resource(engine, "B"), resource(engine, "C")
    pid = make_production(engine)
    t = task(engine, pid, 101, MON, MON, [person_of(engine, a), person_of(engine, b)])
    with engine.begin() as conn:
        conn.execute(text("INSERT INTO backlot.task_assignment (task_id, person_id, role, created_by) VALUES (:t, :p, 'reviewer', 'x')"), {"t": t, "p": person_of(engine, c)})
    out = ok(engine, "backlot.resource.load", {"date_from": MON.isoformat(), "date_to": MON.isoformat(), "as_of": MON.isoformat()})
    assert sorted(days(out, r)[MON.isoformat()][1] for r in (a, b, c)) == [0, 50, 51]


def test_overdue_work_is_due_today_and_unscheduled_work_is_summed(engine: Engine) -> None:
    rid = resource(engine)
    pid = make_production(engine)
    p = person_of(engine, rid)
    task(engine, pid, 300, None, MON - timedelta(days=10), [p])
    task(engine, pid, 120, None, None, [p])
    out = ok(engine, "backlot.resource.load", {"resource_id": str(rid), "date_from": MON.isoformat(), "date_to": MON.isoformat(), "as_of": MON.isoformat()})
    assert days(out, rid)[MON.isoformat()][1] == 300
    assert out["resources"][0]["unscheduled_minutes"] == 120


def test_closed_and_unestimated_tasks_do_not_load(engine: Engine) -> None:
    rid = resource(engine)
    pid = make_production(engine)
    p = person_of(engine, rid)
    task(engine, pid, 400, MON, MON, [p], closed=True)
    task(engine, pid, None, MON, MON, [p])
    out = ok(engine, "backlot.resource.load", {"resource_id": str(rid), "date_from": MON.isoformat(), "date_to": MON.isoformat(), "as_of": MON.isoformat()})
    assert days(out, rid)[MON.isoformat()][1] == 0
    kinds = [c["kind"] for c in ok(engine, "backlot.resource.conflicts", {"resource_id": str(rid), "date_from": MON.isoformat(), "date_to": MON.isoformat(), "as_of": MON.isoformat()})["conflicts"]]
    assert kinds == ["no_estimate"]


def test_an_assignee_without_a_resource_is_counted_apart(engine: Engine) -> None:
    pid = make_production(engine)
    nobody = uuid.UUID(str(ok(engine, "backlot.person.create", {"display_name": "Zed"})["id"]))
    task(engine, pid, 200, MON, MON, [nobody])
    out = ok(engine, "backlot.resource.load", {"date_from": MON.isoformat(), "date_to": MON.isoformat(), "as_of": MON.isoformat()})
    assert out["unresourced_minutes"] == {str(pid): 200}


def test_other_productions_add_to_the_load_but_hide_their_tasks(engine: Engine) -> None:
    rid = resource(engine)
    mine, theirs = make_production(engine, "MINE-1"), make_production(engine, "THEIR-1")
    p = person_of(engine, rid)
    task(engine, mine, 100, MON, MON, [p])
    task(engine, theirs, 200, MON, MON, [p])
    with engine.begin() as conn:
        conn.execute(text("DELETE FROM backlot.production_member WHERE production_id = :p AND actor_ref = :r"), {"p": theirs, "r": ME.ref})
    out = ok(engine, "backlot.resource.load", {"resource_id": str(rid), "date_from": MON.isoformat(), "date_to": MON.isoformat(), "as_of": MON.isoformat()})
    r = out["resources"][0]
    assert days(out, rid)[MON.isoformat()][1] == 300  # still counted: the overload is real
    assert [x["production_id"] for x in r["tasks"]] == [str(mine)] and r["other_productions_minutes"] == 200
    add_member(engine, theirs, OTHER, "viewer")
    out2 = ok(engine, "backlot.resource.load", {"resource_id": str(rid), "date_from": MON.isoformat(), "date_to": MON.isoformat(), "as_of": MON.isoformat()}, OTHER)
    assert [x["production_id"] for x in out2["resources"][0]["tasks"]] == [str(theirs)]


def test_a_team_scope_and_the_window_limit(engine: Engine) -> None:
    a, b = resource(engine, "A"), resource(engine, "B")
    team = ok(engine, "backlot.team.create", {"code": "t1", "name": "T"})["id"]
    ok(engine, "backlot.team.member.add", {"team_id": team, "resource_id": str(a), "valid_from": MON.isoformat()})
    out = ok(engine, "backlot.resource.load", {"team_id": team, "date_from": MON.isoformat(), "date_to": MON.isoformat(), "as_of": MON.isoformat()})
    assert [r["resource_id"] for r in out["resources"]] == [str(a)] and b
    assert err(engine, "backlot.resource.load", {"date_from": MON.isoformat(), "date_to": (MON + timedelta(days=400)).isoformat()}) == "RESOURCE_RANGE_TOO_LARGE"
    assert err(engine, "backlot.resource.load", {"date_from": MON.isoformat(), "date_to": (MON - timedelta(days=1)).isoformat()}) == "INPUT_INVALID"
    assert err(engine, "backlot.resource.load", {"team_id": str(uuid.uuid4())}) == "TEAM_NOT_FOUND"
    assert err(engine, "backlot.resource.load", {"resource_id": str(uuid.uuid4())}) == "RESOURCE_NOT_FOUND"


# ---- conflicts

def test_overload_and_leave_conflicts(engine: Engine) -> None:
    rid = resource(engine)
    pid = make_production(engine)
    p = person_of(engine, rid)
    task(engine, pid, 700, MON, MON, [p])  # 700 on a 480 day
    week = MON + timedelta(days=1)
    task(engine, pid, 100, week, week, [p])
    ok(engine, "backlot.calendar.exception.add", {"resource_id": str(rid), "kind": "leave", "date_from": week.isoformat(), "date_to": week.isoformat()})
    out = ok(engine, "backlot.resource.conflicts", {"resource_id": str(rid), "date_from": MON.isoformat(), "date_to": (MON + timedelta(days=4)).isoformat(), "as_of": MON.isoformat()})
    kinds = {c["kind"]: c for c in out["conflicts"]}
    assert kinds["overload"]["date_from"] == MON.isoformat() and kinds["overload"]["peak_minutes"] == 700
    assert kinds["on_leave"]["minutes"] == 100


def test_a_window_with_no_capacity_is_not_a_leave(engine: Engine) -> None:
    rid = resource(engine)
    pid = make_production(engine)
    sat = MON + timedelta(days=5)
    task(engine, pid, 100, sat, sat, [person_of(engine, rid)])
    out = ok(engine, "backlot.resource.conflicts", {"resource_id": str(rid), "date_from": MON.isoformat(), "date_to": (MON + timedelta(days=6)).isoformat(), "as_of": MON.isoformat()})
    assert [c["kind"] for c in out["conflicts"]] == ["no_capacity"]


# ---- forecast

def test_the_forecast_goes_by_due_date_then_priority(engine: Engine) -> None:
    rid = resource(engine)
    pid = make_production(engine)
    p = person_of(engine, rid)
    late = task(engine, pid, 480, MON, MON + timedelta(days=3), [p])
    first = task(engine, pid, 480, MON, MON + timedelta(days=1), [p])
    urgent = task(engine, pid, 480, MON, MON + timedelta(days=1), [p], priority="urgent")
    out = ok(engine, "backlot.schedule.forecast", {"resource_id": str(rid), "as_of": MON.isoformat()})
    finish = {x["task_id"]: x["projected_finish"] for x in out["tasks"]}
    assert finish[str(urgent)] == MON.isoformat()
    assert finish[str(first)] == (MON + timedelta(days=1)).isoformat()
    assert finish[str(late)] == (MON + timedelta(days=2)).isoformat()
    assert not any(x["projected_late"] for x in out["tasks"])
    assert out["resources"][0]["projected_finish"] == (MON + timedelta(days=2)).isoformat()


def test_the_forecast_skips_the_weekend_and_a_leave_and_flags_lateness(engine: Engine) -> None:
    rid = resource(engine)
    pid = make_production(engine)
    fri = MON + timedelta(days=4)
    ok(engine, "backlot.calendar.exception.add", {"resource_id": str(rid), "kind": "leave", "date_from": (fri + timedelta(days=3)).isoformat(), "date_to": (fri + timedelta(days=3)).isoformat()})
    t = task(engine, pid, 960, fri, fri + timedelta(days=4), [person_of(engine, rid)])  # Fri + Mon(leave) + Tue
    out = ok(engine, "backlot.schedule.forecast", {"resource_id": str(rid), "as_of": fri.isoformat()})
    row = next(x for x in out["tasks"] if x["task_id"] == str(t))
    assert row["projected_finish"] == (fri + timedelta(days=4)).isoformat()  # Fri 480 + Tue 480
    assert row["projected_late"] is False
    due_early = task(engine, pid, 960, fri, fri + timedelta(days=1), [person_of(engine, rid)])
    out2 = ok(engine, "backlot.schedule.forecast", {"resource_id": str(rid), "as_of": fri.isoformat()})
    assert next(x for x in out2["tasks"] if x["task_id"] == str(due_early))["projected_late"] is True


def test_a_calendar_with_no_working_day_never_finishes(engine: Engine) -> None:
    rid = resource(engine)
    cal = calendar(engine, "none", [0, 0, 0, 0, 0, 0, 0])
    ok(engine, "backlot.resource.calendar.set", {"resource_id": str(rid), "calendar_id": str(cal), "valid_from": "2020-01-01"})
    pid = make_production(engine)
    task(engine, pid, 100, MON, MON + timedelta(days=3), [person_of(engine, rid)])
    out = ok(engine, "backlot.schedule.forecast", {"resource_id": str(rid), "as_of": MON.isoformat()})
    assert out["tasks"][0]["projected_finish"] is None and out["tasks"][0]["projected_late"] is True
    assert out["resources"][0]["projected_finish"] is None


def test_bad_input_is_refused_not_crashed(engine: Engine) -> None:
    bads: list[dict[str, object]] = [{"date_from": "nope"}, {"as_of": 5}, {"threshold_percent": 0}, {"threshold_percent": "x"}, {"resource_id": "x"}]
    for bad in bads:
        assert err(engine, "backlot.resource.load", bad) in ("INPUT_INVALID", "PARAM_INVALID", "COMMAND_PARAM_INVALID")
