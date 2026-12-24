"""The common device page of Settings ▸ Hardware & Devices (CFA4-SETTINGS-HW-003 R4, the menu plan's
"common device page"): the devices on the left with their state, tabs on the right (Details,
Capabilities, Drivers, Diagnostics, or what the page asks for) for the device chosen.

A page hands over its devices (:class:`DeviceEntry`) and a ``tab(key, device, parent)`` function
that draws one tab of one device; the page keeps the choice across rebuilds through ``selected``
(read) and ``on_select`` (write). The Accelerators page is the first user; Displays, Storage,
Cameras, Tablets, Audio Hardware and Memory follow the same pattern.

Object names (``<name>`` is the page's, e.g. ``settings.accelerators.page``): ``<name>``,
``<name>.list`` (one row per device, the device id as ``Qt.UserRole``), ``<name>.tabs``,
``<name>.tab.<key>``, ``<name>.empty`` (when there is no device).
"""

from __future__ import annotations

from collections.abc import Callable, Sequence
from dataclasses import dataclass

from PySide6.QtCore import Qt
from PySide6.QtGui import QBrush, QColor
from PySide6.QtWidgets import (
    QHBoxLayout,
    QLabel,
    QListWidget,
    QListWidgetItem,
    QScrollArea,
    QTabWidget,
    QVBoxLayout,
    QWidget,
)

from .. import theme
from ..i18n import N_, tr
from ..design import scale

# the usual tabs, in order (a page may pass its own)
DETAILS = ("details", N_("Details"))
CAPABILITIES = ("capabilities", N_("Capabilities"))
DRIVERS = ("drivers", N_("Drivers"))
DIAGNOSTICS = ("diagnostics", N_("Diagnostics"))
SETTINGS = ("settings", N_("Settings"))
STANDARD_TABS = (DETAILS, CAPABILITIES, DRIVERS, DIAGNOSTICS)
LIST_W = 200


@dataclass(frozen=True)
class DeviceEntry:
    id: str
    title: str
    # a short state under the title ("OK", "2 displays", "read-only"); empty for none
    status: str = ""
    # draws the row in the accent colour (something needs the user)
    warn: bool = False


def rows_widget(parent: QWidget, rows: Sequence[tuple[str, str]], name: str = "") -> QWidget:
    """A two-column key / value list (the Details tab of most pages)."""
    from PySide6.QtWidgets import QFormLayout

    box = QWidget(parent)
    if name:
        box.setObjectName(name)
    form = QFormLayout(box)
    form.setContentsMargins(scale.px(6), scale.px(6), scale.px(6), scale.px(6))
    form.setLabelAlignment(Qt.AlignmentFlag.AlignLeft)
    for key, value in rows:
        v = QLabel(value or "—", box)
        v.setWordWrap(True)
        v.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        form.addRow(QLabel(key, box), v)
    return box


class DevicePage(QWidget):
    def __init__(
        self,
        parent: QWidget,
        name: str,
        devices: Sequence[DeviceEntry],
        tab: Callable[[str, DeviceEntry, QWidget], QWidget],
        tabs: Sequence[tuple[str, str]] = STANDARD_TABS,
        selected: str = "",
        on_select: Callable[[str], None] | None = None,
        empty_text: str = "",
    ) -> None:
        super().__init__(parent)
        self.setObjectName(name)
        self.name = name
        self.devices = list(devices)
        self.tab_fn = tab
        self.tab_keys = list(tabs)
        self.on_select = on_select
        row = QHBoxLayout(self)
        row.setContentsMargins(0, 0, 0, 0)
        row.setSpacing(scale.px(10))
        if not self.devices:
            label = QLabel(empty_text or tr("No device found."), self)
            label.setObjectName(f"{name}.empty")
            label.setWordWrap(True)
            row.addWidget(label)
            self.list = None
            self.tabs = None
            return
        self.list = QListWidget(self)
        self.list.setObjectName(f"{name}.list")
        self.list.setFixedWidth(LIST_W)
        accent = QBrush(QColor(theme.current().accent))
        for d in self.devices:
            text = d.title if not d.status else f"{d.title}\n{d.status}"
            item = QListWidgetItem(text)
            item.setData(Qt.ItemDataRole.UserRole, d.id)
            item.setToolTip(text)
            if d.warn:
                item.setForeground(accent)
            self.list.addItem(item)
        self.list.setMinimumHeight(min(480, 44 * len(self.devices) + 8))
        row.addWidget(self.list, 0, Qt.AlignmentFlag.AlignTop)
        self.tabs = QTabWidget(self)
        self.tabs.setObjectName(f"{name}.tabs")
        row.addWidget(self.tabs, 1)
        index = next((i for i, d in enumerate(self.devices) if d.id == selected), 0)
        self.list.setCurrentRow(index)
        self._fill(index)
        self.list.currentRowChanged.connect(self._chosen)

    def current(self) -> DeviceEntry | None:
        if self.list is None:
            return None
        i = self.list.currentRow()
        return self.devices[i] if 0 <= i < len(self.devices) else None

    def select(self, device_id: str) -> bool:
        """Choose a device by id (agents, links from the Overview)."""
        if self.list is None:
            return False
        i = next((n for n, d in enumerate(self.devices) if d.id == device_id), -1)
        if i < 0:
            return False
        self.list.setCurrentRow(i)
        return True

    def _chosen(self, i: int) -> None:
        self._fill(i)
        d = self.current()
        if d is not None and self.on_select is not None:
            self.on_select(d.id)

    def _fill(self, i: int) -> None:
        if self.tabs is None or not 0 <= i < len(self.devices):
            return
        keep = self.tabs.currentIndex()
        # QTabWidget.clear() keeps the old pages as children: delete them, so the widgets (and their
        # object names) of the device shown before go away
        old = [self.tabs.widget(n) for n in range(self.tabs.count())]
        self.tabs.clear()
        for w in old:
            if w is not None:
                w.deleteLater()
        device = self.devices[i]
        for key, title in self.tab_keys:
            scroll = QScrollArea(self.tabs)
            scroll.setObjectName(f"{self.name}.tab.{key}")
            scroll.setWidgetResizable(True)
            scroll.setFrameShape(QScrollArea.Shape.NoFrame)
            body = QWidget(scroll)
            col = QVBoxLayout(body)
            col.setContentsMargins(scale.px(4), scale.px(4), scale.px(4), scale.px(4))
            col.addWidget(self.tab_fn(key, device, body))
            col.addStretch(1)
            scroll.setWidget(body)
            self.tabs.addTab(scroll, tr(title))
        if 0 <= keep < self.tabs.count():
            self.tabs.setCurrentIndex(keep)
