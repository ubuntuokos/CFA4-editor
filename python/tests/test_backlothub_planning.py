"""BacklotHub step 15 preparation (G2-15, RP-1): resources, teams, work calendars, exceptions and the day capacity.

The migration up and down is in ``test_the_schema_goes_up_and_down`` (dashboard) and the search test, which walk through 0010.
"""

from __future__ import annotations

import uuid
from datetime import date
from typing import Any

import pytest

pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")

from sqlalchemy import Engine, text  # noqa: E402

from cfa4_backlothub import commands  # noqa: E402
from cfa4_backlothub.db import schema as t  # noqa: E402
from cfa4_backlothub.db.uow import Actor  # noqa: E402
from backlot_helpers import ME, OTHER, backlot_events, make_production  # noqa: E402

MON, TUE, WED, SAT, SUN = date(2027, 3, 1), date(2027, 3, 2), date(2027, 3, 3), date(2027, 3, 6), date(2027, 3, 7)


def run(engine: Engine, command: str, params: dict[str, object] | None = None, actor: Actor | None = ME) -> dict[str, object]:
    return commands.run_command(engine, command, params, actor)


def ok(engine: Engine, command: str, params: dict[str, object] | None = None, actor: Actor | None = ME) -> Any:
    out = run(engine, command, params, actor)
    assert out["ok"], out
    return out["result"]


def err(engine: Engine, command: str, params: dict[str, object] | None = None, actor: Actor | None = ME) -> str:
    out = run(engine, command, params, actor)
    assert not out["ok"], out
    return str(out["code"])


def person(engine: Engine, name: str = "Anna", os_user_ref: str | None = None) -> str:
    p: dict[str, object] = {"display_name": name}
    if os_user_ref:
        p["os_user_ref"] = os_user_ref
    return str(ok(engine, "backlot.person.create", p)["id"])


def resource(engine: Engine, name: str = "Anna", os_user_ref: str | None = None, roles: list[str] | None = None) -> uuid.UUID:
    pid = person(engine, name, os_user_ref)
    return uuid.UUID(str(ok(engine, "backlot.resource.create", {"person_id": pid, "roles": roles or []})["id"]))


def calendar(engine: Engine, code: str = "part", weekly: list[int] | None = None) -> uuid.UUID:
    weekly = weekly if weekly is not None else [480, 480, 480, 480, 480, 0, 0]
    return uuid.UUID(str(ok(engine, "backlot.calendar.create", {"code": code, "name": code, "weekly_minutes": weekly})["id"]))


def capacity(engine: Engine, rid: uuid.UUID, day: date) -> int:
    from cfa4_backlothub.planning import calendars

    return calendars.day_capacity(engine, rid, day)


def default_calendar(engine: Engine) -> uuid.UUID:
    with engine.connect() as conn:
        return uuid.UUID(str(conn.execute(text("SELECT id FROM backlot.work_calendar WHERE code = 'default'")).scalar_one()))


# ---- the tables

def test_the_tables_match_the_sqlalchemy_definitions(engine: Engine) -> None:
    names = ("work_calendar", "resource", "team", "team_member", "resource_calendar_period", "calendar_exception", "production_work_calendar")
    with engine.connect() as conn:
        for name in names:
            table = t.metadata.tables[f"backlot.{name}"]
            cols = {r[0] for r in conn.execute(text("SELECT column_name FROM information_schema.columns WHERE table_schema = 'backlot' AND table_name = :t"), {"t": name})}
            assert cols - {"search_vector"} == {c.name for c in table.columns}, name  # the team has the generated search column


def test_the_system_calendar_is_seeded(engine: Engine) -> None:
    out = ok(engine, "backlot.calendar.list")
    assert [c["code"] for c in out] == ["default"]
    assert out[0]["weekly_minutes"] == [480, 480, 480, 480, 480, 0, 0]


# ---- resources

