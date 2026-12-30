"""BacklotHub step 16 (G2-16, TT-2): the report and the export read the entries; the figures add up and the privacy rule holds."""

from __future__ import annotations

import csv
import io
import random
import uuid
from datetime import timedelta
from pathlib import Path
from typing import Any

import pytest

pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")

from sqlalchemy import Engine, text  # noqa: E402

from backlot_helpers import ME, OTHER, add_member, make_production, sql_task  # noqa: E402
from cfa4_backlothub.timetrack import export as tx  # noqa: E402
from test_backlothub_planning import err, ok, person  # noqa: E402
from test_backlothub_time_entries import MON, add, setup  # noqa: E402
from test_backlothub_time_sheets import gui  # noqa: E402

WINDOW = {"date_from": MON.isoformat(), "date_to": (MON + timedelta(days=60)).isoformat()}


def report(engine: Engine, extra: dict[str, Any] | None = None, actor: Any = ME) -> Any:
    return ok(engine, "backlot.time.report", {**WINDOW, **(extra or {})}, actor)


def test_the_report_needs_a_window_and_a_closed_grouping(engine: Engine) -> None:
    setup(engine)
    assert err(engine, "backlot.time.report", {}) == "INPUT_INVALID"
    assert err(engine, "backlot.time.report", {"date_from": "2027-01-01", "date_to": "2030-01-01"}) == "TIME_REPORT_RANGE_TOO_LARGE"
    assert err(engine, "backlot.time.report", {**WINDOW, "group_by": ["color"]}) == "INPUT_INVALID"
    assert err(engine, "backlot.time.report", {**WINDOW, "group_by": ["task", "task"]}) == "INPUT_INVALID"
    assert err(engine, "backlot.time.report", {**WINDOW, "group_by": ["task", "person", "week", "month"]}) == "INPUT_INVALID"
    assert report(engine)["totals"]["logged_minutes"] == 0


def test_the_figures_come_from_the_entries_and_split_by_the_state_of_the_timesheet(engine: Engine) -> None:
    pid, _ = setup(engine)
    first = add(engine, pid, 100)[0]
    add(engine, pid, 40, MON + timedelta(days=8))  # next week
    add(engine, pid, 20, MON + timedelta(days=15))  # third week
    ok(engine, "backlot.timesheet.submit", {"id": first["timesheet_id"]})
    gui(engine, first["timesheet_id"], "approve")
    ok(engine, "backlot.time.entry.correct", {"entry_id": first["id"], "minutes": -10, "note": "break"})
    rep = report(engine, {"group_by": ["week"]})
    assert rep["totals"] == {"logged_minutes": 150, "entries": 3, "approved_minutes": 90, "submitted_minutes": 0, "open_minutes": 60}
    assert [(r["group"]["week"], r["logged_minutes"]) for r in rep["rows"]] == [("2027-03-01", 90), ("2027-03-08", 40), ("2027-03-15", 20)]
    assert sum(r["logged_minutes"] for r in rep["rows"]) == rep["totals"]["logged_minutes"]
    assert report(engine, {"timesheet_status": "approved"})["totals"]["logged_minutes"] == 90


def test_every_grouping_adds_up_to_the_total_whatever_the_data(engine: Engine) -> None:
    pid, _ = setup(engine)
    person(engine, "Anna", OTHER.ref)
    add_member(engine, pid, OTHER, "artist")
    tasks = [sql_task(engine, pid, f"T{i}") for i in range(3)]
    rng = random.Random(7)
    for _ in range(25):
        task = rng.choice([None, *tasks])
        category = rng.choice(["meeting", "travel"] if task is None else ["meeting", "retake", "travel"])
        add(engine, pid, rng.randint(1, 200), MON + timedelta(days=rng.randint(0, 40)), task=task, category=category, actor=rng.choice([ME, OTHER]))
    total = report(engine)["totals"]["logged_minutes"]
    assert total > 0
    for group in (["task"], ["person"], ["category"], ["production"], ["week"], ["month"], ["task_type"], ["entity"], ["person", "week"], ["category", "person", "month"]):
        rep = report(engine, {"group_by": group})
        assert sum(r["logged_minutes"] for r in rep["rows"]) == total, group
        assert sum(r["entries"] for r in rep["rows"]) == report(engine)["totals"]["entries"], group
    # the drill-down: every group's figure equals the sum of its own entries
    for r in report(engine, {"group_by": ["category"]})["rows"]:
        listed = ok(engine, "backlot.time.entry.list", {"production_id": pid, **WINDOW, "category_id": r["group"]["category"], "limit": 500})["entries"]
        assert sum(e["minutes"] for e in listed) == r["logged_minutes"]


