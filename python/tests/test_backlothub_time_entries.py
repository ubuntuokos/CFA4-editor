"""BacklotHub step 16 (G2-16, TT-1/TT-2): categories, entries, the database rules, corrections, the day limit."""

from __future__ import annotations

import threading
import uuid
from datetime import UTC, date, datetime, timedelta
from decimal import Decimal
from typing import Any

import pytest

pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")

from sqlalchemy import Engine, text  # noqa: E402

from cfa4_backlothub.timetrack import core  # noqa: E402
from backlot_helpers import ME, OTHER, add_member, backlot_events, make_production, sql_task  # noqa: E402
from test_backlothub_planning import err, ok, person  # noqa: E402

BP = "Europe/Budapest"
MON = date(2027, 3, 1)  # a Monday


def setup(engine: Engine, code: str = "FILM-1") -> tuple[uuid.UUID, uuid.UUID]:
    """A production (ME owns it) and ME's person."""
    pid = make_production(engine, code)
    return pid, uuid.UUID(person(engine, "Istvan", ME.ref))


def cat(engine: Engine, code: str = "creative") -> uuid.UUID:
    with engine.connect() as conn:
        return uuid.UUID(str(conn.execute(text("SELECT id FROM backlot.time_category WHERE code = :c AND production_id IS NULL"), {"c": code}).scalar_one()))


def add(engine: Engine, pid: uuid.UUID, minutes: int | None = 60, day: date = MON, *, task: uuid.UUID | None = None, category: str = "meeting",
        actor: Any = ME, **extra: object) -> Any:
    params: dict[str, object] = {"production_id": pid, "category_id": cat(engine, category), **extra}
    if minutes is not None:
        params.update(work_date=day, minutes=minutes)
    if task is not None:
        params["task_id"] = task
    return ok(engine, "backlot.time.entry.add", params, actor)


# ---- the pure rules

@pytest.mark.parametrize(("seconds", "minutes"), [(29, 0), (30, 1), (89, 1), (90, 2), (3600, 60), (3629, 60), (3630, 61)])
def test_minutes_round_half_up_on_the_half_minute(seconds: int, minutes: int) -> None:
    start = datetime(2027, 3, 1, 9, 0, tzinfo=UTC)
    assert core.minutes_of(start, start + timedelta(seconds=seconds)) == minutes


def test_the_python_rounding_matches_the_database_check(engine: Engine) -> None:
    pid, _ = setup(engine)
    start = datetime(2027, 3, 1, 9, 0, tzinfo=UTC)
    for seconds in (30, 89, 90, 91, 3629, 3630):  # the CHECK and the code agree on every half minute
        end = start + timedelta(seconds=seconds)
        out = add(engine, pid, None, started_at=start.isoformat(), ended_at=end.isoformat(), timezone="UTC", confirm_overlap=True)
        assert out[0]["minutes"] == core.minutes_of(start, end)
    assert core.minutes_of(start, start + timedelta(seconds=30, microseconds=1)) == 1
    assert Decimal(1) == 1


def test_a_span_is_cut_at_every_local_midnight_and_a_dst_day_cuts_right() -> None:
    zone = core.local_zone(BP)
    start = datetime(2027, 3, 26, 22, 0, tzinfo=UTC)  # 23:00 Budapest, the evening before the spring change (28 March 2027)
    end = datetime(2027, 3, 29, 12, 0, tzinfo=UTC)
    pieces = core.split_at_midnight(start, end, zone)
    assert [p[2] for p in pieces] == [date(2027, 3, 26), date(2027, 3, 27), date(2027, 3, 28), date(2027, 3, 29)]
    assert sum((b - a for a, b, _ in pieces), timedelta()) == end - start
    day = next(b - a for a, b, d in pieces if d == date(2027, 3, 28))
    assert day == timedelta(hours=23)  # the clock went forward: the local day is 23 hours long
    fall = core.split_at_midnight(datetime(2027, 10, 30, 22, 0, tzinfo=UTC), datetime(2027, 11, 1, 0, 0, tzinfo=UTC), zone)
    assert next(b - a for a, b, d in fall if d == date(2027, 10, 31)) == timedelta(hours=25)


