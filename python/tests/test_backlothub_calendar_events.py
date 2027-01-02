"""BacklotHub step 17 (G2-17 4, 6, 8, 11): events, recurrence scopes, overrides, participants, links, hostile input, audit."""

from __future__ import annotations

import uuid
from typing import Any

import pytest

pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")

from sqlalchemy import Engine, text  # noqa: E402

from backlot_helpers import ME, OTHER, add_member, backlot_events, make_production, sql_task  # noqa: E402
from test_backlothub_planning import err, ok, person, resource  # noqa: E402

BP = "Europe/Budapest"


def event(engine: Engine, pid: uuid.UUID, title: str = "Meeting", start: str = "2027-05-03T09:00", end: str = "2027-05-03T10:00", actor: Any = ME, **extra: object) -> dict[str, Any]:
    params: dict[str, object] = {"production_id": pid, "title": title, "start_local": start, "end_local": end, "tz": BP, **extra}
    return ok(engine, "backlot.calendar.event.create", params, actor)  # type: ignore[no-any-return]


def occurrences(engine: Engine, pid: uuid.UUID, a: str = "2027-05-01", b: str = "2027-07-31") -> list[dict[str, Any]]:
    out = ok(engine, "backlot.calendar.range", {"production_id": pid, "date_from": a, "date_to": b, "layers": ["events"]})
    return out["layers"]["events"]["items"]  # type: ignore[no-any-return]


def test_create_and_get_an_event_with_its_zone_and_bounds(engine: Engine) -> None:
    pid = make_production(engine)
    e = event(engine, pid, description="Agenda", location_text="Room 2")
    assert (e["tz"], e["all_day"], e["busy"], e["rrule"], e["row_version"]) == (BP, False, True, None, 1)
    assert (e["start_local"], e["end_local"]) == ("2027-05-03T09:00:00", "2027-05-03T10:00:00")
    assert e["first_start_utc"].startswith("2027-05-03T07:00:00")  # 09:00 local is 07:00 UTC in summer time
    assert e["last_end_utc"].startswith("2027-05-03T08:00:00")
    assert ok(engine, "backlot.calendar.event.get", {"id": e["id"]})["title"] == "Meeting"
    assert [x["id"] for x in ok(engine, "backlot.calendar.event.list", {"production_id": pid})] == [e["id"]]


def test_the_zone_is_kept_explicitly_even_when_not_given(engine: Engine) -> None:
    pid = make_production(engine)
    out = ok(engine, "backlot.calendar.event.create", {"production_id": pid, "title": "x", "start_local": "2027-05-03T09:00", "end_local": "2027-05-03T10:00"})
    assert isinstance(out["tz"], str) and out["tz"]  # the machine's zone at creation time, stored


def test_an_all_day_event_needs_only_dates(engine: Engine) -> None:
    pid = make_production(engine)
    e = event(engine, pid, "Holiday", "2027-05-05", None, all_day=True)  # type: ignore[arg-type]
    assert (e["start_local"], e["end_local"]) == ("2027-05-05T00:00:00", "2027-05-06T00:00:00")
    (item,) = occurrences(engine, pid)
    assert item["all_day"] and item["start_local"].startswith("2027-05-05")


@pytest.mark.parametrize(
    "bad",
    [
        {"title": ""}, {"title": "x" * 301}, {"title": "  "}, {"end_local": "2027-05-03T09:00"}, {"end_local": "2027-05-03T08:00"}, {"end_local": None},
        {"start_local": "2027-05-03T09:00+02:00"}, {"start_local": "garbage"}, {"end_local": "2028-06-01T10:00"}, {"description": "d" * 20001},
        {"location_text": "l" * 501}, {"busy": "yes"}, {"all_day": 1}, {"rrule": "FREQ=SECONDLY"}, {"rrule": "FREQ=DAILY;COUNT=0"},
    ],
)
def test_a_bad_event_is_refused_and_nothing_is_written(engine: Engine, bad: dict[str, object]) -> None:
    pid = make_production(engine)
    params: dict[str, object] = {"production_id": pid, "title": "T", "start_local": "2027-05-03T09:00", "end_local": "2027-05-03T10:00", "tz": BP, **bad}
    out = ok_or_err(engine, params)
    assert out in {"CALENDAR_EVENT_INVALID", "RECURRENCE_RULE_INVALID", "INPUT_INVALID"}, out
    with engine.connect() as conn:
        assert conn.execute(text("SELECT count(*) FROM backlot.calendar_event")).scalar_one() == 0


