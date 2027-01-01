"""BacklotHub step 16 (G2-16, TT-2): the timesheet flow, the guards, corrections, access, and the remaining work."""

from __future__ import annotations

import uuid
from datetime import timedelta
from typing import Any

import pytest

pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")

from sqlalchemy import Engine, text  # noqa: E402

from cfa4_backlothub import commands  # noqa: E402
from cfa4_backlothub.errors import WorkflowDefinitionInvalid  # noqa: E402
from cfa4_backlothub.workflow import guards, runner  # noqa: E402
from backlot_helpers import ME, OTHER, add_member, backlot_events, make_production, sql_task  # noqa: E402
from test_backlothub_planning import err, ok, person  # noqa: E402
from test_backlothub_time_entries import MON, add, cat, setup  # noqa: E402


def sheet_of(engine: Engine, pid: uuid.UUID) -> str:
    return str(ok(engine, "backlot.timesheet.list", {"production_id": pid})["timesheets"][0]["id"])


def gui(engine: Engine, sheet: str, code: str, comment: str | None = None, actor: Any = ME) -> dict[str, Any]:
    """A human decision runs only from the GUI's own path (R5.12)."""
    return runner.transition(engine, "timesheet", uuid.UUID(sheet), code, comment=comment, actor=actor, channel="gui")


def status(engine: Engine, sheet: str) -> str:
    return str(ok(engine, "backlot.timesheet.get", {"id": sheet})["status"])


def test_the_flow_is_seeded_and_its_commands_are_generated(engine: Engine) -> None:
    ids = {c["id"]: c for c in commands.list_commands(engine)}
    assert {"backlot.timesheet.submit", "backlot.timesheet.return", "backlot.timesheet.approve"} <= set(ids)
    assert ids["backlot.timesheet.approve"]["human_only"] is True and ids["backlot.timesheet.return"]["human_only"] is True
    assert ids["backlot.timesheet.submit"]["human_only"] is False


def test_a_timesheet_is_submitted_returned_resubmitted_and_approved(engine: Engine) -> None:
    pid, _ = setup(engine)
    add(engine, pid, 60)
    sheet = sheet_of(engine, pid)
    assert status(engine, sheet) == "open"
    out = ok(engine, "backlot.timesheet.submit", {"id": sheet})
    assert out["to"] == "submitted" and status(engine, sheet) == "submitted"
    got = ok(engine, "backlot.timesheet.get", {"id": sheet})
    assert got["submitted_at"] is not None and got["decided_at"] is None
    assert err(engine, "backlot.timesheet.return", {"id": sheet, "comment": "fix"}) == "HUMAN_ONLY_REFUSED"  # not through the generic channel
    assert err(engine, "backlot.timesheet.approve", {"id": sheet}) == "HUMAN_ONLY_REFUSED"
    with pytest.raises(Exception) as missing:  # noqa: PT011
        gui(engine, sheet, "return")
    assert "WF_COMMENT_REQUIRED" in str(missing.value)
    gui(engine, sheet, "return", "the Friday hours are missing")
    assert status(engine, sheet) == "returned"
    assert ok(engine, "backlot.timesheet.get", {"id": sheet})["decided_at"] is not None
    e = ok(engine, "backlot.time.entry.list", {"production_id": pid})["entries"][0]  # a returned sheet is editable again
    assert ok(engine, "backlot.time.entry.update", {"id": e["id"], "row_version": 1, "minutes": 70})["minutes"] == 70
    ok(engine, "backlot.timesheet.submit", {"id": sheet})
    gui(engine, sheet, "approve")
    done = ok(engine, "backlot.timesheet.get", {"id": sheet})
    assert done["status"] == "approved" and done["decided_at"] is not None and done["week_minutes"] == 70
    assert [x["transition"] for x in done["transitions"]] == ["submit", "return", "approve"] and not any(x["enabled"] for x in done["transitions"])
    assert "workflow.transition" in [ev["action"] for ev in backlot_events(engine)]


