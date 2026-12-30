"""Agent Surfaces panel (CFA4-AG-UI-INTEGRATION-001 F2): a recorded surface drawn with native Qt 6
widgets, keyboard reach, screen-reader names, local edits, hostile text, both themes and the real
engine, without any AI."""

from __future__ import annotations

import json
import os
import time
from pathlib import Path
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
QtCore = pytest.importorskip("PySide6.QtCore")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")

from cfa4_qt import theme  # noqa: E402
from cfa4_qt.agent_surface_view import SurfaceView, pointer_get, pointer_set  # noqa: E402
from cfa4_qt.engine import EngineClient, locate_engine  # noqa: E402
from cfa4_qt.panels.agent_surfaces import AgentSurfacesPanel  # noqa: E402

SAMPLE = Path(__file__).resolve().parents[2] / "crates/engine/src/agent_ui_samples/gallery.json"


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def snapshot() -> dict[str, Any]:
    """What ``agentUi.get`` answers for the recorded sample (the deferred Image as its error card)."""
    body = json.loads(SAMPLE.read_text(encoding="utf-8"))[0]["createSurface"]
    components = []
    for c in body["components"]:
        if c["component"] == "Image":
            components.append({"id": c["id"], "error": "Image is not supported yet"})
        else:
            components.append({"id": c["id"], "component": c["component"], "properties": {k: v for k, v in c.items() if k != "component"}})
    return {"surfaceId": body["surfaceId"], "version": 1, "components": components, "data": body["dataModel"], "warnings": []}


def test_pointers_write_only_what_exists() -> None:
    data: dict[str, Any] = {"a": [{"b~/": 1}]}
    assert pointer_get(data, "/a/0/b~0~1") == 1
    pointer_set(data, "/a/0/b~0~1", 2)
    pointer_set(data, "/missing/x", 3)
    pointer_set(data, "/a/9", 3)
    assert data == {"a": [{"b~/": 2}]}


def test_every_input_has_a_name_and_the_keyboard_reaches_it(app: Any) -> None:
    view = SurfaceView(snapshot())
    view.show()
    inputs = [w for cls in (QtWidgets.QLineEdit, QtWidgets.QPlainTextEdit, QtWidgets.QAbstractButton, QtWidgets.QSlider, QtWidgets.QDateEdit)
              for w in view.findChildren(cls) if w.isVisibleTo(view) and not w.objectName().startswith("qt_")]
    assert inputs
    for widget in inputs:
        if isinstance(widget, QtWidgets.QLineEdit) and isinstance(widget.parent(), QtWidgets.QDateEdit):
            continue  # the date editor's own line edit
        assert widget.accessibleName() or (isinstance(widget, QtWidgets.QAbstractButton) and widget.text()), widget
        assert widget.focusPolicy() & QtCore.Qt.FocusPolicy.TabFocus, widget
    area = view.findChild(QtWidgets.QPlainTextEdit)
    assert area is not None and area.tabChangesFocus()


def test_local_edits_stay_and_bound_texts_follow(app: Any) -> None:
    view = SurfaceView(snapshot())
    assert view.data is not None
    name = next(w for w in view.findChildren(QtWidgets.QLineEdit) if w.accessibleName() == "Name")
    assert name.text() == "Scene 12"
    name.textEdited.emit("Scene 13")
    slider = view.findChild(QtWidgets.QSlider)
    assert slider is not None and slider.value() == 60
    slider.setValue(75)
    archive = next(b for b in view.findChildren(QtWidgets.QRadioButton) if b.text() == "Archive")
    archive.click()
    box = view.findChild(QtWidgets.QCheckBox)
    assert box is not None
    box.click()
    assert (view.data["name"], view.data["quality"], view.data["preset"], view.data["burnIn"]) == ("Scene 13", 75, ["archive"], True)


def test_a_button_says_that_actions_are_not_connected(app: Any) -> None:
    view = SurfaceView(snapshot())
    notices: list[str] = []
    view.notice.connect(notices.append)
    apply = next(b for b in view.findChildren(QtWidgets.QPushButton) if b.text() == "Apply")
    apply.click()
    assert notices == ["Actions are not connected yet."]
    assert not apply.autoDefault(), "Enter must not press a generated button"