def test_a_naive_time_and_a_bad_zone_are_refused() -> None:
    from cfa4_backlothub.errors import InvalidInput

    with pytest.raises(InvalidInput):
        core.aware("x", "2027-03-01T09:00:00")
    with pytest.raises(InvalidInput):
        core.local_zone("Mars/Olympus")


# ---- categories

def test_the_base_categories_are_seeded_and_a_production_adds_its_own(engine: Engine) -> None:
    pid, _ = setup(engine)
    codes = [c["code"] for c in ok(engine, "backlot.time_category.list")]
    assert codes == ["creative", "retake", "meeting", "travel", "admin", "other"]
    made = ok(engine, "backlot.time_category.create", {"production_id": pid, "code": "Render", "name": "Render wait", "requires_task": True})
    assert made["code"] == "render" and made["production_id"] == str(pid)
    assert "render" in [c["code"] for c in ok(engine, "backlot.time_category.list", {"production_id": pid})]
    assert "render" not in [c["code"] for c in ok(engine, "backlot.time_category.list")]
    assert err(engine, "backlot.time_category.create", {"production_id": pid, "code": "render", "name": "again"}) == "INPUT_INVALID"
    renamed = ok(engine, "backlot.time_category.update", {"id": made["id"], "row_version": 1, "name": "Rendering"})
    assert renamed["name"] == "Rendering" and renamed["row_version"] == 2
    assert err(engine, "backlot.time_category.update", {"id": made["id"], "row_version": 1, "name": "x"}) == "CONFLICT_STALE_VERSION"
    assert err(engine, "backlot.time_category.update", {"id": str(cat(engine)), "row_version": 1, "name": "x"}) == "INPUT_INVALID"  # a base one
    ok(engine, "backlot.time_category.retire", {"id": made["id"]})
    assert err(engine, "backlot.time.entry.add", {"production_id": pid, "category_id": made["id"], "work_date": MON, "minutes": 5}) == "TIME_CATEGORY_NOT_FOUND"


def test_only_an_owner_or_producer_makes_a_category(engine: Engine) -> None:
    pid, _ = setup(engine)
    add_member(engine, pid, OTHER, "coordinator")
    assert err(engine, "backlot.time_category.create", {"production_id": pid, "code": "x", "name": "x"}, OTHER) == "PERMISSION_DENIED"


# ---- manual entries

def test_a_manual_entry_makes_its_timesheet_and_the_day_adds_up(engine: Engine) -> None:
    pid, me = setup(engine)
    first = add(engine, pid, 90, MON + timedelta(days=2), note="rough cut")[0]  # a Wednesday
    assert first["minutes"] == 90 and first["kind"] == "work" and first["source"] == "manual" and first["person_id"] == str(me)
    sheets = ok(engine, "backlot.timesheet.list", {"production_id": pid})["timesheets"]
    assert len(sheets) == 1 and sheets[0]["week_start"] == "2027-03-01" and sheets[0]["status"] == "open" and sheets[0]["week_minutes"] == 90
    add(engine, pid, 30, MON + timedelta(days=2))
    add(engine, pid, 45, MON + timedelta(days=9))  # the next week: its own timesheet
    assert len(ok(engine, "backlot.timesheet.list", {"production_id": pid})["timesheets"]) == 2
    sheet = ok(engine, "backlot.timesheet.get", {"production_id": pid, "week_start": "2027-03-03"})  # any day of the week finds it
    assert sheet["daily_minutes"] == {"2027-03-03": 120} and sheet["week_minutes"] == 120 and len(sheet["entries"]) == 2