def test_a_timesheet_with_a_running_timer_or_no_entries_cannot_be_submitted(engine: Engine) -> None:
    pid, _ = setup(engine)
    first = add(engine, pid, 10)[0]
    sheet = sheet_of(engine, pid)
    ok(engine, "backlot.time.entry.delete", {"id": first["id"]})
    assert err(engine, "backlot.timesheet.submit", {"id": sheet}) == "WF_GUARD_FAILED"  # only a deleted entry: empty
    add(engine, pid, 10)
    ok(engine, "backlot.time.start", {"production_id": pid, "category_id": cat(engine, "meeting")})
    assert err(engine, "backlot.timesheet.submit", {"id": sheet}) == "WF_GUARD_FAILED"  # the timer is running: stop it first
    ok(engine, "backlot.time.timer.discard")
    ok(engine, "backlot.timesheet.submit", {"id": sheet})


def test_a_submitted_or_approved_timesheet_is_locked_and_a_returned_one_opens_again(engine: Engine) -> None:
    pid, _ = setup(engine)
    e = add(engine, pid, 60)[0]
    sheet = sheet_of(engine, pid)
    ok(engine, "backlot.timesheet.submit", {"id": sheet})
    assert err(engine, "backlot.time.entry.update", {"id": e["id"], "row_version": 1, "minutes": 5}) == "TIME_TIMESHEET_LOCKED"
    assert err(engine, "backlot.time.entry.delete", {"id": e["id"]}) == "TIME_TIMESHEET_LOCKED"
    assert err(engine, "backlot.time.entry.add", {"production_id": pid, "category_id": cat(engine, "meeting"), "work_date": MON, "minutes": 5}) == "TIME_TIMESHEET_LOCKED"
    assert err(engine, "backlot.time.entry.update", {"id": e["id"], "row_version": 1, "work_date": MON + timedelta(days=8)}) == "TIME_TIMESHEET_LOCKED"
    add(engine, pid, 15, MON + timedelta(days=8))  # another week is another timesheet and is open
    gui(engine, sheet, "return", "again")
    assert ok(engine, "backlot.time.entry.update", {"id": e["id"], "row_version": 1, "minutes": 5})["minutes"] == 5


def test_a_person_submits_their_own_timesheet_and_an_approver_can_do_it_for_them(engine: Engine) -> None:
    pid, _ = setup(engine)
    person(engine, "Anna", OTHER.ref)
    add_member(engine, pid, OTHER, "artist")
    mine = add(engine, pid, 30)[0]
    anna = add(engine, pid, 40, actor=OTHER)[0]
    assert mine["timesheet_id"] != anna["timesheet_id"]
    assert err(engine, "backlot.timesheet.submit", {"id": mine["timesheet_id"]}, OTHER) == "PERMISSION_DENIED"  # not her timesheet
    ok(engine, "backlot.timesheet.submit", {"id": anna["timesheet_id"]}, OTHER)  # her own
    ok(engine, "backlot.timesheet.submit", {"id": mine["timesheet_id"]})  # the owner, for himself
    assert err(engine, "backlot.timesheet.approve", {"id": anna["timesheet_id"]}, OTHER) in ("HUMAN_ONLY_REFUSED", "PERMISSION_DENIED")
    with pytest.raises(Exception) as denied:  # noqa: PT011
        gui(engine, anna["timesheet_id"], "approve", actor=OTHER)  # an artist does not approve, even from the GUI
    assert "PERMISSION_DENIED" in str(denied.value)
    gui(engine, anna["timesheet_id"], "approve")


def _person_id(engine: Engine, ref: str) -> uuid.UUID:
    with engine.connect() as conn:
        return uuid.UUID(str(conn.execute(text("SELECT id FROM backlot.person WHERE os_user_ref = :r"), {"r": ref}).scalar_one()))


def test_each_production_has_its_own_timesheet_for_the_same_week(engine: Engine) -> None:
    p1, _ = setup(engine)
    p2 = make_production(engine, "FILM-2")
    a, b = add(engine, p1, 30)[0], add(engine, p2, 40)[0]
    assert a["timesheet_id"] != b["timesheet_id"]
    ok(engine, "backlot.timesheet.submit", {"id": a["timesheet_id"]})
    assert add(engine, p2, 5)[0]["minutes"] == 5  # FILM-2's week is still open


