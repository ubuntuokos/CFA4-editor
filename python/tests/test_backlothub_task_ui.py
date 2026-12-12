"""BacklotHub step 5 (G2-05), TM-7: the desktop app. Offscreen Qt over a migrated throw-away database."""

from __future__ import annotations

import os
import re
import uuid
from pathlib import Path

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")
pytest.importorskip("PySide6")

from PySide6.QtWidgets import QApplication, QPushButton, QWidget  # noqa: E402
from sqlalchemy import Engine  # noqa: E402

import cfa4_backlothub.ui as ui_pkg  # noqa: E402
from cfa4_backlothub import commands  # noqa: E402
from cfa4_backlothub.task import person as pe  # noqa: E402
from cfa4_backlothub.task import tasks as tk  # noqa: E402
from cfa4_backlothub.ui.backend import Backend, BackendError  # noqa: E402
from cfa4_backlothub.ui.layout import layers  # noqa: E402
from cfa4_backlothub.ui.window import BacklotWindow  # noqa: E402
from cfa4_qt import i18n  # noqa: E402
from backlot_helpers import ME, make_production  # noqa: E402

UI_DIR = Path(ui_pkg.__file__).parent


@pytest.fixture(scope="module")
def qapp() -> QApplication:
    app = QApplication.instance()
    return app if isinstance(app, QApplication) else QApplication([])


def test_layout_groups_states_by_distance_from_the_initial_state() -> None:
    flow = {"states": ["a", "b", "c", "lost"], "initial": "a",
            "transitions": [{"from": ["a"], "to": "b"}, {"from": ["b"], "to": "c"}, {"from": ["c"], "to": "a"}]}
    assert layers(flow) == [["a"], ["b"], ["c"], ["lost"]]
    assert layers({"states": [], "transitions": []}) == []


def test_every_text_of_the_app_has_a_hungarian_translation() -> None:
    plain, _ = i18n.parse_catalog((i18n.CATALOG_DIR / "hu.tsv").read_text(encoding="utf-8"))
    missing = []
    for path in UI_DIR.glob("*.py"):
        for m in re.finditer(r'\b(?:N_|tr|fmt)\(\s*"((?:[^"\\]|\\.)*)"', path.read_text(encoding="utf-8")):
            if m.group(1) not in plain:
                missing.append(m.group(1))
    assert missing == []


def test_the_app_command_is_registered_and_never_modifies_data() -> None:
    cmd = commands.COMMANDS["backlot.open"]
    assert cmd.modifies is False
    assert {p.name for p in cmd.params} == {"production_id", "task_id"}


def test_the_backend_raises_the_stable_code_and_a_sentence(engine: Engine) -> None:
    backend = Backend(engine, ME)
    with pytest.raises(BackendError) as err:
        backend.call("backlot.task.get", {"id": str(uuid.uuid4())})
    assert err.value.code == "TASK_NOT_FOUND"
    assert err.value.message()


def _walk(root: QWidget) -> list[QWidget]:
    return [root, *root.findChildren(QWidget)]


def test_the_window_lists_tasks_runs_a_step_and_every_control_has_an_automation_id(engine: Engine, qapp: QApplication) -> None:
    pid = make_production(engine)
    parent = tk.create_task(engine, pid, {"title": "Rig"}, ME)
    tk.create_task(engine, pid, {"title": "Skin", "parent_task_id": uuid.UUID(parent["id"])}, ME)
    anna = pe.create(engine, {"display_name": "Anna"}, ME)
    tk.assign(engine, uuid.UUID(parent["id"]), uuid.UUID(anna["id"]), "assignee", ME)

    win = BacklotWindow(Backend(engine, ME), str(pid))
    win.show()
    qapp.processEvents()
    assert set(win.ui_state()["tasks"]) >= {parent["id"]}
    top = win.tree.topLevelItem(0)
    assert top is not None and top.childCount() == 1  # the subtask hangs under its parent

    win.select(parent["id"])
    state = win.panel.ui_state()
    assert state["task_id"] == parent["id"] and state["status"] == "waiting"
    assert state["buttons"]["make_ready"] is True
    assert state["buttons"]["approve"] is False  # not in review
    assert win.panel.diagram.current_state() == "waiting"
    assert "waiting" in win.panel.diagram.state_boxes()

    win.panel._buttons["make_ready"].click()
    assert win.panel.ui_state()["status"] == "ready"
    assert win.panel.diagram.current_state() == "ready"

    win.panel._buttons["request_changes"].click()  # disabled: nothing happens, no crash
    assert win.panel.ui_state()["status"] == "ready"

    win.panel.title.setText("Rig v2")
    win.panel.save.click()
    assert win.panel.task is not None and win.panel.task["title"] == "Rig v2"

    for w in _walk(win):
        if isinstance(w, QPushButton) or w.objectName().startswith("backlot."):
            assert w.objectName().startswith("backlot."), type(w).__name__
    win.close()


def test_the_smoke_run_saves_a_picture(engine: Engine, info: str, tmp_path: Path, qapp: QApplication) -> None:
    from cfa4_backlothub.ui import app

    make_production(engine)
    out = tmp_path / "shot.png"
    code = app.main(["--conninfo", info.replace("user=postgres", "user=cfa4_test_app"), "--smoke", "--screenshot", str(out), "--lang", "hu"])
    assert code == 0 and out.stat().st_size > 1000
