"""Qt6 side of MG11 (CFA4-CONTROL-SURFACE-GESTURE-001, plan ``CFA4-CONTROL-SURFACE-GESTURE-001-MG11-TERV.md``).

F1 ([DÖNTÉS 7], István, 2026-12-10): an area selection works on the Project panel's List and Icon
views, on the panel and on a bin tab or window (``projectBin.<k>``). The rows under the rectangle are
taken through the view's own selection model, the ones under an expanded bin included, but only
items: a bin row is never taken. The panel's own route (``itemSelectionChanged`` → ``project.select``)
carries the selection, once for the rectangle. The Media Browser area (MG5) is unchanged.

F2 ([DÖNTÉS 8]): on the Freeform canvas the area goes to the canvas's own selection by the marquee's
rule (the cards whose card rectangle the rectangle meets, a stacked card included): ``select`` /
``add`` / ``deselect`` = hit / selected | hit / selected - hit, one ``project.select``.

F3 ([DÖNTÉS 10, 11, 12]): a Text panel Captions row is a ``caption`` target (the cell's caption id),
a Graphics row a ``timelineClip`` target (the row's clip; the layer does not count). The Transcript,
the header row, empty space and a cell being edited send none. The panel's widgets are the Text
context (``_panel_widget``; gesture_ui.rs module_of).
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

from cfa4_qt.gesture_hud import (  # noqa: E402
    GestureLayer,
    _area_view,
    _conflicts,
    _panel_widget,
    _widget_name,
    apply_area,
    apply_freeform_area,
    target_at,
)
from cfa4_qt.panels.project import BIN_ROLE, ITEM_ROLE, BinView, ProjectPanel  # noqa: E402
from cfa4_qt.panels.text import ID_ROLE, TextPanel  # noqa: E402
from cfa4_qt.window_menu import PANELS  # noqa: E402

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
        # the Preview Area, the breadcrumb and the search field are no area view; the Freeform
        # canvas is (F2), through itself or its scroll area
        for other in (panel.main.preview, panel.main.crumb, panel.main.filter):
            assert _area_view(other) is None, other.objectName()
        assert _area_view(panel.main.canvas) is panel.main.canvas
        assert _area_view(panel.main.free_scroll.viewport()) is panel.main.canvas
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


# F2: two loose cards and a stack of two (item 7 leads, item 8 is behind it)
CARDS = [
    {"item": 5, "x": 0, "y": 0, "size": 120},
    {"item": 6, "x": 200, "y": 0, "size": 120},
    {"item": 7, "x": 0, "y": 200, "size": 120, "stack": 7},
    {"item": 8, "x": 8, "y": 208, "size": 120, "stack": 7},
]
FREE_ROWS = [
    {"item": 5, "name": "a.mov", "type": "Movie", "depth": 0},
    {"item": 6, "name": "Sequence 01", "type": "Sequence", "sequence": True, "depth": 0},
    {"item": 7, "name": "b.mov", "type": "Movie", "depth": 0},
    {"item": 8, "name": "c.mov", "type": "Movie", "depth": 0},
]


def _freeform() -> tuple[ProjectPanel, list[tuple[str, dict[str, Any]]]]:
    panel = ProjectPanel()
    panel.resize(700, 600)
    panel.view = {"view": {"mode": "freeform"}}
    panel.main.set_data({"rows": FREE_ROWS, "cards": CARDS, "freeform": {}, "selection": []})
    panel.show()
    QtWidgets.QApplication.processEvents()
    emitted: list[tuple[str, dict[str, Any]]] = []
    panel.command.connect(lambda c, p: emitted.append((c, dict(p))))
    return panel, emitted


def _card(canvas: Any, item: int) -> QtCore.QRectF:
    return QtCore.QRectF(canvas.card_rect(next(c for c in canvas.cards if c["item"] == item)))


def _canvas_span(canvas: Any, *items: int) -> tuple[QtCore.QPoint, QtCore.QPoint]:
    """A rectangle (global) just inside the union of the cards' rectangles."""
    union = QtCore.QRectF(_card(canvas, items[0]))
    for item in items[1:]:
        union = union.united(_card(canvas, item))
    inner = union.adjusted(2, 2, -2, -2).toRect()
    return canvas.mapToGlobal(inner.topLeft()), canvas.mapToGlobal(inner.bottomRight())