def test_a_task_with_an_estimate_shows_the_variance_and_one_without_stays_out(engine: Engine) -> None:
    pid, _ = setup(engine)
    a, b, c = (sql_task(engine, pid, n) for n in "ABC")
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.task SET estimate_minutes = 100 WHERE id = :t"), {"t": a})
        conn.execute(text("UPDATE backlot.task SET estimate_minutes = 200 WHERE id = :t"), {"t": b})
    add(engine, pid, 150, task=a, category="retake")
    add(engine, pid, 100, task=b, category="retake")
    add(engine, pid, 999, task=c, category="retake")  # no estimate: logged, but not part of the variance
    rows = {r["group"]["task_label"]: r for r in report(engine, {"group_by": ["task"]})["rows"]}
    assert (rows["A"]["estimate_minutes"], rows["A"]["variance_minutes"], rows["A"]["variance_percent"]) == (100, 50, 50.0)
    assert (rows["B"]["variance_minutes"], rows["B"]["variance_percent"]) == (-100, -50.0)
    assert rows["C"]["estimate_minutes"] is None and rows["C"]["variance_minutes"] is None and rows["C"]["logged_minutes"] == 999
    whole = report(engine, {"group_by": ["production"]})["rows"][0]
    assert (whole["estimate_minutes"], whole["variance_minutes"], whole["tasks_without_estimate"]) == (300, -50, 1)  # (150 + 100) - 300
    per_cat = report(engine, {"group_by": ["category"]})["rows"][0]
    assert "estimate_minutes" not in per_cat  # a person-side grouping has no estimate to compare


def test_the_entity_subtree_filter_reaches_the_tasks_below_it(engine: Engine) -> None:
    pid, _ = setup(engine)
    seq = ok(engine, "backlot.structure.entity.create", {"production_id": str(pid), "type": "sequence", "code": "SQ1", "name": "One"})["id"]
    shot = ok(engine, "backlot.structure.entity.create", {"production_id": str(pid), "type": "scene", "code": "SH1", "name": "A", "parent_id": seq})["id"]
    other = ok(engine, "backlot.structure.entity.create", {"production_id": str(pid), "type": "sequence", "code": "SQ2", "name": "Two"})["id"]
    inside = sql_task(engine, pid, "E", entity=uuid.UUID(shot))
    outside = sql_task(engine, pid, "F", entity=uuid.UUID(other))
    add(engine, pid, 30, task=inside, category="retake")
    add(engine, pid, 50, task=outside, category="retake")
    add(engine, pid, 70)
    assert report(engine, {"under_entity_id": seq})["totals"]["logged_minutes"] == 30  # the shot is below the sequence
    assert report(engine, {"under_entity_id": other})["totals"]["logged_minutes"] == 50
    assert report(engine)["totals"]["logged_minutes"] == 150


def test_others_see_aggregates_but_never_a_per_person_split(engine: Engine) -> None:
    pid, _ = setup(engine)
    person(engine, "Anna", OTHER.ref)
    add_member(engine, pid, OTHER, "artist")
    add(engine, pid, 60)
    add(engine, pid, 45, actor=OTHER)
    assert report(engine, actor=OTHER)["totals"]["logged_minutes"] == 105  # the production's total is shared
    seen = report(engine, {"group_by": ["person"]}, OTHER)["rows"]
    assert [r["logged_minutes"] for r in seen] == [45]  # only her own line
    assert sorted(r["logged_minutes"] for r in report(engine, {"group_by": ["person"]})["rows"]) == [45, 60]  # the owner sees both
    assert report(engine, {"person_id": ok(engine, "backlot.time.entry.list", {"production_id": pid})["entries"][0]["person_id"]}, OTHER)["totals"]["logged_minutes"] == 0
    assert err(engine, "backlot.time.report", {**WINDOW, "production_id": make_production(engine, "FILM-9")}, OTHER) == "PERMISSION_DENIED"
    assert report(engine, {}, make_stranger())["totals"]["logged_minutes"] == 0  # nothing of a production she is not in


