"""Qt6 side of MG11 (CFA4-CONTROL-SURFACE-GESTURE-001, plan ``CFA4-CONTROL-SURFACE-GESTURE-001-MG11-TERV.md``).

F1 ([DÖNTÉS 7], István, 2026-12-10): an area selection works on the Project panel's List and Icon
views, on the panel and on a bin tab or window (``projectBin.<k>``). The rows under the rectangle are
taken through the view's own selection model, the ones under an expanded bin included, but only
items: a bin row is never taken. The panel's own route (``itemSelectionChanged`` → ``project.select``)
carries the selection, once for the rectangle. The Media Browser area (MG5) is unchanged.
"""

from __future__ import annotations

import os
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtCore, QtGui, QtWidgets
else:
    QtCore = pytest.importorskip("PySide6.QtCore", exc_type=ImportError)
    QtGui = pytest.importorskip("PySide6.QtGui", exc_type=ImportError)
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.gesture_hud import GestureLayer, _area_view, _conflicts, apply_area, target_at  # noqa: E402
from cfa4_qt.panels.project import BIN_ROLE, ITEM_ROLE, BinView, ProjectPanel  # noqa: E402

PRESS = QtCore.QEvent.Type.MouseButtonPress
RELEASE = QtCore.QEvent.Type.MouseButtonRelease
MOVE = QtCore.QEvent.Type.MouseMove
SIDE = QtCore.Qt.MouseButton.BackButton
NONE = QtCore.Qt.MouseButton.NoButton

# a bin with an item and an open sub-bin with an item, then two top-level items
NESTED = [
    {"bin": 9, "name": "Footage", "depth": 0, "open": True},
    {"item": 7, "name": "b.mov", "type": "Movie", "depth": 1},
    {"bin": 10, "name": "Day 2", "depth": 1, "open": True},
    {"item": 8, "name": "c.mov", "type": "Movie", "depth": 2},
    {"item": 5, "name": "a.mov", "type": "Movie", "depth": 0},
    {"item": 6, "name": "Sequence 01", "type": "Sequence", "sequence": True, "depth": 0},
]
FLAT = [
    {"bin": 9, "name": "Footage", "depth": 0},
    {"item": 5, "name": "a.mov", "type": "Movie", "depth": 0},
    {"item": 6, "name": "Sequence 01", "type": "Sequence", "sequence": True, "depth": 0},
]


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def _close(window: QtWidgets.QWidget) -> None:
    window.close()
    window.deleteLater()
    QtCore.QCoreApplication.sendPostedEvents(None, QtCore.QEvent.Type.DeferredDelete)


def _panel(mode: str, rows: list[dict[str, Any]]) -> tuple[ProjectPanel, list[tuple[str, dict[str, Any]]]]:
    panel = ProjectPanel()
    panel.resize(700, 500)
    panel.view = {"view": {"mode": mode}}
    panel.main.set_data({"rows": rows, "cards": [], "freeform": {}, "selection": []})
    panel.show()
    QtWidgets.QApplication.processEvents()
    emitted: list[tuple[str, dict[str, Any]]] = []
    panel.command.connect(lambda c, p: emitted.append((c, dict(p))))
    return panel, emitted


def _selects(emitted: list[tuple[str, dict[str, Any]]]) -> list[list[int]]:
    return [list(p.get("items") or []) for c, p in emitted if c == "project.select"]


def _tree_rows(tree: QtWidgets.QTreeWidget) -> dict[tuple[str, int], QtWidgets.QTreeWidgetItem]:
    rows: dict[tuple[str, int], QtWidgets.QTreeWidgetItem] = {}
    iterator = QtWidgets.QTreeWidgetItemIterator(tree)
    while iterator.value() is not None:
        row = iterator.value()
        item, bin_id = row.data(0, ITEM_ROLE), row.data(0, BIN_ROLE)
        rows[("item", item) if item is not None else ("bin", bin_id)] = row
        iterator += 1
    return rows


def _global(view: QtWidgets.QAbstractItemView, at: QtCore.QPoint) -> QtCore.QPoint:
    return view.viewport().mapToGlobal(at)


def _over(view: QtWidgets.QAbstractItemView, *rects: QtCore.QRect) -> tuple[QtCore.QPoint, QtCore.QPoint]:
    """A rectangle (in global coordinates) just inside the union of the rows' rectangles."""
    union = QtCore.QRect(rects[0])
    for rect in rects[1:]:
        union = union.united(rect)
    return _global(view, union.topLeft() + QtCore.QPoint(2, 2)), _global(
        view, union.bottomRight() - QtCore.QPoint(2, 2)
    )


def _all(view: QtWidgets.QAbstractItemView) -> tuple[QtCore.QPoint, QtCore.QPoint]:
    viewport = view.viewport()
    return _global(view, QtCore.QPoint(1, 1)), _global(view, QtCore.QPoint(viewport.width() - 2, viewport.height() - 2))


