"""BacklotHub step 5 (G2-05 section 6), TM-5: recurring tasks (RFC 5545 rules, idempotent materialisation)."""

from __future__ import annotations

import threading
import time
import uuid
from datetime import date
from typing import Any

import pytest

pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")
pytest.importorskip("dateutil")

from sqlalchemy import Engine, text  # noqa: E402

from cfa4_backlothub import commands  # noqa: E402
from cfa4_backlothub.errors import ConflictStaleVersion, InvalidInput, PermissionDenied, RecurrenceNotFound, RecurrenceRuleInvalid  # noqa: E402
from cfa4_backlothub.task import person as pe  # noqa: E402
from cfa4_backlothub.task import recurrence as rc  # noqa: E402
from cfa4_backlothub.task import tasks as tk  # noqa: E402
from backlot_helpers import ME, OTHER, add_member, backlot_events, count, make_production  # noqa: E402

TODAY = date(2026, 12, 8)  # a Tuesday


def _rule(engine: Engine, pid: uuid.UUID, rrule: str, dtstart: str = "2026-12-01", **extra: Any) -> dict[str, Any]:
    template = extra.pop("template", {"title": "Weekly prep {date}"})
    return rc.create(engine, pid, {"rrule": rrule, "dtstart": dtstart, "template": template, **extra}, ME)


def _dates(engine: Engine, rid: str) -> list[str]:
    with engine.connect() as conn:
        rows = conn.execute(text("SELECT occurrence_date FROM backlot.task WHERE recurrence_id = :r ORDER BY occurrence_date"), {"r": uuid.UUID(rid)})
        return [d.isoformat() for d in rows.scalars()]


def test_a_weekly_rule_creates_its_instances_for_the_next_30_days(engine: Engine) -> None:
    pid = make_production(engine)
    rule = _rule(engine, pid, "FREQ=WEEKLY;BYDAY=MO", "2026-12-07")
    out = rc.materialize(engine, uuid.UUID(rule["id"]), TODAY, ME)
    assert _dates(engine, rule["id"]) == ["2026-12-07", "2026-12-14", "2026-12-21", "2026-12-28", "2027-01-04"]
    assert out["recurrence"]["materialized_until"] == "2027-01-07"
    first = out["tasks"][0]
    assert first["title"] == "Weekly prep 2026-12-07" and first["start_date"] == first["due_date"] == "2026-12-07"
    assert first["recurrence_id"] == rule["id"] and first["status"] == "waiting"


def test_materialising_twice_creates_nothing_new_but_a_later_day_does(engine: Engine) -> None:
    pid = make_production(engine)
    rule = _rule(engine, pid, "FREQ=WEEKLY;BYDAY=MO", "2026-12-07")
    rid = uuid.UUID(rule["id"])
    assert len(rc.materialize(engine, rid, TODAY, ME)["tasks"]) == 5
    assert rc.materialize(engine, rid, TODAY, ME)["tasks"] == []
    later = rc.materialize(engine, rid, date(2027, 1, 5), ME)  # the horizon moves to 2027-02-04
    assert [t["start_date"] for t in later["tasks"]] == ["2027-01-11", "2027-01-18", "2027-01-25", "2027-02-01"]
    assert count(engine, "task") == 9


def test_two_materialisers_at_once_never_double_an_instance(engine: Engine) -> None:
    pid = make_production(engine)
    rid = uuid.UUID(_rule(engine, pid, "FREQ=DAILY", "2026-12-08")["id"])
    barrier = threading.Barrier(3)
    errors: list[BaseException] = []

    def work() -> None:
        barrier.wait()
        try:
            rc.materialize(engine, rid, TODAY, ME)
        except BaseException as exc:  # noqa: BLE001 - the test reports whatever went wrong
            errors.append(exc)

    threads = [threading.Thread(target=work) for _ in range(3)]
    for th in threads:
        th.start()
    for th in threads:
        th.join()
    assert errors == []
    assert count(engine, "task") == 31  # 8 December .. 7 January, once each


@pytest.mark.parametrize(
    ("rrule", "dtstart", "expected"),
    [
        ("FREQ=WEEKLY;INTERVAL=2;BYDAY=TU", "2026-12-01", ["2026-12-01", "2026-12-15", "2026-12-29"]),  # every second week
        ("FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1", "2026-11-01", ["2026-11-30", "2026-12-31"]),  # the last working day of the month
        ("FREQ=MONTHLY;BYMONTHDAY=-1", "2026-12-01", ["2026-12-31"]),
        ("FREQ=DAILY;COUNT=3", "2026-12-08", ["2026-12-08", "2026-12-09", "2026-12-10"]),
        ("FREQ=YEARLY;BYMONTH=12;BYMONTHDAY=24", "2026-01-01", ["2026-12-24"]),
    ],
)
def test_rfc_5545_examples(engine: Engine, rrule: str, dtstart: str, expected: list[str]) -> None:
    rule = _rule(engine, make_production(engine), rrule, dtstart)
    rc.materialize(engine, uuid.UUID(rule["id"]), TODAY, ME)
    assert _dates(engine, rule["id"]) == expected


