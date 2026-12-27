"""3D Assets ▸ Validate… (CFA4-ANATOMICAL-INTELLIGENCE-001, AN-1): the technical check of a 3D
character asset. The window only calls ``scene3d.validate`` (read-only) and shows the skeleton and
the findings; **Save Report…** writes the engine's report text unchanged.

Every widget has an automation id (``scene3dValidate.*``) and the state reads as JSON.
"""

from __future__ import annotations

from pathlib import Path
from typing import Any

from PySide6.QtWidgets import (
    QDialog,
    QFileDialog,
    QHBoxLayout,
    QLabel,
    QPushButton,
    QTreeWidget,
    QTreeWidgetItem,
    QVBoxLayout,
    QWidget,
)

from ..i18n import N_, tr

STATUS_TEXT = {
    "PASS": N_("Passed"),
    "WARNING": N_("Warning"),
    "FAIL": N_("Failed"),
    "NOT_VERIFIABLE": N_("Not verifiable"),
    "ERROR": N_("Check error"),
}


class Scene3dValidateDialog(QDialog):
    def __init__(self, engine: Any, asset_id: int, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.engine = engine
        self.asset_id = asset_id
        self._report = ""
        self.setObjectName("dialog.scene3dValidate")
        self.setWindowTitle(tr("3D Asset Check"))
        self.setModal(False)
        self.resize(560, 560)
        root = QVBoxLayout(self)
        root.addWidget(QLabel(tr("Skeleton:")))
        self.skeleton = QTreeWidget()
        self.skeleton.setObjectName("scene3dValidate.skeleton")
        self.skeleton.setHeaderHidden(True)
        root.addWidget(self.skeleton, 1)
        root.addWidget(QLabel(tr("Check results:")))
        self.rules = QTreeWidget()
        self.rules.setObjectName("scene3dValidate.rules")
        self.rules.setColumnCount(2)
        self.rules.setHeaderHidden(True)
        root.addWidget(self.rules, 2)
        self.status = QLabel("")
        self.status.setObjectName("scene3dValidate.status")
        self.status.setWordWrap(True)
        root.addWidget(self.status)
        buttons = QHBoxLayout()
        self.save_button = QPushButton(tr("Save Report…"))
        self.save_button.setObjectName("scene3dValidate.save")
        self.save_button.setEnabled(False)
        self.save_button.clicked.connect(lambda _c=False: self.choose_save())
        close = QPushButton(tr("Close"))
        close.setObjectName("scene3dValidate.close")
        close.clicked.connect(self.close)
        buttons.addWidget(self.save_button)
        buttons.addStretch(1)
        buttons.addWidget(close)
        root.addLayout(buttons)

    def run(self) -> None:
        self.engine.execute("scene3d.validate", {"id": self.asset_id}, on_reply=self._got, on_error=self._failed)

    def _failed(self, message: str) -> None:
        self.status.setText(message)

    def _got(self, result: Any, _blob: bytes | None) -> None:
        data = result if isinstance(result, dict) else {}
        self._report = str(data.get("reportText") or "")
        self.save_button.setEnabled(bool(self._report))
        self.status.setText(tr("Changed since import") if data.get("changed") else "")

        self.skeleton.clear()
        raw = data.get("joints")
        joints = [j for j in raw if isinstance(j, dict)] if isinstance(raw, list) else []
        items = {j.get("node"): QTreeWidgetItem([str(j.get("name", ""))]) for j in joints}
        for j in joints:
            item = items[j.get("node")]
            parent = items.get(j.get("parent"))
            if parent is not None and parent is not item:
                parent.addChild(item)
            else:
                self.skeleton.addTopLevelItem(item)
        self.skeleton.expandAll()

        self.rules.clear()
        report = data.get("report")
        rows = report.get("rules") if isinstance(report, dict) else None
        for r in rows if isinstance(rows, list) else []:
            if not isinstance(r, dict):
                continue
            code = str(r.get("status", ""))
            top = QTreeWidgetItem([str(r.get("id", "")), tr(STATUS_TEXT.get(code, code))])
            for f in r.get("findings") or []:
                if isinstance(f, dict):
                    top.addChild(QTreeWidgetItem([str(f.get("element", "")), str(f.get("reason", ""))]))
            if r.get("omitted"):
                top.addChild(QTreeWidgetItem(["…", f"+{r.get('omitted')}"]))
            self.rules.addTopLevelItem(top)
            top.setExpanded(code in ("FAIL", "WARNING", "ERROR"))
        self.rules.resizeColumnToContents(0)

    def choose_save(self) -> None:
        path, _ = QFileDialog.getSaveFileName(self, tr("Save Report…").rstrip("…"), "report.json", "JSON (*.json)")
        if path:
            self.save(path)

    def save(self, path: str) -> None:
        if not self._report:
            return
        try:
            Path(path).write_text(self._report, encoding="utf-8", newline="\n")
        except OSError as e:
            self.status.setText(str(e))
            return
        self.status.setText(tr("The report was saved."))

    def ui_state(self) -> dict[str, Any]:
        def rows(tree: QTreeWidget) -> list[list[str]]:
            out: list[list[str]] = []
            for i in range(tree.topLevelItemCount()):
                item = tree.topLevelItem(i)
                if item is not None:
                    out.append([item.text(c) for c in range(tree.columnCount())])
            return out

        return {"skeleton": rows(self.skeleton), "rules": rows(self.rules), "status": self.status.text()}
