"""BacklotHub step 15 (G2-15, RP-5): the planning page, offscreen Qt over a migrated throw-away database."""

from __future__ import annotations

import os
from datetime import date, timedelta
from pathlib import Path

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")
pytest.importorskip("PySide6")

from PySide6.QtWidgets import QApplication, QScrollArea  # noqa: E402
from sqlalchemy import Engine  # noqa: E402

from cfa4_backlothub.ui.backend import Backend  # noqa: E402
from cfa4_backlothub.ui.planning import GanttView, LoadView, PlanningPage, day_x, visible_range  # noqa: E402
from cfa4_backlothub.ui.window import BacklotWindow  # noqa: E402
from backlot_helpers import ME, make_production, sql_task  # noqa: E402
from test_backlothub_planning import ok, resource  # noqa: E402
from test_backlothub_planning_load import person_of, task  # noqa: E402


@pytest.fixture(scope="module")
def qapp() -> QApplication:
    app = QApplication.instance()
    return app if isinstance(app, QApplication) else QApplication([])


def test_only_the_visible_rows_are_counted() -> None:
    assert list(visible_range(0, 100, 22, 26, 1000)) == [0, 1, 2, 3]
    assert list(visible_range(0, 100, 22, 26, 2)) == [0, 1]
    assert list(visible_range(5000, 5100, 22, 26, 10)) == []
    assert day_x(date(2027, 3, 3), date(2027, 3, 1), 24, 230) == 230 + 48


def test_the_planning_page_draws_the_gantt_and_the_load(engine: Engine, qapp: QApplication, tmp_path: Path) -> None:
    rid = resource(engine, "Anna")
    pid = make_production(engine)
    today = date.today()
    a = sql_task(engine, pid, "Layout", start_date=today, due_date=today + timedelta(days=2))
    b = sql_task(engine, pid, "Animation", start_date=today + timedelta(days=1), due_date=today + timedelta(days=5))
    ok(engine, "backlot.task.dependency.add", {"predecessor_id": str(a), "successor_id": str(b)})  # b starts too early: a violation
    task(engine, pid, 4000, today, today + timedelta(days=3), [person_of(engine, rid)])
    win = BacklotWindow(Backend(engine, ME), str(pid))
    win.resize(1100, 640)
    win.show()
    qapp.processEvents()
    page: PlanningPage = win.planning
    state = page.ui_state()
    assert state["gantt"]["tasks"] == 3 and state["gantt"]["dependencies"] == 1 and state["gantt"]["violations"] == 1
    assert state["load"]["resources"] == 1 and state["load"]["overloaded_resources"] == 1
    assert "1 dependency violations" in page.summary.text()
    win.tabs.setCurrentWidget(page)
    page.tabs.setCurrentIndex(0)
    qapp.processEvents()
    shot = tmp_path / "gantt.png"
    assert page.grab().save(str(shot)) and shot.stat().st_size > 2000
    page.tabs.setCurrentIndex(1)
    qapp.processEvents()
    assert page.grab().save(str(tmp_path / "load.png"))
    page.zoom.setCurrentIndex(2)  # month
    assert page.gantt.ui_state()["day_px"] == 3
    out = os.environ.get("CFA4_UI_SHOTS")
    if out:
        Path(out).mkdir(parents=True, exist_ok=True)
        page.tabs.setCurrentIndex(0)
        page.zoom.setCurrentIndex(0)
        qapp.processEvents()
        page.grab().save(str(Path(out) / "backlothub-planning-gantt.png"))
        page.tabs.setCurrentIndex(1)
        qapp.processEvents()
        page.grab().save(str(Path(out) / "backlothub-planning-load.png"))


def test_a_big_chart_draws_only_what_it_shows(qapp: QApplication) -> None:
    today = date.today()
    tasks = [{"task_id": str(i), "title": f"T{i}", "start": today.isoformat(), "due": (today + timedelta(days=3)).isoformat(), "status_category": "active", "critical": i % 7 == 0} for i in range(5000)]
    area = QScrollArea()  # as in the page: the chart is as tall as all its rows, the viewport shows a few
    view = GanttView()
    area.setWidget(view)
    area.resize(900, 500)
    area.show()
    view.set_data({"tasks": tasks, "dependencies": [], "violations": [], "non_working_days": [], "date_from": today.isoformat(), "date_to": (today + timedelta(days=30)).isoformat()})
    qapp.processEvents()
    area.grab()
    assert 0 < view.ui_state()["painted_rows"] < 40  # not 5000


def test_an_empty_page_is_safe(engine: Engine, qapp: QApplication) -> None:
    page = PlanningPage(Backend(engine, ME))
    page.set_production(None)
    pid = make_production(engine)
    page.set_production(str(pid))  # no dated tasks, no resources
    page.grab()
    assert page.ui_state()["gantt"]["tasks"] == 0 and LoadView().ui_state()["resources"] == 0
