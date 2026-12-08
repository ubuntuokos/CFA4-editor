"""Qt6 side of MG9 (CFA4-CONTROL-SURFACE-GESTURE-001, plan ``CFA4-CONTROL-SURFACE-GESTURE-001-MG9-TERV.md``).

F1: the HUD shows the engine's two new errors ("Nothing to jump to under the pointer", "No effect
under the pointer", [DÖNTÉS 11, t159u]) in the user's language.

F2: on the Timeline a stroke started over a caption block sends a ``caption`` target and one over a
transition's band a ``transition`` target ([DÖNTÉS 3, t159u]). The order is the panel's own: the
caption rows are their own area; on a track a track key, then a clip's Volume key, then a transition,
then the clip ([DÖNTÉS 10, t159u]); the clip's name strip stays the clip. A title and an audio clip
stay ``timelineClip`` targets ([DÖNTÉS 2, t159u]). Only ids go to the engine, which finds the times
(GDR-24; ``gesture_ui::mg9_tests``). The left button stays with the panel.

F3: over the Effects tree an effect or a transition row sends an ``effect`` target with the catalog
id its double-click applies; a preset, a Lumetri preset, a folder and empty space send none
([DÖNTÉS 6, t159u]). The tree's viewport is named by the tree, so the stroke is in the Effects
context (P-MG9-3). Double-click and drag stay the panel's own.
"""

from __future__ import annotations

import os
from pathlib import Path
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtCore, QtGui, QtWidgets
else:
    QtCore = pytest.importorskip("PySide6.QtCore", exc_type=ImportError)
    QtGui = pytest.importorskip("PySide6.QtGui", exc_type=ImportError)
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.engine import EngineClient  # noqa: E402
from cfa4_qt.gesture_hud import HUD_ERRORS, GestureLayer, _lines, _widget_name, target_at  # noqa: E402
from cfa4_qt.i18n import TR, Translator  # noqa: E402
from cfa4_qt.main_window import MainWindow  # noqa: E402
from cfa4_qt.panels.effects import ROLE_ID, ROLE_KIND, EffectsPanel  # noqa: E402

from test_qt_gui import REAL, wait_until  # noqa: E402

NOTHING_TO_JUMP = "Nothing to jump to under the pointer"
NO_EFFECT = "No effect under the pointer"

PRESS = QtCore.QEvent.Type.MouseButtonPress
RELEASE = QtCore.QEvent.Type.MouseButtonRelease
LEFT = QtCore.Qt.MouseButton.LeftButton
SIDE = QtCore.Qt.MouseButton.BackButton
NONE = QtCore.Qt.MouseButton.NoButton


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def test_the_new_hud_errors_are_shown_in_the_users_language() -> None:
    assert NOTHING_TO_JUMP in HUD_ERRORS and NO_EFFECT in HUD_ERRORS
    assert _lines({"error": NOTHING_TO_JUMP}) == [NOTHING_TO_JUMP]
    TR.set_language("hu")
    try:
        assert _lines({"error": NOTHING_TO_JUMP}) == ["Nincs hova ugrani a mutató alatt"]
        assert _lines({"error": NO_EFFECT}) == ["Nincs effekt a mutató alatt"]
    finally:
        TR.set_language("en")
    # every full catalogue has both rows (R1.10, R5.8); en-gb / en-au spell them the same
    for code in ("de", "fr", "ja", "ru", "uk", "zh-cn", "zh-hant", "te", "ka"):
        tr = Translator(code)
        assert tr.has(NOTHING_TO_JUMP) and tr.has(NO_EFFECT), code


class _Engine:
    """Answers every gesture command with an armed state; records what the layer sent."""

    def __init__(self) -> None:
        self.sent: list[tuple[str, dict[str, Any]]] = []

    def execute(
        self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None
    ) -> int:
        self.sent.append((command, params or {}))
        if on_reply is not None:
            on_reply({"armed": True, "hudFrame": {"show": False}}, None)
        return 0

    def presses(self) -> list[dict[str, Any]]:
        return [p for c, p in self.sent if c == "surface.gesture.sample" and p.get("op") == "press"]


