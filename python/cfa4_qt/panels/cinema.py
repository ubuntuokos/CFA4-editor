"""Full Screen Program Monitor (cinema mode, upstream #3708): the Program monitor's picture alone on
black over the whole window, full screen, with the pointer hidden. Guides, margins, rulers, the
transparency grid, zoom and the comparison and multi-camera views are left out while it lasts and
are back afterwards. Escape or ``view.fullScreenProgram`` ends it; playback keys keep working.
"""

from __future__ import annotations

from collections.abc import Callable
from typing import TYPE_CHECKING, Any

from PySide6.QtCore import QEvent, QObject, Qt
from PySide6.QtGui import QKeySequence, QShortcut
from PySide6.QtWidgets import QMainWindow, QVBoxLayout, QWidget

if TYPE_CHECKING:
    from .monitor import ProgramMonitor

# the Program monitor's settings cinema mode overrides: the finished picture only
_PLAIN: dict[str, Any] = {
    "display": "composite",
    "multicam": False,
    "safe_margins": False,
    "transparency_grid": False,
    "zoom": None,
    "show_rulers": False,
    "show_guides": False,
}


class Cinema(QWidget):
    """The black surface over the window; it borrows the Program monitor's picture while shown."""

    def __init__(self, window: QMainWindow, monitor: ProgramMonitor, full_screen: Callable[[], None]) -> None:
        super().__init__(window)
        self.setObjectName("cinema")
        self.setStyleSheet("#cinema { background: black; }")
        self.setAttribute(Qt.WidgetAttribute.WA_StyledBackground)
        self.setCursor(Qt.CursorShape.BlankCursor)
        self.host = window
        self.monitor = monitor
        self.full_screen = full_screen
        self._saved: dict[str, Any] | None = None
        self._was_full = False
        self._focus: QWidget | None = None
        self.lay = QVBoxLayout(self)
        self.lay.setContentsMargins(0, 0, 0, 0)
        self.escape = QShortcut(QKeySequence(Qt.Key.Key_Escape), window, context=Qt.ShortcutContext.WindowShortcut)
        self.escape.setEnabled(False)
        self.escape.activated.connect(self.leave)
        window.installEventFilter(self)
        self.hide()

    @property
    def active(self) -> bool:
        return self._saved is not None

    def toggle(self) -> bool:
        """Start or end cinema mode; returns whether it is on."""
        if self.active:
            self.leave()
        else:
            self.enter()
        return self.active

    def enter(self) -> None:
        if self.active:
            return
        mon = self.monitor
        self._saved = {name: getattr(mon.mv, name) for name in _PLAIN}
        for name, value in _PLAIN.items():
            setattr(mon.mv, name, value)
        self._was_full = self.host.isFullScreen()
        self._focus = self.host.focusWidget()
        view = mon.view
        self.lay.addWidget(view)
        view.setAttribute(Qt.WidgetAttribute.WA_TransparentForMouseEvents, True)
        self.setGeometry(self.host.rect())
        self.show()
        self.raise_()
        view.show()
        self.escape.setEnabled(True)
        if not self._was_full:
            self.full_screen()
        mon.setFocus()
        mon._apply_view()

    def leave(self) -> None:
        saved, self._saved = self._saved, None
        if saved is None:
            return
        mon = self.monitor
        for name, value in saved.items():
            setattr(mon.mv, name, value)
        view = mon.view
        view.setAttribute(Qt.WidgetAttribute.WA_TransparentForMouseEvents, False)
        mon.view_row.addWidget(view, 1)
        self.escape.setEnabled(False)
        self.hide()
        if not self._was_full:
            self.host.showNormal()
        if self._focus is not None:
            self._focus.setFocus()
        mon._apply_view()

    def eventFilter(self, watched: QObject, event: QEvent) -> bool:
        if self.active and watched is self.host and event.type() == QEvent.Type.Resize:
            self.setGeometry(self.host.rect())
        return False