def test_project_list_area_selects_nested_items_and_no_bins(app: Any) -> None:
    panel, emitted = _panel("list", NESTED)
    tree = panel.main.tree
    try:
        rows = _tree_rows(tree)
        assert rows[("bin", 9)].isExpanded() and rows[("bin", 10)].isExpanded()
        assert _area_view(tree.viewport()) is tree
        # the rows stay MG10 targets (a nested item too); an area view is not a Media Browser view
        nested = _global(tree, tree.visualItemRect(rows[("item", 8)]).center())
        assert target_at(tree.viewport(), nested) == {"kind": "projectItem", "item": 8}
        start, end = _all(tree)
        apply_area(tree, start, end, "select")
        app.processEvents()
        assert sorted(panel.main.selected_items()) == [5, 6, 7, 8]
        assert not [row for row in tree.selectedItems() if row.data(0, BIN_ROLE) is not None]
        assert panel.main.selected_bin is None
        assert [sorted(items) for items in _selects(emitted)] == [[5, 6, 7, 8]], "once, through the panel"
        # a collapsed bin's rows are not under the rectangle
        emitted.clear()
        closed = [dict(row, open=False) if row.get("bin") == 10 else row for row in NESTED]
        panel.main.set_data({"rows": closed, "cards": [], "freeform": {}, "selection": []})
        app.processEvents()
        assert not _tree_rows(tree)[("bin", 10)].isExpanded()
        emitted.clear()
        start, end = _all(tree)
        apply_area(tree, start, end, "select")
        app.processEvents()
        assert sorted(panel.main.selected_items()) == [5, 6, 7]
        assert [sorted(items) for items in _selects(emitted)] == [[5, 6, 7]]
        # a rectangle over a bin row alone selects nothing (and clears, as a rubber band does)
        emitted.clear()
        start, end = _over(tree, tree.visualItemRect(_tree_rows(tree)[("bin", 9)]))
        apply_area(tree, start, end, "select")
        app.processEvents()
        assert panel.main.selected_items() == []
        assert not tree.selectedItems()
    finally:
        _close(panel)


def test_project_icon_area_selects_cells(app: Any) -> None:
    panel, emitted = _panel("icon", FLAT)
    icons = panel.main.icons
    try:
        assert icons.objectName() == "project.icons" and icons.isVisible()
        assert _area_view(icons.viewport()) is icons
        start, end = _all(icons)
        apply_area(icons, start, end, "select")
        app.processEvents()
        assert sorted(panel.main.selected_items()) == [5, 6]
        assert not [cell for cell in icons.selectedItems() if cell.data(BIN_ROLE) is not None]
        assert [sorted(items) for items in _selects(emitted)] == [[5, 6]]
        # one cell only
        emitted.clear()
        cell = next(icons.item(i) for i in range(icons.count()) if icons.item(i).data(ITEM_ROLE) == 6)
        start, end = _over(icons, icons.visualItemRect(cell))
        apply_area(icons, start, end, "select")
        app.processEvents()
        assert panel.main.selected_items() == [6]
        assert _selects(emitted) == [[6]]
    finally:
        _close(panel)


def test_project_bin_tab_views_are_area_views(app: Any) -> None:
    panel, _emitted = _panel("list", FLAT)
    try:
        panel.open_bin(panel.main, 9, "newTab")
        tab = next(v for v in panel.views() if isinstance(v, BinView) and v.prefix != "project")
        assert tab.prefix.startswith("projectBin.")
        tab.set_data({"rows": FLAT[1:], "selection": []})
        app.processEvents()
        assert tab.tree.objectName() == f"{tab.prefix}.list"
        assert _area_view(tab.tree.viewport()) is tab.tree
        start, end = _all(tab.tree)
        apply_area(tab.tree, start, end, "select")
        app.processEvents()
        assert sorted(tab.selected_items()) == [5, 6]
        tab.own_mode = "icon"
        tab.set_data({"rows": FLAT[1:], "selection": []})
        app.processEvents()
        assert _area_view(tab.icons.viewport()) is tab.icons
        # the Freeform canvas, its scroll area, the Preview Area, the breadcrumb and the search
        # field are no area view (the Freeform canvas is F2's)
        for other in (
            panel.main.canvas,
            panel.main.free_scroll,
            panel.main.preview,
            panel.main.crumb,
            panel.main.filter,
        ):
            assert _area_view(other) is None, other.objectName()
    finally:
        for window in list(panel.windows):
            _close(window)
        _close(panel)