def _mouse(
    widget: QtWidgets.QWidget, kind: Any, at: QtCore.QPoint, button: Any, buttons: Any, stamp: int
) -> QtGui.QMouseEvent:
    event = QtGui.QMouseEvent(
        kind,
        QtCore.QPointF(at),
        QtCore.QPointF(widget.mapToGlobal(at)),
        button,
        buttons,
        QtCore.Qt.KeyboardModifier.NoModifier,
    )
    event.setTimestamp(stamp)
    return event


def _close(window: QtWidgets.QWidget) -> None:
    window.close()
    window.deleteLater()
    QtCore.QCoreApplication.sendPostedEvents(None, QtCore.QEvent.Type.DeferredDelete)


class _Canvas(QtWidgets.QWidget):
    """Stands in for the Timeline canvas: its hit tests give what the test sets, in the shapes of
    python/cfa4_qt/panels/timeline.py."""

    def __init__(self, parent: QtWidgets.QWidget) -> None:
        super().__init__(parent)
        self.setObjectName("timeline.canvas")
        self.caption: Any = None
        self.lane_key: Any = None
        self.volume_key: Any = None
        self.transition: Any = None
        self.clip: Any = None

    def caption_at(self, _pos: QtCore.QPoint) -> Any:
        return self.caption

    def lane_key_at(self, _pos: QtCore.QPoint) -> Any:
        return self.lane_key

    def volume_key_at(self, _pos: QtCore.QPoint) -> Any:
        return self.volume_key

    def transition_hit(self, _pos: QtCore.QPoint) -> Any:
        return self.transition

    def hit(self, _pos: QtCore.QPoint) -> Any:
        return (None, self.clip, "")


class _Row:
    short = "V1"


def test_the_timeline_order_is_track_key_volume_key_transition_clip(app: Any) -> None:
    window = QtWidgets.QWidget()
    canvas = _Canvas(window)
    at = canvas.mapToGlobal(QtCore.QPoint(1, 1))
    clip = {"clip": 12, "start": 0}
    canvas.clip = clip
    assert target_at(canvas, at) == {"kind": "timelineClip", "clip": 12}
    canvas.transition = (_Row(), {"id": 5, "start": 0, "duration": 10}, "")
    assert target_at(canvas, at) == {"kind": "transition", "transition": 5}
    # the edge zones are the same transition
    canvas.transition = (_Row(), {"id": 5, "start": 0, "duration": 10}, "in")
    assert target_at(canvas, at) == {"kind": "transition", "transition": 5}
    canvas.volume_key = (_Row(), clip, QtCore.QRectF(), 0, 4000)
    assert target_at(canvas, at) == {
        "kind": "keyframe",
        "clip": 12,
        "effect": "volume",
        "param": "level",
        "mediaTime": 4000,
    }
    canvas.lane_key = (_Row(), {"key": "opacity"}, 9000, QtCore.QPointF())
    assert target_at(canvas, at) == {"kind": "trackKeyframe", "strip": "V1", "lane": "opacity", "time": 9000}
    canvas.lane_key = canvas.volume_key = None
    # a transition with an unusable id names nothing rather than the clip under it
    for bad in ({"id": -1}, {"id": "5"}, {"id": True}, {"id": None}, {}):
        canvas.transition = (_Row(), bad, "")
        assert target_at(canvas, at) is None, bad
    canvas.transition = None
    assert target_at(canvas, at) == {"kind": "timelineClip", "clip": 12}
    _close(window)


def test_a_caption_block_is_a_caption_target(app: Any) -> None:
    window = QtWidgets.QWidget()
    canvas = _Canvas(window)
    at = canvas.mapToGlobal(QtCore.QPoint(1, 1))
    track = {"id": 1, "captions": []}
    canvas.caption = (0, track, {"id": 40, "start": 0, "end": 10, "text": "Hi"}, "move")
    assert target_at(canvas, at) == {"kind": "caption", "caption": 40}
    # the trim zones are the same caption
    canvas.caption = (0, track, {"id": 40, "start": 0, "end": 10, "text": "Hi"}, "in")
    assert target_at(canvas, at) == {"kind": "caption", "caption": 40}
    for bad in ({"id": -2}, {"id": "40"}, {"id": 1.5}, {}):
        canvas.caption = (0, track, bad, "move")
        assert target_at(canvas, at) is None, bad
    # the caption rows are not the tracks: nothing under the pointer there is no target
    canvas.caption = None
    assert target_at(canvas, at) is None
    _close(window)