def test_a_resource_is_made_of_a_person_once(engine: Engine) -> None:
    pid = person(engine)
    made = ok(engine, "backlot.resource.create", {"person_id": pid, "roles": ["animator", " animator ", "compositor"], "note": "n"})
    assert made["roles"] == ["animator", "compositor"] and made["kind"] == "person" and made["row_version"] == 1
    assert err(engine, "backlot.resource.create", {"person_id": pid}) == "RESOURCE_PERSON_IN_USE"
    assert err(engine, "backlot.resource.create", {"person_id": str(uuid.uuid4())}) == "PERSON_NOT_FOUND"
    assert err(engine, "backlot.resource.create", {"person_id": person(engine, "B"), "roles": "animator"}) == "INPUT_INVALID"
    assert err(engine, "backlot.resource.create", {"person_id": person(engine, "C"), "roles": [""]}) == "INPUT_INVALID"
    assert len(ok(engine, "backlot.resource.list")) == 1


def test_update_retire_get_and_list(engine: Engine) -> None:
    rid = resource(engine, "Zed", roles=["sound"])
    resource(engine, "Abe", roles=["animator"])
    got = ok(engine, "backlot.resource.get", {"id": rid})
    upd = ok(engine, "backlot.resource.update", {"id": rid, "row_version": got["row_version"], "roles": ["grading"]})
    assert upd["roles"] == ["grading"] and upd["row_version"] == 2
    assert err(engine, "backlot.resource.update", {"id": rid, "row_version": 1, "roles": []}) == "CONFLICT_STALE_VERSION"
    assert err(engine, "backlot.resource.update", {"id": rid, "row_version": 2, "person_id": str(uuid.uuid4())}) == "INPUT_INVALID"
    assert err(engine, "backlot.resource.get", {"id": uuid.uuid4()}) == "RESOURCE_NOT_FOUND"
    listed = ok(engine, "backlot.resource.list")
    assert [r["roles"] for r in listed] == [["animator"], ["grading"]]  # by the person's name: Abe, Zed
    assert [r["id"] for r in ok(engine, "backlot.resource.list", {"role": "grading"})] == [str(rid)]
    ok(engine, "backlot.resource.retire", {"id": rid})
    assert [r["roles"] for r in ok(engine, "backlot.resource.list")] == [["animator"]]
    assert len(ok(engine, "backlot.resource.list", {"include_retired": True})) == 2
    assert ok(engine, "backlot.resource.retire", {"id": rid, "retired": False})["retired_at"] is None
    actions = [e["action"] for e in backlot_events(engine)]
    assert {"resource.created", "resource.updated", "resource.retired", "resource.restored"} <= set(actions)


def test_the_audit_never_holds_the_resource_note(engine: Engine) -> None:
    rid = resource(engine)
    row = ok(engine, "backlot.resource.get", {"id": rid})
    ok(engine, "backlot.resource.update", {"id": rid, "row_version": row["row_version"], "note": "secret words"})
    assert "secret words" not in str(backlot_events(engine))


# ---- calendars and the capacity rule

def test_a_calendar_is_checked(engine: Engine) -> None:
    for weekly in ([1] * 6, [1] * 8, [1441, 0, 0, 0, 0, 0, 0], [-1, 0, 0, 0, 0, 0, 0], [True] * 7, "x"):
        assert err(engine, "backlot.calendar.create", {"code": "bad", "name": "x", "weekly_minutes": weekly}) == "INPUT_INVALID", weekly
    assert err(engine, "backlot.calendar.create", {"code": "Bad Code", "name": "x", "weekly_minutes": [0] * 7}) == "INPUT_INVALID"
    assert err(engine, "backlot.calendar.create", {"code": "ok", "name": "x", "weekly_minutes": [0] * 7, "country": "ZZ"}) == "INPUT_INVALID"
    calendar(engine, "hu-default")
    assert err(engine, "backlot.calendar.create", {"code": "hu-default", "name": "x", "weekly_minutes": [0] * 7}) == "INPUT_INVALID"
    assert err(engine, "backlot.calendar.get", {"id": uuid.uuid4()}) == "CALENDAR_NOT_FOUND"