def ok_or_err(engine: Engine, params: dict[str, object]) -> str:
    return err(engine, "backlot.calendar.event.create", params)


def test_an_unknown_zone_and_a_stranger_are_refused(engine: Engine) -> None:
    pid = make_production(engine)
    base: dict[str, object] = {"production_id": pid, "title": "T", "start_local": "2027-05-03T09:00", "end_local": "2027-05-03T10:00"}
    assert err(engine, "backlot.calendar.event.create", {**base, "tz": "Mars/Base"}) == "CALENDAR_TIMEZONE_UNKNOWN"
    assert err(engine, "backlot.calendar.event.create", {**base, "tz": BP}, OTHER) == "PERMISSION_DENIED"  # not a member
    assert err(engine, "backlot.calendar.event.create", {**base, "production_id": uuid.uuid4()}) == "PRODUCTION_NOT_FOUND"


def test_a_weekly_event_is_expanded_on_the_range_not_stored(engine: Engine) -> None:
    pid = make_production(engine)
    e = event(engine, pid, rrule="FREQ=WEEKLY;COUNT=5")
    items = occurrences(engine, pid, "2027-05-01", "2027-05-20")
    assert [i["start_local"][:10] for i in items] == ["2027-05-03", "2027-05-10", "2027-05-17"]
    assert all(i["recurring"] and i["event_id"] == e["id"] for i in items)
    with engine.connect() as conn:
        assert conn.execute(text("SELECT count(*) FROM backlot.calendar_event")).scalar_one() == 1
    assert e["last_end_utc"].startswith("2027-05-31")  # the fifth occurrence ends the series


def test_one_occurrence_can_be_cancelled_and_changed(engine: Engine) -> None:
    pid = make_production(engine)
    e = event(engine, pid, rrule="FREQ=WEEKLY;COUNT=4")
    ok(engine, "backlot.calendar.event.cancel_occurrence", {"id": e["id"], "occurrence_local": "2027-05-10T09:00"})
    cur = ok(engine, "backlot.calendar.event.get", {"id": e["id"]})
    out = ok(engine, "backlot.calendar.event.update", {"id": e["id"], "row_version": cur["row_version"], "update_scope": "occurrence", "occurrence_local": "2027-05-17T09:00",
                                                        "title": "Moved", "start_local": "2027-05-18T14:00", "end_local": "2027-05-18T15:30"})
    assert out["title"] == "Meeting"  # the series itself is unchanged
    items = occurrences(engine, pid)
    assert [(i["start_local"][:16], i["title"]) for i in items] == [("2027-05-03T09:00", "Meeting"), ("2027-05-18T14:00", "Moved"), ("2027-05-24T09:00", "Meeting")]
    assert items[1]["end_local"][:16] == "2027-05-18T15:30" and items[1]["modified"]
    assert err(engine, "backlot.calendar.event.cancel_occurrence", {"id": e["id"], "occurrence_local": "2027-05-11T09:00"}) == "CALENDAR_OCCURRENCE_NOT_FOUND"


def test_a_moved_occurrence_is_bounded_and_a_single_event_has_no_occurrences(engine: Engine) -> None:
    pid = make_production(engine)
    e = event(engine, pid, rrule="FREQ=WEEKLY")
    base = {"id": e["id"], "row_version": 1, "update_scope": "occurrence", "occurrence_local": "2027-05-10T09:00"}
    assert err(engine, "backlot.calendar.event.update", {**base, "start_local": "2027-05-30T09:00"}) == "CALENDAR_EVENT_INVALID"
    assert err(engine, "backlot.calendar.event.update", {**base, "busy": False}) == "CALENDAR_EVENT_INVALID"  # only title, place, times
    single = event(engine, pid, "Once", "2027-06-01T09:00", "2027-06-01T10:00")
    assert err(engine, "backlot.calendar.event.update", {"id": single["id"], "row_version": 1, "update_scope": "following", "occurrence_local": "2027-06-01T09:00", "title": "x"}) == "CALENDAR_EVENT_INVALID"
    assert err(engine, "backlot.calendar.event.cancel_occurrence", {"id": single["id"], "occurrence_local": "2027-06-01T09:00"}) == "CALENDAR_EVENT_INVALID"