def test_freeform_area_selects_cards_in_the_rectangle(app: Any) -> None:
    panel, emitted = _freeform()
    canvas = panel.main.canvas
    try:
        assert canvas.objectName() == "project.freeform" and canvas.isVisible()
        assert sorted(c["item"] for c in canvas.cards) == [5, 6, 7, 8]
        start, end = _canvas_span(canvas, 5, 6)
        apply_freeform_area(canvas, start, end, "select")
        assert canvas.selected == {5, 6}
        assert panel.main.selected_items() == [5, 6]
        assert _selects(emitted) == [[5, 6]], "once, through the canvas's own route"
        # a rectangle over empty canvas selects nothing (select = hit)
        emitted.clear()
        empty = canvas.mapToGlobal(QtCore.QPoint(500, 450))
        apply_freeform_area(canvas, empty, empty + QtCore.QPoint(30, 30), "select")
        assert canvas.selected == set() and _selects(emitted) == [[]]
    finally:
        _close(panel)


def test_freeform_area_takes_a_stack_by_the_marquee_rule(app: Any) -> None:
    panel, emitted = _freeform()
    canvas = panel.main.canvas
    try:
        assert canvas.stack_of(8) == 7
        # a rectangle over the stack's lead card also meets the card behind it, as the marquee does
        lead = _card(canvas, 7).toRect()
        start = canvas.mapToGlobal(lead.topLeft() + QtCore.QPoint(2, 2))
        end = canvas.mapToGlobal(lead.topLeft() + QtCore.QPoint(40, 40))
        apply_freeform_area(canvas, start, end, "select")
        assert canvas.selected == {7, 8}
        assert _selects(emitted) == [[7, 8]]
    finally:
        _close(panel)


def test_freeform_area_add_and_deselect(app: Any) -> None:
    panel, emitted = _freeform()
    canvas = panel.main.canvas
    try:
        apply_freeform_area(canvas, *_canvas_span(canvas, 5), "select")
        apply_freeform_area(canvas, *_canvas_span(canvas, 6), "add")
        assert canvas.selected == {5, 6}
        apply_freeform_area(canvas, *_canvas_span(canvas, 5), "deselect")
        assert canvas.selected == {6}
        assert _selects(emitted) == [[5], [5, 6], [6]]
        emitted.clear()
        apply_freeform_area(canvas, *_canvas_span(canvas, 6), "toggle")
        assert canvas.selected == {6} and emitted == []
        # the panel's own marquee still works (the same card rule)
        canvas._marquee = QtCore.QRectF(_card(canvas, 5).topLeft(), _card(canvas, 6).bottomRight())
        release = QtGui.QMouseEvent(
            RELEASE,
            QtCore.QPointF(0, 0),
            QtCore.QPointF(0, 0),
            QtCore.Qt.MouseButton.LeftButton,
            NONE,
            QtCore.Qt.KeyboardModifier.NoModifier,
        )
        canvas.mouseReleaseEvent(release)
        assert canvas.selected == {5, 6} and _selects(emitted) == [[5, 6]]
    finally:
        _close(panel)


def test_an_area_stroke_over_the_freeform_canvas_selects_once(app: Any) -> None:
    """The whole path: a side-button stroke from empty canvas, the engine's area reply, one
    ``project.select``. The canvas keeps its cards where they are (no move)."""
    host = QtWidgets.QMainWindow()
    panel, emitted = _freeform()
    host.setCentralWidget(panel)
    host.resize(700, 600)
    host.show()
    engine = _AreaEngine("add")
    layer = GestureLayer(host, engine)
    canvas = panel.main.canvas
    try:
        app.processEvents()
        before = [dict(c) for c in canvas.cards]
        union = _card(canvas, 5).united(_card(canvas, 6))
        start = (union.topLeft() - QtCore.QPointF(4, 4)).toPoint()
        end = union.bottomRight().toPoint() - QtCore.QPoint(2, 2)
        assert canvas.card_at(QtCore.QPointF(start)) is None
        layer.eventFilter(canvas, _mouse(canvas, PRESS, start, SIDE, SIDE, 10))
        layer.eventFilter(canvas, _mouse(canvas, MOVE, (start + end) / 2, NONE, SIDE, 20))
        layer.eventFilter(canvas, _mouse(canvas, RELEASE, end, SIDE, NONE, 30))
        app.processEvents()
        presses = [p for c, p in engine.sent if c == "surface.gesture.sample" and p.get("op") == "press"]
        assert [p.get("widget") for p in presses] == ["project.freeform"]
        assert canvas.selected == {5, 6}
        assert _selects(emitted) == [[5, 6]]
        assert [c for c, _p in emitted if c != "project.select"] == [], "no move, no other command"
        assert canvas.cards == before
    finally:
        layer.deleteLater()
        _close(host)