def test_the_left_button_stays_with_the_timeline(app: Any) -> None:
    """The extra-button layer leaves the left button alone over a transition or a caption."""
    host = QtWidgets.QMainWindow()
    canvas = _Canvas(host)
    host.setCentralWidget(canvas)
    host.resize(600, 300)
    host.show()
    engine = _Engine()
    layer = GestureLayer(host, engine)
    try:
        canvas.transition = (_Row(), {"id": 5}, "")
        at = QtCore.QPoint(20, 20)
        assert layer.eventFilter(canvas, _mouse(canvas, PRESS, at, LEFT, LEFT, 10)) is False
        layer.eventFilter(canvas, _mouse(canvas, RELEASE, at, LEFT, NONE, 11))
        assert all("target" not in p for p in engine.presses())
        # the extra button over the same spot names the transition
        layer.eventFilter(canvas, _mouse(canvas, PRESS, at, SIDE, SIDE, 20))
        layer.eventFilter(canvas, _mouse(canvas, RELEASE, at, SIDE, NONE, 21))
        assert engine.presses()[-1].get("target") == {"kind": "transition", "transition": 5}
    finally:
        layer.deleteLater()
        _close(host)


@pytest.mark.skipif(REAL is None, reason="Rust engine not built (cargo build -p cfa4-cli)")
def test_real_engine_transition_caption_and_audio_clip(app: Any, tmp_path: Path) -> None:
    """With the real engine's demo project: a transition, a caption and an audio clip, found
    by the Timeline's own hit tests, give the targets the engine resolves (gesture_ui::mg9_tests);
    the left button keeps the panel's own transition and caption presses."""
    assert REAL is not None
    settings = QtCore.QSettings(str(tmp_path / "s.ini"), QtCore.QSettings.Format.IniFormat)
    engine = EngineClient(REAL, ["--demo", "--data-dir", str(tmp_path / "data")])
    window = MainWindow(engine, settings)
    window.resize(1600, 1000)
    window.show()
    engine.start()
    canvas = window.timeline.canvas
    emitted: list[tuple[str, dict[str, Any]]] = []
    canvas.command.connect(lambda c, p: emitted.append((c, dict(p))))

    def row(short: str) -> Any:
        return next(r for r in canvas.rows if r.short == short)

    try:
        assert wait_until(app, lambda: window.sequence is not None and len(window.registry.commands) > 100, 60_000)
        canvas.setMinimumHeight(640)
        first = row("V1").track["items"][0]
        engine.execute("sequence.applyVideoTransition", {"clip": first["clip"], "edge": "out", "frames": 48})
        engine.execute("captions.add", {"text": "MG9", "seconds": 1.0, "durationSeconds": 4.0})

        def transition() -> Any:
            xs = row("V1").track.get("transitions") or []
            return next((x for x in xs if x.get("start") is not None and int(x["start"]) < int(first["end"]) + 1), None)

        def caption() -> Any:
            tracks = canvas.caption_tracks()
            return (tracks[0].get("captions") or [None])[0] if tracks else None

        assert wait_until(app, lambda: transition() is not None and caption() is not None, 10_000)
        canvas.zoom_to_fit()
        wait_until(app, lambda: False, 300)
        x = transition()
        r = canvas.transition_rect(row("V1"), x)
        middle = QtCore.QPoint(round(r.center().x()), round(r.center().y()))
        assert canvas.transition_hit(middle) is not None
        assert target_at(canvas, canvas.mapToGlobal(middle)) == {"kind": "transition", "transition": x["id"]}
        # the clip's name strip above the band is still the clip
        strip = QtCore.QPoint(round(r.center().x()), row("V1").top + 6)
        found = canvas.hit(strip)[1]
        assert found is not None
        assert target_at(canvas, canvas.mapToGlobal(strip)) == {"kind": "timelineClip", "clip": found["clip"]}
        # a caption block
        c = caption()
        block = canvas.caption_block_rect(0, c)
        on_caption = QtCore.QPoint(round(block.center().x()), round(block.center().y()))
        assert target_at(canvas, canvas.mapToGlobal(on_caption)) == {"kind": "caption", "caption": c["id"]}
        # a locked and a disabled caption track: the panel still hits the block, so it is still the target
        track_id = canvas.caption_tracks()[0]["id"]
        engine.execute("captions.setTrack", {"track": track_id, "locked": True, "enabled": False})
        assert wait_until(app, lambda: canvas.caption_tracks()[0].get("locked") is True, 10_000)
        assert canvas.caption_tracks()[0].get("enabled") is False
        assert target_at(canvas, canvas.mapToGlobal(on_caption)) == {"kind": "caption", "caption": c["id"]}
        engine.execute("captions.setTrack", {"track": track_id, "locked": False, "enabled": True})
        assert wait_until(app, lambda: canvas.caption_tracks()[0].get("locked") is False, 10_000)
        # an audio clip stays a clip (a title is a clip too: gesture_ui::mg9_tests)
        audio = row("A1").track["items"][0]
        ar = canvas.clip_rect(row("A1"), audio)
        on_audio = QtCore.QPoint(int(ar.left() + ar.width() * 0.5), int(ar.top() + 4))
        assert target_at(canvas, canvas.mapToGlobal(on_audio)) == {"kind": "timelineClip", "clip": audio["clip"]}
        # the left button: the panel selects the transition and the caption, as before
        QtTest = pytest.importorskip("PySide6.QtTest", exc_type=ImportError)
        QtTest.QTest.mouseClick(canvas, LEFT, QtCore.Qt.KeyboardModifier.NoModifier, middle)
        wait_until(app, lambda: False, 600)  # past the double-click interval
        # the new caption is already selected; Ctrl+click is the panel's own "add" press
        QtTest.QTest.mouseClick(canvas, LEFT, QtCore.Qt.KeyboardModifier.ControlModifier, on_caption)
        app.processEvents()
        assert ("timeline.select", {"transitions": [x["id"]], "toggle": False}) in emitted, emitted
        assert ("captions.select", {"captions": [c["id"]], "add": True}) in emitted, emitted
        assert not [cmd for cmd, _p in emitted if cmd.startswith("surface.gesture")]
    finally:
        window._quit_confirmed = True
        window.close()
        engine.stop()


