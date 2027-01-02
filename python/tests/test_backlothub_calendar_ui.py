"""BacklotHub step 17 (G2-17 7): the calendar page, offscreen Qt over a migrated throw-away database."""

from __future__ import annotations

import os
from datetime import date
from collections.abc import Callable
from pathlib import Path
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")
pytest.importorskip("PySide6")

from PySide6.QtCore import QPointF, Qt  # noqa: E402
from PySide6.QtTest import QTest  # noqa: E402
from PySide6.QtWidgets import QApplication, QCheckBox, QDialog, QMessageBox  # noqa: E402
from sqlalchemy import Engine  # noqa: E402

from backlot_helpers import ME, make_production, sql_task  # noqa: E402
from cfa4_backlothub.ui.backend import Backend  # noqa: E402
from cfa4_backlothub.ui.prodcal import CalendarPage, EventDialog, item_days, span_of, step_of  # noqa: E402
from cfa4_backlothub.ui.window import BacklotWindow  # noqa: E402
from test_backlothub_calendar_events import event  # noqa: E402
from test_backlothub_planning import ok, person  # noqa: E402


@pytest.fixture(scope="module")
def qapp() -> QApplication:
    app = QApplication.instance()
    return app if isinstance(app, QApplication) else QApplication([])


def layer_box(page: CalendarPage, key: str) -> QCheckBox:
    box = page.findChild(QCheckBox, f"backlot.calendar.layer.{key}")
    assert box is not None
    return box


def say_no(asked: list[str]) -> Callable[..., QMessageBox.StandardButton]:
    def question(*args: Any, **_kw: Any) -> QMessageBox.StandardButton:
        asked.append(str(args[2]))
        return QMessageBox.StandardButton.No

    return question


def refuse(opened: list[str]) -> Callable[[EventDialog], QDialog.DialogCode]:
    def fake_exec(self: EventDialog) -> QDialog.DialogCode:  # a modal dialog would block the test
        opened.append(self.title.text())
        return QDialog.DialogCode.Rejected

    return fake_exec


def test_the_span_and_step_helpers() -> None:
    assert span_of("day", date(2027, 5, 12)) == (date(2027, 5, 12), date(2027, 5, 12))
    assert span_of("week", date(2027, 5, 12)) == (date(2027, 5, 10), date(2027, 5, 16))
    first, last = span_of("month", date(2027, 5, 12))
    assert first == date(2027, 4, 26) and (last - first).days == 41  # a month view shows six whole weeks
    assert span_of("timeline", date(2027, 5, 12))[0] == date(2027, 5, 10)
    assert step_of("month", date(2027, 12, 1), 1) == date(2028, 1, 1) and step_of("month", date(2027, 1, 1), -1) == date(2026, 12, 1)
    assert step_of("week", date(2027, 5, 12), 1) == date(2027, 5, 19) and step_of("day", date(2027, 5, 12), -1) == date(2027, 5, 11)


def test_item_days_reads_events_and_dated_items_and_survives_garbage() -> None:
    assert item_days({"kind": "event", "start_local": "2027-05-03T23:00", "end_local": "2027-05-04T01:00"}) == [date(2027, 5, 3), date(2027, 5, 4)]
    assert item_days({"kind": "event", "start_local": "2027-05-03T09:00", "end_local": "2027-05-03T10:00"}) == [date(2027, 5, 3)]
    assert item_days({"kind": "task", "date_from": "2027-05-03", "date_to": "2027-05-05"}) == [date(2027, 5, 3), date(2027, 5, 4), date(2027, 5, 5)]
    assert item_days({"kind": "task"}) == [] and item_days({"kind": "event", "start_local": "garbage", "end_local": "x"}) == []


