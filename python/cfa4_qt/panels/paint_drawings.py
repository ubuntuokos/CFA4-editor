"""Frame-by-frame drawing in the Paint effect's Effect Controls (CFA4-IMAGE-INTELLIGENCE-001 K4):
the drawing mode, the drawings of the clip on a strip, their commands and the onion skin.

The drawings are the project's (``paint.drawings``); the onion skin is the Program monitor's view
setting (``paint.onionSkin``).

Automation: ``effectControls.<i>.paint.<drawing|hold|strip|prevDrawing|…|onion|onionBefore|…>``.
"""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from PySide6.QtCore import QRectF, QSize, Signal
from PySide6.QtGui import QColor, QMouseEvent, QPainter, QPaintEvent, QPalette
from PySide6.QtWidgets import (
    QCheckBox,
    QColorDialog,
    QFormLayout,
    QGridLayout,
    QPushButton,
    QSizePolicy,
    QVBoxLayout,
    QWidget,
)

from ..design import scale
from ..i18n import N_, tr
from ..interaction.spin import CalcDoubleSpinBox, CalcSpinBox
from .program_paint import BrushSettings

MAX_HOLD = 10_000

# (object name, label, command)
BUTTONS: tuple[tuple[str, str, str], ...] = (
    ("prevDrawing", N_("Go to Previous Drawing"), "paint.previousDrawing"),
    ("nextDrawing", N_("Go to Next Drawing"), "paint.nextDrawing"),
    ("newDrawing", N_("New Drawing"), "paint.newDrawing"),
    ("copyDrawing", N_("Duplicate Drawing"), "paint.copyDrawing"),
    ("holdDrawing", N_("Hold Drawing"), "paint.holdDrawing"),
    ("deleteDrawing", N_("Delete Drawing"), "paint.deleteDrawing"),
)


class DrawingStrip(QWidget):
    """The clip's frames from left to right, a block per drawing, and the playhead. A click on a
    block asks for its first frame."""

    picked = Signal(int)  # timeline ticks

    def __init__(self, parent: QWidget) -> None:
        super().__init__(parent)
        self.frames = 0
        self.playhead = -1
        self.current: int | None = None
        # (first frame, frames shown, timeline ticks)
        self.blocks: list[tuple[int, int, int]] = []
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)
        self.setAccessibleName(tr("Drawings"))

    def sizeHint(self) -> QSize:
        return QSize(scale.px(160), scale.px(18))

    def set_drawings(self, reply: Any) -> None:
        """``paint.drawings``'s reply; anything malformed is left out."""
        data = reply if isinstance(reply, dict) else {}
        frames, here, current = data.get("clipFrames"), data.get("playheadFrame"), data.get("current")
        self.frames = frames if isinstance(frames, int) and frames > 0 else 0
        self.playhead = here if isinstance(here, int) else -1
        self.current = current if isinstance(current, int) else None
        drawings = data.get("drawings")
        self.blocks = []
        for d in drawings if isinstance(drawings, list) else []:
            if isinstance(d, dict):
                first, count, time = d.get("frame"), d.get("frames"), d.get("time")
                if isinstance(first, int) and isinstance(count, int) and isinstance(time, int):
                    self.blocks.append((first, count, time))
        self.update()

    def rect_of(self, first: int, count: int) -> QRectF:
        w = self.width() / max(1, self.frames)
        return QRectF(first * w, 0.0, max(2.0, count * w - 1.0), self.height())

    def mousePressEvent(self, e: QMouseEvent) -> None:
        for first, count, time in self.blocks:
            if self.rect_of(first, count).contains(e.position()):
                self.picked.emit(time)
                return

    def paintEvent(self, _e: QPaintEvent) -> None:
        p = QPainter(self)
        palette = self.palette()
        p.fillRect(self.rect(), palette.color(QPalette.ColorRole.Base))
        accent = palette.color(QPalette.ColorRole.Highlight)
        dim = QColor(accent)
        dim.setAlphaF(0.55)
        for i, (first, count, _time) in enumerate(self.blocks):
            p.fillRect(self.rect_of(first, count), accent if i == self.current else dim)
        if 0 <= self.playhead < self.frames:
            x = (self.playhead + 0.5) * self.width() / self.frames
            p.fillRect(QRectF(x, 0.0, 1.0, self.height()), palette.color(QPalette.ColorRole.Text))