def test_the_default_capacity_is_a_working_week(engine: Engine) -> None:
    rid = resource(engine)
    assert [capacity(engine, rid, d) for d in (MON, TUE, SAT, SUN)] == [480, 480, 0, 0]


def test_a_part_time_period_scales_the_day_and_periods_chain(engine: Engine) -> None:
    rid, cal = resource(engine), calendar(engine, "wk")
    out = ok(engine, "backlot.resource.calendar.set", {"resource_id": rid, "calendar_id": cal, "valid_from": "2027-03-01", "percent": 50})
    assert capacity(engine, rid, MON) == 240 and capacity(engine, rid, date(2027, 2, 26)) == 480  # before the first period: the system calendar
    out = ok(engine, "backlot.resource.calendar.set", {"resource_id": rid, "calendar_id": cal, "valid_from": "2027-03-03"})
    assert [(p["valid_from"], p["valid_until"], p["percent"]) for p in out["periods"]] == [("2027-03-01", "2027-03-02", 50), ("2027-03-03", None, 100)]
    assert (capacity(engine, rid, TUE), capacity(engine, rid, WED)) == (240, 480)
    assert err(engine, "backlot.resource.calendar.set", {"resource_id": rid, "calendar_id": cal, "valid_from": "2027-03-03"}) == "RESOURCE_CALENDAR_INVALID"
    assert err(engine, "backlot.resource.calendar.set", {"resource_id": rid, "calendar_id": cal, "valid_from": "2027-03-02"}) == "RESOURCE_CALENDAR_INVALID"
    assert err(engine, "backlot.resource.calendar.set", {"resource_id": rid, "calendar_id": cal, "valid_from": "2027-04-01", "percent": 101}) == "RESOURCE_CALENDAR_INVALID"
    assert err(engine, "backlot.resource.calendar.set", {"resource_id": uuid.uuid4(), "calendar_id": cal, "valid_from": "2027-04-01"}) == "RESOURCE_NOT_FOUND"
    assert err(engine, "backlot.resource.calendar.set", {"resource_id": rid, "calendar_id": uuid.uuid4(), "valid_from": "2027-04-01"}) == "CALENDAR_NOT_FOUND"


def _exc(engine: Engine, **p: object) -> Any:
    return ok(engine, "backlot.calendar.exception.add", p)


def test_the_capacity_rule_one_case_per_day(engine: Engine) -> None:
    rid = resource(engine)
    cal = default_calendar(engine)
    _exc(engine, calendar_id=cal, kind="holiday", date_from="2027-03-01")  # Monday: a holiday
    _exc(engine, calendar_id=cal, kind="other_off", date_from="2027-03-02", minutes_override=240)  # Tuesday: half a day
    _exc(engine, resource_id=rid, kind="leave", date_from="2027-03-03", date_to="2027-03-04")  # Wednesday, Thursday: a leave
    _exc(engine, calendar_id=cal, kind="extra_work", date_from="2027-03-06", minutes_override=360)  # Saturday: a working day
    _exc(engine, resource_id=rid, kind="extra_work", date_from="2027-03-07", minutes_override=120)  # Sunday: this resource works
    assert [capacity(engine, rid, date(2027, 3, d)) for d in range(1, 9)] == [0, 240, 0, 0, 480, 360, 120, 480]
    ok(engine, "backlot.calendar.exception.add", {"calendar_id": cal, "kind": "holiday", "date_from": "2027-03-08"})
    assert capacity(engine, rid, date(2027, 3, 8)) == 0


