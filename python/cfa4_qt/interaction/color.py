"""The one colour picker (CFA4-BUI-ADAPTATION-001 C1): a hue and saturation disc with a
brightness slider, RGB, HSV, HSL, alpha and hex fields, copy and paste, the recently used colours
and a live preview. The values shown are the encoded (display) values the project stores; the
picker converts no colour space."""

from __future__ import annotations

import itertools
import math
from collections.abc import Callable
from typing import Any

from PySide6.QtCore import QPointF, QRectF, Qt, Signal
from PySide6.QtGui import QColor, QConicalGradient, QGuiApplication, QKeyEvent, QMouseEvent, QPainter, QPaintEvent, QPen, QRadialGradient
from PySide6.QtWidgets import (
    QDialog,
    QDialogButtonBox,
    QGridLayout,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QPushButton,
    QSlider,
    QToolButton,
    QVBoxLayout,
    QWidget,
)

from ..design import content, scale
from ..i18n import tr
from .spin import CalcSpinBox

RECENT_MAX = 16
RECENT_KEY = "appearance.recentColors"


def to_hex(c: QColor, alpha: bool) -> str:
    """``#rrggbb``, or ``#rrggbbaa`` with ``alpha``."""
    text = f"#{c.red():02x}{c.green():02x}{c.blue():02x}"
    return f"{text}{c.alpha():02x}" if alpha else text


def from_hex(text: str) -> QColor | None:
    """``#rrggbb`` or ``#rrggbbaa`` (the ``#`` is optional); anything else is ``None``."""
    digits = text.strip().removeprefix("#")
    if len(digits) not in (6, 8) or any(ch not in "0123456789abcdefABCDEF" for ch in digits):
        return None
    alpha = int(digits[6:8], 16) if len(digits) == 8 else 255
    return QColor(int(digits[0:2], 16), int(digits[2:4], 16), int(digits[4:6], 16), alpha)


class HueDisc(QWidget):
    """Hue around the disc, saturation from the centre out. Left and Right turn the hue, Up and
    Down change the saturation (Shift in single steps)."""

    picked = Signal(float, float)  # hue 0..1, saturation 0..1

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("colorPicker.disc")
        self.setAccessibleName(tr("Hue and saturation"))
        self.setFocusPolicy(Qt.FocusPolicy.StrongFocus)
        self.setFixedSize(scale.px(180), scale.px(180))
        self.hue = 0.0
        self.saturation = 0.0

    def set_values(self, hue: float, saturation: float) -> None:
        self.hue, self.saturation = hue, saturation
        self.update()

    def _circle(self) -> tuple[QPointF, float]:
        r = min(self.width(), self.height()) / 2 - 6
        return QPointF(self.width() / 2, self.height() / 2), max(1.0, r)

    def paintEvent(self, _e: QPaintEvent) -> None:
        centre, r = self._circle()
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        ring = QConicalGradient(centre, 0)
        for i in range(13):
            ring.setColorAt(i / 12, QColor.fromHsvF(i / 12 % 1.0, 1.0, 1.0))
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(ring)
        p.drawEllipse(centre, r, r)
        fade = QRadialGradient(centre, r)
        white = QColor.fromHsvF(0.0, 0.0, 1.0)
        fade.setColorAt(0.0, white)
        white.setAlpha(0)
        fade.setColorAt(1.0, white)
        p.setBrush(fade)
        p.drawEllipse(centre, r, r)
        angle = self.hue * math.tau
        puck = centre + QPointF(math.cos(angle), -math.sin(angle)) * (self.saturation * r)
        p.setBrush(Qt.BrushStyle.NoBrush)
        p.setPen(QPen(QColor(content.ON_CONTENT), 3))
        p.drawEllipse(puck, 5, 5)
        p.setPen(QPen(QColor.fromHsvF(0.0, 0.0, 0.0), 1))
        p.drawEllipse(puck, 6.5, 6.5)
        if self.hasFocus():
            p.setPen(QPen(self.palette().highlight().color(), 2))
            p.drawEllipse(centre, r + 4, r + 4)

    def _pick(self, at: QPointF) -> None:
        centre, r = self._circle()
        d = at - centre
        hue = math.atan2(-d.y(), d.x()) / math.tau % 1.0
        self.set_values(hue, min(1.0, math.hypot(d.x(), d.y()) / r))
        self.picked.emit(self.hue, self.saturation)

    def mousePressEvent(self, e: QMouseEvent) -> None:
        if e.button() == Qt.MouseButton.LeftButton:
            self._pick(e.position())

    def mouseMoveEvent(self, e: QMouseEvent) -> None:
        if e.buttons() & Qt.MouseButton.LeftButton:
            self._pick(e.position())

    def keyPressEvent(self, e: QKeyEvent) -> None:
        fine = bool(e.modifiers() & Qt.KeyboardModifier.ShiftModifier)
        turn, grow = (1 / 360, 0.01) if fine else (10 / 360, 0.05)
        key = e.key()
        if key in (Qt.Key.Key_Left, Qt.Key.Key_Right):
            self.hue = (self.hue + (turn if key == Qt.Key.Key_Left else -turn)) % 1.0
        elif key in (Qt.Key.Key_Up, Qt.Key.Key_Down):
            self.saturation = max(0.0, min(1.0, self.saturation + (grow if key == Qt.Key.Key_Up else -grow)))
        else:
            super().keyPressEvent(e)
            return
        self.update()
        self.picked.emit(self.hue, self.saturation)


