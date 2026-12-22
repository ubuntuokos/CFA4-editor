"""Tools ▸ Camera Tools ▸ Camera Marks… (CFA4-CAMERA-APPS-001 CA1).

Skeleton panel for CAM-MARK. It only calls ``camera.mark.*`` engine commands. Plan View,
Inventory, Viewfinder, shot list, checks and export belong to CA3–CA4. Lengths stay in metres
in the project; the unit switch is a later phase. Every widget has an automation id
(``camera.mark.*``) and the state reads and sets as JSON.
"""

from __future__ import annotations

from typing import Any

from PySide6.QtWidgets import (
    QComboBox,
    QDialog,
    QHBoxLayout,
    QLabel,
    QListWidget,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from ..i18n import N_, tr

UNITS = (("metres", N_("Metres")), ("feet", N_("Feet")))


class CameraMarkPanel(QDialog):
    def __init__(self, win: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.win = win
        self.engine = win.engine
        self.setObjectName("dialog.camera.mark")
        self.setWindowTitle(tr("Camera Marks"))
        self.setModal(False)
        self.resize(520, 520)

        root = QVBoxLayout(self)
        self.hint = QLabel(tr("This panel is a skeleton. Plan tools start in a later phase."))
        self.hint.setObjectName("camera.mark.hint")
        self.hint.setWordWrap(True)
        root.addWidget(self.hint)

        unit_row = QHBoxLayout()
        unit_row.addWidget(QLabel(tr("Units")))
        self.units = QComboBox()
        self.units.setObjectName("camera.mark.units")
        for key, label in UNITS:
            self.units.addItem(tr(label), key)
        unit_row.addWidget(self.units, 1)
        root.addLayout(unit_row)

        root.addWidget(QLabel(tr("Plan View")))
        self.plan = QListWidget()
        self.plan.setObjectName("camera.mark.plan")
        root.addWidget(self.plan, 1)

        root.addWidget(QLabel(tr("Inventory")))
        self.inventory = QListWidget()
        self.inventory.setObjectName("camera.mark.inventory")
        root.addWidget(self.inventory, 1)

        root.addWidget(QLabel(tr("Viewfinder")))
        self.viewfinder = QLabel("")
        self.viewfinder.setObjectName("camera.mark.viewfinder")
        root.addWidget(self.viewfinder)

        root.addWidget(QLabel(tr("Shot list")))
        self.shots = QListWidget()
        self.shots.setObjectName("camera.mark.shots")
        root.addWidget(self.shots, 1)

        root.addWidget(QLabel(tr("Checks")))
        self.checks = QListWidget()
        self.checks.setObjectName("camera.mark.checks")
        root.addWidget(self.checks, 1)

        self.status = QLabel("")
        self.status.setObjectName("camera.mark.status")
        self.status.setWordWrap(True)
        root.addWidget(self.status)

        buttons = QHBoxLayout()
        self.refresh_button = QPushButton(tr("Refresh"))
        self.refresh_button.setObjectName("camera.mark.refresh")
        self.refresh_button.clicked.connect(lambda _c=False: self.refresh())
        close = QPushButton(tr("Close"))
        close.setObjectName("camera.mark.close")
        close.clicked.connect(self.close)
        buttons.addWidget(self.refresh_button)
        buttons.addStretch(1)
        buttons.addWidget(close)
        root.addLayout(buttons)
        self.refresh()

    def refresh(self) -> None:
        def got_shots(result: Any, _blob: bytes | None) -> None:
            self.shots.clear()
            rows = result.get("shots") if isinstance(result, dict) else None
            for row in rows if isinstance(rows, list) else []:
                if isinstance(row, dict):
                    self.shots.addItem(str(row.get("name") or row.get("id") or ""))
            unit = result.get("display_unit") if isinstance(result, dict) else None
            if unit == "feet":
                self.units.setCurrentIndex(1)
            else:
                self.units.setCurrentIndex(0)
            self.status.setText("")

        def got_preview(result: Any, _blob: bytes | None) -> None:
            cameras = result.get("cameras") if isinstance(result, dict) else 0
            self.viewfinder.setText(str(cameras if isinstance(cameras, int) else 0))

        def failed(message: str) -> None:
            self.status.setText(message)

        self.engine.execute("camera.mark.shot.list", {}, on_reply=got_shots, on_error=failed)
        self.engine.execute("camera.mark.viewfinder.preview", {}, on_reply=got_preview, on_error=failed)

    def ui_state(self) -> dict[str, Any]:
        return {
            "units": self.units.currentData(),
            "plan": [self.plan.item(i).text() for i in range(self.plan.count())],
            "inventory": [self.inventory.item(i).text() for i in range(self.inventory.count())],
            "viewfinder": self.viewfinder.text(),
            "shots": [self.shots.item(i).text() for i in range(self.shots.count())],
            "checks": [self.checks.item(i).text() for i in range(self.checks.count())],
            "status": self.status.text(),
        }

    def set_ui_state(self, patch: dict[str, Any]) -> None:
        if "units" in patch:
            i = self.units.findData(patch["units"])
            if i >= 0:
                self.units.setCurrentIndex(i)
        if "viewfinder" in patch:
            self.viewfinder.setText(str(patch["viewfinder"]))
        if "status" in patch:
            self.status.setText(str(patch["status"]))


def open_camera_mark(win: Any) -> CameraMarkPanel:
    """Shows the panel (one per window) with a fresh shot list."""
    dlg = getattr(win, "camera_mark_panel", None)
    if dlg is None:
        dlg = CameraMarkPanel(win, win)
        win.camera_mark_panel = dlg
    dlg.refresh()
    dlg.show()
    dlg.raise_()
    dlg.activateWindow()
    return dlg
