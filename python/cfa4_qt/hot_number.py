"""The hot number: a blue value that is dragged left / right to scrub it (Shift: fine, a tenth;
Ctrl: snapped to a step; Esc: the whole drag is taken back) or clicked to type a new one: a number,
or a calculation with units (``*2``, ``1920/3``, ``500ms``;
``interaction.units``). Tab reaches it, the arrows step it, and
the context menu resets, copies and pastes it (CFA4-BUI-ADAPTATION-001 N2)."""

from __future__ import annotations

import itertools
import math
from typing import Any

from PySide6.QtCore import QEvent, QObject, QPoint, QSize, Qt, QTimer, Signal
from PySide6.QtGui import QFocusEvent, QGuiApplication, QKeyEvent, QMouseEvent, QShowEvent, QValidator
from PySide6.QtWidgets import QApplication, QDoubleSpinBox, QLineEdit, QMenu, QWidget

from . import theme
from .i18n import tr
from .interaction.spin import read

SCRUB_PX = 3  # movement before a press becomes a scrub
FINE = 0.1  # Shift
_gestures = itertools.count(1)


def nice_step(step: float) -> float:
    """``step`` rounded up to 1, 2 or 5 times a power of ten: the grid Ctrl snaps to."""
    if not math.isfinite(step) or step <= 0:
        return 1.0
    base = 10.0 ** math.floor(math.log10(step))
    return next(m * base for m in (1.0, 2.0, 5.0, 10.0) if m * base >= step * 0.999)