# F3: a caption track with two captions, and two graphics rows (a title's two layers, another clip)
CAPTIONS = {
    "tracks": [
        {
            "id": 1,
            "label": "C1",
            "name": "Subtitles",
            "captions": [
                {"id": 11, "start": 0, "end": 1000, "in": "00:00:00:00", "out": "00:00:01:00", "text": "Hello"},
                {"id": 12, "start": 2000, "end": 3000, "in": "00:00:02:00", "out": "00:00:03:00", "text": "World"},
            ],
        }
    ],
    "selection": [],
}
GRAPHICS = [
    {"clip": 21, "layer": 0, "timecode": "00:00:04:00", "track": "V2", "name": "Title", "text": "HELLO", "at": 0},
    {"clip": 21, "layer": 1, "timecode": "00:00:04:00", "track": "V2", "name": "Title", "text": "SUB", "at": 0},
    {"clip": 22, "layer": 0, "timecode": "00:00:09:00", "track": "V3", "name": "Lower third", "text": "Name", "at": 0},
]
# (a Qt item role cannot hold more than 64 signed bits; a Graphics row's (clip, layer) is a Python
# tuple and also tries 2**64)
BAD_IDS: tuple[Any, ...] = (-1, "11", True, 1.5, None)


def _text_panel(tab: str) -> TextPanel:
    panel = TextPanel(None)
    panel.resize(600, 400)
    panel.set_sequence({"playhead": 5000})
    panel.set_tab(tab)
    panel.captions.set_data(CAPTIONS)
    panel.graphics.set_rows(GRAPHICS)
    panel.show()
    QtWidgets.QApplication.processEvents()
    return panel


def _cell_at(table: QtWidgets.QTableWidget, row: int, col: int) -> QtCore.QPoint:
    cell = table.item(row, col)
    assert cell is not None
    return table.viewport().mapToGlobal(table.visualItemRect(cell).center())


def test_a_captions_row_is_a_caption_target(app: Any) -> None:
    panel = _text_panel("Captions")
    table = panel.captions.table
    viewport = table.viewport()
    try:
        assert table.objectName() == "text.captions.list" and table.isVisible()
        assert table.rowCount() == 2
        for row, ident in ((0, 11), (1, 12)):
            for col in range(table.columnCount()):
                assert target_at(viewport, _cell_at(table, row, col)) == {"kind": "caption", "caption": ident}
        assert _widget_name(viewport) == "text.captions.list"
        # the header row and the empty space under the rows are no target
        header = table.horizontalHeader()
        assert target_at(header.viewport(), header.viewport().mapToGlobal(QtCore.QPoint(10, 5))) is None
        assert target_at(viewport, viewport.mapToGlobal(QtCore.QPoint(10, viewport.height() - 3))) is None
        # an id the engine would refuse names nothing
        cell = table.item(0, 4)
        assert cell is not None
        at = _cell_at(table, 0, 4)
        for bad in BAD_IDS:
            cell.setData(ID_ROLE, bad)
            assert target_at(viewport, at) is None, bad
        # the search field is no target and wins over a stroke (a QLineEdit)
        search = panel.captions.search
        assert target_at(search, search.mapToGlobal(QtCore.QPoint(2, 2))) is None
    finally:
        _close(panel)


