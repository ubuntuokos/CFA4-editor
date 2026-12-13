"""BacklotHub step 7 (G2-07), SE-3: the search page of the desktop app. Offscreen Qt over a migrated throw-away database."""

from __future__ import annotations

import os
import uuid
from pathlib import Path
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")
pytest.importorskip("PySide6")

from PySide6.QtWidgets import QApplication  # noqa: E402
from sqlalchemy import Engine  # noqa: E402

from cfa4_backlothub.structure import entities as ent  # noqa: E402
from cfa4_backlothub.task import tasks as tk  # noqa: E402
from cfa4_backlothub.ui.backend import Backend  # noqa: E402
from cfa4_backlothub.ui.search import snippet_html  # noqa: E402
from cfa4_backlothub.ui.window import BacklotWindow  # noqa: E402
from backlot_helpers import ME, make_production  # noqa: E402


@pytest.fixture(scope="module")
def qapp() -> QApplication:
    app = QApplication.instance()
    return app if isinstance(app, QApplication) else QApplication([])


def _window(engine: Engine, qapp: QApplication) -> tuple[BacklotWindow, uuid.UUID, dict[str, Any]]:
    pid = make_production(engine, title="Vízesés")
    shot = ent.create_entity(engine, pid, {"type": "sequence", "code": "SQ010", "name": "Nyitójelenet", "description": "A vízesésnél játszódó nyitány"}, ME)
    comp = tk.create_task(engine, pid, {"title": "Kompozitálás", "entity_id": uuid.UUID(shot["id"])}, ME)
    tk.create_task(engine, pid, {"title": "Hangkeverés"}, ME)
    win = BacklotWindow(Backend(engine, ME), str(pid))
    win.show()
    qapp.processEvents()
    return win, pid, {"entity": shot, "task": comp}


def test_the_search_page_finds_with_typos_and_counts_per_type(engine: Engine, qapp: QApplication) -> None:
    win, _pid, made = _window(engine, qapp)
    page = win.search
    page.text.setText("kompzit")
    page.search()
    state = page.ui_state()
    assert [h["title"] for h in state["hits"]] == ["Kompozitálás"] and "Task: 1" in state["facets"] or "Feladat: 1" in state["facets"]
    page.scope.setCurrentIndex(page.scope.findData("entity"))
    page.text.setText("vizesesnel")
    page.search()
    hit = page.results.topLevelItem(0)
    assert hit is not None and page.ui_state()["hits"][0]["code"] == "SQ010"
    page.results.setCurrentItem(hit)
    assert "<b>" in page.snippet.text()  # the match is marked in the long text
    related = [page.related.item(i).text() for i in range(page.related.count())]
    assert any("Kompozitálás" in r for r in related)
    page.text.setText("nothingthere")
    page.search()
    assert page.results.topLevelItemCount() == 0 and page.note.text()
    win.close()
    assert made


def test_a_hit_opens_in_the_task_list_and_the_filters_are_task_only(engine: Engine, qapp: QApplication) -> None:
    win, _pid, made = _window(engine, qapp)
    page = win.search
    assert not page.filters["overdue"].isEnabled()
    page.scope.setCurrentIndex(page.scope.findData("task"))
    assert page.filters["overdue"].isEnabled()
    page.text.setText("hangkeveres")
    page.search()
    item = page.results.topLevelItem(0)
    assert item is not None
    page._activate(item)
    assert win.tabs.currentWidget() is win.tasks_page
    assert win.current_id() is not None
    page.scope.setCurrentIndex(page.scope.findData("entity"))
    page.text.setText("SQ010")
    page.search()
    page._activate(page.results.topLevelItem(0))
    assert win.drill_filter == {"under_entity_id": made["entity"]["id"]}
    win.close()


def test_saved_searches_are_listed_applied_and_deleted(engine: Engine, qapp: QApplication) -> None:
    win, _pid, _made = _window(engine, qapp)
    page = win.search
    page.scope.setCurrentIndex(page.scope.findData("task"))
    page.filters["open"].setChecked(True)
    page.text.setText("kompozit")
    assert page.save_current("Nyitott kompozit") is not None
    assert page.saved.count() == 2
    page.text.setText("")
    page.filters["open"].setChecked(False)
    page.saved.setCurrentIndex(1)
    page._run_saved()
    assert page.text.text() == "kompozit" and page.filters["open"].isChecked()
    assert [h["title"] for h in page.ui_state()["hits"]] == ["Kompozitálás"]
    page.delete_saved()
    assert page.saved.count() == 1
    win.close()


def test_the_shortcut_target_and_the_picture(engine: Engine, qapp: QApplication, tmp_path: Path) -> None:
    win, _pid, _made = _window(engine, qapp)
    win._focus_search()
    assert win.tabs.currentWidget() is win.search
    win.search.text.setText("vízesés")
    win.search.search()
    out = tmp_path / "search.png"
    assert win.grab().save(str(out)) and out.stat().st_size > 1000
    win.close()


def test_stored_text_never_becomes_markup() -> None:
    assert snippet_html("a <script>x</script> [[match]]") == "a &lt;script&gt;x&lt;/script&gt; <b>match</b>"