def test_area_add_and_deselect_use_the_selection_model(app: Any) -> None:
    panel, emitted = _panel("list", NESTED)
    tree = panel.main.tree
    try:
        rows = _tree_rows(tree)
        rect = tree.visualItemRect
        start, end = _over(tree, rect(rows[("item", 7)]))
        apply_area(tree, start, end, "select")
        start, end = _over(tree, rect(rows[("item", 5)]), rect(rows[("item", 6)]))
        apply_area(tree, start, end, "add")
        app.processEvents()
        assert sorted(panel.main.selected_items()) == [5, 6, 7]
        start, end = _over(tree, rect(rows[("item", 7)]), rect(rows[("item", 8)]))
        apply_area(tree, start, end, "deselect")
        app.processEvents()
        assert sorted(panel.main.selected_items()) == [5, 6]
        assert [sorted(items) for items in _selects(emitted)] == [[7], [5, 6, 7], [5, 6]]
        # an unknown op changes nothing
        emitted.clear()
        apply_area(tree, start, end, "toggle")
        app.processEvents()
        assert sorted(panel.main.selected_items()) == [5, 6] and emitted == []
    finally:
        _close(panel)


def test_media_browser_area_and_conflicts_are_unchanged(app: Any) -> None:
    """MG5 regression: the Media Browser views keep their top-level area selection, and the
    protected widgets (search field, scroll bar) still win over a stroke on the Project panel."""
    holder = QtWidgets.QWidget()
    holder.resize(300, 300)
    thumbs = QtWidgets.QListWidget(holder)
    thumbs.setObjectName("mediaBrowser.thumbnails")
    thumbs.setSelectionMode(QtWidgets.QAbstractItemView.SelectionMode.ExtendedSelection)
    thumbs.resize(300, 300)
    for name in ("a.mov", "b.mov", "c.mov"):
        thumbs.addItem(name)
    other = QtWidgets.QListWidget(holder)
    other.setObjectName("mediaBrowser.favorites")
    holder.show()
    panel, _emitted = _panel("list", FLAT)
    try:
        app.processEvents()
        assert _area_view(thumbs.viewport()) is thumbs
        assert _area_view(other.viewport()) is None
        first, last = thumbs.item(0), thumbs.item(1)
        assert first is not None and last is not None
        start, end = _over(thumbs, thumbs.visualItemRect(first), thumbs.visualItemRect(last))
        apply_area(thumbs, start, end, "select")
        assert [thumbs.row(cell) for cell in thumbs.selectedItems()] == [0, 1]
        event = QtGui.QMouseEvent(
            PRESS, QtCore.QPointF(2, 2), QtCore.QPointF(2, 2), SIDE, SIDE, QtCore.Qt.KeyboardModifier.NoModifier
        )
        assert _conflicts(panel.main.filter, event, 8)
        assert _conflicts(panel.main.tree.verticalScrollBar(), event, 8)
        assert not _conflicts(panel.main.tree.viewport(), event, 8)
    finally:
        _close(panel)
        _close(holder)


class _AreaEngine:
    """Answers a release with the engine's area reply (gesture_ui.rs finish_stroke) for the op."""

    def __init__(self, op: str) -> None:
        self.op = op
        self.sent: list[tuple[str, dict[str, Any]]] = []

    def execute(
        self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None
    ) -> int:
        body = params or {}
        self.sent.append((command, body))
        if on_reply is not None:
            state: dict[str, Any] = {"armed": True, "hudFrame": {"show": False}}
            if command == "surface.gesture.sample" and body.get("op") == "release":
                state["area"] = {"op": self.op, "context": "Project"}
            on_reply(state, None)
        return 0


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


def test_an_area_stroke_over_the_project_list_selects_through_the_panel(app: Any) -> None:
    host = QtWidgets.QMainWindow()
    panel, emitted = _panel("list", NESTED)
    host.setCentralWidget(panel)
    host.resize(700, 500)
    host.show()
    engine = _AreaEngine("select")
    layer = GestureLayer(host, engine)
    tree = panel.main.tree
    viewport = tree.viewport()
    try:
        app.processEvents()
        rows = _tree_rows(tree)
        top = tree.visualItemRect(rows[("bin", 9)]).topLeft() + QtCore.QPoint(2, 2)
        bottom = tree.visualItemRect(rows[("item", 6)]).bottomRight() - QtCore.QPoint(2, 2)
        layer.eventFilter(viewport, _mouse(viewport, PRESS, top, SIDE, SIDE, 10))
        layer.eventFilter(viewport, _mouse(viewport, MOVE, (top + bottom) / 2, NONE, SIDE, 20))
        layer.eventFilter(viewport, _mouse(viewport, RELEASE, bottom, SIDE, NONE, 30))
        app.processEvents()
        assert [
            p.get("widget") for c, p in engine.sent if c == "surface.gesture.sample" and p.get("op") == "press"
        ] == ["project.tree"]
        assert sorted(panel.main.selected_items()) == [5, 6, 7, 8]
        assert [sorted(items) for items in _selects(emitted)] == [[5, 6, 7, 8]]
        assert not [c for c, _p in emitted if c.startswith("surface.gesture")]
    finally:
        layer.deleteLater()
        _close(host)