def test_the_page_shows_layers_modes_conflicts_and_moves_items(engine: Engine, qapp: QApplication, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    who = person(engine, "Istvan", ME.ref)
    pid = make_production(engine)
    sql_task(engine, pid, "Grade", start_date="2027-05-10", due_date="2027-05-14")
    event(engine, pid, "Kick-off", "2027-05-12T09:00", "2027-05-12T10:00", participants=[who])
    event(engine, pid, "Overlap", "2027-05-12T09:30", "2027-05-12T10:30", participants=[who])
    ok(engine, "backlot.calendar.shooting_day.create", {"production_id": pid, "shoot_date": "2027-05-13"}, ME)
    win = BacklotWindow(Backend(engine, ME), str(pid))
    win.resize(1200, 700)
    win.show()
    qapp.processEvents()
    page: CalendarPage = win.calendar
    page.canvas.anchor = date(2027, 5, 12)
    page.refresh()
    state = page.ui_state()
    assert state["mode"] == "month" and state["date_from"] == "2027-04-26" and state["failed_layers"] == []
    assert state["items"]["events"] == 2 and state["items"]["shooting_days"] == 1 and state["items"]["deadlines"] >= 1
    assert state["conflicts"] >= 1 and page.conflict_list.count() == state["conflicts"]
    for mode in ("week", "day", "timeline", "month"):
        page.mode.setCurrentIndex(page.mode.findData(mode))
        qapp.processEvents()
        assert page.ui_state()["mode"] == mode
        assert page.canvas.grab().save(str(tmp_path / f"{mode}.png"))
    layer_box(page, "events").setChecked(False)
    assert page.ui_state()["layers"]["events"] is False and "events" not in page.ui_state()["items"]
    layer_box(page, "events").setChecked(True)
    assert page.ui_state()["items"]["events"] == 2
    # a drag of a task moves its dates by the source command
    task = next(i for i in page.canvas.layers["deadlines"]["items"] if i["title"] == "Grade")
    page.canvas.moved.emit(task, 2, 0)
    moved = next(i for i in page.canvas.layers["deadlines"]["items"] if i["title"] == "Grade")
    assert moved["due_date"] == "2027-05-16" and moved["start_date"] == "2027-05-12"
    # a drag of an event asks about the conflicts first: refused → nothing is written; confirmed → it moves
    ev = next(i for i in page.canvas.layers["events"]["items"] if i["title"] == "Kick-off")
    asked: list[str] = []
    monkeypatch.setattr(QMessageBox, "question", say_no(asked))
    page.canvas.moved.emit(ev, 0, 15)
    assert len(asked) == 1 and "conflict" in asked[0]  # the same person is in two overlapping events: the move is asked about, and refused here
    still = next(i for i in page.canvas.layers["events"]["items"] if i["title"] == "Kick-off")
    assert still["start_local"].startswith("2027-05-12T09:00")
    monkeypatch.setattr(QMessageBox, "question", lambda *a, **k: QMessageBox.StandardButton.Yes)
    page.canvas.moved.emit(still, 1, 0)
    assert any(i["start_local"].startswith("2027-05-13T09") for i in page.canvas.layers["events"]["items"] if i["title"] == "Kick-off")
    # a shooting day moves too, and the navigation keeps the anchor
    day = page.canvas.layers["shooting_days"]["items"][0]
    page.canvas.moved.emit(day, 1, 0)
    assert page.canvas.layers["shooting_days"]["items"][0]["date_from"] == "2027-05-14"
    page.next_btn.click()
    assert page.canvas.anchor.month == 6
    page.today_btn.click()
    assert page.canvas.anchor == date.today()
    assert win.ui_state()["calendar"]["production_id"] == str(pid)
    win.close()


def test_a_click_on_an_item_opens_it_and_an_empty_day_starts_a_new_event(engine: Engine, qapp: QApplication, monkeypatch: pytest.MonkeyPatch) -> None:
    opened: list[str] = []
    monkeypatch.setattr(EventDialog, "exec", refuse(opened))
    person(engine, "Istvan", ME.ref)
    pid = make_production(engine)
    event(engine, pid, "Kick-off", "2027-05-12T09:00", "2027-05-12T10:00")
    page = CalendarPage(Backend(engine, ME))
    page.resize(1000, 600)
    page.canvas.anchor = date(2027, 5, 12)
    page.set_production(str(pid))
    page.show()
    qapp.processEvents()
    seen: list[object] = []
    page.canvas.activated.connect(seen.append)
    chip = next(rect for rect, it in page.canvas.hits if it["kind"] == "event")
    QTest.mouseDClick(page.canvas, Qt.MouseButton.LeftButton, Qt.KeyboardModifier.NoModifier, chip.center().toPoint())
    assert len(seen) == 1
    starts: list[object] = []
    page.canvas.empty_clicked.connect(starts.append)
    empty = next(rect for rect, d in page.canvas.day_rects if d == date(2027, 5, 20))
    QTest.mouseDClick(page.canvas, Qt.MouseButton.LeftButton, Qt.KeyboardModifier.NoModifier, (empty.bottomRight() - QPointF(3, 3)).toPoint())
    assert starts == [date(2027, 5, 20)] and opened == ["Kick-off", ""]  # the item opens filled in, the empty day opens a blank form
    assert page.canvas.grab().width() > 0


def test_a_page_without_a_production_is_empty_and_quiet(engine: Engine, qapp: QApplication) -> None:
    page = CalendarPage(Backend(engine, ME))
    page.set_production(None)
    state = page.ui_state()
    assert state["items"] == {} and state["conflicts"] == 0 and page.new_event.isEnabled()
    page.canvas.moved.emit({"kind": "task", "id": "x", "row_version": 1, "due_date": "2027-05-01"}, 1, 0)  # nothing happens, nothing raises
    assert page.ui_state()["production_id"] is None
