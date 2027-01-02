# SPDX-License-Identifier: GPL-3.0-or-later
"""VFX Graph (CFA4-VFX-001, E3a): the project's VFX graphs and a view of the selected one, from ``vfx.graph.list``.

The canvas is CFA4's own ``QGraphicsView`` (no node-editor library, BUI D-5). This step only reads: adding,
connecting and moving nodes is E3b, the parameter inspector is E3c. Panning (drag), zooming (wheel) and **Fit**
change the view, never the project.

Everything the engine sends is untrusted: lists are bounded, a value of the wrong type is shown as empty, and an
answer that arrives after the selection moved on is dropped, so it cannot bring back a deleted graph.

Automation ids: ``vfx.graphs`` (the list), ``vfx.canvas``, ``vfx.fit``, ``vfx.status`` and the painted parts
``vfx.graph.<id>`` and ``vfx.node.<id>``. The state reads and sets as JSON (``ui_state`` / ``set_ui_state``).
"""

from __future__ import annotations

import html
import math
from typing import Any

from PySide6.QtCore import QPointF, QRect, QRectF, Qt
from PySide6.QtGui import QPainter, QPainterPath, QPen, QResizeEvent, QShowEvent, QWheelEvent
from PySide6.QtWidgets import (
    QAbstractItemView,
    QGraphicsItem,
    QGraphicsPathItem,
    QGraphicsScene,
    QGraphicsView,
    QHBoxLayout,
    QLabel,
    QPushButton,
    QSplitter,
    QStyleOptionGraphicsItem,
    QTreeWidget,
    QTreeWidgetItem,
    QVBoxLayout,
    QWidget,
)

from .. import theme
from ..design import scale
from ..i18n import N_, tr

# the limits of `cfa4-project`'s `vfx_graph.rs`; a larger answer is cut, not trusted
MAX_GRAPHS = 1_000
MAX_NODES = 4_096
MAX_EDGES = 16_384
MAX_POS = 1.0e7  # the engine's own bound on a node position
MAX_PORTS = 16  # ports drawn on one side of a node; further ones share the last place
MAX_TIP_PARAMS = 20
MIN_ZOOM, MAX_ZOOM = 0.05, 4.0
NODE_W, HEADER_H, PORT_H = 150.0, 38.0, 16.0
COLUMNS = (N_("Name"), N_("Nodes"), N_("Connections"), N_("Clip"))
ENDS = {"input": N_("Input"), "output": N_("Output")}  # the graph's own end nodes
ID_ROLE = int(Qt.ItemDataRole.UserRole)


def _text(value: Any) -> str:
    return value[:256] if isinstance(value, str) else ""


def _int(value: Any) -> int | None:
    return value if isinstance(value, int) and not isinstance(value, bool) and 0 <= value < 2**64 else None


def _coord(value: Any) -> float:
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        return 0.0
    try:
        x = float(value)
    except OverflowError:
        return 0.0
    return max(-MAX_POS, min(MAX_POS, x)) if math.isfinite(x) else 0.0


def _dicts(value: Any, limit: int) -> list[dict[str, Any]]:
    return [v for v in value[:limit] if isinstance(v, dict)] if isinstance(value, list) else []


def plain_tip(lines: list[str]) -> str:
    """A tooltip that shows its lines as text, whatever they hold (Qt would render markup)."""
    return "<qt>" + "<br>".join(html.escape(line) for line in lines) + "</qt>"


def effect_names(result: Any) -> dict[str, tuple[str, str, dict[str, str]]]:
    """``effects.list {detail: true}`` → effect id → (name, category, parameter id → name)."""
    out: dict[str, tuple[str, str, dict[str, str]]] = {}
    for d in _dicts(result, 10_000):
        category = d.get("category")
        params = {_text(p.get("id")): _text(p.get("name")) for p in _dicts(d.get("paramInfo"), 1_000)}
        last = _text(category[-1]) if isinstance(category, list) and category else ""
        out[_text(d.get("id"))] = (_text(d.get("name")), last, params)
    return out


