"""BacklotHub step 16 (G2-16, TT-2): the stopper lives in the database, one per person, and never loses time."""

from __future__ import annotations

import threading
import uuid
from datetime import datetime, timedelta
from typing import Any

import pytest

pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")

from sqlalchemy import Engine, text  # noqa: E402

from cfa4_backlothub import commands  # noqa: E402
from cfa4_backlothub.db.engine import make_engine  # noqa: E402
from backlot_helpers import ME, OTHER, add_member, make_production, sql_task  # noqa: E402
from test_backlothub_planning import err, ok, person  # noqa: E402
from test_backlothub_time_entries import BP, cat, setup  # noqa: E402


def start(engine: Engine, pid: uuid.UUID, **extra: Any) -> Any:
    return ok(engine, "backlot.time.start", {"production_id": pid, "category_id": cat(engine, "meeting"), **extra})


def age(engine: Engine, hours: float = 0, minutes: float = 0, *, person_ref: str = ME.ref) -> None:
    """Make the running timer older (the clock itself is not moved)."""
    with engine.begin() as conn:
        conn.execute(
            text("UPDATE backlot.time_timer SET started_at = clock_timestamp() - make_interval(hours => :h, mins => :m) "
                 "WHERE person_id = (SELECT id FROM backlot.person WHERE os_user_ref = :r)"),
            {"h": hours, "m": minutes, "r": person_ref},
        )


def timer_started(engine: Engine) -> datetime:
    with engine.connect() as conn:
        return conn.execute(text("SELECT started_at FROM backlot.time_timer")).scalar_one()  # type: ignore[no-any-return]


def test_a_started_timer_is_reported_and_a_second_start_is_refused(engine: Engine) -> None:
    pid, _ = setup(engine)
    assert ok(engine, "backlot.time.timer.get") is None
    out = start(engine, pid, note="grading")
    assert out["stopped"] == [] and out["timer"]["note"] == "grading" and out["timer"]["stale"] is False
    got = ok(engine, "backlot.time.timer.get")
    assert got["production_id"] == str(pid) and got["running_seconds"] >= 0
    assert err(engine, "backlot.time.start", {"production_id": pid, "category_id": cat(engine, "meeting")}) == "TIME_TIMER_RUNNING"


def test_the_stopper_is_not_an_audited_fact_but_its_entry_is(engine: Engine) -> None:
    from backlot_helpers import backlot_events

    pid, _ = setup(engine)
    start(engine, pid)
    assert [e for e in backlot_events(engine) if e["action"].startswith("time")] == []
    age(engine, minutes=45)
    ok(engine, "backlot.time.stop")
    assert [e["action"] for e in backlot_events(engine) if e["action"].startswith("time")] == ["time_entry.created"]


def test_stopping_turns_the_timer_into_a_rounded_entry(engine: Engine) -> None:
    pid, me = setup(engine)
    task = sql_task(engine, pid)
    start(engine, pid, task_id=task)
    age(engine, minutes=95)
    out = ok(engine, "backlot.time.stop")
    entry = out["entries"][0]  # a timer that runs across the local midnight is cut in two (the test must not depend on the time of day)
    assert sum(e["minutes"] for e in out["entries"]) == 95 and entry["source"] == "timer" and entry["task_id"] == str(task) and entry["person_id"] == str(me)
    assert entry["started_at"] is not None and entry["ended_at"] is not None
    assert ok(engine, "backlot.time.timer.get") is None
    assert err(engine, "backlot.time.stop") == "TIME_TIMER_NOT_FOUND"


def test_a_too_short_stop_leaves_the_timer_running(engine: Engine) -> None:
    pid, _ = setup(engine)
    start(engine, pid)
    assert err(engine, "backlot.time.stop") == "TIME_ENTRY_TOO_SHORT"
    assert ok(engine, "backlot.time.timer.get") is not None  # nothing is lost; the UI offers to discard
    ok(engine, "backlot.time.timer.discard")
    assert ok(engine, "backlot.time.timer.get") is None
    assert err(engine, "backlot.time.timer.discard") == "TIME_TIMER_NOT_FOUND"


def test_a_discarded_timer_is_audited_because_time_is_lost(engine: Engine) -> None:
    from backlot_helpers import backlot_events

    pid, _ = setup(engine)
    start(engine, pid)
    ok(engine, "backlot.time.timer.discard")
    assert [e["action"] for e in backlot_events(engine) if e["action"].startswith("time")] == ["time_timer.discarded"]


def test_switching_stops_the_old_and_starts_the_new_in_one_transaction(engine: Engine) -> None:
    pid, _ = setup(engine)
    start(engine, pid, note="first")
    age(engine, minutes=30)
    out = start(engine, pid, note="second", switch=True)
    assert sum(e["minutes"] for e in out["stopped"]) == 30 and out["timer"]["note"] == "second"
    # a switch that cannot stop the old one (too short) starts nothing new and keeps the old timer
    assert err(engine, "backlot.time.start", {"production_id": pid, "category_id": cat(engine, "meeting"), "note": "third", "switch": True}) == "TIME_ENTRY_TOO_SHORT"
    assert ok(engine, "backlot.time.timer.get")["note"] == "second"