# ----- F3: the Effects tree -----

EFFECTS = [
    {"id": "gaussian_blur", "name": "Gaussian Blur", "kind": "Video Effect", "path": "Video Effects/Blur & Sharpen"},
    {
        "id": "cross_dissolve",
        "name": "Cross Dissolve",
        "kind": "Video Transition",
        "path": "Video Transitions/Dissolve",
    },
    {"id": "volume", "name": "Volume", "kind": "Audio Effect", "path": "Audio Effects"},
]


def _effects_panel() -> EffectsPanel:
    panel = EffectsPanel()
    panel.resize(400, 700)
    panel.presets = [{"name": "My Preset", "builtin": False}]
    panel.lumetri = {"folders": ["Film"], "presets": [{"name": "Warm", "folder": "Film"}]}
    panel.set_effects(EFFECTS)
    panel.tree.expandAll()
    panel.show()
    return panel


def _rows(tree: QtWidgets.QTreeWidget) -> dict[str, QtWidgets.QTreeWidgetItem]:
    out: dict[str, QtWidgets.QTreeWidgetItem] = {}
    it = QtWidgets.QTreeWidgetItemIterator(tree)
    while it.value() is not None:
        item = it.value()
        out[str(item.data(0, ROLE_ID))] = item
        it += 1
    return out


def _on(tree: QtWidgets.QTreeWidget, item: QtWidgets.QTreeWidgetItem) -> QtCore.QPoint:
    tree.scrollToItem(item)
    return tree.visualItemRect(item).center()


