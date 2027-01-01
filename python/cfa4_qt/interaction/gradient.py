"""The multi-stop gradient editor (CFA4-BUI-ADAPTATION-001 C2): a bar with one handle per colour
stop, and the selected stop's position and colour as numbers.

Click the bar to add a stop, drag a handle to move it, double-click it (or press Enter) for its
colour, Delete removes it, the arrows move it (Shift in finer steps). Esc during a drag takes the
drag back. A gradient holds 2 to 32 stops; the editor keeps no state of its own beyond the drag."""

from __future__ import annotations

import itertools
from typing import Any

from PySide6.QtCore import QPointF, QRectF, Qt, Signal
from PySide6.QtGui import QColor, QKeyEvent, QLinearGradient, QMouseEvent, QPainter, QPaintEvent, QPen, QPolygonF
from PySide6.QtWidgets import QHBoxLayout, QPushButton, QSizePolicy, QVBoxLayout, QWidget

from .. import theme
from ..design import content, scale
from ..i18n import tr
from .color import get_color, to_hex
from .spin import CalcDoubleSpinBox

STOPS_MIN = 2
STOPS_MAX = 32

_gestures = itertools.count(1)

Stop = list[float]  # position 0..1, r, g, b, a (all 0..1)


def stops_of(value: Any) -> list[Stop]:
    """``value`` as sorted, usable stops; anything else is an empty list."""
    if not isinstance(value, list):
        return []
    out: list[Stop] = []
    for item in value[:STOPS_MAX]:
        if isinstance(item, list) and len(item) == 5 and all(isinstance(v, (int, float)) and 0.0 <= v <= 1.0 for v in item):
            out.append([float(v) for v in item])
    return sorted(out, key=lambda s: s[0]) if len(out) >= STOPS_MIN else []


def colour_of(stop: Stop) -> QColor:
    return QColor.fromRgbF(stop[1], stop[2], stop[3], stop[4])


def colour_at(stops: list[Stop], position: float) -> list[float]:
    """The colour (r, g, b, a) the ramp shows at ``position``, used for a new stop."""
    below = stops[0]
    for above in stops[1:]:
        if position < above[0]:
            span = above[0] - below[0]
            f = 1.0 if span <= 1e-6 else max(0.0, min(1.0, (position - below[0]) / span))
            return [below[i] + (above[i] - below[i]) * f for i in range(1, 5)]
        below = above
    return below[1:]