def test_a_correction_is_signed_reasoned_and_only_on_an_approved_timesheet(engine: Engine) -> None:
    pid, _ = setup(engine)
    e = add(engine, pid, 120)[0]
    sheet = e["timesheet_id"]
    assert err(engine, "backlot.time.entry.correct", {"entry_id": e["id"], "minutes": -30, "note": "typo"}) == "TIME_CORRECTION_INVALID"  # not approved yet
    ok(engine, "backlot.timesheet.submit", {"id": sheet})
    gui(engine, sheet, "approve")
    assert err(engine, "backlot.time.entry.update", {"id": e["id"], "row_version": 1, "minutes": 5}) == "TIME_TIMESHEET_LOCKED"
    fix = ok(engine, "backlot.time.entry.correct", {"entry_id": e["id"], "minutes": -30, "note": "lunch was not work"})
    assert fix["kind"] == "correction" and fix["minutes"] == -30 and fix["corrects_entry_id"] == e["id"] and fix["timesheet_id"] == sheet
    assert status(engine, sheet) == "approved"  # a correction does not reopen the timesheet
    got = ok(engine, "backlot.timesheet.get", {"id": sheet})
    assert got["week_minutes"] == 90 and len(got["entries"]) == 2  # the original stays, the net is 90
    assert err(engine, "backlot.time.entry.correct", {"entry_id": e["id"], "minutes": 0, "note": "x"}) == "TIME_CORRECTION_INVALID"
    assert err(engine, "backlot.time.entry.correct", {"entry_id": e["id"], "minutes": 5, "note": "  "}) == "INPUT_INVALID"
    assert err(engine, "backlot.time.entry.correct", {"entry_id": e["id"], "minutes": -100, "note": "too much"}) == "TIME_CORRECTION_INVALID"  # net would be -10
    assert err(engine, "backlot.time.entry.correct", {"entry_id": fix["id"], "minutes": 5, "note": "of a correction"}) == "TIME_CORRECTION_INVALID"
    assert err(engine, "backlot.time.entry.update", {"id": fix["id"], "row_version": 1, "note": "x"}) == "TIME_CORRECTION_INVALID"
    assert err(engine, "backlot.time.entry.delete", {"id": fix["id"]}) == "TIME_CORRECTION_INVALID"
    assert ok(engine, "backlot.time.entry.correct", {"entry_id": e["id"], "minutes": -90, "note": "all of it"})["minutes"] == -90  # net exactly zero is allowed
    notes = [ev for ev in backlot_events(engine) if ev["action"] == "time_entry.corrected"]
    assert len(notes) == 2 and "lunch" not in str(notes)  # the reason is a free text: redacted in the audit


def test_a_correction_respects_the_day_limit(engine: Engine) -> None:
    pid, _ = setup(engine)
    e = add(engine, pid, 1400)[0]
    ok(engine, "backlot.timesheet.submit", {"id": e["timesheet_id"]})
    gui(engine, e["timesheet_id"], "approve")
    assert err(engine, "backlot.time.entry.correct", {"entry_id": e["id"], "minutes": 100, "note": "more"}) == "TIME_ENTRY_INVALID"
    assert ok(engine, "backlot.time.entry.correct", {"entry_id": e["id"], "minutes": 40, "note": "exactly the limit"})["minutes"] == 40


def test_somebody_elses_timesheet_shows_sums_but_no_detail(engine: Engine) -> None:
    pid, _ = setup(engine)
    person(engine, "Anna", OTHER.ref)
    add_member(engine, pid, OTHER, "coordinator")
    e = add(engine, pid, 55, note="private")[0]
    got = ok(engine, "backlot.timesheet.get", {"id": e["timesheet_id"]}, OTHER)
    assert got["week_minutes"] == 55 and got["entries"] == [] and got["transitions"] == []
    assert ok(engine, "backlot.timesheet.list", {"production_id": pid}, OTHER)["timesheets"] == []  # she lists only her own
    assert err(engine, "backlot.timesheet.get", {"id": e["timesheet_id"]}, make_stranger()) == "PERMISSION_DENIED"
    assert err(engine, "backlot.timesheet.get", {"id": str(uuid.uuid4())}) == "TIME_TIMESHEET_NOT_FOUND"
    assert err(engine, "backlot.timesheet.get", {}) == "INPUT_INVALID"


