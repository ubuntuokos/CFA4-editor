"""BacklotHub step 17 (G2-17 3, 4.4, 5, 8, 11): layers, conflicts, shooting days, search, the database rules."""

from __future__ import annotations

import uuid
from typing import Any

import pytest

pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")

from sqlalchemy import Engine, text  # noqa: E402

from backlot_helpers import ME, OTHER, add_member, backlot_events, make_production, sql_task  # noqa: E402
from cfa4_backlothub import migrate  # noqa: E402
from cfa4_backlothub.prodcal import layers as pl  # noqa: E402
from test_backlothub_calendar_events import event  # noqa: E402
from test_backlothub_planning import calendar, err, ok, person, resource  # noqa: E402


def rng(engine: Engine, pid: uuid.UUID, a: str = "2027-05-01", b: str = "2027-05-31", layers: list[str] | None = None, actor: Any = ME) -> dict[str, Any]:
    params: dict[str, object] = {"production_id": pid, "date_from": a, "date_to": b}
    if layers is not None:
        params["layers"] = layers
    return ok(engine, "backlot.calendar.range", params, actor)["layers"]  # type: ignore[no-any-return]


def person_of(engine: Engine, rid: uuid.UUID) -> uuid.UUID:
    with engine.connect() as conn:
        return uuid.UUID(str(conn.execute(text("SELECT person_id FROM backlot.resource WHERE id = :r"), {"r": rid}).scalar_one()))


def assign(engine: Engine, task: uuid.UUID, person_id: uuid.UUID) -> None:
    with engine.begin() as conn:
        conn.execute(text("INSERT INTO backlot.task_assignment (task_id, person_id, role, created_by) VALUES (:t, :p, 'assignee', 'x')"), {"t": task, "p": person_id})


# ---- the registry and the migration

def test_the_layer_list_names_the_registered_layers_and_no_document_layer(engine: Engine) -> None:
    ids = [x["id"] for x in ok(engine, "backlot.calendar.layers")]
    assert ids == ["deadlines", "milestones", "assignments", "unavailability", "events", "shooting_days"]  # the expiries layer waits for the document module (14)
    assert migrate.head() == "0012"


def test_the_migration_round_trips(engine: Engine) -> None:
    migrate.downgrade(engine, "0011")
    assert migrate.current(engine) == "0011"
    migrate.upgrade(engine)
    assert migrate.current(engine) == "0012"


# ---- the layers read the source, copy nothing

def test_deadlines_and_milestones_come_from_the_tasks_and_the_production(engine: Engine) -> None:
    pid = make_production(engine)
    task = sql_task(engine, pid, "Grade", start_date="2027-05-10", due_date="2027-05-14")
    sql_task(engine, pid, "Out of range", due_date="2027-08-01")
    ok(engine, "backlot.production.milestone.add", {"production_id": pid, "name": "Picture lock", "due_date": "2027-05-20"})
    layers = rng(engine, pid)
    (d,) = layers["deadlines"]["items"]
    assert (d["id"], d["title"], d["date_from"], d["date_to"], d["done"]) == (str(task), "Grade", "2027-05-10", "2027-05-14", False)
    assert d["edit"] == {"command": "backlot.task.update", "fields": ["start_date", "due_date"]}
    (m,) = layers["milestones"]["items"]
    assert (m["title"], m["date_from"], m["done"]) == ("Picture lock", "2027-05-20", False)
    assert m["edit"]["command"] == "backlot.production.milestone.update"
    with engine.connect() as conn:
        for table in ("calendar_event", "shooting_day"):
            assert conn.execute(text(f"SELECT count(*) FROM backlot.{table}")).scalar_one() == 0  # nothing was copied anywhere


def test_a_change_at_the_source_shows_in_the_next_query(engine: Engine) -> None:
    pid = make_production(engine)
    task = sql_task(engine, pid, "T", due_date="2027-05-14")
    cur = ok(engine, "backlot.task.get", {"id": task})
    ok(engine, "backlot.task.update", {"id": task, "row_version": cur["row_version"], "due_date": "2027-05-18"})
    (d,) = rng(engine, pid, layers=["deadlines"])["deadlines"]["items"]
    assert d["date_to"] == "2027-05-18"