def test_a_creative_entry_needs_a_task_and_a_foreign_or_retired_task_is_refused(engine: Engine) -> None:
    pid, _ = setup(engine)
    assert err(engine, "backlot.time.entry.add", {"production_id": pid, "category_id": cat(engine, "creative"), "work_date": MON, "minutes": 5}) == "TIME_ENTRY_INVALID"
    task = sql_task(engine, pid)
    assert add(engine, pid, 10, task=task, category="creative")[0]["task_id"] == str(task)
    other = make_production(engine, "FILM-2")
    foreign = sql_task(engine, other)
    assert err(engine, "backlot.time.entry.add", {"production_id": pid, "category_id": cat(engine), "task_id": foreign, "work_date": MON, "minutes": 5}) == "TIME_ENTRY_INVALID"
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.task SET retired_at = now() WHERE id = :t"), {"t": task})
    assert err(engine, "backlot.time.entry.add", {"production_id": pid, "category_id": cat(engine), "task_id": task, "work_date": MON, "minutes": 5}) == "TIME_TASK_RETIRED"
    assert err(engine, "backlot.time.entry.add", {"production_id": pid, "category_id": cat(engine, "meeting"), "task_id": uuid.uuid4(), "work_date": MON, "minutes": 5}) == "TASK_NOT_FOUND"


def test_a_closed_task_still_takes_late_work(engine: Engine) -> None:
    pid, _ = setup(engine)
    task = sql_task(engine, pid)
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.task SET status_id = (SELECT s.id FROM backlot.status s WHERE s.category = 'closed' LIMIT 1) WHERE id = :t"), {"t": task})
    assert add(engine, pid, 10, task=task, category="retake")[0]["minutes"] == 10


def test_bad_input_is_answered_with_codes_and_writes_nothing(engine: Engine) -> None:
    pid, _ = setup(engine)
    base = {"production_id": pid, "category_id": cat(engine, "meeting")}
    for bad in ({"work_date": MON, "minutes": 0}, {"work_date": MON, "minutes": -5}, {"work_date": MON, "minutes": 1441}, {"work_date": "nope", "minutes": 5},
                {"minutes": 5}, {"work_date": MON}, {"work_date": MON, "minutes": True}, {"work_date": MON, "minutes": 5, "started_at": "2027-03-01T09:00:00+00:00"},
                {"started_at": "2027-03-01T09:00:00+00:00"}, {"started_at": "2027-03-01T09:00:00", "ended_at": "2027-03-01T10:00:00"},
                {"started_at": "2027-03-01T10:00:00+00:00", "ended_at": "2027-03-01T09:00:00+00:00"},
                {"started_at": "2027-03-01T10:00:00+00:00", "ended_at": "2027-03-01T10:00:00+00:00"}):
        assert err(engine, "backlot.time.entry.add", {**base, **bad}) in ("INPUT_INVALID", "TIME_ENTRY_INVALID"), bad
    assert err(engine, "backlot.time.entry.add", {**base, "work_date": MON, "minutes": 5, "note": "x" * 2001}) == "INPUT_INVALID"
    assert err(engine, "backlot.time.entry.add", {**base, "work_date": MON, "minutes": 5, "timezone": "Mars/X"}) == "INPUT_INVALID"
    with engine.connect() as conn:
        assert conn.execute(text("SELECT count(*) FROM backlot.time_entry")).scalar_one() == 0


def test_a_timed_entry_cut_at_midnight_gives_two_days_in_one_group(engine: Engine) -> None:
    pid, _ = setup(engine)
    made = add(engine, pid, None, started_at="2027-03-01T23:30:00+01:00", ended_at="2027-03-02T00:45:00+01:00", timezone=BP)
    assert [(m["work_date"], m["minutes"]) for m in made] == [("2027-03-01", 30), ("2027-03-02", 45)]
    assert made[0]["split_group_id"] == made[1]["split_group_id"] is not None
    assert made[0]["timesheet_id"] == made[1]["timesheet_id"]  # Monday and Tuesday, one ISO week


