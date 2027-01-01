"""The earlier audits, as they were and as they count today (plan ch. 7)."""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import Signal
from PySide6.QtWidgets import QVBoxLayout, QWidget

from ..i18n import N_
from . import model, table


class HistoryView(QWidget):
    failed = Signal(str)

    def __init__(self, engine: Any) -> None:
        super().__init__()
        self.engine = engine
        self.table = table.make("assurance.legacy", [N_("Name"), N_("Original status"), N_("Today"), N_("Validity"), N_("File")])
        QVBoxLayout(self).addWidget(self.table)

    def refresh(self) -> None:
        self.engine.call("assurance.legacy", on_reply=lambda r, _b: self.show_records(r), on_error=self.failed.emit)

    def show_records(self, answer: Any) -> None:
        table.fill(self.table, [model.legacy_row(r) for r in model.items(answer, "records")])
