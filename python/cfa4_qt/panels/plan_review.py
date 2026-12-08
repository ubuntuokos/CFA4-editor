"""Plan Review panel (PLR-F1/F2): the plans agents submitted, a section outline, the plan text, the agent
context, the user's annotations (selection to note, edit, resolve, delete, confirm a new place) and the
Compare Versions view. Approval and execution authorization come in later phases as ``human_only``
commands (ADR 0017); this panel has no button for them, and no wire method exists for an agent to call.
"""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import Qt, Signal
from PySide6.QtGui import QColor, QTextCharFormat, QTextCursor, QTextDocument
from PySide6.QtWidgets import (
    QComboBox,
    QHBoxLayout,
    QInputDialog,
    QLabel,
    QListWidget,
    QListWidgetItem,
    QPlainTextEdit,
    QPushButton,
    QSplitter,
    QTabWidget,
    QTextBrowser,
    QTextEdit,
    QTreeWidget,
    QTreeWidgetItem,
    QVBoxLayout,
    QWidget,
)

from ..i18n import N_, fmt, tr
from .plan_review_changes import render_diff, summary_lines
from .plan_review_map import Seg, range_to_doc, selection_to_range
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
MAX_ANNOTATIONS = 5000
KINDS = (
    ("comment", N_("Comment")),
    ("correction", N_("Correction")),
    ("missing_requirement", N_("Missing requirement")),
    ("scope_violation", N_("Scope violation")),
    ("risk", N_("Risk")),
    ("question", N_("Question")),
    ("blocking_issue", N_("Blocking issue")),
    ("acceptance_change", N_("Acceptance change")),
    ("dependency", N_("Dependency")),
    ("decision", N_("Decision")),
)
ANNOTATION_STATES = {
    "opened": N_("Open"),
    "addressed": N_("Addressed"),
    "resolved": N_("Resolved"),
    "withdrawn": N_("Withdrawn"),
}
OUTCOMES = {
    "original": "",
    "carried": N_("moved with the text"),
    "reanchored_by_user": N_("place confirmed"),
    "needs_reanchor": N_("needs a new place"),
    "orphaned": N_("text is gone"),
}
PLACED = ("original", "carried", "reanchored_by_user")
AUTHOR = "user"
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
        self.version_id = ""
        self.plan_id = ""
        self.sections: list[Any] = []
        self.segs: list[Seg] = []
        self.rows: list[dict[str, Any]] = []
        self.versions_info: list[dict[str, Any]] = []
        self._outlines: dict[str, Any] = {}
        self.kind = QComboBox(self)
        self.kind.setObjectName("planreview.kind")
        for key, label in KINDS:
            self.kind.addItem(tr(label), key)
        self.annotate_button = QPushButton(tr("Annotate selection"), self)
        self.annotate_button.setObjectName("planreview.annotate")
        self.annotations = QListWidget(self)
        self.annotations.setObjectName("planreview.annotations")
        self.edit_button = QPushButton(tr("Edit"), self)
        self.edit_button.setObjectName("planreview.annotation.edit")
        self.resolve_button = QPushButton(tr("Resolve"), self)
        self.resolve_button.setObjectName("planreview.annotation.resolve")
        self.delete_button = QPushButton(tr("Delete"), self)
        self.delete_button.setObjectName("planreview.annotation.delete")
        self.place_button = QPushButton(tr("Use the first candidate place"), self)
        self.place_button.setObjectName("planreview.annotation.reanchor")
        self.versions = QComboBox(self)
        self.versions.setObjectName("planreview.versions")
        self.compare_button = QPushButton(tr("Compare with this version"), self)
        self.compare_button.setObjectName("planreview.compare")
        self.changes = QTextBrowser(self)
        self.changes.setObjectName("planreview.changes")
        self.changes.setOpenLinks(False)
        self.changes.setOpenExternalLinks(False)
        self.changes.setDocument(QTextDocument(self.changes))
        left = QSplitter(Qt.Orientation.Vertical, self)
        left.addWidget(self.plans)
        left.addWidget(self.outline)
        notes = QWidget(self)
        notes_layout = QVBoxLayout(notes)
        notes_layout.setContentsMargins(0, 0, 0, 0)
        notes_layout.addWidget(self.annotations, 1)
        buttons = QHBoxLayout()
        for b in (self.edit_button, self.resolve_button, self.delete_button, self.place_button):
            buttons.addWidget(b)
        notes_layout.addLayout(buttons)
        compare = QWidget(self)
        compare_layout = QVBoxLayout(compare)
        compare_layout.setContentsMargins(0, 0, 0, 0)
        row = QHBoxLayout()
        row.addWidget(self.versions, 1)
        row.addWidget(self.compare_button)
        compare_layout.addLayout(row)
        compare_layout.addWidget(self.changes, 1)
        tabs = QTabWidget(self)
        tabs.setObjectName("planreview.tabs")
        tabs.addTab(self.context, tr("Agent context"))
        tabs.addTab(notes, tr("Annotations"))
        tabs.addTab(compare, tr("Compare versions"))
        doc_side = QWidget(self)
        doc_layout = QVBoxLayout(doc_side)
        doc_layout.setContentsMargins(0, 0, 0, 0)
        bar = QHBoxLayout()
        bar.addWidget(self.kind)
        bar.addWidget(self.annotate_button)
        bar.addStretch(1)
        doc_layout.addLayout(bar)
        doc_layout.addWidget(self.document, 1)
        main = QSplitter(Qt.Orientation.Horizontal, self)
        main.addWidget(left)
        main.addWidget(doc_side)
        main.addWidget(tabs)
        main.setSizes([200, 500, 320])
        layout = QVBoxLayout(self)
        layout.setContentsMargins(4, 4, 4, 4)
        layout.addWidget(self.status)
        layout.addWidget(main, 1)
        self.annotate_button.clicked.connect(self._annotate_clicked)
        self.edit_button.clicked.connect(self._edit_clicked)
        self.resolve_button.clicked.connect(lambda: self._event("resolved"))
        self.delete_button.clicked.connect(lambda: self._event("deleted"))
        self.place_button.clicked.connect(self.confirm_first_candidate)
        self.compare_button.clicked.connect(self.compare)
        self.annotations.currentRowChanged.connect(self._annotation_selected)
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
        self.version_id = version_id
        self.annotations.clear()
        self.rows = []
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
        v = version if isinstance(version, dict) else {}
        self.context.setPlainText(context_text(v))
        self.plan_id = str(v.get("planId", ""))
        if self.plan_id and getattr(self.engine, "running", False):
            self.engine.call(
                "plan.versions",
                {"planId": self.plan_id},
                on_reply=lambda r, _b: self.set_versions(r),
                on_error=self.set_error,
            )

    def set_versions(self, reply: Any) -> None:
        rows = reply.get("versions") if isinstance(reply, dict) else None
        self.versions_info = [r for r in rows if isinstance(r, dict)] if isinstance(rows, list) else []
        self.versions.clear()
        for r in self.versions_info:
            if str(r.get("versionId", "")) != self.version_id:
                note = str(r.get("changeSummary") or "")
                self.versions.addItem(f"v{r.get('versionNo', '?')}  {note[:60]}", str(r.get("versionId", "")))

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
        self.sections = sections
        self.segs = []
        self.anchors = render(self.document.document() or QTextDocument(), sections, self.segs)
        self._outlines[self.version_id] = sections
        if self.version_id and getattr(self.engine, "running", False):
            self.load_annotations()

    def _section_selected(self, item: QTreeWidgetItem | None) -> None:
        if item is None:
            return
        pos = self.anchors.get(str(item.data(0, Qt.ItemDataRole.UserRole) or ""))
        if pos is not None:
            cursor = QTextCursor(self.document.document())
            cursor.setPosition(pos)
            self.document.setTextCursor(cursor)
            self.document.ensureCursorVisible()

    # ----- annotations (PLR-F2) -----
    def load_annotations(self) -> None:
        self.engine.call(
            "plan.annotations",
            {"versionId": self.version_id},
            on_reply=lambda r, _b: self.set_annotations(r),
            on_error=self.set_error,
        )

    def set_annotations(self, reply: Any) -> None:
        rows = reply.get("annotations") if isinstance(reply, dict) else None
        self.rows = [r for r in rows[:MAX_ANNOTATIONS] if isinstance(r, dict)] if isinstance(rows, list) else []
        self.annotations.clear()
        for r in self.rows:
            state = tr(ANNOTATION_STATES.get(str(r.get("state")), str(r.get("state"))))
            outcome = OUTCOMES.get(str(r.get("outcome")), "")
            kind = dict(KINDS).get(str(r.get("kind")), str(r.get("kind")))
            tail = f"  ·  {tr(outcome)}" if outcome else ""
            self.annotations.addItem(f"{tr(kind)}  ·  {state}{tail}\n{str(r.get('body', ''))[:200]}")
        self._highlight()

    def _highlight(self) -> None:
        """Mark the text of every annotation that has a place in this version."""
        marks: list[QTextEdit.ExtraSelection] = []
        doc = self.document.document()
        for r in self.rows:
            start, end = r.get("start"), r.get("end")
            if r.get("outcome") not in PLACED or not isinstance(start, int) or not isinstance(end, int) or doc is None:
                continue
            for a, b in range_to_doc(self.segs, str(r.get("sectionKey", "")), start, end):
                sel = QTextEdit.ExtraSelection()
                cur = QTextCursor(doc)
                cur.setPosition(a)
                cur.setPosition(b, QTextCursor.MoveMode.KeepAnchor)
                sel.cursor = cur
                f = QTextCharFormat()
                f.setBackground(QColor(255, 200, 0, 90))
                sel.format = f
                marks.append(sel)
        self.document.setExtraSelections(marks)

    def selection_range(self) -> tuple[str, int, int] | None:
        """The current selection as ``(section key, start, end)`` in scalar values, or ``None``."""
        cur = self.document.textCursor()
        return selection_to_range(self.segs, cur.selectionStart(), cur.selectionEnd())

    def add_annotation(self, body: str) -> bool:
        """Send the current selection as a new annotation. Returns ``False`` (and says why) if there is none."""
        if not self.version_id or not getattr(self.engine, "running", False):
            return False
        rng = self.selection_range()
        if rng is None:
            self.status.setText(tr("Select some text inside one section first."))
            return False
        key, start, end = rng
        self.engine.call(
            "plan.annotation.create",
            {
                "versionId": self.version_id,
                "sectionKey": key,
                "kind": str(self.kind.currentData() or "comment"),
                "start": start,
                "end": end,
                "body": body,
                "author": AUTHOR,
            },
            on_reply=lambda _r, _b: self.load_annotations(),
            on_error=self.set_error,
        )
        return True

    def _annotate_clicked(self) -> None:
        if self.selection_range() is None:
            self.status.setText(tr("Select some text inside one section first."))
            return
        body, ok = QInputDialog.getMultiLineText(self, tr("Annotation"), tr("Your note:"))
        if ok and body.strip():
            self.add_annotation(body)

    def _current_row(self) -> dict[str, Any] | None:
        i = self.annotations.currentRow()
        return self.rows[i] if 0 <= i < len(self.rows) else None

    def edit_annotation(self, body: str) -> None:
        row = self._current_row()
        if row is not None and getattr(self.engine, "running", False):
            self.engine.call(
                "plan.annotation.edit",
                {"annotationId": row.get("annotationId"), "body": body, "author": AUTHOR},
                on_reply=lambda _r, _b: self.load_annotations(),
                on_error=self.set_error,
            )

    def _edit_clicked(self) -> None:
        row = self._current_row()
        if row is None:
            return
        body, ok = QInputDialog.getMultiLineText(self, tr("Annotation"), tr("Your note:"), str(row.get("body", "")))
        if ok and body.strip():
            self.edit_annotation(body)

    def _event(self, event: str) -> None:
        row = self._current_row()
        if row is not None and getattr(self.engine, "running", False):
            params = {"annotationId": row.get("annotationId"), "event": event, "actor": AUTHOR, "actorKind": "user"}
            if event == "resolved":
                params["resolution"] = "accepted"
            self.engine.call(
                "plan.annotation.event", params, on_reply=lambda _r, _b: self.load_annotations(), on_error=self.set_error
            )

    def confirm_first_candidate(self) -> None:
        """The user confirms the first candidate place of an annotation that needs one."""
        row = self._current_row()
        cands = row.get("candidates") if row else None
        if row is None or row.get("outcome") != "needs_reanchor" or not isinstance(cands, list) or not cands:
            self.status.setText(tr("This annotation has no candidate place."))
            return
        c = cands[0]
        if isinstance(c, dict) and getattr(self.engine, "running", False):
            self.engine.call(
                "plan.annotation.reanchor",
                {
                    "annotationId": row.get("annotationId"),
                    "toVersionId": self.version_id,
                    "sectionKey": c.get("section_key"),
                    "start": c.get("start"),
                    "end": c.get("end"),
                    "author": AUTHOR,
                },
                on_reply=lambda _r, _b: self.load_annotations(),
                on_error=self.set_error,
            )

    def _annotation_selected(self, index: int) -> None:
        """Scroll to the text of the chosen annotation, if it has a place here."""
        if not 0 <= index < len(self.rows):
            return
        r = self.rows[index]
        start, end = r.get("start"), r.get("end")
        if r.get("outcome") in PLACED and isinstance(start, int) and isinstance(end, int):
            spans = range_to_doc(self.segs, str(r.get("sectionKey", "")), start, end)
            doc = self.document.document()
            if spans and doc is not None:
                cur = QTextCursor(doc)
                cur.setPosition(spans[0][0])
                self.document.setTextCursor(cur)
                self.document.ensureCursorVisible()

    # ----- compare versions (PLR-F2) -----
    def compare(self) -> None:
        """Compare the chosen (other) version with the one shown."""
        other = str(self.versions.currentData() or "")
        if not other or not self.version_id or not getattr(self.engine, "running", False):
            return
        known = {str(v.get("versionId")): int(v.get("versionNo", 0)) for v in self.versions_info}
        a, b = (other, self.version_id) if known.get(other, 0) < known.get(self.version_id, 0) else (self.version_id, other)
        self._pending = {"from": a, "to": b, "diff": None}
        for vid in (a, b):
            self.engine.call(
                "plan.outline",
                {"versionId": vid},
                on_reply=lambda r, _b, vid=vid: self._cache_outline(vid, r),
                on_error=self.set_error,
            )
        self.engine.call(
            "plan.diff",
            {"fromVersionId": a, "toVersionId": b},
            on_reply=lambda r, _b: self._diff_arrived(r),
            on_error=self.set_error,
        )

    def _cache_outline(self, version_id: str, reply: Any) -> None:
        self._outlines[version_id] = reply.get("sections") if isinstance(reply, dict) else []
        self._draw_diff()

    def _diff_arrived(self, reply: Any) -> None:
        pending = getattr(self, "_pending", None)
        if pending is not None and isinstance(reply, dict):
            pending["diff"] = reply.get("diff")
            self.status.setText(" ".join(summary_lines(reply.get("diff") or {})))
        self._draw_diff()

    def _draw_diff(self) -> None:
        p = getattr(self, "_pending", None)
        if p and p["diff"] is not None and p["from"] in self._outlines and p["to"] in self._outlines:
            render_diff(self.changes.document() or QTextDocument(), p["diff"], self._outlines[p["from"]], self._outlines[p["to"]])