def test_a_span_across_a_week_edge_goes_on_two_timesheets(engine: Engine) -> None:
    pid, _ = setup(engine)
    made = add(engine, pid, None, started_at="2027-03-07T23:00:00+01:00", ended_at="2027-03-08T01:00:00+01:00", timezone=BP)  # Sunday into Monday
    assert made[0]["timesheet_id"] != made[1]["timesheet_id"]
    assert [m["minutes"] for m in made] == [60, 60]


def test_under_half_a_minute_is_too_short_and_writes_nothing(engine: Engine) -> None:
    pid, _ = setup(engine)
    assert err(engine, "backlot.time.entry.add", {"production_id": pid, "category_id": cat(engine, "meeting"), "started_at": "2027-03-01T09:00:00+00:00",
                                                  "ended_at": "2027-03-01T09:00:29+00:00"}) == "TIME_ENTRY_TOO_SHORT"


def test_an_overlap_is_a_warning_the_caller_can_confirm(engine: Engine) -> None:
    pid, _ = setup(engine)
    a: dict[str, Any] = {"started_at": "2027-03-01T09:00:00+00:00", "ended_at": "2027-03-01T10:00:00+00:00", "timezone": "UTC"}
    add(engine, pid, None, **a)
    b: dict[str, Any] = {"started_at": "2027-03-01T09:30:00+00:00", "ended_at": "2027-03-01T10:30:00+00:00", "timezone": "UTC"}
    assert err(engine, "backlot.time.entry.add", {"production_id": pid, "category_id": cat(engine, "meeting"), **b}) == "TIME_ENTRY_OVERLAP"
    assert add(engine, pid, None, confirm_overlap=True, **b)[0]["minutes"] == 60
    c: dict[str, Any] = {"started_at": "2027-03-01T10:00:00+00:00", "ended_at": "2027-03-01T10:15:00+00:00", "timezone": "UTC"}  # touching is not overlapping... but b is there
    assert err(engine, "backlot.time.entry.add", {"production_id": pid, "category_id": cat(engine, "meeting"), **c}) == "TIME_ENTRY_OVERLAP"
    add(engine, pid, 30, MON)  # a duration-only entry never collides
    other_day: dict[str, Any] = {"started_at": "2027-03-02T10:00:00+00:00", "ended_at": "2027-03-02T10:15:00+00:00", "timezone": "UTC"}
    assert add(engine, pid, None, **other_day)[0]["minutes"] == 15


def test_the_day_limit_is_across_productions_and_by_net_minutes(engine: Engine) -> None:
    p1, _ = setup(engine)
    p2 = make_production(engine, "FILM-2")
    add(engine, p1, 1000, MON)
    assert err(engine, "backlot.time.entry.add", {"production_id": p2, "category_id": cat(engine), "work_date": MON, "minutes": 441}) == "TIME_ENTRY_INVALID"
    assert add(engine, p2, 440, MON)[0]["minutes"] == 440  # exactly 1440
    entry = add(engine, p1, 10, MON + timedelta(days=1))[0]
    ok(engine, "backlot.time.entry.delete", {"id": entry["id"]})
    assert add(engine, p1, 1440, MON + timedelta(days=1))[0]["minutes"] == 1440  # the retired one no longer counts


