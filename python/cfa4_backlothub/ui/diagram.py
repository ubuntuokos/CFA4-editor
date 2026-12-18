"""The flow diagram: the states of the task flow as boxes, the transitions as arrows, the task's state highlighted."""

from __future__ import annotations

from collections.abc import Mapping
from typing import Any

from PySide6.QtCore import QPointF, QRectF, Qt
from PySide6.QtGui import QColor, QPainter, QPen, QPolygonF
from PySide6.QtWidgets import QWidget

from cfa4_qt import theme

from .layout import layers

BOX_W, BOX_H, GAP_X, GAP_Y, PAD = 96, 30, 36, 14, 12


class FlowDiagram(QWidget):
    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("backlot.flow_diagram")
        self._definition: Mapping[str, Any] = {}
        self._current: str | None = None
        self._boxes: dict[str, QRectF] = {}
        self.setMinimumHeight(120)

    def set_flow(self, definition: Mapping[str, Any], current: str | None) -> None:
        self._definition, self._current = definition, current
        self._boxes = {}
        for col, names in enumerate(layers(definition)):
            for row, name in enumerate(names):
                self._boxes[name] = QRectF(PAD + col * (BOX_W + GAP_X), PAD + row * (BOX_H + GAP_Y), BOX_W, BOX_H)
        width = int(max((b.right() for b in self._boxes.values()), default=0) + PAD)
        height = int(max((b.bottom() for b in self._boxes.values()), default=0) + PAD)
        self.setMinimumSize(width, max(height, 120))
        self.update()

    def state_boxes(self) -> dict[str, QRectF]:
        return dict(self._boxes)

    def current_state(self) -> str | None:
        return self._current

    def ui_state(self) -> dict[str, Any]:
        return {"current": self._current, "states": list(self._boxes)}

    def paintEvent(self, _event: object) -> None:  # noqa: N802
        t = theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        line = QPen(QColor(t.text), 1)
        for tr in self._definition.get("transitions", []):
            dst = self._boxes.get(str(tr.get("to")))
            for src_name in tr.get("from", []):
                src = self._boxes.get(str(src_name))
                if src is None or dst is None or src is dst:
                    continue
                p.setPen(line)
                a = QPointF(src.right(), src.center().y()) if dst.left() > src.left() else QPointF(src.left(), src.center().y())
                b = QPointF(dst.left(), dst.center().y()) if dst.left() > src.left() else QPointF(dst.right(), dst.center().y())
                p.drawLine(a, b)
                sign = 1 if b.x() >= a.x() else -1
                p.setBrush(QColor(t.text))
                p.drawPolygon(QPolygonF([b, QPointF(b.x() - 6 * sign, b.y() - 3), QPointF(b.x() - 6 * sign, b.y() + 3)]))
        for name, box in self._boxes.items():
            on = name == self._current
            p.setPen(QPen(QColor(t.accent), 2 if on else 1))
            p.setBrush(QColor(t.accent) if on else QColor(t.panel_bg))
            p.drawRoundedRect(box, 4, 4)
            p.setPen(QColor(t.text))
            p.drawText(box, int(Qt.AlignmentFlag.AlignCenter), name)
        p.end()
