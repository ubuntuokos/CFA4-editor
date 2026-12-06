"""Plan Review panel (PLR-F1, read only): the plans agents submitted, a section outline, the plan text and
the agent context. It only reads (``plan.list``, ``plan.get``, ``plan.outline``). Approval and execution
authorization come in later phases as ``human_only`` commands (ADR 0017); this panel has no button for
them, and no wire method exists for an agent to call.
"""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import Qt, Signal
from PySide6.QtGui import QTextCursor, QTextDocument
from PySide6.QtWidgets import (
    QLabel,
    QListWidget,
    QListWidgetItem,
    QPlainTextEdit,
    QSplitter,
    QTextBrowser,
    QTreeWidget,
    QTreeWidgetItem,
    QVBoxLayout,
    QWidget,
)

from ..i18n import N_, fmt, tr
from .plan_review_view import render

STATES = {
    "draft": N_("Draft"),
    "in_review": N_("In review"),
    "changes_requested": N_("Changes requested"),
    "rejected": N_("Rejected"),
    "approved": N_("Approved"),
    "execution_ready": N_("Execution authorized"),
    "executing": N_("Executing"),
    "completed": N_("Completed"),
}
MAX_PLANS = 1000
NOT_PROVIDED = "Not Provided"
FIELD_LABELS = (
    ("goal", N_("Goal")),
    ("scope", N_("Plan scope")),
    ("exclusions", N_("Exclusions")),
    ("dependencies", N_("Dependencies")),
    ("risks", N_("Risks")),
    ("acceptance_criteria", N_("Acceptance criteria")),
    ("expected_output", N_("Expected output")),
    ("agent_id", N_("Agent")),
    ("session_id", N_("Session")),
    ("task_id", N_("Task")),
)


def context_text(version: dict[str, Any]) -> str:
    """The agent context of a version: its structured fields, with ``Not Provided`` shown as such."""
    meta = version.get("meta")
    meta = meta if isinstance(meta, dict) else {}
    lines = [fmt("Content hash: {hash}", hash=str(version.get("contentSha256", "")))]
    for key, label in FIELD_LABELS:
        value = meta.get(key, NOT_PROVIDED)
        lines.append(f"{tr(label)}: {value if isinstance(value, str) else NOT_PROVIDED}")
    return "\n".join(lines)


class PlanReviewPanel(QWidget):
    """Plans list, outline, document and agent context. Read only."""

    # Never emitted (the panel has no commands); the main window connects every panel's `command`.
    command = Signal(str, dict)

    def __init__(self, engine: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.engine = engine
        self.setObjectName("panel.PlanReview")
        self.anchors: dict[str, int] = {}
        self.plans = QListWidget(self)
        self.plans.setObjectName("planreview.plans")
        self.outline = QTreeWidget(self)
        self.outline.setObjectName("planreview.outline")
        self.outline.setHeaderHidden(True)
        self.document = QTextBrowser(self)
        self.document.setObjectName("planreview.document")
        self.document.setOpenLinks(False)
        self.document.setOpenExternalLinks(False)
        self.document.setDocument(QTextDocument(self.document))
        self.context = QPlainTextEdit(self)
        self.context.setObjectName("planreview.context")
        self.context.setReadOnly(True)
        self.status = QLabel(self)
        self.status.setObjectName("planreview.status")
        left = QSplitter(Qt.Orientation.Vertical, self)
        left.addWidget(self.plans)
        left.addWidget(self.outline)
        main = QSplitter(Qt.Orientation.Horizontal, self)
        main.addWidget(left)
        main.addWidget(self.document)
        main.addWidget(self.context)
        main.setSizes([200, 500, 220])
        layout = QVBoxLayout(self)
        layout.setContentsMargins(4, 4, 4, 4)
        layout.addWidget(self.status)
        layout.addWidget(main, 1)
        self.plans.currentItemChanged.connect(self._plan_selected)
        self.outline.currentItemChanged.connect(self._section_selected)
        self.status.setText(tr("No plans yet."))

    # ----- loading -----
    def watch(self, shown: bool) -> None:
        if shown:
            self.refresh()

    def refresh(self) -> None:
        if not getattr(self.engine, "running", False):
            return
        self.engine.call("plan.list", {}, on_reply=lambda r, _b: self.set_plans(r), on_error=self.set_error)

    def set_error(self, message: str) -> None:
        self.status.setText(fmt("Plans are not available: {why}", why=str(message)))

    def set_plans(self, reply: Any) -> None:
        rows = reply.get("plans") if isinstance(reply, dict) else None
        rows = rows[:MAX_PLANS] if isinstance(rows, list) else []
        self.plans.clear()
        for row in rows:
            if not isinstance(row, dict):
                continue
            state = str(row.get("state", ""))
            title = str(row.get("title", ""))
            item = QListWidgetItem(f"{title}  ·  {tr(STATES.get(state, state))}")
            item.setData(Qt.ItemDataRole.UserRole, str(row.get("versionId", "")))
            self.plans.addItem(item)
        self.status.setText(fmt("{n} plans", n=self.plans.count()) if self.plans.count() else tr("No plans yet."))

    def _plan_selected(self, item: QListWidgetItem | None) -> None:
        if item is None or not getattr(self.engine, "running", False):
            return
        version_id = str(item.data(Qt.ItemDataRole.UserRole) or "")
        if not version_id:
            return
        self.engine.call(
            "plan.get", {"versionId": version_id}, on_reply=lambda r, _b: self.set_version(r), on_error=self.set_error
        )
        self.engine.call(
            "plan.outline",
            {"versionId": version_id},
            on_reply=lambda r, _b: self.set_outline(r),
            on_error=self.set_error,
        )

    def set_version(self, version: Any) -> None:
        self.context.setPlainText(context_text(version if isinstance(version, dict) else {}))

    def set_outline(self, reply: Any) -> None:
        sections = reply.get("sections") if isinstance(reply, dict) else None
        sections = sections if isinstance(sections, list) else []
        self.outline.clear()
        for sec in sections:
            if isinstance(sec, dict):
                level = sec.get("level", 0)
                level = level if isinstance(level, int) else 0
                title = str(sec.get("title", "")) or tr("(start of the plan)")
                row = QTreeWidgetItem(["    " * max(0, level - 1) + title])
                row.setData(0, Qt.ItemDataRole.UserRole, str(sec.get("key", "")))
                self.outline.addTopLevelItem(row)
        self.anchors = render(self.document.document() or QTextDocument(), sections)

    def _section_selected(self, item: QTreeWidgetItem | None) -> None:
        if item is None:
            return
        pos = self.anchors.get(str(item.data(0, Qt.ItemDataRole.UserRole) or ""))
        if pos is not None:
            cursor = QTextCursor(self.document.document())
            cursor.setPosition(pos)
            self.document.setTextCursor(cursor)
            self.document.ensureCursorVisible()