def test_two_writers_cannot_both_pass_the_day_limit(engine: Engine) -> None:
    pid, _ = setup(engine)
    add(engine, pid, 1400, MON)
    results: list[dict[str, object]] = []
    gate = threading.Barrier(4)

    def worker() -> None:
        gate.wait()
        from cfa4_backlothub import commands

        results.append(commands.run_command(engine, "backlot.time.entry.add", {"production_id": pid, "category_id": cat(engine, "meeting"), "work_date": MON, "minutes": 20}, ME))

    threads = [threading.Thread(target=worker) for _ in range(4)]
    for th in threads:
        th.start()
    for th in threads:
        th.join()
    assert sum(1 for r in results if r["ok"]) == 2  # 1400 + 2 * 20 = 1440; the other two are refused
    assert {r.get("code") for r in results if not r["ok"]} == {"TIME_ENTRY_INVALID"}
    with engine.connect() as conn:
        assert conn.execute(text("SELECT sum(minutes) FROM backlot.time_entry")).scalar_one() == 1440


# ---- edit, delete

def test_an_entry_is_edited_moved_and_retired_on_an_open_timesheet(engine: Engine) -> None:
    pid, _ = setup(engine)
    e = add(engine, pid, 60, MON, note="a")[0]
    changed = ok(engine, "backlot.time.entry.update", {"id": e["id"], "row_version": 1, "minutes": 75, "note": "b"})
    assert changed["minutes"] == 75 and changed["row_version"] == 2
    assert err(engine, "backlot.time.entry.update", {"id": e["id"], "row_version": 1, "minutes": 80}) == "CONFLICT_STALE_VERSION"
    moved = ok(engine, "backlot.time.entry.update", {"id": e["id"], "row_version": 2, "work_date": MON + timedelta(days=8)})  # next Tuesday
    assert moved["timesheet_id"] != e["timesheet_id"] and moved["work_date"] == "2027-03-09"  # the timesheet follows the entry
    assert err(engine, "backlot.time.entry.update", {"id": e["id"], "row_version": 3, "started_at": "2027-03-09T09:00:00+00:00", "ended_at": "2027-03-09T10:00:00+00:00"}) == "INPUT_INVALID"
    assert err(engine, "backlot.time.entry.update", {"id": e["id"], "row_version": 3}) == "INPUT_INVALID"
    assert err(engine, "backlot.time.entry.update", {"id": e["id"], "row_version": 3, "bogus": 1}) == "INPUT_INVALID"
    gone = ok(engine, "backlot.time.entry.delete", {"id": e["id"]})
    assert gone["retired_at"] is not None
    assert ok(engine, "backlot.time.entry.list", {"production_id": pid, "date_from": MON, "date_to": MON + timedelta(days=30)})["entries"] == []
    assert len(ok(engine, "backlot.time.entry.list", {"production_id": pid, "include_retired": True})["entries"]) == 1
    assert err(engine, "backlot.time.entry.update", {"id": e["id"], "row_version": 3, "minutes": 5}) == "TIME_ENTRY_NOT_FOUND"


def test_a_timed_entry_is_edited_by_its_times_and_cannot_cross_midnight(engine: Engine) -> None:
    pid, _ = setup(engine)
    e = add(engine, pid, None, started_at="2027-03-01T09:00:00+00:00", ended_at="2027-03-01T10:00:00+00:00", timezone="UTC")[0]
    assert err(engine, "backlot.time.entry.update", {"id": e["id"], "row_version": 1, "minutes": 30}) == "INPUT_INVALID"
    longer = ok(engine, "backlot.time.entry.update", {"id": e["id"], "row_version": 1, "ended_at": "2027-03-01T10:20:00+00:00", "timezone": "UTC"})
    assert longer["minutes"] == 80
    assert err(engine, "backlot.time.entry.update", {"id": e["id"], "row_version": 2, "ended_at": "2027-03-02T02:00:00+00:00", "timezone": "UTC"}) == "TIME_ENTRY_INVALID"