def test_the_modal_opens_on_the_users_click_and_is_marked(app: Any) -> None:
    view = SurfaceView(snapshot())
    view.show()
    next(b for b in view.findChildren(QtWidgets.QPushButton) if b.text() == "Details").click()
    dialog = view.findChild(QtWidgets.QDialog, "agentUi.modal")
    assert dialog is not None and dialog.windowTitle() == "Made by AI"
    dialog.reject()
    app.sendPostedEvents(None, QtCore.QEvent.Type.DeferredDelete)
    box = view.findChild(QtWidgets.QCheckBox)
    assert box is not None
    box.click()  # the closed dialog's bindings are gone


def test_agent_text_is_never_rich_text_and_hostile_snapshots_do_not_raise(app: Any) -> None:
    hostile = {"surfaceId": "<img src=x>", "version": 1, "data": {"a": [1] * 50}, "components": [
        {"id": "root", "component": "Column", "properties": {"children": ["t", "b", "gone", "loop", "bad", "c"]}},
        {"id": "t", "component": "Text", "properties": {"text": "<img src='file:///etc/passwd'>"}},
        {"id": "b", "component": "Button", "properties": {"child": "t", "action": {"event": {"name": "x"}}}},
        {"id": "loop", "component": "List", "properties": {"children": {"componentId": "loop", "path": "/a"}}},
        {"id": "bad", "component": "Slider", "properties": {"max": "nonsense", "value": {"@call": "x"}}},
        {"id": "c", "component": "../../etc", "properties": {}},
        "junk",
    ]}
    view = SurfaceView(hostile)
    for label in view.findChildren(QtWidgets.QLabel):
        assert label.textFormat() == QtCore.Qt.TextFormat.PlainText


def test_placeholder_for_a_component_that_has_not_arrived(app: Any) -> None:
    view = SurfaceView({"surfaceId": "s", "components": [{"id": "root", "component": "Card", "properties": {"child": "later"}}], "data": {}})
    assert any(label.text() == "Waiting for content…" for label in view.findChildren(QtWidgets.QLabel))


@pytest.mark.parametrize("name", ["darkest", "light"])
def test_both_themes_draw_the_sample(app: Any, name: str) -> None:
    before = app.palette()
    try:
        theme.apply(theme.tokens_from_prefs({"theme": name}), app)
        view = SurfaceView(snapshot())
        view.resize(480, 900)
        view.show()
        app.processEvents()
        image = view.grab().toImage()
        assert image.width() and image.height()
    finally:
        app.setPalette(before)
        app.setStyleSheet("")


def wait_until(app: Any, predicate: Any, timeout: float = 15.0) -> bool:
    end = time.monotonic() + timeout
    while not predicate():
        if time.monotonic() > end:
            return False
        app.processEvents(QtCore.QEventLoop.ProcessEventsFlag.AllEvents, 20)
    return True


REAL = locate_engine()


@pytest.mark.skipif(REAL is None, reason="Rust engine not built (cargo build -p cfa4-cli)")
def test_the_recorded_sample_through_the_real_engine(app: Any, tmp_path: Path) -> None:
    assert REAL is not None
    engine = EngineClient(REAL, ["--demo", "--data-dir", str(tmp_path / "data")])
    panel = AgentSurfacesPanel(engine)
    events: list[str] = []

    def on_event(event: dict[str, Any]) -> None:
        events.append(str(event.get("event")))
        if event.get("event") == "agentUiChanged":
            panel.on_changed()

    engine.engine_event.connect(on_event)
    ready: list[Any] = []
    engine.started.connect(ready.append)
    engine.start()
    try:
        assert wait_until(app, lambda: bool(ready))
        panel.resize(520, 900)
        panel.show()
        panel.watch(True)
        panel.sample.click()
        assert wait_until(app, lambda: "sample.gallery" in panel.frames)
        assert "agentUiChanged" in events
        frame = panel.frames["sample.gallery"]
        assert any(label.text() == "Made by AI" for label in frame.findChildren(QtWidgets.QLabel))
        assert any("Image is not supported yet" in label.text() for label in frame.findChildren(QtWidgets.QLabel))
        assert not panel.notice.text()
        close = frame.findChild(QtWidgets.QPushButton, "agentSurfaces.close")
        assert close is not None
        close.click()
        assert wait_until(app, lambda: not panel.frames)
    finally:
        engine.stop(timeout=5.0)
