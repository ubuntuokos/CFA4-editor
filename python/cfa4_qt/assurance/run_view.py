"""The runs, the results of the chosen run, and the start of a new one."""

from __future__ import annotations

import tempfile
from pathlib import Path
from typing import Any

from PySide6.QtCore import QProcess, Qt, Signal
from PySide6.QtWidgets import (
    QCheckBox,
    QComboBox,
    QFileDialog,
    QHBoxLayout,
    QLabel,
    QPushButton,
    QSplitter,
    QVBoxLayout,
    QWidget,
)

from ..i18n import N_, fmt, tr
from . import model, table
from .evidence_view import EvidenceView
from .pdf import write_pdf
from .verdict_dialog import VerdictDialog


class RunView(QWidget):
    failed = Signal(str)
    loaded = Signal()  # the newest report is on screen (or there is none)

    def __init__(self, engine: Any) -> None:
        super().__init__()
        self.engine = engine
        self.run_id = ""
        self.rows: list[model.Result] = []
        self.manual: set[str] = set()
        self._process: QProcess | None = None
        self._ids: list[str] = []

        self.profile = QComboBox()
        self.profile.setObjectName("assurance.profile")
        self.profile.setAccessibleName(tr("Profile"))
        self.profile.addItems(list(model.PROFILES))
        self.offline = QCheckBox(tr("Work without the network"))
        self.offline.setObjectName("assurance.offline")
        self.offline.setChecked(True)
        self.start = QPushButton(tr("New run…"))
        self.start.setObjectName("assurance.newRun")
        self.start.clicked.connect(self._ask_folder)
        self.export = QPushButton(tr("Export"))
        self.export.setObjectName("assurance.export")
        self.export.setEnabled(False)
        self.export.clicked.connect(self._ask_export)
        self.judge = QPushButton(tr("Record judgement"))
        self.judge.setEnabled(False)
        self.judge.clicked.connect(self._judge)
        self.summary = QLabel("")
        self.summary.setObjectName("assurance.summary")
        self.summary.setWordWrap(True)
        self.summary.setTextFormat(Qt.TextFormat.PlainText)

        bar = QHBoxLayout()
        for widget in (QLabel(tr("Profile")), self.profile, self.offline, self.start):
            bar.addWidget(widget)
        bar.addStretch(1)
        bar.addWidget(self.export)
        bar.addWidget(self.judge)

        self.runs = table.make("assurance.runs", [N_("Started"), N_("Profile"), N_("Status")])
        self.results = table.make("assurance.results", [N_("Rule"), N_("Component"), N_("Status"), N_("Severity"), N_("Details")])
        self.evidence = EvidenceView(engine)
        self.runs.itemSelectionChanged.connect(self._run_chosen)
        self.results.itemSelectionChanged.connect(self._result_chosen)
        split = QSplitter(Qt.Orientation.Vertical)
        for part in (self.runs, self.results, self.evidence):
            split.addWidget(part)
        split.setSizes([140, 320, 180])

        root = QVBoxLayout(self)
        root.addLayout(bar)
        root.addWidget(self.summary)
        root.addWidget(split, 1)

    def refresh(self) -> None:
        self.engine.call("assurance.rules", on_reply=lambda r, _b: self._rules(r), on_error=self.failed.emit)
        self.engine.call("assurance.runs", on_reply=lambda r, _b: self._runs(r), on_error=self._no_runs)

    def _rules(self, answer: Any) -> None:
        self.manual = model.manual_rules(answer)
        self._result_chosen()

    def _no_runs(self, message: str) -> None:
        self.failed.emit(message)
        self.loaded.emit()

    def _runs(self, answer: Any) -> None:
        rows = model.items(answer, "runs")
        self._ids = [model.text(r, "runId") for r in rows]
        table.fill(self.runs, [[model.text(r, k) for k in ("startedAt", "profile", "status")] for r in rows])
        if rows:
            self.runs.selectRow(0)
        else:
            self.loaded.emit()

    def _run_chosen(self) -> None:
        row = self.runs.currentRow()
        if not 0 <= row < len(self._ids):
            return
        self.run_id = self._ids[row]
        wanted = self.run_id
        self.engine.call(
            "assurance.report",
            {"runId": wanted},
            on_reply=lambda r, _b: self.show_report(r) if wanted == self.run_id else None,
            on_error=self._no_runs,
        )

    def show_report(self, answer: Any) -> None:
        self.rows = model.results(answer)
        self.export.setEnabled(bool(self.rows))
        self.summary.setText(model.summary(answer))
        table.fill(
            self.results,
            [
                [
                    r.rule_id,
                    r.scope,
                    r.status + (f" · {tr('Expired')}" if r.expired else ""),
                    r.severity,
                    r.judged or r.detail.replace("\n", " · "),
                ]
                for r in self.rows
            ],
        )
        self._result_chosen()
        self.loaded.emit()

    def chosen(self) -> model.Result | None:
        row = self.results.currentRow()
        return self.rows[row] if 0 <= row < len(self.rows) and self.results.selectedItems() else None

    def _result_chosen(self) -> None:
        result = self.chosen()
        self.judge.setEnabled(result is not None and result.rule_id in self.manual)
        self.evidence.show_result(result)

    def _judge(self) -> None:
        result = self.chosen()
        if result is None or result.rule_id not in self.manual:
            return
        if VerdictDialog(self.engine, self.run_id, result, self).exec():
            self._run_chosen()

    def _ask_export(self) -> None:
        path, _filter = QFileDialog.getSaveFileName(self, tr("Export"), "", "PDF (*.pdf);;Markdown (*.md)")
        if path:
            self.export_report(Path(path))

    def export_report(self, target: Path) -> None:
        """The chosen run as Markdown, or as PDF when the name ends in ``.pdf``."""

        def write(answer: Any) -> None:
            text = model.text(answer, "markdown")
            try:
                if not text:
                    raise OSError("the engine sent no report")
                if target.suffix.lower() == ".pdf":
                    write_pdf(text, target)
                else:
                    target.write_text(text, encoding="utf-8")
            except OSError as exc:
                self.failed.emit(str(exc))

        self.engine.call(
            "assurance.report", {"runId": self.run_id, "markdown": True}, on_reply=lambda r, _b: write(r), on_error=self.failed.emit
        )

    def _ask_folder(self) -> None:
        root = QFileDialog.getExistingDirectory(self, tr("Folder with the clones"))
        if root:
            self.run_audit(root)

    def run_audit(self, root: str) -> None:
        """``cfa4-cli assurance run --save`` as a process of its own; the window stays usable."""
        if self._process is not None:
            return
        out = tempfile.TemporaryDirectory(prefix="cfa4-assurance-")
        process = QProcess(self)
        process.setProgram(str(self.engine.engine))
        process.setArguments(
            model.run_arguments(root, self.profile.currentText(), self.offline.isChecked(), str(Path(out.name) / "report.json"))
        )
        process.setStandardOutputFile(QProcess.nullDevice())

        def done(*_: object) -> None:
            if self._process is not process:
                return
            self._process = None
            self.start.setEnabled(True)
            error = bytes(process.readAllStandardError().data()).decode("utf-8", "replace").strip()
            if process.exitCode() != 0 or process.exitStatus() != QProcess.ExitStatus.NormalExit:
                self.failed.emit(fmt("The audit could not run: {reason}", reason=error[-500:] or process.errorString()))
            out.cleanup()
            process.deleteLater()
            self.refresh()

        process.finished.connect(done)
        process.errorOccurred.connect(lambda e: done() if e == QProcess.ProcessError.FailedToStart else None)
        self._process = process
        self.start.setEnabled(False)
        process.start()

    def stop(self) -> None:
        """A running audit ends with the window; it has saved nothing until it finishes."""
        process, self._process = self._process, None
        if process is not None:
            process.kill()
            process.waitForFinished(3000)