class NodeItem(QGraphicsItem):
    """One node: its title, its category and a dot per port. Read-only in E3a."""

    def __init__(self, node_id: int, title: str, category: str, inputs: list[str], outputs: list[str]) -> None:
        super().__init__()
        self.node_id = node_id
        self.title = title
        self.category = category
        self.inputs = inputs[:MAX_PORTS]
        self.outputs = outputs[:MAX_PORTS]
        self.height = HEADER_H + PORT_H * max(len(self.inputs), len(self.outputs), 1)

    def boundingRect(self) -> QRectF:  # noqa: N802 (Qt override)
        return QRectF(-5.0, -1.0, NODE_W + 10.0, self.height + 2.0)

    def port_pos(self, port: str, output: bool) -> QPointF:
        """The port's dot in scene coordinates."""
        ports = self.outputs if output else self.inputs
        at = ports.index(port) if port in ports else max(len(ports) - 1, 0)
        return self.mapToScene(QPointF(NODE_W if output else 0.0, HEADER_H + PORT_H * (at + 0.5)))

    def paint(self, painter: QPainter, option: QStyleOptionGraphicsItem, widget: QWidget | None = None) -> None:
        t = theme.current()
        painter.setRenderHint(QPainter.RenderHint.Antialiasing)
        painter.setPen(QPen(t.c("field_border"), 1.0))
        painter.setBrush(t.c("control_surface"))
        painter.drawRoundedRect(QRectF(0.0, 0.0, NODE_W, self.height), 6.0, 6.0)
        metrics = painter.fontMetrics()
        room = int(NODE_W - 16)
        painter.setPen(t.c("text"))
        painter.drawText(QRectF(8.0, 3.0, NODE_W - 16, 17.0), Qt.AlignmentFlag.AlignVCenter,
                         metrics.elidedText(self.title, Qt.TextElideMode.ElideRight, room))
        painter.setPen(t.c("text_dim"))
        painter.drawText(QRectF(8.0, 20.0, NODE_W - 16, 16.0), Qt.AlignmentFlag.AlignVCenter,
                         metrics.elidedText(self.category, Qt.TextElideMode.ElideRight, room))
        for ports, x, align in ((self.inputs, 0.0, Qt.AlignmentFlag.AlignLeft), (self.outputs, NODE_W, Qt.AlignmentFlag.AlignRight)):
            for i, port in enumerate(ports):
                y = HEADER_H + PORT_H * (i + 0.5)
                painter.setPen(Qt.PenStyle.NoPen)
                painter.setBrush(t.c("accent"))
                painter.drawEllipse(QPointF(x, y), 4.0, 4.0)
                if port not in ("in", "out"):  # the default ports need no label
                    painter.setPen(t.c("text_dim"))
                    half = NODE_W / 2 - 10
                    left = 8.0 if x == 0.0 else NODE_W / 2 + 2
                    painter.drawText(QRectF(left, y - PORT_H / 2, half, PORT_H), align | Qt.AlignmentFlag.AlignVCenter,
                                     metrics.elidedText(tr(port), Qt.TextElideMode.ElideRight, int(half)))


def edge_path(start: QPointF, end: QPointF) -> QPainterPath:
    path = QPainterPath(start)
    bend = max(30.0, abs(end.x() - start.x()) / 2)
    path.cubicTo(QPointF(start.x() + bend, start.y()), QPointF(end.x() - bend, end.y()), end)
    return path