def test_assignments_show_an_open_assigned_task_on_the_resource(engine: Engine) -> None:
    pid = make_production(engine)
    rid = resource(engine, "Anna")
    task = sql_task(engine, pid, "Edit", start_date="2027-05-03", due_date="2027-05-07")
    assign(engine, task, person_of(engine, rid))
    (a,) = rng(engine, pid, layers=["assignments"])["assignments"]["items"]
    assert (a["resource_id"], a["title"], a["date_from"], a["date_to"]) == (str(rid), "Edit", "2027-05-03", "2027-05-07")


def test_unavailability_holds_the_holiday_and_a_leave_whose_words_only_its_person_sees(engine: Engine) -> None:
    pid = make_production(engine)
    cal = calendar(engine, "prodcal")
    ok(engine, "backlot.calendar.production.set", {"production_id": pid, "calendar_id": cal})
    ok(engine, "backlot.calendar.exception.add", {"calendar_id": cal, "kind": "holiday", "date_from": "2027-05-25", "label": "Whit Monday"})
    rid = resource(engine, "Anna", OTHER.ref)
    task = sql_task(engine, pid, "T", due_date="2027-05-20")
    assign(engine, task, person_of(engine, rid))
    ok(engine, "backlot.calendar.exception.add", {"resource_id": rid, "kind": "leave", "date_from": "2027-05-12", "date_to": "2027-05-14", "label": "Dentist"})
    add_member(engine, pid, OTHER, "coordinator")
    mine = {i["kind"]: i for i in rng(engine, pid, layers=["unavailability"], actor=OTHER)["unavailability"]["items"]}
    theirs = {i["kind"]: i for i in rng(engine, pid, layers=["unavailability"])["unavailability"]["items"]}
    assert mine["holiday"]["title"] == "Whit Monday" and theirs["holiday"]["title"] == "Whit Monday"
    assert mine["leave"]["title"] == "Dentist"  # the person's own leave
    assert theirs["leave"]["title"] is None and theirs["leave"]["date_from"] == "2027-05-12"  # the owner sees "not available", not the words


def test_events_and_shooting_days_are_layers(engine: Engine) -> None:
    pid = make_production(engine)
    event(engine, pid, rrule="FREQ=WEEKLY;COUNT=2")
    ok(engine, "backlot.calendar.shooting_day.create", {"production_id": pid, "shoot_date": "2027-05-12", "label": "Day 1"})
    layers = rng(engine, pid, "2027-05-01", "2027-05-12", ["events", "shooting_days"])
    assert [i["start_local"][:10] for i in layers["events"]["items"]] == ["2027-05-03", "2027-05-10"]
    assert [(i["title"], i["date_from"]) for i in layers["shooting_days"]["items"]] == [("Day 1", "2027-05-12")]


def test_a_non_member_sees_nothing_and_the_range_is_bounded(engine: Engine) -> None:
    pid = make_production(engine)
    p: dict[str, object] = {"production_id": pid, "date_from": "2027-05-01", "date_to": "2027-05-31"}
    assert err(engine, "backlot.calendar.range", p, OTHER) == "PERMISSION_DENIED"
    assert err(engine, "backlot.calendar.range", {**p, "date_to": "2028-05-02"}) == "CALENDAR_RANGE_TOO_LARGE"  # 367 days
    assert ok(engine, "backlot.calendar.range", {**p, "date_to": "2028-04-30"})["layers"]  # 366 days
    assert err(engine, "backlot.calendar.range", {**p, "date_to": "2027-04-01"}) == "INPUT_INVALID"
    assert err(engine, "backlot.calendar.range", {**p, "layers": ["nope"]}) == "INPUT_INVALID"
    assert err(engine, "backlot.calendar.conflicts", p, OTHER) == "PERMISSION_DENIED"