def test_a_graphics_row_is_its_clip(app: Any) -> None:
    panel = _text_panel("Graphics")
    table = panel.graphics.table
    viewport = table.viewport()
    try:
        assert table.objectName() == "text.graphics.list" and table.isVisible()
        assert table.rowCount() == 3
        # both layers of the title are the title clip; the layer does not count
        for row, clip in ((0, 21), (1, 21), (2, 22)):
            for col in range(table.columnCount()):
                assert target_at(viewport, _cell_at(table, row, col)) == {"kind": "timelineClip", "clip": clip}
        assert _widget_name(viewport) == "text.graphics.list"
        cell = table.item(2, 0)
        assert cell is not None
        at = _cell_at(table, 2, 0)
        for bad in (*((value, 0) for value in BAD_IDS), (2**64, 0), 22, (22,), (22, 0, 1), "22"):
            cell.setData(ID_ROLE, bad)
            assert target_at(viewport, at) is None, bad
    finally:
        _close(panel)


def test_the_transcript_and_the_editor_are_no_target(app: Any) -> None:
    panel = _text_panel("Transcript")
    try:
        words = panel.findChild(QtWidgets.QWidget, "text.transcript.words")
        assert words is not None
        assert target_at(words, words.mapToGlobal(QtCore.QPoint(5, 5))) is None
        assert _widget_name(words) == "text.transcript.words"
        panel.set_tab("Captions")
        app.processEvents()
        table = panel.captions.table
        cell = table.item(0, 4)
        assert cell is not None and cell.flags() & QtCore.Qt.ItemFlag.ItemIsEditable
        table.editItem(cell)
        app.processEvents()
        editor = table.findChild(QtWidgets.QLineEdit)
        assert editor is not None and editor.isVisible()
        event = QtGui.QMouseEvent(
            PRESS, QtCore.QPointF(2, 2), QtCore.QPointF(2, 2), SIDE, SIDE, QtCore.Qt.KeyboardModifier.NoModifier
        )
        assert _conflicts(editor, event, 8), "a cell being edited is protected"
        assert not _conflicts(table.viewport(), event, 8)
    finally:
        _close(panel)


def test_the_text_panel_is_the_text_context(app: Any) -> None:
    for name in ("panel.Text", "text.captions.list", "text.graphics.list", "text.transcript.words", "text.tabs"):
        assert _panel_widget(name), name
    for name in ("panel.TextToSpeech", "textToSpeech.voice", "texts.list"):
        assert not _panel_widget(name), name
    # the Text profile row's window command is a Window menu entry
    assert "Text" in [entry.title for entry in PANELS]


# F4 ([DÖNTÉS 4, 5]): an Effect Controls effect header is an applied-effect target
def _effect_controls() -> tuple[QtWidgets.QMainWindow, Any, list[tuple[str, dict[str, Any]]]]:
    from cfa4_qt.panels.effect_controls import EffectControlsPanel

    class Monitor:
        playing = False
        playhead = 2000

        def stop(self) -> None:
            self.playing = False

        def frame(self) -> int:
            return 50

    host = QtWidgets.QMainWindow()
    host.monitor = Monitor()  # type: ignore[attr-defined]
    panel = EffectControlsPanel(host)
    host.setCentralWidget(panel)
    sent: list[tuple[str, dict[str, Any]]] = []
    panel.command.connect(lambda c, p: sent.append((c, dict(p))))
    host.resize(1000, 600)
    host.show()
    panel._show(
        {
            "clip": 3,
            "name": "C",
            "start": 1000,
            "end": 9000,
            "frame": 100,
            "playhead": 2000,
            "mediaTimeAtPlayhead": 1000,
            "effects": [
                {"index": 0, "effect": "motion", "name": "Motion", "enabled": True, "params": []},
                {"index": 1, "effect": "gaussian_blur", "name": "Gaussian Blur", "enabled": True, "params": []},
            ],
        }
    )
    QtWidgets.QApplication.processEvents()
    return host, panel, sent


def _header(panel: Any, name: str) -> Any:
    header = panel.findChild(QtWidgets.QWidget, name)
    assert header is not None and hasattr(header, "effect_id"), name
    return header


def _centre(widget: QtWidgets.QWidget) -> QtCore.QPoint:
    return widget.mapToGlobal(widget.rect().center())


