"""Qt6 side of MG10 (CFA4-CONTROL-SURFACE-GESTURE-001, plan ``CFA4-CONTROL-SURFACE-GESTURE-001-MG10-TERV.md``).

F1: the HUD shows the engine's new error ("No project item under the pointer", [DÖNTÉS 8, t163u])
in the user's language.

F2: over the Project panel's List, Icon and Freeform views, on the panel and on a bin tab or window
(``projectBin.<k>``), a stroke started over an item sends a ``projectItem`` target with the item's
id ([DÖNTÉS 1, 7, t163u]). A bin row, empty space, the Preview Area, the breadcrumb and the search
field send none ([DÖNTÉS 9, t163u]). The views are named by themselves, so the engine resolves the
Project context (gesture_ui.rs module_of; ``gesture_ui::mg10_tests``). The left button, its
double-click and the panel's own menus are unchanged.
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
from cfa4_qt.gesture_hud import HUD_ERRORS, GestureLayer, _conflicts, _lines, _widget_name, target_at  # noqa: E402
from cfa4_qt.i18n import TR, Translator  # noqa: E402
from cfa4_qt.main_window import MainWindow  # noqa: E402
from cfa4_qt.panels.project import BIN_ROLE, ITEM_ROLE, ROW_ROLE, BinView, ProjectPanel  # noqa: E402

from test_qt_gui import REAL, wait_until  # noqa: E402

NO_PROJECT_ITEM = "No project item under the pointer"

PRESS = QtCore.QEvent.Type.MouseButtonPress
RELEASE = QtCore.QEvent.Type.MouseButtonRelease
DOUBLE = QtCore.QEvent.Type.MouseButtonDblClick
LEFT = QtCore.Qt.MouseButton.LeftButton
SIDE = QtCore.Qt.MouseButton.BackButton
NONE = QtCore.Qt.MouseButton.NoButton

ROWS = [
    {"bin": 9, "name": "Footage", "depth": 0},
    {"item": 5, "name": "a.mov", "type": "Movie", "depth": 0},
    {"item": 6, "name": "Sequence 01", "type": "Sequence", "sequence": True, "depth": 0},
]
CARDS = [{"item": 5, "x": 0, "y": 0, "size": 120}, {"item": 6, "x": 200, "y": 0, "size": 120}]
# (a Qt item role cannot hold more than 64 signed bits; a Freeform card is a Python dict and also
# tries 2**64)
BAD_IDS: tuple[Any, ...] = (-1, "5", True, 1.5, None)


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def test_the_new_hud_error_is_shown_in_the_users_language() -> None:
    assert NO_PROJECT_ITEM in HUD_ERRORS
    assert _lines({"error": NO_PROJECT_ITEM}) == [NO_PROJECT_ITEM]
    TR.set_language("hu")
    try:
        assert _lines({"error": NO_PROJECT_ITEM}) == ["Nincs projektelem a mutató alatt"]
    finally:
        TR.set_language("en")
    # every full catalogue has the row (R1.10, R5.8); en-gb / en-au spell it the same
    for code in ("de", "fr", "ja", "ru", "uk", "zh-cn", "zh-hant", "te", "ka"):
        assert Translator(code).has(NO_PROJECT_ITEM), code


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


def _panel(mode: str) -> ProjectPanel:
    panel = ProjectPanel()
    panel.resize(700, 500)
    panel.view = {"view": {"mode": mode}}
    panel.main.set_data({"rows": ROWS, "cards": CARDS, "freeform": {}, "selection": []})
    panel.show()
    QtWidgets.QApplication.processEvents()
    return panel


def _tree_row(tree: QtWidgets.QTreeWidget, key: str, value: int) -> QtCore.QPoint:
    role = ITEM_ROLE if key == "item" else BIN_ROLE
    for i in range(tree.topLevelItemCount()):
        row = tree.topLevelItem(i)
        if row is not None and row.data(0, role) == value:
            return tree.visualItemRect(row).center()
    raise AssertionError(f"no {key} {value}")


def _icon_cell(icons: QtWidgets.QListWidget, key: str, value: int) -> QtCore.QPoint:
    role = ITEM_ROLE if key == "item" else BIN_ROLE
    for i in range(icons.count()):
        cell = icons.item(i)
        if cell is not None and cell.data(role) == value:
            return icons.visualItemRect(cell).center()
    raise AssertionError(f"no {key} {value}")


def _item(ident: int) -> dict[str, Any]:
    return {"kind": "projectItem", "item": ident}


def test_a_list_row_is_a_project_item_target(app: Any) -> None:
    panel = _panel("list")
    view = panel.main
    tree = view.tree
    viewport = tree.viewport()
    try:
        assert tree.objectName() == "project.tree" and tree.isVisible()
        for ident in (5, 6):
            at = viewport.mapToGlobal(_tree_row(tree, "item", ident))
            assert target_at(viewport, at) == _item(ident), ident
            assert target_at(tree, at) == _item(ident), ident
        # a bin row and empty space under the last row are no target
        assert target_at(viewport, viewport.mapToGlobal(_tree_row(tree, "bin", 9))) is None
        assert target_at(viewport, viewport.mapToGlobal(QtCore.QPoint(5, viewport.height() - 2))) is None
        # an id the engine would refuse names nothing (the engine never sees it)
        row = tree.topLevelItem(1)
        assert row is not None
        at = viewport.mapToGlobal(tree.visualItemRect(row).center())
        for bad in BAD_IDS:
            row.setData(0, ITEM_ROLE, bad)
            assert target_at(viewport, at) is None, bad
        # the other columns of the row are the same item (column 0 holds the id)
        row.setData(0, ITEM_ROLE, 5)
        if tree.columnCount() > 1:
            right = tree.visualItemRect(row)
            assert target_at(
                viewport, viewport.mapToGlobal(QtCore.QPoint(right.right() - 4, right.center().y()))
            ) == _item(5)
        # the Preview Area, the breadcrumb and the search field are no target
        for other in (view.preview, view.crumb, view.filter):
            assert target_at(other, other.mapToGlobal(QtCore.QPoint(2, 2))) is None, other.objectName()
    finally:
        _close(panel)


def test_an_icon_cell_is_a_project_item_target(app: Any) -> None:
    panel = _panel("icon")
    icons = panel.main.icons
    viewport = icons.viewport()
    try:
        assert icons.objectName() == "project.icons" and icons.isVisible()
        for ident in (5, 6):
            at = viewport.mapToGlobal(_icon_cell(icons, "item", ident))
            assert target_at(viewport, at) == _item(ident), ident
        assert target_at(viewport, viewport.mapToGlobal(_icon_cell(icons, "bin", 9))) is None
        assert (
            target_at(viewport, viewport.mapToGlobal(QtCore.QPoint(viewport.width() - 3, viewport.height() - 3)))
            is None
        )
        cell = icons.item(1)
        assert cell is not None
        at = viewport.mapToGlobal(icons.visualItemRect(cell).center())
        for bad in BAD_IDS:
            cell.setData(ITEM_ROLE, bad)
            assert target_at(viewport, at) is None, bad
    finally:
        _close(panel)


def test_a_freeform_card_is_a_project_item_target(app: Any) -> None:
    panel = _panel("freeform")
    canvas = panel.main.canvas
    scroll = panel.main.free_scroll
    try:
        assert canvas.objectName() == "project.freeform" and scroll.objectName() == "project.freeformScroll"
        assert canvas.isVisible()
        for card in CARDS:
            centre = canvas.card_rect(card).center().toPoint()
            at = canvas.mapToGlobal(centre)
            assert target_at(canvas, at) == _item(card["item"]), card
            # the scroll area's viewport maps the point onto the canvas
            assert target_at(scroll.viewport(), at) == _item(card["item"]), card
        # a spot without a card is no target
        empty = canvas.mapToGlobal(QtCore.QPoint(canvas.width() - 3, canvas.height() - 3))
        assert canvas.card_at(QtCore.QPointF(canvas.mapFromGlobal(empty))) is None
        assert target_at(canvas, empty) is None
        assert target_at(scroll.viewport(), empty) is None
        # in a stack the card drawn on top (the stack's first card) is the target, as card_at gives it
        canvas.cards = [dict(CARDS[0], stack=6), dict(CARDS[0], item=6, stack=6)]
        on_stack = canvas.mapToGlobal(canvas.card_rect(canvas.cards[0]).center().toPoint())
        assert target_at(canvas, on_stack) == _item(6)
        canvas.cards = [dict(c) for c in CARDS]
        # a card whose id the engine would refuse
        at = canvas.mapToGlobal(canvas.card_rect(CARDS[0]).center().toPoint())
        for bad in (*BAD_IDS, 2**64):
            canvas.cards[0] = dict(CARDS[0], item=bad)
            assert target_at(canvas, at) is None, bad
    finally:
        _close(panel)


def test_a_bin_tab_and_a_bin_window_are_project_views(app: Any) -> None:
    panel = _panel("list")
    try:
        panel.open_bin(panel.main, 9, "newTab")
        tab = next(v for v in panel.views() if isinstance(v, BinView) and v.prefix != "project")
        assert tab.prefix.startswith("projectBin.")
        tab.set_data({"rows": ROWS[1:], "selection": []})
        app.processEvents()
        assert tab.tree.objectName() == f"{tab.prefix}.list"
        viewport = tab.tree.viewport()
        at = viewport.mapToGlobal(_tree_row(tab.tree, "item", 6))
        assert target_at(viewport, at) == _item(6)
        assert _widget_name(viewport) == f"{tab.prefix}.list"
        # the bin's own Icon view
        tab.own_mode = "icon"
        tab.set_data({"rows": ROWS[1:], "selection": []})
        app.processEvents()
        assert tab.icons.objectName() == f"{tab.prefix}.icons"
        cell = tab.icons.viewport().mapToGlobal(_icon_cell(tab.icons, "item", 5))
        assert target_at(tab.icons.viewport(), cell) == _item(5)
        assert _widget_name(tab.icons.viewport()) == f"{tab.prefix}.icons"
        # a bin opened in a window
        panel.open_bin(panel.main, 9, "newWindow")
        window = panel.windows[-1]
        floating = window.findChild(BinView)
        assert floating is not None and window.objectName() == f"{floating.prefix}.window"
        floating.set_data({"rows": ROWS[1:], "selection": []})
        app.processEvents()
        viewport = floating.tree.viewport()
        assert target_at(viewport, viewport.mapToGlobal(_tree_row(floating.tree, "item", 5))) == _item(5)
        assert _widget_name(viewport) == f"{floating.prefix}.list"
    finally:
        for window in list(panel.windows):
            _close(window)
        _close(panel)


def test_the_project_views_are_the_project_context(app: Any) -> None:
    """The views' viewports are named by the views (gesture_ui.rs module_of: ``project.*``,
    ``projectBin.*``, ``panel.Project``); the search field stays itself and is protected."""
    panel = _panel("list")
    try:
        view = panel.main
        assert view.tree.viewport().objectName() == "qt_scrollarea_viewport"
        assert _widget_name(view.tree.viewport()) == "project.tree"
        assert _widget_name(view.icons.viewport()) == "project.icons"
        assert _widget_name(view.free_scroll.viewport()) == "project.freeformScroll"
        assert _widget_name(view.canvas) == "project.freeform"
        assert _widget_name(view.filter) == "project.search"
        assert _widget_name(panel) == "panel.Project"
        press = _mouse(view.filter, PRESS, QtCore.QPoint(2, 2), SIDE, SIDE, 1)
        assert _conflicts(view.filter, press, int(SIDE.value)) is True
        # another panel whose name starts like it is not the Project panel
        notes = QtWidgets.QWidget()
        notes.setObjectName("panel.ProjectNotes")
        child = QtWidgets.QWidget(notes)
        assert _widget_name(child) == "panel.ProjectNotes"
        notes.deleteLater()
    finally:
        _close(panel)


def test_the_project_panel_keeps_its_left_button(app: Any) -> None:
    """The extra button over a row sends the project item; the left button and its double-click
    (``source.open`` / ``sequence.open``, as before MG10) stay the panel's own."""
    host = QtWidgets.QMainWindow()
    panel = _panel("list")
    host.setCentralWidget(panel)
    host.resize(700, 500)
    host.show()
    engine = _Engine()
    layer = GestureLayer(host, engine)
    emitted: list[tuple[str, dict[str, Any]]] = []
    panel.command.connect(lambda c, p: emitted.append((c, dict(p))))
    tree = panel.main.tree
    viewport = tree.viewport()
    try:
        app.processEvents()
        at = _tree_row(tree, "item", 5)
        assert layer.eventFilter(viewport, _mouse(viewport, PRESS, at, LEFT, LEFT, 10)) is False
        assert layer.eventFilter(viewport, _mouse(viewport, RELEASE, at, LEFT, NONE, 11)) is False
        assert layer.eventFilter(viewport, _mouse(viewport, DOUBLE, at, LEFT, LEFT, 12)) is False
        assert all("target" not in p for p in engine.presses())
        layer.eventFilter(viewport, _mouse(viewport, PRESS, at, SIDE, SIDE, 20))
        layer.eventFilter(viewport, _mouse(viewport, RELEASE, at, SIDE, NONE, 21))
        press = engine.presses()[-1]
        assert press.get("target") == _item(5)
        assert press.get("widget") == "project.tree"
        # over the bin row the extra button sends no target
        at_bin = _tree_row(tree, "bin", 9)
        layer.eventFilter(viewport, _mouse(viewport, PRESS, at_bin, SIDE, SIDE, 30))
        layer.eventFilter(viewport, _mouse(viewport, RELEASE, at_bin, SIDE, NONE, 31))
        assert "target" not in engine.presses()[-1]
        # the panel's double-click opens the item, as before (sent through the application, so
        # every installed filter sees it)
        for item, want in ((5, ("source.open", {"item": 5})), (6, ("sequence.open", {"item": 6}))):
            at = _tree_row(tree, "item", item)
            for stamp, (kind, button, buttons) in enumerate(
                ((PRESS, LEFT, LEFT), (RELEASE, LEFT, NONE), (DOUBLE, LEFT, LEFT), (RELEASE, LEFT, NONE))
            ):
                QtWidgets.QApplication.sendEvent(
                    viewport, _mouse(viewport, kind, at, button, buttons, 100 * item + stamp)
                )
            app.processEvents()
            assert want in emitted, emitted
        assert not [c for c, _p in emitted if c.startswith("surface.gesture")]
    finally:
        layer.deleteLater()
        _close(host)