class GradientBar(QWidget):
    """``changed`` (stops, gesture key, first) while editing, ``cancelled`` (key) on Esc."""

    changed = Signal(object, str, bool)
    cancelled = Signal(str)
    selected = Signal()
    colour_requested = Signal()

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("graphics.gradient.bar")
        self.setAccessibleName(tr("Gradient stops"))
        self.setFocusPolicy(Qt.FocusPolicy.StrongFocus)
        self.setMinimumSize(scale.px(120), scale.px(34))
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)
        self.stops: list[Stop] = []
        self.current = 0
        self._key: str | None = None  # the running drag
        self._sent = False
        self._before: list[Stop] = []

    def dragging(self) -> bool:
        return self._key is not None

    def set_stops(self, stops: list[Stop]) -> None:
        if self.dragging():
            return
        self.stops = [list(s) for s in stops]
        self.current = max(0, min(self.current, len(self.stops) - 1))
        self.update()
        self.selected.emit()

    def _bar(self) -> QRectF:
        return QRectF(6, 2, max(1, self.width() - 12), self.height() - 14)

    def _x(self, position: float) -> float:
        bar = self._bar()
        return bar.left() + position * bar.width()

    def _position(self, x: float) -> float:
        bar = self._bar()
        return round(max(0.0, min(1.0, (x - bar.left()) / bar.width())), 4)

    def paintEvent(self, _e: QPaintEvent) -> None:
        t = theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        bar = self._bar()
        if self.stops:
            ramp = QLinearGradient(bar.topLeft(), bar.topRight())
            for stop in self.stops:
                ramp.setColorAt(stop[0], colour_of(stop))
            p.fillRect(bar, ramp)
        p.setPen(QPen(t.c("text_faint"), 1))
        p.setBrush(Qt.BrushStyle.NoBrush)
        p.drawRect(bar)
        for i, stop in enumerate(self.stops):
            x = self._x(stop[0])
            y = bar.bottom() + 1
            handle = QPolygonF([QPointF(x, y), QPointF(x - 5, y + 9), QPointF(x + 5, y + 9)])
            colour = colour_of(stop)
            colour.setAlpha(255)
            p.setBrush(colour)
            chosen = i == self.current
            p.setPen(QPen(QColor(content.ON_CONTENT) if chosen else t.c("text_faint"), 2 if chosen else 1))
            p.drawPolygon(handle)
        if self.hasFocus():
            p.setBrush(Qt.BrushStyle.NoBrush)
            p.setPen(QPen(self.palette().highlight().color(), 1))
            p.drawRect(self.rect().adjusted(0, 0, -1, -1))

    def _hit(self, x: float) -> int | None:
        near = [(abs(self._x(s[0]) - x), i != self.current, i) for i, s in enumerate(self.stops)]
        near = [n for n in near if n[0] <= 6]
        return min(near)[2] if near else None

    def _emit(self, key: str, first: bool) -> None:
        self.changed.emit([list(s) for s in self.stops], key, first)
        self.update()
        self.selected.emit()

    def _sort(self) -> None:
        stop = self.stops[self.current]
        self.stops.sort(key=lambda s: s[0])
        self.current = next(i for i, s in enumerate(self.stops) if s is stop)

    def _new_key(self) -> str:
        return f"gradient:{next(_gestures)}"

    def edit(self, position: float | None = None, colour: list[float] | None = None) -> None:
        """One typed or chosen change of the selected stop, its own undo step."""
        if not self.stops:
            return
        if position is not None:
            self.stops[self.current][0] = max(0.0, min(1.0, position))
        if colour is not None:
            self.stops[self.current][1:] = colour
        self._sort()
        self._emit(self._new_key(), True)

    def add(self, position: float) -> None:
        if not self.stops or len(self.stops) >= STOPS_MAX:
            return
        stop = [position, *colour_at(self.stops, position)]
        self.stops.append(stop)
        self.current = len(self.stops) - 1
        self._sort()

    def remove(self) -> None:
        if len(self.stops) > STOPS_MIN:
            del self.stops[self.current]
            self.current = min(self.current, len(self.stops) - 1)
            self._emit(self._new_key(), True)

    def mousePressEvent(self, e: QMouseEvent) -> None:
        if e.button() != Qt.MouseButton.LeftButton or not self.stops:
            return
        self._before = [list(s) for s in self.stops]
        hit = self._hit(e.position().x())
        key, self._sent = self._new_key(), False
        if hit is None:
            if len(self.stops) >= STOPS_MAX:
                return
            self.add(self._position(e.position().x()))
            self._key = key
            self._emit(key, True)
            self._sent = True
        else:
            self.current = hit
            self._key = key
            self.update()
            self.selected.emit()

    def mouseMoveEvent(self, e: QMouseEvent) -> None:
        if self._key is None or not e.buttons() & Qt.MouseButton.LeftButton:
            return
        position = self._position(e.position().x())
        if position == self.stops[self.current][0]:
            return
        self.stops[self.current][0] = position
        self._sort()
        self._emit(self._key, not self._sent)
        self._sent = True

    def mouseReleaseEvent(self, _e: QMouseEvent) -> None:
        self._key = None

    def mouseDoubleClickEvent(self, e: QMouseEvent) -> None:
        if self._hit(e.position().x()) is not None:
            self._key = None
            self.colour_requested.emit()

    def keyPressEvent(self, e: QKeyEvent) -> None:
        key = e.key()
        if key == Qt.Key.Key_Escape and self._key is not None:
            gesture, self._key = self._key, None
            self.set_stops(self._before)
            if self._sent:
                self.cancelled.emit(gesture)
        elif key in (Qt.Key.Key_Delete, Qt.Key.Key_Backspace):
            self.remove()
        elif key in (Qt.Key.Key_Return, Qt.Key.Key_Enter):
            self.colour_requested.emit()
        elif key in (Qt.Key.Key_Left, Qt.Key.Key_Right) and self.stops:
            step = 0.001 if e.modifiers() & Qt.KeyboardModifier.ShiftModifier else 0.01
            self.edit(position=round(self.stops[self.current][0] + (step if key == Qt.Key.Key_Right else -step), 4))
        elif key in (Qt.Key.Key_PageUp, Qt.Key.Key_PageDown) and self.stops:
            self.current = (self.current + (1 if key == Qt.Key.Key_PageDown else -1)) % len(self.stops)
            self.update()
            self.selected.emit()
        else:
            super().keyPressEvent(e)