def test_an_effect_header_is_an_applied_effect_target(app: Any) -> None:
    host, panel, _sent = _effect_controls()
    try:
        blur = _header(panel, "effectControls.1")
        motion = _header(panel, "effectControls.0")
        expected = {"kind": "appliedEffect", "clip": 3, "index": 1, "effect": "gaussian_blur"}
        assert target_at(blur, _centre(blur)) == expected
        # its buttons are the same row
        for button in (blur.fx, blur.twirl):
            assert target_at(button, _centre(button)) == expected
        # an intrinsic effect is a target too
        assert target_at(motion, _centre(motion)) == {
            "kind": "appliedEffect",
            "clip": 3,
            "index": 0,
            "effect": "motion",
        }
        # the press names the header (gesture_ui.rs module_of: effectControls.* is the Effects context)
        assert _widget_name(blur) == "effectControls.1"
    finally:
        _close(host)


def test_a_linked_audio_header_and_bad_header_values(app: Any) -> None:
    host, panel, _sent = _effect_controls()
    try:
        blur = _header(panel, "effectControls.1")
        blur.setObjectName("effectControls.audio.1")
        blur.clip = 4
        assert target_at(blur, _centre(blur)) == {
            "kind": "appliedEffect",
            "clip": 4,
            "index": 1,
            "effect": "gaussian_blur",
        }
        for attr, value in (
            ("clip", -1),
            ("clip", None),
            ("clip", True),
            ("index", -1),
            ("index", 4097),
            ("index", "1"),
            ("effect_id", ""),
            ("effect_id", "a b"),
            ("effect_id", "x" * 65),
        ):
            saved = getattr(blur, attr)
            setattr(blur, attr, value)
            try:
                assert target_at(blur, _centre(blur)) is None, (attr, value)
            finally:
                setattr(blur, attr, saved)
        # a widget named like a header without the header's attributes is no target
        stray = QtWidgets.QLabel("x", panel)
        stray.setObjectName("effectControls.7")
        stray.show()
        assert target_at(stray, _centre(stray)) is None
    finally:
        _close(host)


def test_the_fx_switch_keeps_its_left_button(app: Any) -> None:
    host, panel, sent = _effect_controls()
    engine = _AreaEngine("select")
    layer = GestureLayer(host, engine)
    try:
        blur = _header(panel, "effectControls.1")
        fx = blur.fx
        at = fx.rect().center()
        left = QtCore.Qt.MouseButton.LeftButton
        assert layer.eventFilter(fx, _mouse(fx, PRESS, at, left, left, 10)) is False
        assert layer.eventFilter(fx, _mouse(fx, RELEASE, at, left, NONE, 11)) is False
        assert not [p for c, p in engine.sent if c == "surface.gesture.sample" and "target" in p]
        fx.click()
        app.processEvents()
        assert ("effects.toggleEnabled", {"clip": 3, "index": 1}) in sent, sent
        # the extra button over the switch sends the header's target
        layer.eventFilter(fx, _mouse(fx, PRESS, at, SIDE, SIDE, 20))
        layer.eventFilter(fx, _mouse(fx, RELEASE, at, SIDE, NONE, 21))
        presses = [p for c, p in engine.sent if c == "surface.gesture.sample" and p.get("op") == "press"]
        assert presses and presses[-1].get("target") == {
            "kind": "appliedEffect",
            "clip": 3,
            "index": 1,
            "effect": "gaussian_blur",
        }
    finally:
        layer.deleteLater()
        _close(host)


def test_the_applied_effect_error_is_shown_in_the_users_language() -> None:
    from cfa4_qt.gesture_hud import HUD_ERRORS, _lines
    from cfa4_qt.i18n import TR, Translator

    error = "No applied effect under the pointer"
    assert error in HUD_ERRORS
    TR.set_language("hu")
    try:
        assert _lines({"error": error}) == ["Nincs alkalmazott effekt a mutató alatt"]
    finally:
        TR.set_language("en")
    for code in ("de", "fr", "ja", "ru", "uk", "zh-cn", "zh-hant", "te", "ka", "hu"):
        tr = Translator(code)
        assert tr.has(error) and tr.has("Toggle Effect"), code