def test_an_effects_tree_row_is_an_effect_target(app: Any) -> None:
    panel = _effects_panel()
    tree = panel.tree
    view = tree.viewport()
    try:
        rows = _rows(tree)
        kinds = {
            key: rows[key].data(0, ROLE_KIND)
            for key in ("gaussian_blur", "cross_dissolve", "preset:My Preset", "lumetri:Warm")
        }
        assert kinds == {
            "gaussian_blur": "effect",
            "cross_dissolve": "transition",
            "preset:My Preset": "preset",
            "lumetri:Warm": "lumetri",
        }
        for key in ("gaussian_blur", "cross_dissolve", "volume"):
            at = view.mapToGlobal(_on(tree, rows[key]))
            assert target_at(view, at) == {"kind": "effect", "effect": key}, key
            # the tree itself and a child of the viewport name the same row
            assert target_at(tree, at) == {"kind": "effect", "effect": key}, key
        # a preset, a Lumetri preset and a folder are no target: their commands are not bindable
        folders = [k for k, item in rows.items() if item.data(0, ROLE_KIND) == "folder"]
        assert folders
        for key in ["preset:My Preset", "lumetri:Warm", *folders]:
            assert target_at(view, view.mapToGlobal(_on(tree, rows[key]))) is None, key
        # empty space under the last row
        assert target_at(view, view.mapToGlobal(QtCore.QPoint(5, view.height() - 2))) is None
        # a row whose id the engine would refuse names nothing (the engine never sees it)
        item = rows["gaussian_blur"]
        at = view.mapToGlobal(_on(tree, item))
        for bad in ("", "a b", "x" * 65, "blur;rm", 7, None):
            item.setData(0, ROLE_ID, bad)
            assert target_at(view, at) is None, bad
        item.setData(0, ROLE_ID, "gaussian_blur")
        # the Effect Controls panel and the rest are as before
        assert target_at(panel.search, panel.search.mapToGlobal(QtCore.QPoint(2, 2))) is None
    finally:
        _close(panel)


def test_the_effects_tree_is_the_effects_context(app: Any) -> None:
    """The tree's viewport and its scroll bar are named by the tree, so the engine resolves the
    Effects context (gesture_ui.rs module_of: ``effects.*``); the search field stays itself."""
    panel = _effects_panel()
    try:
        assert panel.tree.viewport().objectName() == "qt_scrollarea_viewport"
        assert _widget_name(panel.tree.viewport()) == "effects.tree"
        assert _widget_name(panel.tree) == "effects.tree"
        assert _widget_name(panel.search) == "effects.search"
        assert _widget_name(panel) == "panel.Effects"
    finally:
        _close(panel)


def test_the_effects_tree_keeps_its_left_button(app: Any) -> None:
    """The extra button over a row sends the effect target; the left button, its double-click
    (effects.apply) and a drag stay the panel's own."""
    host = QtWidgets.QMainWindow()
    panel = _effects_panel()
    host.setCentralWidget(panel)
    host.resize(500, 700)
    host.show()
    panel.tree.expandAll()
    engine = _Engine()
    layer = GestureLayer(host, engine)
    emitted: list[tuple[str, dict[str, Any]]] = []
    panel.command.connect(lambda c, p: emitted.append((c, dict(p))))
    view = panel.tree.viewport()
    try:
        rows = _rows(panel.tree)
        at = _on(panel.tree, rows["gaussian_blur"])
        assert layer.eventFilter(view, _mouse(view, PRESS, at, LEFT, LEFT, 10)) is False
        assert layer.eventFilter(view, _mouse(view, RELEASE, at, LEFT, NONE, 11)) is False
        dbl = _mouse(view, QtCore.QEvent.Type.MouseButtonDblClick, at, LEFT, LEFT, 12)
        assert layer.eventFilter(view, dbl) is False
        assert all("target" not in p for p in engine.presses())
        layer.eventFilter(view, _mouse(view, PRESS, at, SIDE, SIDE, 20))
        layer.eventFilter(view, _mouse(view, RELEASE, at, SIDE, NONE, 21))
        press = engine.presses()[-1]
        assert press.get("target") == {"kind": "effect", "effect": "gaussian_blur"}
        assert press.get("widget") == "effects.tree"
        # over a preset the extra button sends no target
        layer.eventFilter(view, _mouse(view, PRESS, _on(panel.tree, rows["preset:My Preset"]), SIDE, SIDE, 30))
        layer.eventFilter(view, _mouse(view, RELEASE, _on(panel.tree, rows["preset:My Preset"]), SIDE, NONE, 31))
        assert "target" not in engine.presses()[-1]
        # the panel's double-click still applies the row (effects.apply), as before MG9
        # (sent through the application, so every installed filter sees it; QTest.mouseDClick
        # gives an item view no press before the double-click)
        at = _on(panel.tree, rows["cross_dissolve"])
        double = QtCore.QEvent.Type.MouseButtonDblClick
        for stamp, (kind, button, buttons) in enumerate(
            ((PRESS, LEFT, LEFT), (RELEASE, LEFT, NONE), (double, LEFT, LEFT), (RELEASE, LEFT, NONE))
        ):
            QtWidgets.QApplication.sendEvent(view, _mouse(view, kind, at, button, buttons, 50 + stamp))
        app.processEvents()
        assert ("effects.apply", {"effect": "cross_dissolve"}) in emitted, emitted
        assert not [c for c, _p in emitted if c.startswith("surface.gesture")]
        # the drag source is unchanged: the current row's catalog id
        assert panel.tree.dragEnabled()
        current = panel.tree.currentItem()
        assert current is not None and current.data(0, ROLE_ID) == "cross_dissolve"
    finally:
        layer.deleteLater()
        _close(host)