def make_stranger() -> Any:
    from cfa4_backlothub.db.uow import Actor

    return Actor("os_user", "uid:1999/stranger")


# ---- the export

def rows_of(path: Path) -> list[list[str]]:
    return list(csv.reader(io.StringIO(path.read_text(encoding="utf-8"), newline="")))


def test_the_csv_export_has_the_entries_behind_the_filter(engine: Engine, tmp_path: Path) -> None:
    pid, _ = setup(engine)
    task = sql_task(engine, pid, "=SUM(1)")
    add(engine, pid, 60, task=task, category="retake")
    add(engine, pid, 30, MON + timedelta(days=1))
    target = tmp_path / "out.csv"
    out = ok(engine, "backlot.time.export", {"format": "csv", "path": str(target), "production_id": pid, **WINDOW})
    assert out["rows"] == 2 and out["path"] == str(target)
    grid = rows_of(target)
    assert grid[0] == ["production", "task", "person", "category", "date", "minutes", "kind", "timesheet_status"]
    assert sum(int(r[5]) for r in grid[1:]) == 90
    assert any(r[1] == "'=SUM(1)" for r in grid[1:])  # a formula is made harmless
    assert b"\r\n" in target.read_bytes()
    assert not [p for p in tmp_path.iterdir() if p.name.startswith(".time-export-")]


def test_the_export_is_audited_without_its_content(engine: Engine, tmp_path: Path) -> None:
    from backlot_helpers import backlot_events

    pid, _ = setup(engine)
    add(engine, pid, 10, note="secret note")
    ok(engine, "backlot.time.export", {"format": "csv", "path": str(tmp_path / "a.csv"), "production_id": pid, **WINDOW})
    ev = [e for e in backlot_events(engine) if e["action"] == "time.exported"]
    assert len(ev) == 1 and "secret" not in str(ev) and "a.csv" not in str(ev)


def test_the_export_of_others_leaves_out_what_the_actor_may_not_see(engine: Engine, tmp_path: Path) -> None:
    pid, _ = setup(engine)
    person(engine, "Anna", OTHER.ref)
    add_member(engine, pid, OTHER, "artist")
    add(engine, pid, 60)
    add(engine, pid, 45, actor=OTHER)
    target = tmp_path / "anna.csv"
    ok(engine, "backlot.time.export", {"format": "csv", "path": str(target), "production_id": pid, **WINDOW}, OTHER)
    assert [r[5] for r in rows_of(target)[1:]] == ["45"]


def test_a_bad_target_is_an_error_and_leaves_nothing_behind(engine: Engine, tmp_path: Path) -> None:
    pid, _ = setup(engine)
    add(engine, pid, 10)
    base = {"format": "csv", "production_id": pid, **WINDOW}
    assert err(engine, "backlot.time.export", {**base, "path": "relative.csv"}) == "INPUT_INVALID"
    assert err(engine, "backlot.time.export", {**base, "path": ""}) == "INPUT_INVALID"
    assert err(engine, "backlot.time.export", {**base, "path": str(tmp_path / "x.csv"), "format": "xls"}) == "INPUT_INVALID"
    assert err(engine, "backlot.time.export", {**base, "path": str(tmp_path / "missing" / "x.csv")}) == "TIME_EXPORT_FAILED"
    assert list(tmp_path.iterdir()) == []


def test_the_formula_guard_and_the_quoting_of_the_csv_text() -> None:
    from datetime import date

    row = {"production": "P", "task": '@cmd, "x"', "person": "-1", "category": "a\nb", "work_date": date(2027, 3, 1), "minutes": 5, "kind": "work", "status": "open"}
    grid = list(csv.reader(io.StringIO(tx.csv_text([row]), newline="")))
    assert grid[1][1] == "'@cmd, \"x\"" and grid[1][2] == "'-1" and grid[1][3] == "a\nb" and grid[1][4] == "2027-03-01"