class _Swatch(QWidget):
    """A colour over a checkerboard, so that its alpha shows."""

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.colour = QColor.fromHsvF(0.0, 0.0, 0.0)
        self.setMinimumSize(scale.px(60), scale.px(28))

    def set_colour(self, c: QColor) -> None:
        self.colour = QColor(c)
        self.update()

    def paintEvent(self, _e: QPaintEvent) -> None:
        p = QPainter(self)
        cell = 6
        light, dark = QColor.fromHsvF(0.0, 0.0, 0.8), QColor.fromHsvF(0.0, 0.0, 0.5)
        for y in range(0, self.height(), cell):
            for x in range(0, self.width(), cell):
                p.fillRect(QRectF(x, y, cell, cell), light if (x // cell + y // cell) % 2 else dark)
        p.fillRect(self.rect(), self.colour)


class ColorPickerDialog(QDialog):
    """``previewed`` fires for every change while the dialog is open; :meth:`color` is the
    colour now shown."""

    previewed = Signal(QColor)

    def __init__(self, initial: QColor, parent: QWidget | None, title: str, *, alpha: bool,
                 recent: list[str] | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("colorPicker")
        self.setWindowTitle(title)
        self.alpha = alpha
        start = QColor(initial) if initial.isValid() else QColor.fromHsvF(0.0, 0.0, 0.0)
        if not alpha:
            start.setAlpha(255)
        self._rgba = (start.red(), start.green(), start.blue(), start.alpha())
        # hue and saturation are kept apart from the RGB value: grey and black have no hue of
        # their own, and dragging through them must not reset the disc
        self._hue = max(0.0, start.hsvHueF())
        self._saturation = start.hsvSaturationF()
        self._filling = False

        outer = QVBoxLayout(self)
        top = QHBoxLayout()
        outer.addLayout(top)
        self.disc = HueDisc(self)
        self.disc.picked.connect(self._disc_picked)
        top.addWidget(self.disc)
        self.value_slider = QSlider(Qt.Orientation.Vertical, self)
        self.value_slider.setObjectName("colorPicker.value")
        self.value_slider.setAccessibleName(tr("Brightness"))
        self.value_slider.setRange(0, 255)
        self.value_slider.valueChanged.connect(self._value_picked)
        top.addWidget(self.value_slider)

        grid = QGridLayout()
        top.addLayout(grid)
        self.fields: dict[str, CalcSpinBox] = {}
        rows: list[tuple[str, int]] = [("R", 255), ("G", 255), ("B", 255)]
        hsv: list[tuple[str, int]] = [("H", 359), ("S", 100), ("V", 100)]
        hsl: list[tuple[str, int]] = [("HSL H", 359), ("HSL S", 100), ("L", 100)]
        for column, group in enumerate((rows, hsv, hsl)):
            for row, (name, top_value) in enumerate(group):
                grid.addWidget(QLabel(name.removeprefix("HSL "), self), row, column * 2)
                grid.addWidget(self._field(name, top_value), row, column * 2 + 1)
        if alpha:
            grid.addWidget(QLabel("A", self), 3, 0)
            grid.addWidget(self._field("A", 255), 3, 1)
        grid.addWidget(QLabel(tr("Hex value"), self), 4, 0)
        self.hex = QLineEdit(self)
        self.hex.setObjectName("colorPicker.hex")
        self.hex.setAccessibleName(tr("Hex value"))
        self.hex.setMaxLength(9)
        self.hex.editingFinished.connect(self._hex_typed)
        grid.addWidget(self.hex, 4, 1, 1, 3)
        buttons = QHBoxLayout()
        for name, label, slot in (("copy", "Copy", self.copy), ("paste", "Paste", self.paste)):
            b = QPushButton(tr(label), self)
            b.setObjectName(f"colorPicker.{name}")
            b.setAutoDefault(False)
            b.clicked.connect(slot)
            buttons.addWidget(b)
        grid.addLayout(buttons, 4, 4, 1, 2)

        swatches = QHBoxLayout()
        outer.addLayout(swatches)
        before = _Swatch(self)
        before.set_colour(start)
        before.setToolTip(tr("Before"))
        self.after = _Swatch(self)
        self.after.setToolTip(tr("After"))
        swatches.addWidget(before)
        swatches.addWidget(self.after)

        self.recent_row = QHBoxLayout()
        outer.addLayout(self.recent_row)
        self.recent_row.addWidget(QLabel(tr("Recent colors"), self))
        self.recent_row.addStretch(1)
        self.set_recent(recent or [])

        note = QLabel(tr("The values are display (encoded) values."), self)
        note.setWordWrap(True)
        outer.addWidget(note)
        box = QDialogButtonBox(QDialogButtonBox.StandardButton.Ok | QDialogButtonBox.StandardButton.Cancel, self)
        box.accepted.connect(self.accept)
        box.rejected.connect(self.reject)
        outer.addWidget(box)
        self._show()

    def set_recent(self, recent: list[str]) -> None:
        """Show the recently used colours (replacing the chips shown before)."""
        for old in self.findChildren(QToolButton):
            self.recent_row.removeWidget(old)
            old.setParent(None)
            old.deleteLater()
        for i, text in enumerate(recent[:RECENT_MAX]):
            c = from_hex(text)
            if c is None:
                continue
            chip = QToolButton(self)
            chip.setObjectName(f"colorPicker.recent.{i}")
            chip.setAccessibleName(to_hex(c, self.alpha))
            chip.setToolTip(to_hex(c, self.alpha))
            chip.setFixedSize(scale.px(18), scale.px(18))
            chip.setStyleSheet(f"QToolButton {{ background: {c.name()}; }}")
            chip.clicked.connect(lambda _=False, colour=c: self.set_color(colour))
            self.recent_row.insertWidget(self.recent_row.count() - 1, chip)

    def _field(self, name: str, top: int) -> CalcSpinBox:
        spin = CalcSpinBox(self)
        spin.setObjectName(f"colorPicker.{name.replace(' ', '')}")
        spin.setAccessibleName(name)
        spin.setRange(0, top)
        spin.valueChanged.connect(lambda _v, field=name: self._field_typed(field))
        self.fields[name] = spin
        return spin

    def color(self) -> QColor:
        return QColor(*self._rgba)

    def set_color(self, c: QColor) -> None:
        """Take ``c`` (its alpha only where alpha is allowed)."""
        alpha = c.alpha() if self.alpha else 255
        if c.hsvHueF() >= 0.0 and c.value() > 0:
            self._hue = c.hsvHueF()
        if c.value() > 0:
            self._saturation = c.hsvSaturationF()
        self._set((c.red(), c.green(), c.blue(), alpha))

    def _set(self, rgba: tuple[int, int, int, int]) -> None:
        changed = rgba != self._rgba
        self._rgba = rgba
        self._show()
        if changed:
            self.previewed.emit(self.color())

    def _show(self) -> None:
        c = self.color()
        hue = round(self._hue * 360) % 360
        hsl_hue = c.hslHue() if c.hslHue() >= 0 else hue
        values = {"R": c.red(), "G": c.green(), "B": c.blue(), "A": c.alpha(), "H": hue,
                  "S": round(self._saturation * 100), "V": round(c.valueF() * 100),
                  "HSL H": hsl_hue, "HSL S": round(c.hslSaturationF() * 100), "L": round(c.lightnessF() * 100)}
        was, self._filling = self._filling, True
        try:
            for name, spin in self.fields.items():
                if not spin.hasFocus() or spin.value() != values[name]:
                    spin.setValue(values[name])
            self.value_slider.setValue(c.value())
            self.disc.set_values(self._hue, self._saturation)
            self.hex.setText(to_hex(c, self.alpha))
            self.after.set_colour(c)
        finally:
            self._filling = was

    def _from_hsv(self, value: float) -> None:
        c = QColor.fromHsvF(self._hue % 1.0, self._saturation, value)
        self._set((c.red(), c.green(), c.blue(), self._rgba[3]))

    def _disc_picked(self, hue: float, saturation: float) -> None:
        self._hue, self._saturation = hue, saturation
        # picking on the disc while the brightness is zero would show black whatever is picked
        self._from_hsv(self.color().valueF() or 1.0)

    def _value_picked(self, value: int) -> None:
        if not self._filling:
            self._from_hsv(value / 255)

    def _field_typed(self, name: str) -> None:
        if self._filling:
            return
        get = {key: spin.value() for key, spin in self.fields.items()}
        r, g, b, a = self._rgba
        if name == "A":
            self._set((r, g, b, get["A"]))
        elif name in ("R", "G", "B"):
            self.set_color(QColor(get["R"], get["G"], get["B"], a))
        elif name in ("H", "S", "V"):
            # only the edited component takes the field's rounded number; the others stay exact
            value = self.color().valueF()
            if name == "H":
                self._hue = get["H"] / 360
            elif name == "S":
                self._saturation = get["S"] / 100
            else:
                value = get["V"] / 100
            self._from_hsv(value)
        else:
            now = self.color()
            hue = get["HSL H"] / 360 if name == "HSL H" else max(0.0, now.hslHueF()) if now.hslHueF() >= 0 else self._hue
            sat = get["HSL S"] / 100 if name == "HSL S" else now.hslSaturationF()
            light = get["L"] / 100 if name == "L" else now.lightnessF()
            c = QColor.fromHslF(hue, sat, light)
            self.set_color(QColor(c.red(), c.green(), c.blue(), a))

    def _hex_typed(self) -> None:
        c = from_hex(self.hex.text())
        if c is None:
            self.hex.setText(to_hex(self.color(), self.alpha))
            return
        if len(self.hex.text().strip().removeprefix("#")) == 6:
            c.setAlpha(self._rgba[3])
        self.set_color(c)

    def copy(self) -> None:
        QGuiApplication.clipboard().setText(to_hex(self.color(), self.alpha))

    def paste(self) -> None:
        c = from_hex(QGuiApplication.clipboard().text())
        if c is not None:
            self.set_color(c)


def _engine_of(widget: QWidget | None) -> Any:
    """The engine of the window ``widget`` belongs to (dialogs are walked up to their owner)."""
    while widget is not None:
        engine = getattr(widget, "engine", None)
        if engine is not None and hasattr(engine, "execute"):
            return engine
        widget = widget.parentWidget()
    return None


_recent: list[str] = []


_gestures = itertools.count(1)


def next_color_gesture(name: str) -> str:
    """A merge key of its own for one visit to the picker (its previews are one undo step)."""
    return f"color:{name}:{next(_gestures)}"


def get_color(initial: QColor, parent: QWidget | None, title: str, *, alpha: bool = False,
              on_preview: Callable[[QColor], None] | None = None,
              on_cancel: Callable[[], None] | None = None) -> QColor:
    """Ask for a colour. Returns an invalid :class:`QColor` when cancelled (Esc, Cancel or the
    close button), after calling ``on_cancel`` if anything had been previewed."""
    engine = _engine_of(parent)
    dialog = ColorPickerDialog(initial, parent, title, alpha=alpha, recent=_recent)
    previewed = []
    if on_preview is not None:
        def preview(c: QColor) -> None:
            previewed.append(True)
            on_preview(c)

        dialog.previewed.connect(preview)
    closed: list[bool] = []
    if engine is not None:
        def show_recent(result: Any, _binary: Any = None) -> None:
            value = (result or {}).get("appearance", {}).get("recentColors") if isinstance(result, dict) else None
            if isinstance(value, list):
                _recent[:] = [str(v) for v in value][:RECENT_MAX]
                if not closed:
                    dialog.set_recent(_recent)

        engine.execute("prefs.get", {}, on_reply=show_recent)
    accepted = dialog.exec() == QDialog.DialogCode.Accepted
    closed.append(True)
    result = dialog.color()
    dialog.deleteLater()
    if not accepted:
        if previewed and on_cancel is not None:
            on_cancel()
        return QColor()
    text = to_hex(result, True)
    _recent[:] = [text, *(c for c in _recent if c != text)][:RECENT_MAX]
    if engine is not None:
        engine.execute("prefs.set", {"key": RECENT_KEY, "value": list(_recent)})
    return result


__all__ = ["ColorPickerDialog", "HueDisc", "from_hex", "get_color", "next_color_gesture", "to_hex"]