@pytest.mark.skipif(REAL is None, reason="Rust engine not built (cargo build -p cfa4-cli)")
def test_real_engine_effects_tree_rows(app: Any, tmp_path: Path) -> None:
    """With the real engine's catalog: an effect and a transition row of the Effects panel give the
    ids the engine knows (gesture_ui::mg9_tests every_catalog_effect_id_is_a_usable_target), and a
    press over the tree is in the engine's Effects context."""
    assert REAL is not None
    settings = QtCore.QSettings(str(tmp_path / "s.ini"), QtCore.QSettings.Format.IniFormat)
    engine = EngineClient(REAL, ["--demo", "--data-dir", str(tmp_path / "data")])
    window = MainWindow(engine, settings)
    window.resize(1600, 1000)
    window.show()
    engine.start()
    panel = window.effects
    replies: list[Any] = []
    try:
        assert wait_until(app, lambda: len(panel.effects) > 20, 60_000)
        panel.tree.expandAll()
        panel.tree.setMinimumHeight(400)
        app.processEvents()
        rows = _rows(panel.tree)
        effect = next(
            e["id"]
            for e in panel.effects
            if rows.get(str(e["id"])) is not None and rows[str(e["id"])].data(0, ROLE_KIND) == "effect"
        )
        assert "cross_dissolve" in rows and rows["cross_dissolve"].data(0, ROLE_KIND) == "transition"
        view = panel.tree.viewport()
        for key in (str(effect), "cross_dissolve"):
            assert target_at(view, view.mapToGlobal(_on(panel.tree, rows[key]))) == {"kind": "effect", "effect": key}
        # the press the layer builds over the row (its widget name and target) is taken by the
        # real engine, which is then in the Effects context
        at = view.mapToGlobal(_on(panel.tree, rows["cross_dissolve"]))
        engine.execute(
            "surface.gesture.configure", {"enabled": True, "armed": True}, on_reply=lambda r, _b: replies.append(r)
        )
        assert wait_until(app, lambda: bool(replies), 10_000) and replies[-1].get("armed") is True, replies
        replies.clear()
        press = {"op": "press", "code": 8, "x": 10, "y": 10, "tNs": 1_000_000_000, "from": "window", "modifiers": 0}
        press |= {"widget": _widget_name(view), "conflict": False, "target": target_at(view, at)}
        engine.execute(
            "surface.gesture.sample",
            press,
            on_reply=lambda r, _b: replies.append(r),
            on_error=lambda e: replies.append(e),
        )
        engine.execute(
            "surface.gesture.inspect",
            {},
            on_reply=lambda r, _b: replies.append(r),
            on_error=lambda e: replies.append(e),
        )
        assert wait_until(app, lambda: len(replies) >= 2, 10_000)
        assert all(isinstance(r, dict) for r in replies), replies
        assert replies[0].get("error") is None, replies[0]
        assert replies[-1].get("activeContext") == "Effects", replies[-1].get("activeContext")
        release = {"op": "release", "code": 8, "x": 10, "y": 10, "tNs": 1_100_000_000, "from": "window", "modifiers": 0}
        engine.execute("surface.gesture.sample", release | {"widget": "effects.tree", "conflict": False})
        app.processEvents()
    finally:
        window._quit_confirmed = True
        window.close()
        engine.stop()