@pytest.mark.skipif(REAL is None, reason="Rust engine not built (cargo build -p cfa4-cli)")
def test_real_engine_project_item_opens_in_the_source_monitor(app: Any, tmp_path: Path) -> None:
    """With the real engine's demo project: a Project Icon cell gives an id the engine knows; a
    stroke started over it is in the Project context and runs the bound ``source.open`` on that
    item (gesture_ui::mg10_tests)."""
    assert REAL is not None
    settings = QtCore.QSettings(str(tmp_path / "s.ini"), QtCore.QSettings.Format.IniFormat)
    engine = EngineClient(REAL, ["--demo", "--data-dir", str(tmp_path / "data")])
    window = MainWindow(engine, settings)
    window.resize(1600, 1000)
    window.show()
    engine.start()
    panel = window.project_panel
    replies: list[Any] = []

    def ask(command: str, params: dict[str, Any]) -> Any:
        replies.clear()
        engine.execute(command, params, on_reply=lambda r, _b: replies.append(r), on_error=lambda e: replies.append(e))
        assert wait_until(app, lambda: bool(replies), 10_000), command
        assert isinstance(replies[0], dict), (command, replies[0])
        return replies[0]

    def media_cell() -> Any:
        icons = panel.main.icons
        for i in range(icons.count()):
            cell = icons.item(i)
            if (
                cell is not None
                and isinstance(cell.data(ITEM_ROLE), int)
                and not (cell.data(ROW_ROLE) or {}).get("sequence")
            ):
                return cell
        return None

    try:
        assert wait_until(app, lambda: window.sequence is not None and len(window.registry.commands) > 100, 60_000)
        # the demo project opens in the Icon view with its bins; the Footage bin holds media
        assert wait_until(app, lambda: panel.main.mode == "icon" and bool(panel.main.data.get("rows")), 10_000)
        footage = next(
            r["bin"] for r in panel.main.data["rows"] if r.get("bin") is not None and r.get("name") == "Footage"
        )
        panel.main.navigate(footage)
        assert wait_until(app, lambda: media_cell() is not None, 10_000)
        icons = panel.main.icons
        cell = media_cell()
        icons.scrollToItem(cell)
        app.processEvents()
        ident = cell.data(ITEM_ROLE)
        viewport = icons.viewport()
        at = viewport.mapToGlobal(icons.visualItemRect(cell).center())
        assert target_at(viewport, at) == _item(ident)
        ask("surface.gesture.configure", {"enabled": True})
        # teach the engine the side button, as gesture_ui::mg10_tests does
        learn = {"from": "editor", "modifiers": 0}
        ask("surface.gesture.learn", {"mode": "button", "phase": "begin"})
        ask("surface.gesture.sample", learn | {"op": "press", "code": 8, "tNs": 1_000})
        ask("surface.gesture.sample", learn | {"op": "press", "code": 16, "tNs": 2_000})
        ask("surface.gesture.learn", {"mode": "off", "phase": "end"})
        ask("surface.gesture.sample", learn | {"op": "release", "code": 8, "tNs": 3_000})
        ask("surface.gesture.sample", learn | {"op": "release", "code": 16, "tNs": 4_000})
        ask("surface.gesture.configure", {"enabled": True, "armed": True})
        ask(
            "surface.gesture.map",
            {"op": "set", "id": "direction.right", "command": "source.open", "context": "Project"},
        )
        widget = _widget_name(viewport)
        base = {"from": "window", "modifiers": 0, "widget": widget, "conflict": False}
        ask(
            "surface.gesture.sample",
            base | {"op": "press", "code": 8, "x": 0, "y": 0, "tNs": 1_000_000_000, "target": target_at(viewport, at)},
        )
        for step in range(1, 4):
            ask(
                "surface.gesture.sample",
                base | {"op": "move", "x": 40 * step, "y": 0, "tNs": 1_000_000_000 + 40_000_000 * step},
            )
        inspected = ask("surface.gesture.inspect", {})
        assert inspected.get("activeContext") == "Project", inspected.get("activeContext")
        done = ask(
            "surface.gesture.sample", base | {"op": "release", "code": 8, "x": 120, "y": 0, "tNs": 1_200_000_000}
        )
        feedback = (done.get("injected") or {}).get("feedback") or {}
        assert feedback.get("command") == "source.open", done
        assert feedback.get("status") == "dispatched", done
    finally:
        window._quit_confirmed = True
        window.close()
        engine.stop()
