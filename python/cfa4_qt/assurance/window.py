"""The audit window: runs and results, findings, earlier audits."""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import Qt
from PySide6.QtGui import QCloseEvent, QKeySequence, QShortcut
from PySide6.QtWidgets import QLabel, QMainWindow, QTabWidget, QVBoxLayout, QWidget

from ..i18n import tr
from .findings_view import FindingsView
from .history_view import HistoryView
from .run_view import RunView


class AssuranceWindow(QMainWindow):
    def __init__(self, engine: Any) -> None:
        super().__init__()
        self.setObjectName("assurance.window")
        self.setWindowTitle("CFA4 — " + tr("Audit"))
        self.resize(1100, 760)
        self.runs = RunView(engine)
        self.findings = FindingsView(engine)
        self.history = HistoryView(engine)
        tabs = QTabWidget()
        tabs.setObjectName("assurance.tabs")
        tabs.addTab(self.runs, tr("Runs"))
        tabs.addTab(self.findings, tr("Findings"))
        tabs.addTab(self.history, tr("Earlier audits"))
        self.message = QLabel("")
        self.message.setObjectName("assurance.message")
        self.message.setTextFormat(Qt.TextFormat.PlainText)
        self.message.setWordWrap(True)
        body = QWidget()
        layout = QVBoxLayout(body)
        layout.addWidget(tabs, 1)
        layout.addWidget(self.message)
        self.setCentralWidget(body)
        for view in (self.runs, self.findings, self.history):
            view.failed.connect(self.message.setText)
        QShortcut(QKeySequence(QKeySequence.StandardKey.Refresh), self, self.refresh)

    def refresh(self) -> None:
        self.message.clear()
        for view in (self.runs, self.findings, self.history):
            view.refresh()

    def closeEvent(self, event: QCloseEvent) -> None:  # noqa: N802 (Qt)
        self.runs.stop()
        super().closeEvent(event)