def test_a_failing_layer_is_marked_and_the_others_still_come_back(engine: Engine, monkeypatch: pytest.MonkeyPatch) -> None:
    pid = make_production(engine)
    ok(engine, "backlot.production.milestone.add", {"production_id": pid, "name": "M", "due_date": "2027-05-20"})

    def broken(conn: Any, actor: Any, production_id: Any, d_from: Any, d_to: Any) -> list[dict[str, Any]]:
        conn.execute(text("SELECT * FROM backlot.no_such_table"))  # a database error inside the layer
        return []

    monkeypatch.setitem(pl.LAYERS, "deadlines", pl.Layer("deadlines", "x", broken, None))
    layers = rng(engine, pid)
    assert layers["deadlines"]["error"] == "CALENDAR_LAYER_FAILED"
    assert len(layers["milestones"]["items"]) == 1 and "error" not in layers["events"]  # the savepoint kept the transaction usable


def test_too_many_items_are_refused(engine: Engine, monkeypatch: pytest.MonkeyPatch) -> None:
    pid = make_production(engine)
    monkeypatch.setattr(pl, "ITEMS_MAX", 2)
    for i in range(3):
        ok(engine, "backlot.production.milestone.add", {"production_id": pid, "name": f"M{i}", "due_date": "2027-05-20"})
    assert err(engine, "backlot.calendar.range", {"production_id": pid, "date_from": "2027-05-01", "date_to": "2027-05-31", "layers": ["milestones"]}) == "CALENDAR_RANGE_TOO_LARGE"


# ---- conflicts

def kinds(items: list[dict[str, Any]]) -> list[str]:
    return sorted(c["kind"] for c in items)


def conflicts(engine: Engine, pid: uuid.UUID, a: str = "2027-05-01", b: str = "2027-05-31") -> list[dict[str, Any]]:
    return ok(engine, "backlot.calendar.conflicts", {"production_id": pid, "date_from": a, "date_to": b})["conflicts"]  # type: ignore[no-any-return]


def test_two_busy_events_of_one_participant_overlap_and_saving_is_never_refused(engine: Engine) -> None:
    pid = make_production(engine)
    a = person(engine, "Anna")
    first = event(engine, pid, "One", "2027-05-03T09:00", "2027-05-03T10:00", participants=[a])
    assert first["conflicts"] == []
    second = event(engine, pid, "Two", "2027-05-03T09:30", "2027-05-03T11:00", participants=[a])  # saved, with a warning in the answer
    assert kinds(second["conflicts"]) == ["event_overlap"] and second["conflicts"][0]["severity"] == "warning"
    assert kinds(conflicts(engine, pid)) == ["event_overlap"]
    event(engine, pid, "Three", "2027-05-03T11:00", "2027-05-03T11:30", participants=[a])  # touching ends (Two ends at 11:00) do not overlap
    assert kinds(conflicts(engine, pid)) == ["event_overlap"]
    event(engine, pid, "Free", "2027-05-03T09:30", "2027-05-03T10:30", participants=[a], busy=False)
    assert kinds(conflicts(engine, pid)) == ["event_overlap"]  # a non-busy event never collides


def test_an_all_day_busy_event_collides_with_anything_on_its_day(engine: Engine) -> None:
    pid = make_production(engine)
    a = person(engine, "Anna")
    event(engine, pid, "Travel", "2027-05-04", None, all_day=True, participants=[a])  # type: ignore[arg-type]
    out = event(engine, pid, "Call", "2027-05-04T15:00", "2027-05-04T15:30", participants=[a])
    assert kinds(out["conflicts"]) == ["event_overlap"]
    assert conflicts(engine, pid, "2027-05-05", "2027-05-31") == []


