"""The selected asset's registry record in the 3D Assets window (CFA4-THREEJS-PLAN-001 G3):
version, SHA-256, origin and licence. Origin and licence are stored with one
``scene3d.setAssetRecord`` command (undoable); the widget keeps nothing of its own.

Automation ids: ``scene3d.registry.*``; state as JSON (``ui_state``).
"""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from PySide6.QtCore import Qt
from PySide6.QtWidgets import QFormLayout, QLabel, QLineEdit, QWidget

from ..i18n import tr


class Scene3dAssetRecord(QWidget):
    def __init__(self, store: Callable[[dict[str, Any]], None]) -> None:
        """``store`` sends ``scene3d.setAssetRecord`` with the given parameters."""
        super().__init__()
        self.setObjectName("scene3d.registry")
        self._store = store
        self._asset: dict[str, Any] | None = None
        form = QFormLayout(self)
        form.setContentsMargins(0, 0, 0, 0)
        self.version = QLabel("")
        self.version.setObjectName("scene3d.registry.version")
        form.addRow(tr("Version"), self.version)
        self.sha256 = QLabel("")
        self.sha256.setObjectName("scene3d.registry.sha256")
        self.sha256.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        self.sha256.setWordWrap(True)
        form.addRow("SHA-256", self.sha256)
        self.origin = self._field("origin", 4096)
        form.addRow(tr("Origin"), self.origin)
        self.licence = self._field("licence", 256)
        form.addRow(tr("Licence"), self.licence)
        self.show_asset(None)

    def _field(self, key: str, longest: int) -> QLineEdit:
        box = QLineEdit()
        box.setObjectName(f"scene3d.registry.{key}")
        box.setMaxLength(longest)
        box.editingFinished.connect(lambda k=key, b=box: self._changed(k, b))
        return box

    def show_asset(self, asset: dict[str, Any] | None) -> None:
        self._asset = asset
        self.setEnabled(asset is not None)
        a = asset or {}
        version = a.get("version")
        self.version.setText(str(version) if isinstance(version, int) else "")
        self.sha256.setText(str(a.get("sha256", "")))
        self.origin.setText(str(a.get("origin", "")))
        self.licence.setText(str(a.get("licence", "")))

    def _changed(self, key: str, box: QLineEdit) -> None:
        a = self._asset
        if a is None or not isinstance(a.get("id"), int) or box.text().strip() == str(a.get(key, "")):
            return
        a[key] = box.text().strip()  # a second editingFinished sends nothing
        self._store({"id": a["id"], key: a[key]})

    def ui_state(self) -> dict[str, str]:
        return {
            "version": self.version.text(),
            "sha256": self.sha256.text(),
            "origin": self.origin.text(),
            "licence": self.licence.text(),
        }