def make_stranger() -> Any:
    from cfa4_backlothub.db.uow import Actor

    return Actor("os_user", "uid:1999/stranger")


# ---- the guards belong to timesheets

def test_the_timesheet_predicates_refuse_any_other_subject() -> None:
    assert guards.parse({"all": [{"no_running_timer": {}}, {"has_entries": {}}]}, "timesheet")
    for kind in ("task", "production", "story"):
        with pytest.raises(WorkflowDefinitionInvalid):
            guards.parse({"has_entries": {}}, kind)
    with pytest.raises(WorkflowDefinitionInvalid):
        guards.parse({"no_running_timer": {"x": 1}}, "timesheet")


# ---- the remaining work (G2-16 section 9)

def remaining(engine: Engine, task: uuid.UUID) -> dict[str, Any]:
    with engine.connect() as conn:
        return dict(conn.execute(text("SELECT remaining_minutes, no_estimate, logged_minutes, over_estimate FROM backlot.task_remaining_minutes WHERE task_id = :t"), {"t": task}).mappings().one())


def test_the_remaining_work_is_the_estimate_less_the_logged_time_from_everyone_and_every_state(engine: Engine) -> None:
    pid, _ = setup(engine)
    person(engine, "Anna", OTHER.ref)
    add_member(engine, pid, OTHER, "artist")
    task = sql_task(engine, pid)
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.task SET estimate_minutes = 600 WHERE id = :t"), {"t": task})
    assert remaining(engine, task) == {"remaining_minutes": 600, "no_estimate": False, "logged_minutes": 0, "over_estimate": False}
    a = add(engine, pid, 100, task=task, category="retake")[0]
    add(engine, pid, 50, task=task, category="retake", actor=OTHER)  # somebody else's time counts too (an open sheet, not approved)
    assert remaining(engine, task)["remaining_minutes"] == 450
    ok(engine, "backlot.time.entry.delete", {"id": a["id"]})
    assert remaining(engine, task)["remaining_minutes"] == 550  # a retired entry is not counted
    add(engine, pid, 560, task=task, category="retake")
    assert remaining(engine, task) == {"remaining_minutes": 0, "no_estimate": False, "logged_minutes": 610, "over_estimate": True}
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.task SET status_id = (SELECT s.id FROM backlot.status s WHERE s.category = 'closed' LIMIT 1) WHERE id = :t"), {"t": task})
    assert remaining(engine, task)["remaining_minutes"] == 0 and remaining(engine, task)["over_estimate"] is False  # a closed task has nothing left


def test_a_task_without_an_estimate_stays_out_of_the_backlog(engine: Engine) -> None:
    pid, _ = setup(engine)
    task = sql_task(engine, pid)
    add(engine, pid, 100, task=task, category="retake")
    assert remaining(engine, task) == {"remaining_minutes": 0, "no_estimate": True, "logged_minutes": 100, "over_estimate": False}


def test_the_resource_load_falls_as_time_is_logged(engine: Engine) -> None:
    from datetime import date

    from test_backlothub_planning import resource

    pid, _ = setup(engine)
    rid = resource(engine, "Anna", OTHER.ref)
    with engine.connect() as conn:
        anna = uuid.UUID(str(conn.execute(text("SELECT person_id FROM backlot.resource WHERE id = :r"), {"r": rid}).scalar_one()))
    add_member(engine, pid, OTHER, "artist")
    task = sql_task(engine, pid, start_date=date(2027, 3, 1), due_date=date(2027, 3, 5))
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.task SET estimate_minutes = 2400 WHERE id = :t"), {"t": task})
        conn.execute(text("INSERT INTO backlot.task_assignment (task_id, person_id, role, created_by) VALUES (:t, :p, 'assignee', 'x')"), {"t": task, "p": anna})
    params = {"resource_id": rid, "date_from": "2027-03-01", "date_to": "2027-03-05", "as_of": "2027-03-01"}
    before = ok(engine, "backlot.resource.load", params)["resources"][0]
    assert sum(d["load_minutes"] for d in before["days"]) == 2400
    add(engine, pid, 960, task=task, category="retake", actor=OTHER)
    after = ok(engine, "backlot.resource.load", params)["resources"][0]
    assert sum(d["load_minutes"] for d in after["days"]) == 1440