def test_the_smaller_capacity_wins_and_a_leave_zeroes_extra_work(engine: Engine) -> None:
    rid = resource(engine)
    cal = default_calendar(engine)
    _exc(engine, calendar_id=cal, kind="other_off", date_from="2027-03-01", minutes_override=300)
    _exc(engine, calendar_id=cal, kind="holiday", date_from="2027-03-01")  # two exceptions on one day: the holiday (0) is smaller
    _exc(engine, resource_id=rid, kind="other_off", date_from="2027-03-02", minutes_override=100)  # the resource's own half-day
    _exc(engine, calendar_id=cal, kind="other_off", date_from="2027-03-02", minutes_override=200)
    _exc(engine, calendar_id=cal, kind="extra_work", date_from="2027-03-06", minutes_override=400)  # a working Saturday ...
    _exc(engine, resource_id=rid, kind="leave", date_from="2027-03-06")  # ... but this resource is on leave
    _exc(engine, calendar_id=cal, kind="holiday", date_from="2027-03-03")  # a holiday and extra work on the same day: the extra work stays
    _exc(engine, calendar_id=cal, kind="extra_work", date_from="2027-03-03", minutes_override=60)
    assert [capacity(engine, rid, d) for d in (MON, TUE, WED, SAT)] == [0, 100, 60, 0]


def test_a_part_time_resource_is_scaled_but_extra_work_is_not(engine: Engine) -> None:
    rid, cal = resource(engine), calendar(engine, "wk")
    ok(engine, "backlot.resource.calendar.set", {"resource_id": rid, "calendar_id": cal, "valid_from": "2027-01-01", "percent": 25})
    _exc(engine, calendar_id=cal, kind="extra_work", date_from="2027-03-06", minutes_override=400)
    assert (capacity(engine, rid, MON), capacity(engine, rid, SAT)) == (120, 400)


def test_exceptions_are_checked(engine: Engine) -> None:
    rid, cal = resource(engine), default_calendar(engine)
    bad: list[dict[str, object]] = [
        {"kind": "holiday", "date_from": "2027-03-01"},  # no target
        {"calendar_id": cal, "resource_id": rid, "kind": "other_off", "date_from": "2027-03-01"},  # two targets
        {"resource_id": rid, "kind": "holiday", "date_from": "2027-03-01"},  # a holiday of a resource
        {"calendar_id": cal, "kind": "leave", "date_from": "2027-03-01"},  # a leave of a calendar
        {"calendar_id": cal, "kind": "extra_work", "date_from": "2027-03-01"},  # no minutes
        {"calendar_id": cal, "kind": "other_off", "date_from": "2027-03-01", "minutes_override": 1441},
        {"calendar_id": cal, "kind": "sick", "date_from": "2027-03-01"},  # no health-related kind (SEC-06)
        {"calendar_id": cal, "kind": "holiday", "date_from": "2027-03-05", "date_to": "2027-03-01"},
        {"calendar_id": cal, "kind": "holiday", "date_from": "2027-03-01", "date_to": "2040-01-01"},
        {"calendar_id": cal, "kind": "holiday", "date_from": "not a date"},
    ]
    for p in bad:
        assert err(engine, "backlot.calendar.exception.add", p) in ("CALENDAR_EXCEPTION_INVALID", "INPUT_INVALID"), p
    assert err(engine, "backlot.calendar.exception.add", {"calendar_id": uuid.uuid4(), "kind": "holiday", "date_from": "2027-03-01"}) == "CALENDAR_NOT_FOUND"
    assert err(engine, "backlot.calendar.exception.add", {"resource_id": uuid.uuid4(), "kind": "leave", "date_from": "2027-03-01"}) == "RESOURCE_NOT_FOUND"
    assert err(engine, "backlot.calendar.exception.remove", {"id": uuid.uuid4()}) == "CALENDAR_EXCEPTION_INVALID"
    assert ok(engine, "backlot.calendar.exception.list", {"calendar_id": cal, "date_from": "2027-01-01"}) == []


def test_removing_an_exception_gives_the_day_back(engine: Engine) -> None:
    rid = resource(engine)
    eid = _exc(engine, resource_id=rid, kind="leave", date_from="2027-03-01")["id"]
    assert capacity(engine, rid, MON) == 0
    assert ok(engine, "backlot.calendar.exception.remove", {"id": eid}) == {"id": eid, "removed": True}
    assert capacity(engine, rid, MON) == 480
    assert "calendar.exception_removed" in [e["action"] for e in backlot_events(engine)]


