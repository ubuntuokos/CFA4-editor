"""3D Reconstruction (CFA4-SPATIAL-MOTION-INTELLIGENCE-001, SMI-13): check a COLMAP dataset and add
a finished 3D reconstruction to the project.

Nothing is trained here: the editor has no runner for AI jobs yet, so *Start* is disabled and says
why. There is no 3D viewer either.

Automation ids: ``recon.check``, ``recon.dataset``, ``recon.start``, ``recon.reason``,
``recon.import``, ``recon.results``, ``recon.noResults``.
"""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from PySide6.QtCore import Qt
from PySide6.QtGui import QShowEvent
from PySide6.QtWidgets import QFileDialog, QHBoxLayout, QLabel, QPushButton, QTreeWidget, QTreeWidgetItem, QVBoxLayout, QWidget

from ..design import scale
from ..engine import EngineClient
from ..i18n import fmt, tr
from .dcpomatic_rows import human_bytes


class ReconstructionPanel(QWidget):
    def __init__(self, engine: EngineClient, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("panel.3DReconstruction")
        self.engine = engine
        self.pick_folder: Callable[[str], str] = lambda title: QFileDialog.getExistingDirectory(self, title)

        self.check_button = QPushButton(tr("Check Dataset…"), self)
        self.check_button.setObjectName("recon.check")
        self.check_button.clicked.connect(lambda _on: self.check())
        self.dataset = self._note("recon.dataset")
        self.dataset.setText(tr("Choose the folder of a COLMAP dataset."))
        self.start_button = QPushButton(tr("Start"), self)
        self.start_button.setObjectName("recon.start")
        self.start_button.setEnabled(False)
        self.reason = self._note("recon.reason")
        self.reason.setText(tr("Starting a reconstruction is not available yet."))
        self.import_button = QPushButton(tr("Import Result…"), self)
        self.import_button.setObjectName("recon.import")
        self.import_button.clicked.connect(lambda _on: self.import_result())
        self.results = QTreeWidget(self)
        self.results.setObjectName("recon.results")
        self.results.setColumnCount(1)
        self.results.setHeaderHidden(True)
        self.no_results = self._note("recon.noResults")
        self.no_results.setText(tr("There are no reconstructions in this project."))
        viewer = self._note("recon.noViewer")
        viewer.setText(tr("There is no 3D preview yet."))

        layout = QVBoxLayout(self)
        layout.setContentsMargins(scale.px(6), scale.px(6), scale.px(6), scale.px(6))
        for widgets in ((self.check_button, self.start_button), (self.import_button,)):
            row = QHBoxLayout()
            for w in widgets:
                row.addWidget(w)
            row.addStretch(1)
            layout.addLayout(row)
            if widgets[0] is self.check_button:
                layout.addWidget(self.dataset)
                layout.addWidget(self.reason)
        layout.addWidget(self.no_results)
        layout.addWidget(self.results, 1)
        layout.addWidget(viewer)

    def _note(self, name: str) -> QLabel:
        label = QLabel(self)
        label.setObjectName(name)
        label.setWordWrap(True)
        label.setTextFormat(Qt.TextFormat.PlainText)
        return label

    # ----- the engine -----
    def refresh(self) -> None:
        if self.engine.running and self.isVisible():
            self.engine.execute("recon.list", {}, on_reply=self._got_list)

    def showEvent(self, e: QShowEvent) -> None:
        super().showEvent(e)
        self.refresh()

    def check(self) -> None:
        path = self.pick_folder(tr("COLMAP dataset folder"))
        if path:
            self.dataset.setText(tr("Checking…"))
            self.engine.execute("recon.estimate", {"dataset": path}, on_reply=self._got_estimate, on_error=self._failed)

    def import_result(self) -> None:
        path = self.pick_folder(tr("Reconstruction result folder"))
        if path:
            self.engine.execute("recon.import", {"dir": path}, on_reply=lambda _r, _b: self.refresh(), on_error=self._failed)

    def _failed(self, message: str) -> None:
        self.dataset.setText(message)

    def _got_estimate(self, result: Any, _b: bytes | None) -> None:
        r = result if isinstance(result, dict) else {}
        counts = fmt("{images} images, {cameras} cameras, {points} points", images=r.get("images"), cameras=r.get("cameras"), points=r.get("points"))
        self.dataset.setText("\n".join([
            str(r.get("dataset") or ""),
            f"{counts} · {human_bytes(int(r.get('imageBytes') or 0))}",
            tr("Expected time: not measured"),
        ]))

    def _got_list(self, result: Any, _b: bytes | None) -> None:
        rows = result.get("reconstructions") if isinstance(result, dict) else None
        self.results.clear()
        for r in rows if isinstance(rows, list) else []:
            if not isinstance(r, dict):
                continue
            name = f"{r.get('engine', '')} {r.get('engineVersion', '')} · {fmt('Gaussian points: {n}', n=r.get('splats'))}"
            if r.get("filesPresent") is not True:
                name += f" · {tr('Files are missing')}"
            top = QTreeWidgetItem([name])
            top.addChild(QTreeWidgetItem([str(r.get("dir") or "")]))
            if r.get("unit") == "unscaled":
                top.addChild(QTreeWidgetItem([tr("The size of the scene is not known.")]))
            for note in r.get("limitations") or []:
                top.addChild(QTreeWidgetItem([str(note)]))
            self.results.addTopLevelItem(top)
        self.results.expandAll()
        self.no_results.setVisible(self.results.topLevelItemCount() == 0)