def test_two_starts_at_once_give_one_timer_and_one_refusal_each(engine: Engine) -> None:
    pid, _ = setup(engine)
    results: list[dict[str, object]] = []
    gate = threading.Barrier(4)

    def worker() -> None:
        gate.wait()
        results.append(commands.run_command(engine, "backlot.time.start", {"production_id": pid, "category_id": cat(engine, "meeting")}, ME))

    threads = [threading.Thread(target=worker) for _ in range(4)]
    for th in threads:
        th.start()
    for th in threads:
        th.join()
    assert sum(1 for r in results if r["ok"]) == 1
    assert {r.get("code") for r in results if not r["ok"]} == {"TIME_TIMER_RUNNING"}
    with engine.connect() as conn:
        assert conn.execute(text("SELECT count(*) FROM backlot.time_timer")).scalar_one() == 1


def test_the_timer_survives_a_restart_of_the_service(engine: Engine, info: str) -> None:
    pid, _ = setup(engine)
    start(engine, pid, note="long job")
    age(engine, minutes=20)
    other = make_engine(info.replace("user=postgres", "user=cfa4_test_app"))  # a new process would open a new engine: the state is in the database, not in memory
    try:
        got = ok(other, "backlot.time.timer.get")
        assert got["note"] == "long job" and got["running_seconds"] >= 20 * 60
        assert sum(e["minutes"] for e in ok(other, "backlot.time.stop")["entries"]) == 20
    finally:
        other.dispose()


def test_a_stale_timer_needs_an_explicit_end(engine: Engine) -> None:
    pid, _ = setup(engine)
    start(engine, pid)
    age(engine, hours=20)
    assert ok(engine, "backlot.time.timer.get")["stale"] is True
    assert err(engine, "backlot.time.stop") == "TIME_TIMER_STALE"
    began = timer_started(engine)
    assert err(engine, "backlot.time.stop", {"ended_at": (began - timedelta(minutes=1)).isoformat()}) == "TIME_ENTRY_INVALID"  # before the start
    assert err(engine, "backlot.time.stop", {"ended_at": (began + timedelta(days=3)).isoformat()}) == "TIME_ENTRY_INVALID"  # in the future
    assert err(engine, "backlot.time.stop", {"ended_at": "yesterday"}) == "INPUT_INVALID"
    assert ok(engine, "backlot.time.timer.get") is not None  # none of the refusals dropped the timer
    out = ok(engine, "backlot.time.stop", {"ended_at": (began + timedelta(hours=3)).isoformat(), "timezone": "UTC"})
    assert sum(e["minutes"] for e in out["entries"]) == 180
    assert err(engine, "backlot.time.timer.get", {"stale_hours": 0}) == "INPUT_INVALID"


def test_a_clock_that_went_back_is_an_error_and_keeps_the_timer(engine: Engine) -> None:
    pid, _ = setup(engine)
    start(engine, pid)
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.time_timer SET started_at = clock_timestamp() + interval '2 hours'"))  # the clock was set back since the start
    assert err(engine, "backlot.time.stop") == "TIME_ENTRY_INVALID"
    assert ok(engine, "backlot.time.timer.get") is not None


def test_a_timer_across_midnight_and_the_spring_change_is_cut_into_local_days(engine: Engine) -> None:
    pid, _ = setup(engine)
    start(engine, pid)
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.time_timer SET started_at = '2025-03-29 22:00:00+00'"))  # 23:00 on Saturday in Budapest; the change is on Sunday
    out = ok(engine, "backlot.time.stop", {"ended_at": "2025-03-30T12:00:00+00:00", "timezone": BP})
    days = {e["work_date"]: e["minutes"] for e in out["entries"]}
    assert days["2025-03-29"] == 60 and days["2025-03-30"] == 13 * 60  # Sunday 00:00 CET to 14:00 CEST is 14 hours on the wall, 13 elapsed
    assert len({e["split_group_id"] for e in out["entries"]}) == 1


def test_the_timer_needs_a_member_a_valid_target_and_a_person(engine: Engine) -> None:
    pid, _ = setup(engine)
    other = make_production(engine, "FILM-2")
    foreign = sql_task(engine, other)
    assert err(engine, "backlot.time.start", {"production_id": pid, "category_id": cat(engine, "meeting"), "task_id": foreign}) == "TIME_ENTRY_INVALID"
    assert err(engine, "backlot.time.start", {"production_id": pid, "category_id": cat(engine, "creative")}) == "TIME_ENTRY_INVALID"  # needs a task
    assert err(engine, "backlot.time.start", {"production_id": pid, "category_id": cat(engine, "meeting")}, OTHER) == "PERMISSION_DENIED"  # not a member
    add_member(engine, pid, OTHER, "artist")
    assert err(engine, "backlot.time.start", {"production_id": pid, "category_id": cat(engine, "meeting")}, OTHER) == "PERSON_NOT_FOUND"  # no person bound
    person(engine, "Anna", OTHER.ref)
    start_other = ok(engine, "backlot.time.start", {"production_id": pid, "category_id": cat(engine, "meeting")}, OTHER)
    assert ok(engine, "backlot.time.timer.get", None, OTHER)["person_id"] == start_other["timer"]["person_id"]  # her own timer
    assert err(engine, "backlot.time.stop", None, ME) == "TIME_TIMER_NOT_FOUND"  # nobody stops another person's timer


def test_a_retired_task_cannot_start_a_timer(engine: Engine) -> None:
    pid, _ = setup(engine)
    task = sql_task(engine, pid)
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.task SET retired_at = now() WHERE id = :t"), {"t": task})
    assert err(engine, "backlot.time.start", {"production_id": pid, "category_id": cat(engine, "meeting"), "task_id": task}) == "TIME_TASK_RETIRED"