def test_a_participant_on_leave_and_the_day_of_a_shooting_on_a_holiday(engine: Engine) -> None:
    pid = make_production(engine)
    cal = calendar(engine, "c2")
    ok(engine, "backlot.calendar.production.set", {"production_id": pid, "calendar_id": cal})
    ok(engine, "backlot.calendar.exception.add", {"calendar_id": cal, "kind": "holiday", "date_from": "2027-05-25"})  # a Tuesday
    rid = resource(engine, "Anna")
    ok(engine, "backlot.calendar.exception.add", {"resource_id": rid, "kind": "leave", "date_from": "2027-05-12", "date_to": "2027-05-13", "label": "private"})
    out = event(engine, pid, "Review", "2027-05-12T09:00", "2027-05-12T10:00", participants=[person_of(engine, rid)])
    (c,) = out["conflicts"]
    assert (c["kind"], c["date"]) == ("participant_on_leave", "2027-05-12") and "private" not in str(c)
    ok(engine, "backlot.calendar.shooting_day.create", {"production_id": pid, "shoot_date": "2027-05-25"})  # on the holiday: warns
    ok(engine, "backlot.calendar.shooting_day.create", {"production_id": pid, "shoot_date": "2027-05-29"})  # a Saturday: no warning
    found = [c for c in conflicts(engine, pid) if c["kind"] == "shooting_on_holiday"]
    assert [c["date"] for c in found] == ["2027-05-25"]


def test_an_overloaded_participant_day_is_information_only(engine: Engine) -> None:
    pid = make_production(engine)
    rid = resource(engine, "Anna")
    task = sql_task(engine, pid, "Big", start_date="2027-05-03", due_date="2027-05-03")
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.task SET estimate_minutes = 3000 WHERE id = :t"), {"t": task})
    assign(engine, task, person_of(engine, rid))
    out = event(engine, pid, "Sync", "2027-05-03T09:00", "2027-05-03T10:00", participants=[person_of(engine, rid)])
    assert [(c["kind"], c["severity"]) for c in out["conflicts"]] == [("participant_overload_day", "info")]


def test_an_event_is_not_counted_into_the_capacity(engine: Engine) -> None:
    pid = make_production(engine)
    rid = resource(engine, "Anna")
    before = ok(engine, "backlot.resource.load", {"resource_id": rid, "date_from": "2027-05-03", "date_to": "2027-05-03"})
    event(engine, pid, "Long", "2027-05-03T08:00", "2027-05-03T18:00", participants=[person_of(engine, rid)])
    assert ok(engine, "backlot.resource.load", {"resource_id": rid, "date_from": "2027-05-03", "date_to": "2027-05-03"}) == before


# ---- shooting days

def test_shooting_days_are_unique_per_date_and_unit_and_a_retired_one_is_revived(engine: Engine) -> None:
    pid = make_production(engine)
    d = ok(engine, "backlot.calendar.shooting_day.create", {"production_id": pid, "shoot_date": "2027-06-01", "note": "Exterior"})
    assert (d["unit"], d["note"]) == ("1", "Exterior")
    assert err(engine, "backlot.calendar.shooting_day.create", {"production_id": pid, "shoot_date": "2027-06-01"}) == "SHOOTING_DAY_EXISTS"
    second = ok(engine, "backlot.calendar.shooting_day.create", {"production_id": pid, "shoot_date": "2027-06-01", "unit": "2. egység"})
    assert second["id"] != d["id"]
    ok(engine, "backlot.calendar.shooting_day.retire", {"id": d["id"]})
    assert [x["unit"] for x in ok(engine, "backlot.calendar.shooting_day.list", {"production_id": pid})] == ["2. egység"]
    again = ok(engine, "backlot.calendar.shooting_day.create", {"production_id": pid, "shoot_date": "2027-06-01", "label": "Back"})
    assert again["id"] == d["id"] and again["retired_at"] is None and again["label"] == "Back"  # the same row, the same id (step 23 relies on it)
    cur = again
    moved = ok(engine, "backlot.calendar.shooting_day.update", {"id": d["id"], "row_version": cur["row_version"], "shoot_date": "2027-06-02"})
    assert moved["shoot_date"] == "2027-06-02"
    assert err(engine, "backlot.calendar.shooting_day.update", {"id": second["id"], "row_version": 1, "shoot_date": "2027-06-02", "unit": "1"}) == "SHOOTING_DAY_EXISTS"
    assert err(engine, "backlot.calendar.shooting_day.update", {"id": d["id"], "row_version": 1, "note": "stale"}) == "CONFLICT_STALE_VERSION"


