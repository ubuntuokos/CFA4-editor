"""Every finding with its state across the runs."""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import Signal
from PySide6.QtWidgets import QVBoxLayout, QWidget

from ..i18n import N_
from . import model, table


class FindingsView(QWidget):
    failed = Signal(str)

    def __init__(self, engine: Any) -> None:
        super().__init__()
        self.engine = engine
        self.table = table.make("assurance.findings", [N_("Rule"), N_("Component"), N_("Severity"), N_("State"), N_("Details")])
        QVBoxLayout(self).addWidget(self.table)

    def refresh(self) -> None:
        self.engine.call("assurance.findings", on_reply=lambda r, _b: self.show_findings(r), on_error=self.failed.emit)

    def show_findings(self, answer: Any) -> None:
        table.fill(
            self.table,
            [
                [
                    *(model.text(f, k) for k in ("ruleId", "scope", "severity", "state")),
                    f"{model.text(f, 'location')}: {model.text(f, 'message')}",
                ]
                for f in model.items(answer, "findings")
            ],
        )
