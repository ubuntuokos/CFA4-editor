"""A menu that stays open while its on/off options are toggled (upstream #3746): the Timeline's
and the monitors' settings menus. An action marked with :func:`keep_open` toggles without closing
the menu; choices and commands close it as usual."""

from __future__ import annotations

from PySide6.QtCore import Qt
from PySide6.QtGui import QAction, QMouseEvent
from PySide6.QtWidgets import QMenu

_KEEP = "cfa4.keepMenuOpen"


def keep_open(action: QAction) -> None:
    action.setProperty(_KEEP, True)


class StayOpenMenu(QMenu):
    def mouseReleaseEvent(self, e: QMouseEvent) -> None:
        action = self.actionAt(e.position().toPoint())
        if e.button() == Qt.MouseButton.LeftButton and action is not None and action.isEnabled() and action.property(_KEEP):
            action.trigger()
            return
        super().mouseReleaseEvent(e)