class GradientEditor(QWidget):
    """The bar, the selected stop's position (percent) and colour, add and remove."""

    changed = Signal(object, str, bool)
    cancelled = Signal(str)

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("graphics.gradient")
        outer = QVBoxLayout(self)
        outer.setContentsMargins(0, 0, 0, 0)
        self.bar = GradientBar(self)
        self.bar.changed.connect(self.changed)
        self.bar.cancelled.connect(self.cancelled)
        self.bar.selected.connect(self._show)
        self.bar.colour_requested.connect(self.pick)
        outer.addWidget(self.bar)
        row = QHBoxLayout()
        outer.addLayout(row)
        self.position = CalcDoubleSpinBox(self)
        self.position.setObjectName("graphics.gradient.position")
        self.position.setAccessibleName(tr("Stop position"))
        self.position.setRange(0.0, 100.0)
        self.position.setDecimals(1)
        self.position.setSuffix(" %")
        self.position.valueChanged.connect(self._typed)
        row.addWidget(self.position)
        self.colour = QPushButton(self)
        self.colour.setObjectName("graphics.gradient.colour")
        self.colour.setAccessibleName(tr("Stop color"))
        self.colour.setFixedSize(scale.px(34), scale.px(20))
        self.colour.clicked.connect(self.pick)
        row.addWidget(self.colour)
        self.add_button = QPushButton("+", self)
        self.add_button.setObjectName("graphics.gradient.add")
        self.add_button.setAccessibleName(tr("Add stop"))
        self.add_button.setToolTip(tr("Add stop"))
        self.add_button.setFixedWidth(scale.px(28))
        self.add_button.clicked.connect(self._add)
        row.addWidget(self.add_button)
        self.remove_button = QPushButton("−", self)
        self.remove_button.setObjectName("graphics.gradient.remove")
        self.remove_button.setAccessibleName(tr("Remove stop"))
        self.remove_button.setToolTip(tr("Remove stop"))
        self.remove_button.setFixedWidth(scale.px(28))
        self.remove_button.clicked.connect(self.bar.remove)
        row.addWidget(self.remove_button)
        row.addStretch(1)

    def set_stops(self, stops: list[Stop]) -> None:
        self.bar.set_stops(stops)

    def _show(self) -> None:
        stops = self.bar.stops
        if not stops:
            return
        stop = stops[self.bar.current]
        self.position.blockSignals(True)
        self.position.setValue(stop[0] * 100.0)
        self.position.blockSignals(False)
        colour = colour_of(stop)
        self.colour.setStyleSheet(f"QPushButton {{ background: {colour.name()}; border: 1px solid {theme.current().field_border}; border-radius: 2px; }}")
        self.colour.setToolTip(to_hex(colour, True))
        self.add_button.setEnabled(len(stops) < STOPS_MAX)
        self.remove_button.setEnabled(len(stops) > STOPS_MIN)

    def _typed(self, percent: float) -> None:
        self.bar.edit(position=percent / 100.0)

    def _add(self) -> None:
        """A stop in the middle of the widest gap."""
        stops = self.bar.stops
        if len(stops) < STOPS_MIN or len(stops) >= STOPS_MAX:
            return
        low, high = max(zip(stops, stops[1:], strict=False), key=lambda pair: pair[1][0] - pair[0][0])
        self.bar.add((low[0] + high[0]) / 2)
        self.changed.emit([list(s) for s in self.bar.stops], self.bar._new_key(), True)
        self.bar.update()
        self._show()

    def pick(self) -> None:
        stops = self.bar.stops
        if not stops:
            return
        chosen = get_color(colour_of(stops[self.bar.current]), self.window(), tr("Stop color"), alpha=True)
        if chosen.isValid():
            self.bar.edit(colour=[chosen.redF(), chosen.greenF(), chosen.blueF(), chosen.alphaF()])


__all__ = ["STOPS_MAX", "STOPS_MIN", "GradientBar", "GradientEditor", "colour_at", "stops_of"]
