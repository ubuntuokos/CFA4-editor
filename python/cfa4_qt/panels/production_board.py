"""Production Board (phase F8, H-22): where a motion production stands, stage by stage.

Read-only. ``gate.get`` fills the list (REF, STORY, CHARACTER, KEYFRAMES, CLIPS, AUDIO, FINAL, each with its
state), the rules of the selected stage and whether the production is ready for approval. The decisions that
belong to a person (``gate.review``, ``gate.promote``, ``gate.notApplicable``) are ``human_only``
(R5.12, ADR 0017); they get their own confirmation dialog and have no button here.

Automation ids: ``production.stages`` (rows are the parts ``production.stage.<STAGE>``),
``production.rules``, ``production.approval``, ``production.refresh``, ``production.message``.
"""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import QRect, Qt, Signal
from PySide6.QtWidgets import QHBoxLayout, QLabel, QListWidget, QListWidgetItem, QPushButton, QVBoxLayout, QWidget

from ..i18n import fmt, tr
from ..design import scale

MAX_ROWS = 50  # what an engine sends is untrusted


def _list(value: Any) -> list[Any]:
    return value if isinstance(value, list) else []


def _dict(value: Any) -> dict[str, Any]:
    return value if isinstance(value, dict) else {}


def _text(value: Any) -> str:
    return value if isinstance(value, str) else ""


class ProductionBoardPanel(QWidget):
    """Window ▸ Production Board."""

    command = Signal(str, dict)
    message = Signal(str)

    def __init__(self, engine: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("panel.ProductionBoard")
        self.engine = engine
        self.data: dict[str, Any] = {}
        root = QVBoxLayout(self)
        root.setContentsMargins(scale.px(6), scale.px(6), scale.px(6), scale.px(6))
        top = QHBoxLayout()
        self.approval = QLabel("", self)
        self.approval.setObjectName("production.approval")
        self.approval.setWordWrap(True)
        top.addWidget(self.approval, 1)
        self.refresh_button = QPushButton(tr("Refresh"), self)
        self.refresh_button.setObjectName("production.refresh")
        self.refresh_button.clicked.connect(self.refresh)
        top.addWidget(self.refresh_button)
        root.addLayout(top)
        self.stages = QListWidget(self)
        self.stages.setObjectName("production.stages")
        self.stages.currentItemChanged.connect(lambda _c, _p=None: self._show_rules())
        root.addWidget(self.stages, 1)
        self.rules = QListWidget(self)
        self.rules.setObjectName("production.rules")
        root.addWidget(self.rules, 1)
        self.note = QLabel("", self)
        self.note.setObjectName("production.message")
        self.note.setWordWrap(True)
        root.addWidget(self.note)

    def _ready(self) -> bool:
        return bool(getattr(self.engine, "running", False))

    def watch(self, shown: bool) -> None:
        if shown:
            self.refresh()

    def _say(self, text: str) -> None:
        self.note.setText(text)
        if text:
            self.message.emit(text)

    def refresh(self) -> None:
        if not self._ready():
            return
        self.engine.execute("gate.get", {}, on_reply=self._got, on_error=lambda m: self._say(str(m)))

    def _got(self, result: Any, _b: Any = None) -> None:
        self.data = _dict(result)
        keep = self.current_stage()
        self.stages.blockSignals(True)
        self.stages.clear()
        for row in _list(self.data.get("stages"))[:MAX_ROWS]:
            d = _dict(row)
            name = _text(d.get("stage"))
            if not name:
                continue
            item = QListWidgetItem(f"{name}  {_text(d.get('state'))}")
            item.setData(Qt.ItemDataRole.UserRole, name)
            self.stages.addItem(item)
        self.stages.blockSignals(False)
        ap = _dict(self.data.get("approval"))
        if ap.get("ready") is True:
            self.approval.setText(tr("Ready for approval"))
        else:
            self.approval.setText(fmt("Not ready for approval: {reason}", reason=_text(ap.get("reason"))))
        for i in range(self.stages.count()):
            it = self.stages.item(i)
            if it is not None and it.data(Qt.ItemDataRole.UserRole) == keep:
                self.stages.setCurrentRow(i)
                break
        else:
            if self.stages.count():
                self.stages.setCurrentRow(0)
        self._show_rules()

    def current_stage(self) -> str | None:
        item = self.stages.currentItem()
        v = item.data(Qt.ItemDataRole.UserRole) if item is not None else None
        return v if isinstance(v, str) else None

    def _show_rules(self) -> None:
        self.rules.clear()
        stage = self.current_stage()
        for row in _list(self.data.get("rules"))[:MAX_ROWS * 4]:
            d = _dict(row)
            if _text(d.get("stage")) == stage:
                self.rules.addItem(f"{_text(d.get('id'))}  {_text(d.get('kind'))}  {_text(d.get('mode'))}")

    def automation_parts(self) -> list[tuple[str, QRect, str]]:
        out: list[tuple[str, QRect, str]] = []
        view = self.stages.viewport()
        for i in range(self.stages.count()):
            item = self.stages.item(i)
            name = item.data(Qt.ItemDataRole.UserRole) if item is not None else None
            if item is None or not isinstance(name, str):
                continue
            r = self.stages.visualItemRect(item).intersected(view.rect())
            if r.isValid():
                out.append((f"production.stage.{name}", r.translated(view.pos()), item.text()))
        return out
