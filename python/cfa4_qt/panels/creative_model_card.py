"""Non-blocking model recommendation card (CFA4-CREATIVE-AI-WORKFLOW-001 §10, AC-20).

CFA4 does not distribute models. The user starts every download. Licence acceptance is
``human_only``. Manual editing continues while the card is visible.
"""

from __future__ import annotations

from typing import Any

from PySide6.QtWidgets import QLabel, QSizePolicy, QVBoxLayout, QWidget

from ..i18n import fmt, tr

NOTICE = (
    "CFA4 does not distribute models. You start every download yourself. "
    "Only you decide whether to accept a model licence. Manual editing continues without a model."
)


class ModelRecommendCard(QWidget):
    """Shows a recommendation; never downloads and never accepts a licence."""

    def __init__(self, engine: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.engine = engine
        self.setObjectName("creativeModel.card")
        self.title = QLabel(tr("Model recommendation"), self)
        self.title.setObjectName("creativeModel.title")
        self.body = QLabel(tr("CFA4 does not distribute models. You start every download yourself. Only you decide whether to accept a model licence. Manual editing continues without a model."), self)
        self.body.setObjectName("creativeModel.body")
        self.body.setWordWrap(True)
        self.detail = QLabel("", self)
        self.detail.setObjectName("creativeModel.detail")
        self.detail.setWordWrap(True)
        root = QVBoxLayout(self)
        root.setContentsMargins(0, 0, 0, 0)
        root.addWidget(self.title)
        root.addWidget(self.body)
        root.addWidget(self.detail)
        # wrapped text needs its height for the width: never let the card shrink below it (DS6e)
        for lab in (self.body, self.detail):
            lab.setSizePolicy(QSizePolicy.Policy.Preferred, QSizePolicy.Policy.MinimumExpanding)
        self.setSizePolicy(QSizePolicy.Policy.Preferred, QSizePolicy.Policy.MinimumExpanding)

    def refresh(self) -> None:
        if not getattr(self.engine, "running", False):
            return
        self.engine.execute("creative.model.recommend", {"function": "storyboard"}, on_reply=self._got, on_error=lambda _m: None)

    def _got(self, result: Any, _binary: bytes | None = None) -> None:
        if not isinstance(result, dict):
            return
        recs = result.get("recommendations")
        first = recs[0] if isinstance(recs, list) and recs and isinstance(recs[0], dict) else {}
        self.detail.setText(
            fmt(
                "Function: {function}. Hardware: {hardware}. Source: {source}. Licence: {license}.",
                function=str(first.get("function") or result.get("function") or ""),
                hardware=str(first.get("hardware") or ""),
                source=str(first.get("source") or ""),
                license=str(first.get("license") or ""),
            )
        )