class HotSpin(QDoubleSpinBox):
    """``edited(value, begin)``: a typed value or a scrub step; ``begin`` is true for a typed
    value and for the first step of a scrub, so a whole scrub is one undo step. While scrubbing,
    :attr:`merge` is the drag's own key: send it as ``merge``, and on ``cancelled(key)`` (Esc) drop
    the unsent values and run ``history.cancelGesture`` with that key."""

    edited = Signal(float, bool)
    released = Signal()  # a scrub ended
    cancelled = Signal(str)  # a scrub was given up with Esc; the value is already back

    def __init__(
        self,
        parent: QWidget | None = None,
        lo: float = -1e6,
        hi: float = 1e6,
        decimals: int = 1,
        speed: float = 1.0,
        suffix: str = "",
    ) -> None:
        super().__init__(parent)
        self.speed = speed
        self.default: float | None = None  # the engine's default, for the context menu
        self.unit: str | None = None  # see cfa4_qt.interaction.spin
        self.frame_ticks: int | None = None
        self.drop_frame = False
        self.setRange(lo, hi)
        self.setDecimals(decimals)
        self.setSingleStep(speed)
        self.setSuffix(suffix)
        self.setKeyboardTracking(False)
        self.setAlignment(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter)
        self._press: tuple[float, float] | None = None  # x, value at the press
        self._scrubbing = False
        self._typing = False  # a click opened the field for typing
        self._animated = False
        self.gesture_key = ""
        self._style = ""
        self.restyle()
        self._line = self.lineEdit()  # kept: a fresh wrapper per lineEdit() call fails `is`
        self._line.installEventFilter(self)
        self._line.setCursor(Qt.CursorShape.SizeHorCursor)
        # Tab, but not click: a press must reach the scrub unfocused (Qt focuses a ClickFocus
        # widget before its event filters see the press)
        self.setFocusPolicy(Qt.FocusPolicy.TabFocus)
        self.valueChanged.connect(lambda v: self.edited.emit(float(v), True))

    def restyle(self) -> None:
        t = theme.current()
        # an animated (keyframed) value is underlined
        under = f" border-bottom: 1px solid {t.accent};" if self._animated else ""
        # zero-width arrows: NoButtons under the app style sheet leaves the line edit 1 px wide
        style = (
            f"QDoubleSpinBox {{ background: transparent; border: none; padding: 0 2px; color: {t.hot_text};{under} }}"
            f" QDoubleSpinBox:disabled {{ color: {t.text_faint}; }}"
            f" QDoubleSpinBox:focus {{ background: {t.field_bg}; border: 1px solid {t.focus}; color: {t.text}; }}"
            " QDoubleSpinBox::up-button, QDoubleSpinBox::down-button { width: 0px; border: none; }"
        )
        if style != self._style:
            self._style = style
            self.setStyleSheet(style)

    def set_animated(self, animated: bool) -> None:
        self._animated = animated
        self.restyle()

    def set_default(self, value: Any) -> None:
        number = isinstance(value, int | float) and not isinstance(value, bool) and math.isfinite(value)
        self.default = float(value) if number else None

    def _typed(self, text: str) -> float | None:
        return read(self, text)

    def validate(self, text: str, pos: int) -> tuple[QValidator.State, str, int]:
        # anything may be typed; Enter takes it when it reads as a number or a calculation
        state = QValidator.State.Acceptable if self._typed(text) is not None else QValidator.State.Intermediate
        return (state, text, pos)

    def valueFromText(self, text: str) -> float:
        v = self._typed(text)
        return self.value() if v is None else v

    def sizeHint(self) -> QSize:
        # as wide as the value shown, not as the widest value in range (egui's)
        h = super().sizeHint()
        return QSize(max(36, self.fontMetrics().horizontalAdvance(self.text()) + 12), h.height())

    def minimumSizeHint(self) -> QSize:
        return self.sizeHint()

    @property
    def busy(self) -> bool:
        """Being typed into or scrubbed: a new value from the engine must not replace it. Keyboard
        focus alone is not typing, so a focused field still follows the engine."""
        return self._scrubbing or (self.hasFocus() and (self._typing or self.lineEdit().isModified()))

    @property
    def merge(self) -> str | bool:
        """The ``merge`` parameter for the edit being made: the drag's key, else true."""
        return self.gesture_key if self._scrubbing else True

    def showEvent(self, e: QShowEvent) -> None:
        # a screen reader needs a name: the tooltip, else what the field edits
        if not self.accessibleName():
            self.setAccessibleName(self.toolTip() or self.objectName())
        super().showEvent(e)

    def set_value(self, value: Any) -> None:
        if self.busy:
            return
        try:
            v = float(value)
        except (TypeError, ValueError):
            return
        self._show(v)
        self.updateGeometry()

    def _show(self, v: float) -> None:
        self.blockSignals(True)
        self.setValue(v)
        self.blockSignals(False)

    def _commit(self, v: float) -> None:
        """A value from the context menu: one edit of its own."""
        v = round(max(self.minimum(), min(self.maximum(), v)), self.decimals())
        self._show(v)
        self.updateGeometry()
        self.edited.emit(v, True)

    def _dragged(self, v0: float, dx: float, mods: Qt.KeyboardModifier) -> float:
        fine = FINE if mods & Qt.KeyboardModifier.ShiftModifier else 1.0
        v = v0 + dx * self.speed * fine
        if mods & Qt.KeyboardModifier.ControlModifier:
            step = nice_step(max(self.singleStep() * fine, 10.0 ** -self.decimals()))
            v = round(v / step) * step
        return max(self.minimum(), min(self.maximum(), round(v, self.decimals())))

    # ----- typing -----
    def start_typing(self) -> None:
        self._typing = True
        self._line.setFocus(Qt.FocusReason.MouseFocusReason)
        self._line.selectAll()

    def focusOutEvent(self, e: QFocusEvent) -> None:
        super().focusOutEvent(e)
        if e.reason() != Qt.FocusReason.PopupFocusReason:
            self._typing = False

    def keyPressEvent(self, e: QKeyEvent) -> None:
        if e.key() == Qt.Key.Key_Escape and self.hasFocus():
            self._show(self.value())  # the typed text is dropped
            self._typing = False
            self.clearFocus()
            return
        super().keyPressEvent(e)

    # ----- scrubbing -----
    def _end_scrub(self) -> None:
        self._press = None
        self._scrubbing = False
        app = QApplication.instance()
        if app is not None:
            app.removeEventFilter(self)

    def cancel_scrub(self) -> None:
        """Give up the running drag: the value goes back and the edits are taken back."""
        if self._press is None or not self._scrubbing:
            return
        v0, key = self._press[1], self.gesture_key
        self._end_scrub()
        self._show(v0)
        self.updateGeometry()
        self.cancelled.emit(key)

    def context_menu(self) -> QMenu:
        menu = QMenu(self)
        menu.addAction(tr("Edit Value"), self.start_typing)
        reset = menu.addAction(tr("Reset"), self.reset_to_default)
        reset.setEnabled(self.default is not None)
        clip = QGuiApplication.clipboard()
        menu.addAction(tr("Copy"), lambda: clip.setText(f"{self.value():.{self.decimals()}f}"))
        paste = menu.addAction(tr("Paste"), lambda: self.paste(clip.text()))
        paste.setEnabled(self._typed(clip.text()) is not None)
        return menu

    def reset_to_default(self) -> None:
        if self.default is not None:
            self._commit(self.default)

    def paste(self, text: str) -> None:
        v = self._typed(text)
        if v is not None:
            self._commit(v)

    def _popup(self, at: QPoint) -> None:
        menu = self.context_menu()
        menu.setAttribute(Qt.WidgetAttribute.WA_DeleteOnClose)
        menu.popup(at)

    def eventFilter(self, watched: QObject, e: QEvent) -> bool:
        kind = e.type()
        # while scrubbing the whole application is filtered, for Esc: the field has no focus
        if self._scrubbing and kind in (QEvent.Type.ShortcutOverride, QEvent.Type.KeyPress) and isinstance(e, QKeyEvent):
            if e.key() == Qt.Key.Key_Escape:
                e.accept()
                if kind == QEvent.Type.KeyPress:
                    self.cancel_scrub()
                return True
        if watched is not self._line or not self.isEnabled():
            return False
        if self._typing and self.hasFocus():
            return False  # the line edit's own editing, selection and menu
        if kind == QEvent.Type.ContextMenu:
            self._popup(self._line.mapToGlobal(self._line.rect().center()))
            return True
        if kind == QEvent.Type.MouseButtonPress and isinstance(e, QMouseEvent) and e.button() == Qt.MouseButton.LeftButton:
            self._press = (e.position().x(), self.value())
            self._scrubbing = False
            return True
        if kind == QEvent.Type.MouseMove and isinstance(e, QMouseEvent) and self._press is not None:
            x0, v0 = self._press
            dx = e.position().x() - x0
            if not self._scrubbing and abs(dx) < SCRUB_PX:
                return True
            begin = not self._scrubbing
            if begin:
                self._scrubbing = True
                self.gesture_key = f"scrub:{self.objectName()}:{next(_gestures)}"
                app = QApplication.instance()
                if app is not None:
                    app.installEventFilter(self)
            v = self._dragged(v0, dx, e.modifiers())
            if v != self.value() or begin:
                self._show(v)
                self.edited.emit(v, begin)
            return True
        if kind == QEvent.Type.MouseButtonRelease and isinstance(e, QMouseEvent) and self._press is not None:
            if self._scrubbing:
                self._end_scrub()
                self.released.emit()
            else:  # a click: type a value
                self._press = None
                self.start_typing()
            return True
        return False


class _SelectAllOnClick(QObject):
    """Selects a line edit's whole value when a click focuses it (Tab does already); a drag that
    focuses it keeps the dragged selection (upstream #3655)."""

    def __init__(self, line: QLineEdit) -> None:
        super().__init__(line)
        self.line = line
        self.pending = False

    def eventFilter(self, obj: QObject, event: QEvent) -> bool:
        if isinstance(event, QFocusEvent) and event.type() == QEvent.Type.FocusIn:
            self.pending = event.reason() == Qt.FocusReason.MouseFocusReason
        elif self.pending and event.type() == QEvent.Type.MouseButtonRelease:
            self.pending = False
            if not self.line.hasSelectedText():
                # after the line edit's own release handling, which would move the cursor
                QTimer.singleShot(0, self.line, self.line.selectAll)
        return False


def select_all_on_focus(line: QLineEdit) -> None:
    """Typing into a clicked value field replaces the value."""
    line.installEventFilter(_SelectAllOnClick(line))