class GraphView(QGraphicsView):
    """The canvas: drag to pan, wheel to zoom."""

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("vfx.canvas")
        self.graph_scene = QGraphicsScene(self)
        self.setScene(self.graph_scene)
        self.setDragMode(QGraphicsView.DragMode.ScrollHandDrag)
        self.setTransformationAnchor(QGraphicsView.ViewportAnchor.AnchorUnderMouse)
        self.nodes: dict[int, NodeItem] = {}
        self.edges: list[QGraphicsPathItem] = []
        self.fit_pending = False

    @property
    def zoom(self) -> float:
        return self.transform().m11()

    def set_zoom(self, value: float) -> None:
        value = max(MIN_ZOOM, min(MAX_ZOOM, value))
        self.scale(value / self.zoom, value / self.zoom)
        self.fit_pending = False

    def clear_graph(self) -> None:
        self.nodes = {}
        self.edges = []
        self.graph_scene.clear()
        self.graph_scene.setSceneRect(QRectF())
        self.fit_pending = False

    def set_graph(self, graph: dict[str, Any], names: dict[str, tuple[str, str, dict[str, str]]]) -> None:
        self.clear_graph()
        self.setBackgroundBrush(theme.current().c("panel_bg"))
        edges: list[tuple[int, str, int, str]] = []
        for e in _dicts(graph.get("edges"), MAX_EDGES):
            a, b = _int(e.get("from")), _int(e.get("to"))
            if a is not None and b is not None:
                edges.append((a, _text(e.get("fromPort")), b, _text(e.get("toPort"))))
        used_in: dict[int, set[str]] = {}
        used_out: dict[int, set[str]] = {}
        for a, from_port, b, to_port in edges:
            used_out.setdefault(a, set()).add(from_port)
            used_in.setdefault(b, set()).add(to_port)
        for n in _dicts(graph.get("nodes"), MAX_NODES):
            node_id = _int(n.get("id"))
            if node_id is None or node_id in self.nodes:
                continue
            kind = _text(n.get("kind"))
            end = kind.casefold()
            name, category, param_names = names.get(kind, ("", "", {}))
            inputs = used_in.get(node_id, set()) | (set() if end == "input" else {"in"})
            outputs = used_out.get(node_id, set()) | (set() if end == "output" else {"out"})
            title = tr(ENDS[end]) if end in ENDS else tr(name) if name else kind
            item = NodeItem(node_id, title, tr(category) if category else "", sorted(inputs), sorted(outputs))
            pos = n.get("pos")
            if isinstance(pos, list) and len(pos) == 2:
                item.setPos(_coord(pos[0]), _coord(pos[1]))
            params = n.get("params")
            lines = [title]
            if isinstance(params, dict):
                for key, value in list(params.items())[:MAX_TIP_PARAMS]:
                    if isinstance(value, (int, float)) and not isinstance(value, bool):
                        label = param_names.get(str(key), "")
                        lines.append(f"{tr(label) if label else _text(key)}: {_coord(value):g}")
            item.setToolTip(plain_tip(lines))
            self.nodes[node_id] = item
            self.graph_scene.addItem(item)
        pen = QPen(theme.current().c("text_dim"), 1.5)
        for a, from_port, b, to_port in edges:
            source, target = self.nodes.get(a), self.nodes.get(b)
            if source is None or target is None:
                continue
            line = QGraphicsPathItem(edge_path(source.port_pos(from_port, True), target.port_pos(to_port, False)))
            line.setPen(pen)
            line.setZValue(-1.0)
            self.edges.append(line)
            self.graph_scene.addItem(line)
        self.graph_scene.setSceneRect(self.graph_scene.itemsBoundingRect().adjusted(-40, -40, 40, 40))

    def fit(self) -> None:
        """Show the whole graph, never larger than life."""
        if not self.nodes:
            return
        if self.viewport().width() < 50 or not self.isVisible():
            self.fit_pending = True  # no size yet: fit when the panel gets one
            return
        self.resetTransform()
        rect = self.graph_scene.sceneRect()
        if rect.width() > self.viewport().width() or rect.height() > self.viewport().height():
            self.fitInView(rect, Qt.AspectRatioMode.KeepAspectRatio)
            if self.zoom < MIN_ZOOM:
                self.set_zoom(MIN_ZOOM)
        self.centerOn(rect.center())
        self.fit_pending = False

    def showEvent(self, event: QShowEvent) -> None:  # noqa: N802 (Qt override)
        super().showEvent(event)
        if self.fit_pending:
            self.fit()

    def resizeEvent(self, event: QResizeEvent) -> None:  # noqa: N802 (Qt override)
        super().resizeEvent(event)
        if self.fit_pending:
            self.fit()

    def wheelEvent(self, event: QWheelEvent) -> None:  # noqa: N802 (Qt override)
        steps = event.angleDelta().y() / 120.0
        if steps:
            self.set_zoom(self.zoom * 1.15 ** max(-10.0, min(10.0, steps)))
        event.accept()

    def automation_parts(self) -> list[tuple[str, QRect, str]]:
        """``vfx.node.<id>`` for the nodes in view, in this widget's coordinates."""
        view = self.viewport().rect()
        offset = self.viewport().pos()
        out: list[tuple[str, QRect, str]] = []
        for node_id, item in self.nodes.items():
            body = item.mapRectToScene(QRectF(0.0, 0.0, NODE_W, item.height))
            rect = self.mapFromScene(body).boundingRect().intersected(view)
            if not rect.isEmpty():
                out.append((f"vfx.node.{node_id}", rect.translated(offset), item.title))
        return out


