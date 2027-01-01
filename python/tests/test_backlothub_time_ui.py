"""BacklotHub step 16 (G2-16, TT-4): the time page, offscreen Qt over a migrated throw-away database."""

from __future__ import annotations

import os
from datetime import date, timedelta
from pathlib import Path

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")
pytest.importorskip("PySide6")

from PySide6.QtWidgets import QApplication  # noqa: E402
from sqlalchemy import Engine, text  # noqa: E402

from backlot_helpers import ME, make_production  # noqa: E402
from cfa4_backlothub.ui.backend import Backend  # noqa: E402
from cfa4_backlothub.ui.timetrack import TimePage, clock, monday_of  # noqa: E402
from cfa4_backlothub.ui.window import BacklotWindow  # noqa: E402
from test_backlothub_planning import ok, person  # noqa: E402


@pytest.fixture(scope="module")
def qapp() -> QApplication:
    app = QApplication.instance()
    return app if isinstance(app, QApplication) else QApplication([])


def test_the_clock_and_the_week_helpers() -> None:
    assert clock(0) == "0:00:00" and clock(3661) == "1:01:01" and clock(-5) == "0:00:00" and clock(36000) == "10:00:00"
    assert monday_of(date(2027, 3, 3)) == date(2027, 3, 1) and monday_of(date(2027, 3, 7)) == date(2027, 3, 1)


def test_the_time_page_starts_stops_adds_and_submits(engine: Engine, qapp: QApplication, tmp_path: Path) -> None:
    person(engine, "Istvan", ME.ref)
    pid = make_production(engine)
    win = BacklotWindow(Backend(engine, ME), str(pid))
    win.resize(1100, 640)
    win.show()
    qapp.processEvents()
    page: TimePage = win.time
    state = page.ui_state()
    assert state["running"] is False and page.stop_btn.isEnabled() is False and page.start_btn.isEnabled() is True and state["entries"] == 0
    meeting_id = next(c["id"] for c in ok(engine, "backlot.time_category.list", {"production_id": str(pid)}, ME) if c["code"] == "meeting")
    assert page.category.count() >= 6 and page.category.findData(meeting_id) >= 0
    page.category.setCurrentIndex(page.category.findData(meeting_id))
    page.start_btn.click()
    qapp.processEvents()
    assert page.ui_state()["running"] is True and page.stop_btn.isEnabled() and not page.start_btn.isEnabled()
    assert ok(engine, "backlot.time.timer.get", None, ME) is not None
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.time_timer SET started_at = clock_timestamp() - interval '25 minutes'"))
    page.refresh()  # as after a restart: the database knows the running time
    assert page.ui_state()["running_seconds"] >= 25 * 60 and "0:25" in page.running.text()
    page.stop_btn.click()
    qapp.processEvents()
    state = page.ui_state()
    assert state["running"] is False and 1 <= state["entries"] <= 2 and 0 < state["week_minutes"] <= 25  # across midnight the timer is cut in two
    page.day.setDate(page.day.date().addDays(0))
    page.minutes.setValue(35)
    page.add_btn.click()
    qapp.processEvents()
    assert page.ui_state()["entries"] >= 2 and page.ui_state()["week_minutes"] >= 35
    assert page.report.rowCount() >= 1 and "60" in page.report_total.text()  # the report window is eight weeks: a cut across a week still adds up to 60
    assert page.submit_btn.isEnabled()
    shot = tmp_path / "time.png"
    win.tabs.setCurrentWidget(page)
    qapp.processEvents()
    assert win.grab().save(str(shot)) and shot.stat().st_size > 1000
    page.submit_btn.click()
    qapp.processEvents()
    state = page.ui_state()
    assert state["status"] == "submitted" and page.submit_btn.isEnabled() is False
    page.prev_btn.click()
    qapp.processEvents()
    assert page.ui_state()["entries"] == 0 and page.week == monday_of(date.today()) - timedelta(days=7)
    page.next_btn.click()
    assert win.ui_state()["time"]["status"] == "submitted"
    win.close()


def test_a_page_without_a_production_is_empty_and_quiet(engine: Engine, qapp: QApplication) -> None:
    page = TimePage(Backend(engine, ME))
    page.set_production(None)
    assert page.ui_state()["entries"] == 0 and page.start_btn.isEnabled() is False
