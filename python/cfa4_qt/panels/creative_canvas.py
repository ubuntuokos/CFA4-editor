"""Intelligent Creative Canvas panel (CFA4-CREATIVE-AI-WORKFLOW-001 P0).

Object graph overview, targeted edit with ImpactPreview, version picker and undo.
Manual canvas edits do not need the AI runtime.
"""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import Signal
from PySide6.QtWidgets import (
    QComboBox,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QListWidget,
    QPushButton,
    QTreeWidget,
    QTreeWidgetItem,
    QVBoxLayout,
    QWidget,
)

from ..i18n import fmt, tr
from ..design import scale

MAX_ROWS = 500


def object_rows(state: dict[str, Any] | None) -> list[tuple[str, str, int, list[int]]]:
    """Pure parser: (id, kind, current, versions)."""
    if not isinstance(state, dict):
        return []
    objects = state.get("objects")
    if not isinstance(objects, list):
        return []
    rows: list[tuple[str, str, int, list[int]]] = []
    for item in objects[:MAX_ROWS]:
        if not isinstance(item, dict):
            continue
        versions = []
        raw = item.get("versions")
        if isinstance(raw, list):
            for ver in raw:
                if isinstance(ver, dict) and isinstance(ver.get("version"), int):
                    versions.append(ver["version"])
        current = item.get("current")
        rows.append((str(item.get("id") or ""), str(item.get("kind") or ""), int(current) if isinstance(current, int) else 0, versions))
    return rows


class CreativeCanvasPanel(QWidget):
    """Window ▸ Intelligent Canvas: graph, impact preview, version picker, undo."""

    command = Signal(str, dict)

    def __init__(self, engine: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.engine = engine
        self.setObjectName("panel.IntelligentCanvas")
        self.status = QLabel(tr("No canvas yet."), self)
        self.status.setObjectName("creativeCanvas.status")
        self.tree = QTreeWidget(self)
        self.tree.setObjectName("creativeCanvas.objects")
        self.tree.setHeaderLabels([tr("Object"), tr("Kind"), tr("Version")])
        self.tree.itemSelectionChanged.connect(self._selection_changed)
        self.payload = QLineEdit(self)
        self.payload.setObjectName("creativeCanvas.payload")
        self.payload.setPlaceholderText(tr("New payload"))
        self.preview_btn = QPushButton(tr("Preview impact"), self)
        self.preview_btn.setObjectName("creativeCanvas.preview")
        self.preview_btn.clicked.connect(self._preview)
        self.apply_btn = QPushButton(tr("Apply to selected object"), self)
        self.apply_btn.setObjectName("creativeCanvas.apply")
        self.apply_btn.clicked.connect(self._apply)
        self.undo_btn = QPushButton(tr("Undo"), self)
        self.undo_btn.setObjectName("creativeCanvas.undo")
        self.undo_btn.clicked.connect(lambda: self.command.emit("creative.canvas.undo", {}))
        self.versions = QComboBox(self)
        self.versions.setObjectName("creativeCanvas.versions")
        self.restore_btn = QPushButton(tr("Restore version"), self)
        self.restore_btn.setObjectName("creativeCanvas.restore")
        self.restore_btn.clicked.connect(self._restore)
        self.impact = QListWidget(self)
        self.impact.setObjectName("creativeCanvas.impact")

        actions = QHBoxLayout()
        for w in (self.payload, self.preview_btn, self.apply_btn, self.undo_btn, self.versions, self.restore_btn):
            actions.addWidget(w)
        root = QVBoxLayout(self)
        root.setContentsMargins(scale.px(8), scale.px(6), scale.px(8), scale.px(6))
        root.addWidget(self.status)
        root.addWidget(self.tree)
        root.addLayout(actions)
        root.addWidget(QLabel(tr("Impact preview"), self))
        root.addWidget(self.impact)

    def watch(self, shown: bool) -> None:
        if shown:
            self.refresh()

    def refresh(self) -> None:
        if not getattr(self.engine, "running", False):
            return
        self.engine.execute("creative.canvas.state", {}, on_reply=self._got, on_error=self._fail)

    def _selected_id(self) -> str:
        items = self.tree.selectedItems()
        if not items:
            return ""
        return items[0].text(0)

    def _selection_changed(self) -> None:
        self.versions.clear()
        items = self.tree.selectedItems()
        if not items:
            return
        versions = items[0].data(0, 256)
        if isinstance(versions, list):
            for ver in versions:
                self.versions.addItem(str(ver), ver)

    def _preview(self) -> None:
        oid = self._selected_id()
        if not oid:
            return
        self.engine.execute(
            "creative.canvas.preview",
            {"id": oid, "plan": self.payload.text()},
            on_reply=self._got_preview,
            on_error=self._fail,
        )

    def _apply(self) -> None:
        oid = self._selected_id()
        if not oid:
            return
        self.command.emit("creative.canvas.apply", {"id": oid, "payload": self.payload.text()})

    def _restore(self) -> None:
        oid = self._selected_id()
        version = self.versions.currentData()
        if not oid or not isinstance(version, int):
            return
        self.command.emit("creative.canvas.restoreVersion", {"id": oid, "version": version})

    def _got(self, result: Any, _binary: bytes | None = None) -> None:
        self.tree.clear()
        rows = object_rows(result if isinstance(result, dict) else None)
        for oid, kind, current, versions in rows:
            item = QTreeWidgetItem([oid, kind, str(current)])
            item.setData(0, 256, versions)
            self.tree.addTopLevelItem(item)
        self.status.setText(fmt("{n} canvas objects", n=len(rows)))

    def _got_preview(self, result: Any, _binary: bytes | None = None) -> None:
        self.impact.clear()
        if not isinstance(result, dict):
            return
        affected = result.get("affected")
        if isinstance(affected, list):
            for item in affected[:MAX_ROWS]:
                self.impact.addItem(str(item))
        self.status.setText(fmt("Impact: {n} objects", n=self.impact.count()))

    def _fail(self, message: str) -> None:
        self.status.setText(fmt("Not available: {why}", why=str(message)))