class GraphList(QTreeWidget):
    def automation_parts(self) -> list[tuple[str, QRect, str]]:
        """``vfx.graph.<id>`` for the rows in view."""
        view = self.viewport().rect()
        offset = self.viewport().pos()
        out: list[tuple[str, QRect, str]] = []
        for i in range(self.topLevelItemCount()):
            item = self.topLevelItem(i)
            if item is None:
                continue
            rect = self.visualItemRect(item)
            if rect.isValid() and view.intersects(rect):
                out.append((f"vfx.graph.{item.data(0, ID_ROLE)}", rect.translated(offset), item.text(0)))
        return out


class VfxGraphPanel(QWidget):
    """Window ▸ VFX Graph."""

    def __init__(self, engine: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("panel.VFXGraph")
        self.engine = engine
        self.selected: str | None = None  # the graph id as text: a u64 does not survive a QVariant
        self.shown_graph: str | None = None
        self.watching = False
        self.names: dict[str, tuple[str, str, dict[str, str]]] = {}
        self._names_asked = False
        self._list_request = 0
        self._graph_request = 0
        self._graph: dict[str, Any] | None = None
        self._filled = False
        self.status = QLabel(self)
        self.status.setObjectName("vfx.status")
        self.status.setTextFormat(Qt.TextFormat.PlainText)
        self.status.setWordWrap(True)
        self.graphs = GraphList(self)
        self.graphs.setObjectName("vfx.graphs")
        self.graphs.setColumnCount(len(COLUMNS))
        self.graphs.setHeaderLabels([tr(c) for c in COLUMNS])
        self.graphs.setSelectionMode(QAbstractItemView.SelectionMode.SingleSelection)
        self.graphs.setRootIsDecorated(False)
        self.graphs.setUniformRowHeights(True)
        self.graphs.itemSelectionChanged.connect(self._selected)
        self.view = GraphView(self)
        self.fit_button = QPushButton(tr("Fit"), self)
        self.fit_button.setObjectName("vfx.fit")
        self.fit_button.clicked.connect(self.view.fit)
        split = QSplitter(Qt.Orientation.Vertical, self)
        split.addWidget(self.graphs)
        split.addWidget(self.view)
        split.setStretchFactor(0, 1)
        split.setStretchFactor(1, 3)
        split.setSizes([100, 300])  # most of the height to the canvas
        top = QHBoxLayout()
        top.addWidget(self.status, 1)
        top.addWidget(self.fit_button)
        layout = QVBoxLayout(self)
        layout.setContentsMargins(scale.px(8), scale.px(6), scale.px(8), scale.px(6))
        layout.addLayout(top)
        layout.addWidget(split, 1)
        self._update_status()

    # ----- reading the engine -----
    def watch(self, shown: bool) -> None:
        """Read while the panel is open."""
        self.watching = shown
        if shown:
            self.refresh()

    def project_changed(self) -> None:
        if self.watching:
            self.refresh()

    def refresh(self) -> None:
        if not getattr(self.engine, "running", False):
            return
        if not self._names_asked:
            self._names_asked = True
            self.engine.execute("effects.list", {"detail": True}, on_reply=self._take_names, on_error=self._no_names)
        self._list_request += 1
        request = self._list_request

        def reply(result: Any, _binary: Any) -> None:
            if request == self._list_request:
                self.set_graphs(result)

        def error(message: Any) -> None:
            if request == self._list_request:
                self.set_unavailable(str(message))

        self.engine.execute("vfx.graph.list", {}, on_reply=reply, on_error=error)

    def _take_names(self, result: Any, _binary: Any) -> None:
        self.names = effect_names(result)
        if self._graph is not None:
            self.view.set_graph(self._graph, self.names)

    def _no_names(self, _message: Any) -> None:
        self._names_asked = False

    def _read_graph(self) -> None:
        self._graph_request += 1
        request, wanted = self._graph_request, self.selected
        if wanted is None:
            return

        def reply(result: Any, _binary: Any) -> None:
            if request == self._graph_request and wanted == self.selected:
                self.set_graph(result)

        def error(message: Any) -> None:
            if request == self._graph_request and wanted == self.selected:
                self.set_unavailable(str(message))

        self.engine.execute("vfx.graph.list", {"graph": int(wanted)}, on_reply=reply, on_error=error)

    # ----- showing -----
    def _clear_graph(self) -> None:
        self._graph = None
        self.shown_graph = None
        self._graph_request += 1  # an answer on its way is no longer wanted
        self.view.clear_graph()

    def set_unavailable(self, message: str) -> None:
        self.graphs.blockSignals(True)
        self.graphs.clear()
        self.graphs.blockSignals(False)
        self.selected = None
        self._filled = False
        self._clear_graph()
        self.status.setText(message[:500])

    def set_graphs(self, result: Any) -> None:
        graphs = _dicts(result.get("graphs") if isinstance(result, dict) else None, MAX_GRAPHS)
        rows: list[tuple[str, list[str]]] = []
        for g in graphs:
            number = _int(g.get("id"))
            if number is None:
                continue
            clip = _int(g.get("clip"))
            rows.append((str(number), [
                _text(g.get("name")),
                str(_int(g.get("nodes")) or 0),
                str(_int(g.get("edges")) or 0),
                "" if clip is None else str(clip),
            ]))
        ids = [i for i, _ in rows]
        if self.selected not in ids:
            # a deleted graph stays deselected; only the first filling picks one by itself
            self.selected = ids[0] if ids and not self._filled else None
            self._clear_graph()
        self._filled = self._filled or bool(ids)
        self.graphs.blockSignals(True)
        self.graphs.clear()
        for graph_id, cells in rows:
            item = QTreeWidgetItem(cells)
            item.setData(0, ID_ROLE, graph_id)
            item.setToolTip(0, plain_tip(cells[:1]))
            self.graphs.addTopLevelItem(item)
            if graph_id == self.selected:
                item.setSelected(True)
        self.graphs.blockSignals(False)
        self._update_status()
        self._read_graph()

    def set_graph(self, result: Any) -> None:
        if not isinstance(result, dict) or str(_int(result.get("id"))) != self.selected:
            return
        new = self.shown_graph != self.selected
        if not new and result == self._graph:
            return  # nothing changed: keep the view as the user left it
        self._graph = result
        self.shown_graph = self.selected
        self.view.set_graph(result, self.names)
        self._update_status()
        if new:
            self.view.fit()

    def _selected(self) -> None:
        items = self.graphs.selectedItems()
        graph_id = str(items[0].data(0, ID_ROLE)) if items else None
        if graph_id == self.selected:
            return
        self.selected = graph_id
        self._clear_graph()
        self._update_status()
        self._read_graph()

    def _update_status(self) -> None:
        if self.graphs.topLevelItemCount() == 0:
            self.status.setText(tr("No VFX graphs in this project."))
        elif self.selected is None:
            self.status.setText(tr("Select a graph to see it."))
        else:
            self.status.setText("")
        self.fit_button.setEnabled(self.selected is not None)

    # ----- state for the control channel -----
    def ui_state(self) -> dict[str, Any]:
        return {"graph": None if self.selected is None else int(self.selected), "zoom": self.view.zoom}

    def set_ui_state(self, patch: dict[str, Any]) -> None:
        unknown = set(patch) - {"graph", "zoom"}
        if unknown:
            raise ValueError(f"unknown field {sorted(unknown)[0]!r}")
        zoom = patch.get("zoom")
        if "zoom" in patch and (isinstance(zoom, bool) or not isinstance(zoom, (int, float)) or not MIN_ZOOM <= zoom <= MAX_ZOOM):
            raise ValueError(f"zoom is a number from {MIN_ZOOM} to {MAX_ZOOM}")
        if "graph" in patch:
            if patch["graph"] is None:
                self.graphs.clearSelection()
            else:
                wanted = str(_int(patch["graph"]))
                for i in range(self.graphs.topLevelItemCount()):
                    item = self.graphs.topLevelItem(i)
                    if item is not None and item.data(0, ID_ROLE) == wanted:
                        self.graphs.setCurrentItem(item)
                        break
                else:
                    raise ValueError(f"no graph {patch['graph']!r} in the list")
        if zoom is not None:
            self.view.set_zoom(float(zoom))