def test_the_list_window_is_bounded(engine: Engine) -> None:
    cal = default_calendar(engine)
    _exc(engine, calendar_id=cal, kind="holiday", date_from="2027-12-25")
    assert err(engine, "backlot.calendar.exception.list", {"calendar_id": cal, "date_from": "2027-01-01", "date_to": "2028-12-31"}) == "RESOURCE_RANGE_TOO_LARGE"
    listed = ok(engine, "backlot.calendar.exception.list", {"calendar_id": cal, "date_from": "2027-01-01"})
    assert [e["date_from"] for e in listed] == ["2027-12-25"]  # the default window is 366 days


# ---- personal data (SEC-06)

def test_a_leave_label_is_for_its_own_person_and_never_in_the_audit(engine: Engine) -> None:
    rid = resource(engine, "Me", os_user_ref=ME.ref)
    rid2 = resource(engine, "Other", os_user_ref=OTHER.ref)
    _exc(engine, resource_id=rid, kind="leave", date_from="2027-03-01", label="doctor's appointment")
    _exc(engine, resource_id=rid2, kind="leave", date_from="2027-03-01", label="family reason")
    mine = ok(engine, "backlot.calendar.exception.list", {"resource_id": rid, "date_from": "2027-03-01"}, ME)
    other = ok(engine, "backlot.calendar.exception.list", {"resource_id": rid2, "date_from": "2027-03-01"}, ME)
    assert mine[0]["label"] == "doctor's appointment" and other[0]["label"] is None  # the day is visible, the words not
    assert ok(engine, "backlot.calendar.exception.list", {"resource_id": rid2, "date_from": "2027-03-01"}, OTHER)[0]["label"] == "family reason"
    assert "doctor" not in str(backlot_events(engine)) and "family" not in str(backlot_events(engine))


# ---- teams

def test_teams_and_dated_membership(engine: Engine) -> None:
    rid = resource(engine)
    pid = make_production(engine)
    shared = ok(engine, "backlot.team.create", {"code": "anim", "name": "Animation", "kind": "department"})
    local = ok(engine, "backlot.team.create", {"code": "anim", "name": "Animation team", "production_id": pid})  # the same code in a production
    assert err(engine, "backlot.team.create", {"code": "anim", "name": "again"}) == "INPUT_INVALID"  # NULL production counts as one value
    assert err(engine, "backlot.team.create", {"code": "anim", "name": "again", "production_id": pid}) == "INPUT_INVALID"
    assert err(engine, "backlot.team.create", {"code": "x1", "name": "x", "kind": "crew"}) == "INPUT_INVALID"
    assert err(engine, "backlot.team.create", {"code": "x1", "name": "x", "production_id": uuid.uuid4()}) == "PRODUCTION_NOT_FOUND"
    assert len(ok(engine, "backlot.team.list", {})) == 2
    other_pid = make_production(engine, "FILM-2")
    assert [x["id"] for x in ok(engine, "backlot.team.list", {"production_id": other_pid})] == [shared["id"]]
    assert local["production_id"] == str(pid)

    tid = shared["id"]
    out = ok(engine, "backlot.team.member.add", {"team_id": tid, "resource_id": rid, "valid_from": "2027-03-01"})
    assert out["members"] == [{"resource_id": str(rid), "valid_from": "2027-03-01", "valid_until": None}]
    assert err(engine, "backlot.team.member.add", {"team_id": tid, "resource_id": rid, "valid_from": "2027-04-01"}) == "INPUT_INVALID"  # still a member
    assert err(engine, "backlot.team.member.add", {"team_id": tid, "resource_id": uuid.uuid4()}) == "RESOURCE_NOT_FOUND"
    assert err(engine, "backlot.team.member.add", {"team_id": uuid.uuid4(), "resource_id": rid}) == "TEAM_NOT_FOUND"
    assert err(engine, "backlot.team.member.remove", {"team_id": tid, "resource_id": rid, "valid_until": "2027-02-01"}) == "INPUT_INVALID"
    out = ok(engine, "backlot.team.member.remove", {"team_id": tid, "resource_id": rid, "valid_until": "2027-03-31"})
    assert out["members"][0]["valid_until"] == "2027-03-31"
    assert err(engine, "backlot.team.member.remove", {"team_id": tid, "resource_id": rid}) == "TEAM_MEMBER_NOT_FOUND"
    ok(engine, "backlot.team.member.add", {"team_id": tid, "resource_id": rid, "valid_from": "2027-05-01"})  # a second spell is fine
    assert len(ok(engine, "backlot.team.member.add", {"team_id": ok(engine, "backlot.team.create", {"code": "snd", "name": "Sound"})["id"], "resource_id": rid})["members"]) == 1