@pytest.mark.parametrize("bad", [{"shoot_date": "1999-01-01"}, {"shoot_date": "soon"}, {"unit": ""}, {"unit": "x" * 41}, {"label": "l" * 201}, {"note": "n" * 5001}])
def test_a_bad_shooting_day_is_refused(engine: Engine, bad: dict[str, object]) -> None:
    pid = make_production(engine)
    code = err(engine, "backlot.calendar.shooting_day.create", {"production_id": pid, "shoot_date": "2027-06-01", **bad})
    assert code in {"SHOOTING_DAY_INVALID", "INPUT_INVALID"}
    assert err(engine, "backlot.calendar.shooting_day.create", {"production_id": pid, "shoot_date": "2027-06-01"}, OTHER) == "PERMISSION_DENIED"


def test_shooting_day_writes_are_audited(engine: Engine) -> None:
    pid = make_production(engine)
    d = ok(engine, "backlot.calendar.shooting_day.create", {"production_id": pid, "shoot_date": "2027-06-01"})
    ok(engine, "backlot.calendar.shooting_day.retire", {"id": d["id"]})
    assert [e["action"] for e in backlot_events(engine) if e["action"].startswith("shooting_day.")] == ["shooting_day.created", "shooting_day.retired"]


# ---- search

def test_events_and_shooting_days_are_searchable_without_leaking_other_productions(engine: Engine) -> None:
    pid, other = make_production(engine), make_production(engine, "FILM-2")
    event(engine, pid, "Vízesés forgatás előkészítés", location_text="Gellért-hegy", description="Tájolás és engedélyek")
    event(engine, other, "Vízesés másik film")
    ok(engine, "backlot.calendar.shooting_day.create", {"production_id": pid, "shoot_date": "2027-06-01", "label": "Vízesés jelenet"})
    found = ok(engine, "backlot.search.query", {"text": "vizeses", "production_id": pid, "types": ["calendar_event", "shooting_day"]})
    titles = sorted(h["title"] for h in found["hits"])
    assert titles == ["Vízesés forgatás előkészítés", "Vízesés jelenet · 2027-06-01"]
    place = ok(engine, "backlot.search.query", {"text": "Gellert", "production_id": pid, "types": ["calendar_event"]})
    assert [h["title"] for h in place["hits"]] == ["Vízesés forgatás előkészítés"]
    ok(engine, "backlot.calendar.event.retire", {"id": ok(engine, "backlot.calendar.event.list", {"production_id": pid})[0]["id"]})
    assert ok(engine, "backlot.search.query", {"text": "vizeses", "production_id": pid, "types": ["calendar_event"]})["hits"] == []


# ---- database rules

def test_the_database_keeps_its_own_rules(engine: Engine) -> None:
    pid = make_production(engine)
    e = event(engine, pid)
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.calendar_event SET title = title WHERE id = :i"), {"i": e["id"]})
    for sql in (
        "UPDATE backlot.calendar_event SET end_local = start_local WHERE id = :i",
        "UPDATE backlot.calendar_event SET all_day = true WHERE id = :i",  # 09:00 is not a midnight
        "INSERT INTO backlot.calendar_event_override (event_id, occurrence_local, kind, title) VALUES (:i, '2027-05-03 09:00', 'cancelled', 'x')",
        "INSERT INTO backlot.calendar_event_override (event_id, occurrence_local, kind) VALUES (:i, '2027-05-03 09:00', 'gone')",
        "INSERT INTO backlot.shooting_day (id, production_id, shoot_date, unit, created_by, updated_by) SELECT gen_random_uuid(), production_id, '2027-06-01', '', 'x', 'x' FROM backlot.calendar_event WHERE id = :i",
    ):
        with pytest.raises(Exception) as caught:  # noqa: PT011 - any database refusal is the point
            with engine.begin() as conn:
                conn.execute(text(sql), {"i": e["id"]})
        assert "check" in str(caught.value).lower() or "constraint" in str(caught.value).lower(), sql