def test_following_splits_the_series_without_gap_or_overlap(engine: Engine) -> None:
    pid = make_production(engine)
    p = uuid.UUID(person(engine, "Anna"))
    e = event(engine, pid, rrule="FREQ=WEEKLY;COUNT=6", participants=[p])
    ok(engine, "backlot.calendar.event.cancel_occurrence", {"id": e["id"], "occurrence_local": "2027-05-24T09:00"})
    cur = ok(engine, "backlot.calendar.event.get", {"id": e["id"]})
    before = [i["start_local"][:16] for i in occurrences(engine, pid, "2027-05-01", "2027-07-31")]
    new = ok(engine, "backlot.calendar.event.update", {"id": e["id"], "row_version": cur["row_version"], "update_scope": "following", "occurrence_local": "2027-05-17T09:00",
                                                        "title": "New time", "start_local": "2027-05-17T11:00", "end_local": "2027-05-17T12:00"})
    assert new["id"] != e["id"] and new["series_split_from_id"] == e["id"] and new["previous_event_id"] == e["id"]
    assert new["participants"] == [str(p)] and new["rrule"] == "FREQ=WEEKLY;COUNT=4"  # COUNT is reduced by the two occurrences before
    after = occurrences(engine, pid, "2027-05-01", "2027-07-31")
    old = [i for i in after if i["title"] == "Meeting"]
    fresh = [i for i in after if i["title"] == "New time"]
    assert [i["start_local"][:16] for i in old] == ["2027-05-03T09:00", "2027-05-10T09:00"]
    assert [i["start_local"][:16] for i in fresh] == ["2027-05-17T11:00", "2027-05-31T11:00", "2027-06-07T11:00"]  # the cancelled 24th stays cancelled, at the new hour
    assert [i["start_local"][:10] for i in old + fresh] == [d[:10] for d in before if d[:10] != "2027-05-24"]  # the same days, no gap, no overlap


def test_all_scope_changes_the_series_and_drops_overrides_that_no_longer_fit(engine: Engine) -> None:
    pid = make_production(engine)
    e = event(engine, pid, rrule="FREQ=WEEKLY;COUNT=3")
    ok(engine, "backlot.calendar.event.cancel_occurrence", {"id": e["id"], "occurrence_local": "2027-05-10T09:00"})
    cur = ok(engine, "backlot.calendar.event.get", {"id": e["id"]})
    out = ok(engine, "backlot.calendar.event.update", {"id": e["id"], "row_version": cur["row_version"], "start_local": "2027-05-03T10:00", "end_local": "2027-05-03T11:00"})
    assert out["overrides"] == [] and out["row_version"] == cur["row_version"] + 1  # the cancelled 09:00 is no occurrence of the 10:00 series
    assert len(occurrences(engine, pid)) == 3
    assert err(engine, "backlot.calendar.event.update", {"id": e["id"], "row_version": cur["row_version"], "title": "stale"}) == "CONFLICT_STALE_VERSION"


def test_retire_hides_the_event_and_restoring_brings_it_back(engine: Engine) -> None:
    pid = make_production(engine)
    e = event(engine, pid)
    ok(engine, "backlot.calendar.event.retire", {"id": e["id"]})
    assert occurrences(engine, pid) == [] and ok(engine, "backlot.calendar.event.list", {"production_id": pid}) == []
    assert len(ok(engine, "backlot.calendar.event.list", {"production_id": pid, "include_retired": True})) == 1
    assert err(engine, "backlot.calendar.event.update", {"id": e["id"], "row_version": 2, "title": "x"}) == "CALENDAR_EVENT_INVALID"
    ok(engine, "backlot.calendar.event.retire", {"id": e["id"], "retired": False})
    assert len(occurrences(engine, pid)) == 1
    assert err(engine, "backlot.calendar.event.get", {"id": uuid.uuid4()}) == "CALENDAR_EVENT_NOT_FOUND"