class DrawingControls(QWidget):
    """Drawing mode, drawings and onion skin of one Paint effect."""

    def __init__(self, parent: QWidget, clip: int, effect: int, name: str, settings: BrushSettings,
                 send: Callable[[str, dict[str, Any]], None]) -> None:
        super().__init__(parent)
        self.clip, self.effect = clip, effect
        self.settings, self.send = settings, send
        v = QVBoxLayout(self)
        v.setContentsMargins(0, 0, 0, 0)
        v.setSpacing(scale.px(3))

        self.mode = QCheckBox(tr("Frame-by-frame drawing"), self)
        self.mode.setObjectName(f"{name}.paint.drawing")
        self.mode.setToolTip(tr("Keys while painting: , previous drawing, . next drawing, N new drawing, O onion skin."))
        self.mode.setChecked(settings.drawing)
        v.addWidget(self.mode)

        self.body = QWidget(self)
        body = QVBoxLayout(self.body)
        body.setContentsMargins(0, 0, 0, 0)
        body.setSpacing(scale.px(3))
        v.addWidget(self.body)
        self.body.setVisible(settings.drawing)
        self.mode.toggled.connect(self._set_mode)

        form = QFormLayout()
        form.setContentsMargins(0, 0, 0, 0)
        form.setVerticalSpacing(scale.px(2))
        self.hold = CalcSpinBox(self.body)
        self.hold.setObjectName(f"{name}.paint.hold")
        self.hold.setRange(1, MAX_HOLD)
        self.hold.setKeyboardTracking(False)
        self.hold.setValue(settings.hold)
        self.hold.valueChanged.connect(lambda value: setattr(self.settings, "hold", int(value)))
        form.addRow(tr("Frames per drawing"), self.hold)
        body.addLayout(form)

        self.strip = DrawingStrip(self.body)
        self.strip.setObjectName(f"{name}.paint.strip")
        self.strip.picked.connect(lambda t: self.send("playhead.set", {"time": t}))
        body.addWidget(self.strip)

        grid = QGridLayout()
        grid.setContentsMargins(0, 0, 0, 0)
        self.buttons: dict[str, QPushButton] = {}
        for i, (key, label, command) in enumerate(BUTTONS):
            button = QPushButton(tr(label), self.body)
            button.setObjectName(f"{name}.paint.{key}")
            button.clicked.connect(lambda _c=False, c=command: self._run(c))
            grid.addWidget(button, i // 2, i % 2)
            self.buttons[key] = button
        body.addLayout(grid)

        self.onion = QCheckBox(tr("Onion Skin"), self.body)
        self.onion.setObjectName(f"{name}.paint.onion")
        self.onion.toggled.connect(lambda on: self._onion("enabled", bool(on)))
        body.addWidget(self.onion)
        skin = QFormLayout()
        skin.setContentsMargins(0, 0, 0, 0)
        skin.setVerticalSpacing(scale.px(2))
        self.counts: dict[str, CalcSpinBox] = {}
        for key, object_name, label in (("before", "onionBefore", N_("Drawings before")),
                                        ("after", "onionAfter", N_("Drawings after"))):
            box = CalcSpinBox(self.body)
            box.setObjectName(f"{name}.paint.{object_name}")
            box.setRange(0, 5)
            box.setKeyboardTracking(False)
            box.setValue(2)
            box.valueChanged.connect(lambda value, k=key: self._onion(k, int(value)))
            skin.addRow(tr(label), box)
            self.counts[key] = box
        self.amounts: dict[str, CalcDoubleSpinBox] = {}
        for key, object_name, label, value in (("strength", "onionStrength", N_("Onion skin opacity"), 0.6),
                                               ("step", "onionStep", N_("Fade per drawing"), 0.65)):
            amount = CalcDoubleSpinBox(self.body)
            amount.setObjectName(f"{name}.paint.{object_name}")
            amount.setRange(0.0, 1.0)
            amount.setSingleStep(0.05)
            amount.setKeyboardTracking(False)
            amount.setValue(value)
            amount.valueChanged.connect(lambda v_, k=key: self._onion(k, float(v_)))
            skin.addRow(tr(label), amount)
            self.amounts[key] = amount
        self.colors: dict[str, QPushButton] = {}
        self.color_values: dict[str, QColor] = {}
        for key, object_name, label in (("beforeColor", "onionBeforeColor", N_("Colour before")),
                                        ("afterColor", "onionAfterColor", N_("Colour after"))):
            button = QPushButton(self.body)
            button.setObjectName(f"{name}.paint.{object_name}")
            button.setAccessibleName(tr(label))
            button.clicked.connect(lambda _c=False, k=key: self._pick_color(k))
            skin.addRow(tr(label), button)
            self.colors[key] = button
        body.addLayout(skin)
        self.below = QCheckBox(tr("Under the current drawing"), self.body)
        self.below.setObjectName(f"{name}.paint.onionBelow")
        self.below.toggled.connect(lambda on: self._onion("below", bool(on)))
        body.addWidget(self.below)

    def _set_mode(self, on: bool) -> None:
        self.settings.drawing = on
        self.body.setVisible(on)

    def _run(self, command: str) -> None:
        params: dict[str, Any] = {"clip": self.clip, "effect": self.effect}
        if command == "paint.holdDrawing":
            params["frames"] = self.hold.value()
        self.send(command, params)

    def _onion(self, key: str, value: Any) -> None:
        self.send("paint.onionSkin", {key: value})

    def _pick_color(self, key: str) -> None:
        color = QColorDialog.getColor(self.color_values.get(key, QColor()), self, tr("Onion skin colour"))
        if color.isValid():
            self._onion(key, [color.redF(), color.greenF(), color.blueF()])

    def set_drawings(self, reply: Any) -> None:
        self.strip.set_drawings(reply)
        on_one = self.strip.current is not None
        for key in ("copyDrawing", "holdDrawing", "deleteDrawing"):
            self.buttons[key].setEnabled(on_one)

    def set_onion(self, onion: Any) -> None:
        """Show the monitor's onion skin settings without sending them back."""
        if not isinstance(onion, dict):
            return
        widgets: list[tuple[Any, str]] = [(self.onion, "enabled"), (self.below, "below")]
        widgets += [(box, key) for key, box in self.counts.items()]
        widgets += [(box, key) for key, box in self.amounts.items()]
        for widget, key in widgets:
            value = onion.get(key)
            if not isinstance(value, (bool, int, float)):
                continue
            widget.blockSignals(True)
            if isinstance(widget, QCheckBox):
                widget.setChecked(bool(value))
            elif isinstance(widget, CalcSpinBox):
                widget.setValue(int(value))
            else:
                widget.setValue(float(value))
            widget.blockSignals(False)
        for key, button in self.colors.items():
            rgb = onion.get(key)
            if isinstance(rgb, list) and len(rgb) == 3 and all(isinstance(c, (int, float)) for c in rgb):
                color = QColor.fromRgbF(*(min(1.0, max(0.0, float(c))) for c in rgb))
                self.color_values[key] = color
                button.setText(color.name())
                button.setStyleSheet(f"border-left: {scale.px(10)}px solid {color.name()};")
