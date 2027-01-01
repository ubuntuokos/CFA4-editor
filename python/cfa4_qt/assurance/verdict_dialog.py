"""A person's judgement of a manual rule: ``human_only`` (R5.12, ADR 0026). No widget here has an
automation id, and each carries the mark that makes the control channel refuse it."""

from __future__ import annotations

from typing import Any

from PySide6.QtWidgets import (
    QComboBox,
    QDialog,
    QDialogButtonBox,
    QFileDialog,
    QFormLayout,
    QLabel,
    QLineEdit,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from ..human_only import HUMAN_ONLY_PROPERTY
from ..i18n import tr
from . import model

VERDICT_METHOD = "assurance.recordVerdict"


class VerdictDialog(QDialog):
    def __init__(self, engine: Any, run_id: str, result: model.Result, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.engine = engine
        self.run_id = run_id
        self.result_row = result
        self.setWindowTitle(tr("Record judgement"))
        self.setModal(True)

        self.status = QComboBox()
        # nothing is chosen for the person
        self.status.addItems(["", "PASS", "FAIL"])
        self.note = QLineEdit()
        self.note.setMaxLength(4000)
        self.path = QLineEdit()
        self.browse = QPushButton(tr("Choose…"))
        self.browse.clicked.connect(self._choose)
        self.message = QLabel("")
        self.message.setWordWrap(True)
        self.buttons = QDialogButtonBox(QDialogButtonBox.StandardButton.Ok | QDialogButtonBox.StandardButton.Cancel)
        self.ok = self.buttons.button(QDialogButtonBox.StandardButton.Ok)
        cancel = self.buttons.button(QDialogButtonBox.StandardButton.Cancel)
        cancel.setDefault(True)
        self.ok.setAutoDefault(False)
        self.buttons.accepted.connect(self._record)
        self.buttons.rejected.connect(self.reject)

        root = QVBoxLayout(self)
        root.addWidget(QLabel(f"{result.rule_id} · {result.scope}"))
        form = QFormLayout()
        form.addRow(tr("Judgement"), self.status)
        form.addRow(tr("Note"), self.note)
        form.addRow(tr("Evidence file"), self.path)
        form.addRow("", self.browse)
        root.addLayout(form)
        root.addWidget(self.message)
        root.addWidget(self.buttons)
        for widget in (self, self.status, self.note, self.path, self.browse, self.ok, cancel):
            widget.setProperty(HUMAN_ONLY_PROPERTY, True)
        self.status.currentTextChanged.connect(self._check)
        self.note.textChanged.connect(self._check)
        self.path.textChanged.connect(self._check)
        self._check()

    def _check(self, *_: object) -> None:
        self.ok.setEnabled(model.filled([self.status.currentText(), self.note.text(), self.path.text()]))

    def _choose(self) -> None:
        path, _filter = QFileDialog.getOpenFileName(self, tr("Evidence file"))
        if path:
            self.path.setText(path)

    def _record(self) -> None:
        self.ok.setEnabled(False)
        self.engine.call(
            VERDICT_METHOD,
            {
                "runId": self.run_id,
                "ruleId": self.result_row.rule_id,
                "scope": self.result_row.scope,
                "status": self.status.currentText(),
                "note": self.note.text().strip(),
                "evidencePath": self.path.text(),
            },
            on_reply=lambda _r, _b: self.accept(),
            on_error=self._refused,
        )

    def _refused(self, message: str) -> None:
        self.message.setText(message)
        self._check()