def test_a_timesheet_pdf_and_a_report_pdf_are_valid_files(engine: Engine, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    pytest.importorskip("PySide6")
    monkeypatch.setenv("QT_QPA_PLATFORM", "offscreen")
    pid, _ = setup(engine)
    e = add(engine, pid, 75)[0]
    for name, extra in (("sheet.pdf", {"timesheet_id": e["timesheet_id"]}), ("report.pdf", {"group_by": ["category"], "production_id": pid, **WINDOW})):
        target = tmp_path / name
        out = ok(engine, "backlot.time.export", {"format": "pdf", "path": str(target), **extra})
        assert out["format"] == "pdf" and target.read_bytes().startswith(b"%PDF-") and uuid.UUID(e["id"])


# ---- the search type (G2-07)

def find(engine: Engine, where: dict[str, Any] | None = None, actor: Any = ME, **extra: Any) -> list[dict[str, Any]]:
    out = ok(engine, "backlot.search.query", {"types": ["time_entry"], "where": where, **extra}, actor)
    return list(out["hits"])


def test_time_entries_are_searchable_by_the_filter_language_but_only_those_the_actor_may_see(engine: Engine) -> None:
    pid, _ = setup(engine)
    person(engine, "Anna", OTHER.ref)
    add_member(engine, pid, OTHER, "artist")
    mine = add(engine, pid, 60, MON, note="mine")[0]
    hers = add(engine, pid, 45, MON + timedelta(days=1), actor=OTHER)[0]
    assert {r["id"] for r in find(engine, {"field": "minutes", "op": "ge", "value": 1})} == {mine["id"], hers["id"]}  # the owner sees both
    assert [r["id"] for r in find(engine, {"field": "minutes", "op": "ge", "value": 1}, OTHER)] == [hers["id"]]  # an artist only her own
    assert [r["id"] for r in find(engine, {"field": "date", "op": "eq", "value": MON.isoformat()})] == [mine["id"]]
    assert [r["id"] for r in find(engine, {"field": "person", "op": "eq", "value": mine["person_id"]})] == [mine["id"]]
    assert find(engine, {"field": "status", "op": "eq", "value": "approved"}) == []
    assert all(h["type"] != "time_entry" for h in ok(engine, "backlot.search.query", {"text": "mine"}, ME)["hits"])  # a free text never reads the private notes


def test_anonymising_a_person_keeps_the_sums(engine: Engine) -> None:
    """The entries belong to the person row, not to the name: when a later step anonymises the person, the totals stay (G2-16 section 10)."""
    pid, me = setup(engine)
    add(engine, pid, 60)
    add(engine, pid, 25, MON + timedelta(days=2))
    before = report(engine, {"group_by": ["person"]})["rows"]
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.person SET display_name = 'anonymised', anonymized_at = now() WHERE id = :p"), {"p": me})
    after = report(engine, {"group_by": ["person"]})["rows"]
    assert [r["logged_minutes"] for r in after] == [r["logged_minutes"] for r in before] == [85]
    assert after[0]["group"]["person"] == str(me) and after[0]["group"]["person_label"] == "anonymised"


@pytest.mark.parametrize("params", [
    {"minutes": -5}, {"minutes": 0}, {"minutes": 2**40}, {"minutes": True}, {"work_date": "2027-13-45"},
    {"work_date": "not a date"}, {"note": "x" * 20000}, {"timezone": "Mars/Base"}, {"timezone": "../etc"},
    {"started_at": "2027-03-01T10:00:00+00:00"}, {"started_at": "2027-03-01T10:00:00+00:00", "ended_at": "2027-03-01T09:00:00+00:00"},
    {"started_at": "garbage", "ended_at": "garbage"}, {"confirm_overlap": "maybe"}, {"person_id": "nope"}, {"unknown_key": 1},
])
def test_hostile_input_is_refused_with_an_error_and_writes_nothing(engine: Engine, params: dict[str, Any]) -> None:
    pid, _ = setup(engine)
    base: dict[str, Any] = {"production_id": pid, "category_id": cat_id(engine), "work_date": MON, "minutes": 10}
    code = err(engine, "backlot.time.entry.add", {**base, **params})
    assert code in ("INPUT_INVALID", "TIME_ENTRY_INVALID", "TIME_ENTRY_TOO_SHORT", "TIME_ENTRY_OVERLAP"), code
    assert ok(engine, "backlot.time.entry.list", {"production_id": pid})["entries"] == []


def cat_id(engine: Engine) -> uuid.UUID:
    from test_backlothub_time_entries import cat

    return cat(engine, "meeting")