def test_until_ends_the_rule(engine: Engine) -> None:
    rule = _rule(engine, make_production(engine), "FREQ=DAILY", "2026-12-08", until="2026-12-10")
    out = rc.materialize(engine, uuid.UUID(rule["id"]), TODAY, ME)
    assert [t["start_date"] for t in out["tasks"]] == ["2026-12-08", "2026-12-09", "2026-12-10"]
    assert out["recurrence"]["materialized_until"] == "2026-12-10"


def test_the_template_sets_due_date_and_assignees(engine: Engine) -> None:
    pid = make_production(engine)
    anna = pe.create(engine, {"display_name": "Anna"}, ME)
    rule = _rule(engine, pid, "FREQ=DAILY;COUNT=1", "2026-12-08",
                 template={"title": "Review {date}", "task_type": "editing", "priority": "high", "due_offset_days": 2, "assignees": [anna["id"]]})  # fmt: skip
    (task,) = rc.materialize(engine, uuid.UUID(rule["id"]), TODAY, ME)["tasks"]
    assert (task["task_type"], task["priority"], task["start_date"], task["due_date"]) == ("editing", "high", "2026-12-08", "2026-12-10")
    assert [a["person_id"] for a in task["assignments"]] == [anna["id"]]


@pytest.mark.parametrize(
    "rrule",
    ["", "   ", "garbage", "FREQ=HOURLY", "FREQ=DAILY;BYHOUR=3", "FREQ=DAILY;COUNT=0", "FREQ=DAILY;INTERVAL=0", "FREQ=DAILY;INTERVAL=1001",
     "RRULE:FREQ=DAILY", "FREQ=DAILY;UNTIL=20270101", "FREQ=DAILY;FREQ=WEEKLY", "FREQ=WEEKLY;BYDAY=XX", "FREQ=MONTHLY;BYMONTHDAY=0",
     "FREQ=MONTHLY;BYMONTHDAY=32", "FREQ=DAILY;BYMONTH=2;BYMONTHDAY=31", "FREQ=DAILY\nFREQ=WEEKLY", "x" * 501, "FREQ=DAILY;COUNT=10001"],
)  # fmt: skip
def test_bad_rules_are_refused_quickly(engine: Engine, rrule: str) -> None:
    pid = make_production(engine)
    started = time.monotonic()
    with pytest.raises(RecurrenceRuleInvalid):
        rc.create(engine, pid, {"rrule": rrule, "dtstart": "2026-12-01", "template": {"title": "x"}}, ME)
    assert time.monotonic() - started < 1.0  # an impossible rule must not make dateutil loop for seconds
    assert count(engine, "task_recurrence") == 0


def test_bad_dates_and_templates_are_refused(engine: Engine) -> None:
    pid = make_production(engine)
    ok: dict[str, Any] = {"rrule": "FREQ=DAILY", "dtstart": "2026-12-01", "template": {"title": "x"}}
    for change in ({"dtstart": "1999-01-01"}, {"dtstart": "2300-01-01"}, {"until": "2026-11-01"}):
        with pytest.raises((RecurrenceRuleInvalid, InvalidInput)):
            rc.create(engine, pid, {**ok, **change}, ME)
    for template in (None, {}, {"title": "x", "bogus": 1}, {"title": "x", "due_offset_days": -1}, {"title": "x", "assignees": ["nope"]}):
        with pytest.raises(InvalidInput):
            rc.create(engine, pid, {**ok, "template": template}, ME)


def test_too_many_instances_at_once_create_nothing(engine: Engine) -> None:
    rule = _rule(engine, make_production(engine), "FREQ=DAILY", "2025-01-01")  # nearly two years behind
    with pytest.raises(RecurrenceRuleInvalid):
        rc.materialize(engine, uuid.UUID(rule["id"]), TODAY, ME)
    assert count(engine, "task") == 0 and rc.list_recurrences(engine, uuid.UUID(rule["production_id"]), ME)[0]["materialized_until"] is None