def test_only_the_person_and_the_approvers_touch_an_entry(engine: Engine) -> None:
    pid, _ = setup(engine)
    add_member(engine, pid, OTHER, "coordinator")
    person(engine, "Anna", OTHER.ref)
    e = add(engine, pid, 30)[0]
    assert err(engine, "backlot.time.entry.update", {"id": e["id"], "row_version": 1, "minutes": 5}, OTHER) == "PERMISSION_DENIED"
    assert err(engine, "backlot.time.entry.delete", {"id": e["id"]}, OTHER) == "PERMISSION_DENIED"
    assert err(engine, "backlot.time.entry.get", {"id": e["id"]}, OTHER) == "PERMISSION_DENIED"
    assert ok(engine, "backlot.time.entry.list", {"production_id": pid}, OTHER)["entries"] == []  # no detail of someone else's time
    assert err(engine, "backlot.time.entry.add", {"production_id": pid, "category_id": cat(engine, "meeting"), "work_date": MON, "minutes": 5, "person_id": uuid.uuid4()}, OTHER) == "PERMISSION_DENIED"


def test_an_approver_enters_time_for_another_person(engine: Engine) -> None:
    pid, _ = setup(engine)
    anna = uuid.UUID(person(engine, "Anna", OTHER.ref))
    made = add(engine, pid, 45, person_id=str(anna))[0]
    assert made["person_id"] == str(anna)
    add_member(engine, pid, OTHER, "coordinator")
    assert [x["id"] for x in ok(engine, "backlot.time.entry.list", {"production_id": pid}, OTHER)["entries"]] == [made["id"]]  # Anna sees her own


# ---- the audit

def test_the_audit_names_the_entry_but_never_the_note(engine: Engine) -> None:
    pid, _ = setup(engine)
    add(engine, pid, 20, note="called Bela about the contract")
    events = [e for e in backlot_events(engine) if e["action"].startswith("time_entry.")]
    assert [e["action"] for e in events] == ["time_entry.created"]
    assert "Bela" not in str(events) and events[0]["change"]["note"] == {"redacted": True}


# ---- the schema's own rules

def test_the_database_refuses_what_the_service_would_not_send(engine: Engine) -> None:
    pid, me = setup(engine)
    e = add(engine, pid, 10)[0]
    with engine.begin() as conn:
        sheet = conn.execute(text("SELECT timesheet_id FROM backlot.time_entry WHERE id = :i"), {"i": e["id"]}).scalar_one()
    base = {"p": pid, "ts": sheet, "pe": me, "c": cat(engine, "meeting")}
    insert = ("INSERT INTO backlot.time_entry (id, production_id, timesheet_id, person_id, category_id, kind, source, work_date, minutes, "
              "created_by, updated_by) VALUES (gen_random_uuid(), :p, :ts, :pe, :c, 'work', 'manual', :d, :m, 'x', 'x')")
    for params in ({"d": MON, "m": 0}, {"d": MON, "m": 1441}, {"d": date(2027, 3, 9), "m": 5}):  # minutes out of range; a date in another week
        with pytest.raises(Exception), engine.begin() as conn:  # noqa: B017, PT011 - any database refusal
            conn.execute(text(insert), {**base, **params})
    with pytest.raises(Exception), engine.begin() as conn:  # noqa: B017, PT011
        conn.execute(text("DELETE FROM backlot.time_entry WHERE id = :i"), {"i": e["id"]})  # an entry is never deleted
    with pytest.raises(Exception), engine.begin() as conn:  # noqa: B017, PT011
        conn.execute(text("UPDATE backlot.time_entry SET started_at = now() WHERE id = :i"), {"i": e["id"]})  # the end is missing


def test_a_week_start_must_be_a_monday(engine: Engine) -> None:
    pid, me = setup(engine)
    with pytest.raises(Exception), engine.begin() as conn:  # noqa: B017, PT011
        conn.execute(text("INSERT INTO backlot.timesheet (id, production_id, person_id, week_start, status_id, created_by, updated_by) "
                          "SELECT gen_random_uuid(), :p, :pe, '2027-03-02', s.id, 'x', 'x' FROM backlot.status s WHERE s.code = 'open' LIMIT 1"), {"p": pid, "pe": me})