def test_participants_and_links(engine: Engine) -> None:
    pid = make_production(engine)
    other_pid = make_production(engine, "FILM-2")
    a, b = person(engine, "Anna"), person(engine, "Bela")
    e = event(engine, pid, participants=[a])
    out = ok(engine, "backlot.calendar.event.participant.add", {"id": e["id"], "person_ids": [b, a]})
    assert sorted(out["participants"]) == sorted([a, b])
    out = ok(engine, "backlot.calendar.event.participant.remove", {"id": e["id"], "person_ids": [a]})
    assert out["participants"] == [b]
    assert err(engine, "backlot.calendar.event.participant.add", {"id": e["id"], "person_ids": [uuid.uuid4()]}) == "PERSON_NOT_FOUND"
    task = sql_task(engine, pid)
    out = ok(engine, "backlot.calendar.event.link.add", {"id": e["id"], "subject_kind": "task", "subject_id": task})
    assert out["links"] == [{"subject_kind": "task", "subject_id": str(task)}]
    ok(engine, "backlot.calendar.event.link.add", {"id": e["id"], "subject_kind": "task", "subject_id": task})  # twice is once
    assert len(ok(engine, "backlot.calendar.event.get", {"id": e["id"]})["links"]) == 1
    assert err(engine, "backlot.calendar.event.link.add", {"id": e["id"], "subject_kind": "location", "subject_id": task}) == "CALENDAR_LINK_KIND_UNKNOWN"
    assert err(engine, "backlot.calendar.event.link.add", {"id": e["id"], "subject_kind": "task", "subject_id": sql_task(engine, other_pid)}) == "CALENDAR_EVENT_INVALID"
    assert err(engine, "backlot.calendar.event.link.add", {"id": e["id"], "subject_kind": "task", "subject_id": uuid.uuid4()}) == "TASK_NOT_FOUND"
    assert ok(engine, "backlot.calendar.event.link.remove", {"id": e["id"], "subject_kind": "task", "subject_id": task})["links"] == []


def test_every_write_is_audited_and_the_description_is_not_in_the_audit(engine: Engine) -> None:
    pid = make_production(engine)
    e = event(engine, pid, description="Secret agenda")
    cur = ok(engine, "backlot.calendar.event.get", {"id": e["id"]})
    ok(engine, "backlot.calendar.event.update", {"id": e["id"], "row_version": cur["row_version"], "description": "Other secret"})
    ok(engine, "backlot.calendar.event.retire", {"id": e["id"]})
    events = [ev for ev in backlot_events(engine) if ev["action"].startswith("calendar.")]
    actions = [ev["action"] for ev in events]
    assert actions == ["calendar.event_created", "calendar.event_updated", "calendar.event_retired"]
    assert "Secret agenda" not in repr(events) and "Other secret" not in repr(events)


def test_only_members_read_and_change_events(engine: Engine) -> None:
    pid = make_production(engine)
    e = event(engine, pid)
    assert err(engine, "backlot.calendar.event.get", {"id": e["id"]}, OTHER) == "PERMISSION_DENIED"
    assert err(engine, "backlot.calendar.event.list", {"production_id": pid}, OTHER) == "PERMISSION_DENIED"
    assert err(engine, "backlot.calendar.event.retire", {"id": e["id"]}, OTHER) == "PERMISSION_DENIED"
    add_member(engine, pid, OTHER, "viewer")
    assert ok(engine, "backlot.calendar.event.get", {"id": e["id"]}, OTHER)["id"] == e["id"]


def test_hostile_input_never_crashes(engine: Engine) -> None:
    pid = make_production(engine)
    for params in (
        {"production_id": pid, "title": "T", "start_local": "2027-05-03T09:00", "end_local": "2027-05-03T10:00", "tz": BP, "participants": "not a list"},
        {"production_id": pid, "title": "T", "start_local": "2027-05-03T09:00", "end_local": "2027-05-03T10:00", "tz": BP, "links": [1, 2]},
        {"production_id": pid, "title": "T", "start_local": "2027-05-03T09:00", "end_local": "2027-05-03T10:00", "tz": BP, "participants": ["nope"]},
        {"production_id": pid, "title": "T", "start_local": "9999-12-31T23:59", "end_local": "9999-12-31T23:59", "tz": BP},
        {"production_id": pid, "title": "T", "start_local": "2027-05-03T09:00", "tz": BP},
        {"production_id": pid, "title": "T" * 5000, "start_local": "2027-05-03T09:00", "end_local": "2027-05-03T10:00", "tz": BP},
    ):
        out = commands_run(engine, "backlot.calendar.event.create", params)
        assert out["ok"] is False and out["code"] != "INTERNAL_ERROR", (params, out)


def commands_run(engine: Engine, command: str, params: dict[str, object]) -> dict[str, object]:
    from cfa4_backlothub import commands

    return commands.run_command(engine, command, params, ME)


def test_the_resource_of_a_participant_is_found_by_person(engine: Engine) -> None:
    # a participant is a person; the calendar reaches the resource through resource.person_id (G2-17 4.2)
    pid = make_production(engine)
    r = resource(engine, "Anna")
    with engine.connect() as conn:
        person_id = conn.execute(text("SELECT person_id FROM backlot.resource WHERE id = :r"), {"r": r}).scalar_one()
    e = event(engine, pid, participants=[person_id])
    assert e["participants"] == [str(person_id)]