def test_a_changed_rule_only_affects_instances_not_created_yet(engine: Engine) -> None:
    pid = make_production(engine)
    rule = _rule(engine, pid, "FREQ=WEEKLY;BYDAY=MO", "2026-12-07")
    rid = uuid.UUID(rule["id"])
    rc.materialize(engine, rid, TODAY, ME)
    before = _dates(engine, rule["id"])
    changed = rc.update_recurrence(engine, rid, 2, {"rrule": "FREQ=WEEKLY;BYDAY=FR", "template": {"title": "Friday prep {date}"}}, ME)
    assert changed["rrule"] == "FREQ=WEEKLY;BYDAY=FR" and _dates(engine, rule["id"]) == before  # nothing created is touched
    rc.materialize(engine, rid, date(2027, 1, 5), ME)
    new = [d for d in _dates(engine, rule["id"]) if d not in before]
    assert new == ["2027-01-08", "2027-01-15", "2027-01-22", "2027-01-29"]  # Fridays from the old horizon on (2027-02-05 is past the new one)
    with pytest.raises(InvalidInput):
        rc.update_recurrence(engine, rid, 4, {"dtstart": "2026-12-14"}, ME)  # instances exist: make a new rule instead
    with pytest.raises(ConflictStaleVersion):
        rc.update_recurrence(engine, rid, 1, {"until": "2027-06-01"}, ME)


def test_a_stopped_rule_creates_nothing_more(engine: Engine) -> None:
    rule = _rule(engine, make_production(engine), "FREQ=DAILY", "2026-12-08")
    rid = uuid.UUID(rule["id"])
    assert rc.stop(engine, rid, ME)["active"] is False
    assert rc.materialize(engine, rid, TODAY, ME)["tasks"] == [] and count(engine, "task") == 0
    assert [e["action"] for e in backlot_events(engine) if e["action"].startswith("task.recurrence")] == ["task.recurrence.created", "task.recurrence.stopped"]


def test_only_producers_manage_rules_and_a_stranger_is_refused(engine: Engine) -> None:
    pid = make_production(engine)
    add_member(engine, pid, OTHER, "viewer")
    with pytest.raises(PermissionDenied):
        rc.create(engine, pid, {"rrule": "FREQ=DAILY", "dtstart": "2026-12-01", "template": {"title": "x"}}, OTHER)
    rule = _rule(engine, pid, "FREQ=DAILY")
    assert [r["id"] for r in rc.list_recurrences(engine, pid, OTHER)] == [rule["id"]]  # a viewer may read
    with pytest.raises(RecurrenceNotFound):
        rc.stop(engine, uuid.uuid4(), ME)


def test_the_task_list_materialises_what_is_due_and_survives_a_broken_rule(engine: Engine) -> None:
    pid = make_production(engine)
    good = _rule(engine, pid, "FREQ=DAILY;COUNT=2", "2026-12-08")
    broken = _rule(engine, pid, "FREQ=DAILY", "2026-12-08")
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.task_recurrence SET rrule = 'FREQ=NONSENSE' WHERE id = :i"), {"i": uuid.UUID(broken["id"])})
    res = commands.run_command(engine, "backlot.task.list", {"production_id": str(pid)}, ME)
    assert res["ok"] and res["result"]["total"] == 2  # the good rule's two instances; the broken rule only skipped
    assert _dates(engine, good["id"]) == ["2026-12-08", "2026-12-09"]
    again = commands.run_command(engine, "backlot.task.list", {"production_id": str(pid)}, ME)
    assert again["result"]["total"] == 2


def test_the_recurrence_commands_run_through_the_registry(engine: Engine) -> None:
    pid = make_production(engine)
    made = commands.run_command(engine, "backlot.task.recurrence.create",
                                {"production_id": str(pid), "rrule": "FREQ=WEEKLY;BYDAY=MO", "dtstart": "2026-12-07", "template": {"title": "Prep"}}, ME)  # fmt: skip
    assert made["ok"]
    rid = made["result"]["id"]
    assert commands.run_command(engine, "backlot.task.recurrence.list", {"production_id": str(pid)}, ME)["result"][0]["id"] == rid
    mat = commands.run_command(engine, "backlot.task.recurrence.materialize", {"id": rid}, ME)
    assert mat["ok"] and len(mat["result"]["tasks"]) >= 5
    bad = commands.run_command(engine, "backlot.task.recurrence.create",
                               {"production_id": str(pid), "rrule": "FREQ=HOURLY", "dtstart": "2026-12-07", "template": {"title": "x"}}, ME)  # fmt: skip
    assert bad["ok"] is False and bad["code"] == "RECURRENCE_RULE_INVALID"
    assert commands.run_command(engine, "backlot.task.recurrence.stop", {"id": rid}, ME)["result"]["active"] is False
    assert tk.list_tasks(engine, {"production_id": pid}, ME)["total"] >= 5
