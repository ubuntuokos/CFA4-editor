"""The details of one result and the text of its evidence."""

from __future__ import annotations

from typing import Any

from PySide6.QtWidgets import QPlainTextEdit

from ..i18n import tr
from . import model


class EvidenceView(QPlainTextEdit):
    def __init__(self, engine: Any) -> None:
        super().__init__()
        self.engine = engine
        self.setObjectName("assurance.evidence")
        self.setAccessibleName(tr("Evidence"))
        self.setReadOnly(True)
        self._shown = 0

    def show_result(self, result: model.Result | None) -> None:
        self._shown += 1
        shown = self._shown
        if result is None:
            self.clear()
            return
        head = [f"{result.rule_id} · {result.scope} · {result.status}", result.detail]
        if result.judged:
            head.append(result.judged)
        self.setPlainText("\n".join(x for x in head if x))
        for sha in result.evidence:
            self.engine.call(
                "assurance.evidence",
                {"sha256": sha},
                on_reply=lambda r, _b, s=shown: self._add(s, model.text(r, "text")),
                on_error=lambda m, s=shown: self._add(s, m),
            )

    def _add(self, shown: int, text: str) -> None:
        # an answer for a result that is no longer selected is dropped
        if shown == self._shown:
            self.appendPlainText("\n" + text)