# ---- the production's calendar and the remaining work

def test_the_production_calendar_falls_back_in_three_steps(engine: Engine) -> None:
    pid = make_production(engine, country="HU")
    default = default_calendar(engine)

    def resolved() -> uuid.UUID:
        with engine.connect() as conn:
            return uuid.UUID(str(conn.execute(text("SELECT backlot.production_calendar(:p)"), {"p": pid}).scalar_one()))

    assert resolved() == default
    hu = calendar(engine, "hu-default")
    assert resolved() == hu
    own = calendar(engine, "own")
    with engine.begin() as conn:
        conn.execute(text("INSERT INTO backlot.production_work_calendar (production_id, calendar_id, updated_by) VALUES (:p, :c, 'x')"), {"c": own, "p": pid})
    assert resolved() == own


def test_the_remaining_minutes_view(engine: Engine) -> None:
    from backlot_helpers import sql_task

    pid = make_production(engine)
    a = sql_task(engine, pid, "a")
    b = sql_task(engine, pid, "b")
    c = sql_task(engine, pid, "c")
    d = sql_task(engine, pid, "d")
    e = sql_task(engine, pid, "e")
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.task SET estimate_minutes = 90 WHERE id IN (:a, :c, :d, :e)"), {"a": a, "c": c, "d": d, "e": e})
        for task, status in ((c, "done"), (d, "omitted")):
            conn.execute(text("UPDATE backlot.task SET status_id = (SELECT s.id FROM backlot.status s JOIN backlot.status_list sl ON sl.id = s.status_list_id "
                              "WHERE sl.code = 'task_default' AND s.code = :s) WHERE id = :t"), {"s": status, "t": task})
        conn.execute(text("UPDATE backlot.task SET retired_at = now() WHERE id = :t"), {"t": e})
    with engine.connect() as conn:
        rows = {r[0]: (r[1], r[2]) for r in conn.execute(text("SELECT task_id, remaining_minutes, no_estimate FROM backlot.task_remaining_minutes"))}
    assert rows[a] == (90, False)  # open with an estimate
    assert rows[b] == (0, True)  # open without one: no load, but flagged
    assert rows[c] == (0, False) and rows[d] == (0, False) and rows[e] == (0, False)  # closed, cancelled, retired


# ---- never crash

def test_bad_input_is_answered_with_codes(engine: Engine) -> None:
    for command in ("backlot.resource.create", "backlot.calendar.create", "backlot.calendar.exception.add", "backlot.team.create", "backlot.team.member.add"):
        out = run(engine, command, {})
        assert not out["ok"] and out["code"] in ("INPUT_INVALID", "CALENDAR_EXCEPTION_INVALID"), (command, out)
    assert err(engine, "backlot.calendar.exception.list", {"date_from": "2027-01-01"}) == "CALENDAR_EXCEPTION_INVALID"
    assert err(engine, "backlot.resource.list", {"limit": 100000}) == "INPUT_INVALID"
    assert err(engine, "backlot.resource.create", {"person_id": "not-a-uuid"}) == "INPUT_INVALID"
