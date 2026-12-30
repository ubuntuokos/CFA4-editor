"""Smaller panels: History, Events and the Libraries placeholder."""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import Qt, Signal
from PySide6.QtGui import QColor, QIcon, QPainter, QPen, QPixmap
from PySide6.QtWidgets import (
    QLabel,
    QListWidget,
    QListWidgetItem,
    QVBoxLayout,
    QWidget,
)

from ..i18n import fmt, tr
from ..design import scale
from .project import kind_icon
from .tools import tool_icon


# History (upstream #3776): the tool's icon for a command a timeline tool runs, a bin or sequence
# icon for those, and a plain square for every other command and for a step made outside one.
_HISTORY_TOOLS: dict[str, tuple[str, ...]] = {
    "selection": ("timeline.move", "timeline.trim", "timeline.place", "timeline.setTrack", "timeline.nudge",
                  "trim.previous", "trim.next"),
    "razor": ("timeline.razor", "sequence.addEdit", "sequence.addEditAllTracks", "multicam.cut"),
    "rolling": ("timeline.roll",),
    "rateStretch": ("timeline.rateStretch",),
    "remix": ("clip.remix",),
    "slip": ("timeline.slip",),
    "slide": ("timeline.slide",),
    "ripple": ("edit.rippleDelete", "edit.rippleDeleteHead", "sequence.closeGap", "trim.rippleNext",
               "trim.ripplePrevious", "timeline.trim.ripple"),
    "type": ("graphics.newText", "graphics.newVerticalText", "graphics.setText", "graphics.setCharStyle"),
    "rectangle": ("graphics.newRectangle",),
    "ellipse": ("graphics.newEllipse",),
    "pen": ("graphics.newShape", "graphics.newPolygon"),
}
_HISTORY_ITEMS: dict[str, tuple[str, ...]] = {
    "bin": ("file.newBin", "file.newBinFromSelection", "file.newSearchBin", "project.moveToBin", "project.renameBin"),
    "sequence": ("file.newSequence", "file.newSequenceFromClip", "sequence.makeSubsequence"),
}


def history_icon(command: Any, color: QColor) -> QIcon:
    """The icon of a History step made by ``command`` (an engine command id or None)."""
    for tool, ids in _HISTORY_TOOLS.items():
        if command in ids:
            return tool_icon(tool, color)
    for kind, ids in _HISTORY_ITEMS.items():
        if command in ids:
            return kind_icon(kind, color)
    pm = QPixmap(32, 32)
    pm.fill(Qt.GlobalColor.transparent)
    p = QPainter(pm)
    p.setPen(QPen(color, 2.5))
    p.drawRect(9, 9, 14, 14)
    p.end()
    return QIcon(pm)


class HistoryPanel(QWidget):
    """egui's History: Open, then every undo step (the current one highlighted), then the
    redo steps dimmed; a click undoes or redoes to that step."""

    command = Signal(str, dict)

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("panel.History")
        self.list = QListWidget(self)
        self.list.setObjectName("history.list")
        self.list.itemClicked.connect(self._clicked)
        layout = QVBoxLayout(self)
        layout.setContentsMargins(scale.px(2), scale.px(2), scale.px(2), scale.px(2))
        layout.addWidget(self.list)

    def set_history(self, history: Any) -> None:
        self.list.clear()
        if not isinstance(history, dict):
            return
        undo = [str(x) for x in history.get("undo") or []]
        redo = [str(x) for x in reversed(history.get("redo") or [])]
        done = list(history.get("undoCommands") or [])
        redone = list(reversed(history.get("redoCommands") or []))
        color, dim = self.palette().text().color(), self.palette().placeholderText().color()

        def icon(commands: list[Any], i: int, faint: bool) -> QIcon:
            return history_icon(commands[i] if i < len(commands) else None, dim if faint else color)

        rows = [(tr("Open"), -len(undo))] + [(tr(label), i + 1 - len(undo)) for i, label in enumerate(undo)]
        for n, (label, steps) in enumerate(rows):
            it = QListWidgetItem(label)
            it.setData(Qt.ItemDataRole.UserRole, steps)
            if n > 0:
                it.setIcon(icon(done, n - 1, False))
            self.list.addItem(it)
            if steps == 0:
                it.setSelected(True)
                self.list.setCurrentItem(it)
        for i, label in enumerate(redo):
            it = QListWidgetItem(tr(label))
            it.setData(Qt.ItemDataRole.UserRole, i + 1)
            it.setIcon(icon(redone, i, True))
            it.setForeground(self.palette().placeholderText())
            self.list.addItem(it)
        self.list.scrollToBottom()

    def _clicked(self, item: QListWidgetItem) -> None:
        steps = int(item.data(Qt.ItemDataRole.UserRole) or 0)
        for _ in range(abs(steps)):
            self.command.emit("edit.undo" if steps < 0 else "edit.redo", {})


class LibrariesPanel(QLabel):
    """Libraries: egui shows this panel as a placeholder for a later milestone, and so does the Qt
    GUI (``crates/ui-egui/src/dock.rs`` ``placeholder``)."""

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(fmt("{panel} — coming in a later milestone", panel=tr("Libraries")), parent)
        self.setObjectName("panel.Libraries")
        self.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.setWordWrap(True)
        self.setEnabled(False)  # drawn dimmed, as egui's placeholder text
