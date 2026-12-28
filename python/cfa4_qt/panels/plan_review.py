"""Plan Review panel: the plans agents submitted, a section outline, the plan text and the agent context
(PLR-F1), and, since PLR-F2, the user's annotations on a version (select text, add a comment, edit, resolve,
withdraw, delete; the history with the agent's answers) and Compare Versions (``plan.diff``).

Annotating is the user's: the widgets that write an annotation have no automation id (ADR 0017: not
reachable from ``ui.click``), and the MCP server has no annotation tool. Approval and execution
authorization come in later phases as ``human_only`` commands; this panel has no button for them, and no
wire method exists for an agent to call.
"""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import Qt, Signal
from PySide6.QtGui import QColor, QTextCursor, QTextDocument
from PySide6.QtWidgets import (
    QComboBox,
    QHBoxLayout,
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

from ..design import content_panels as CP
from ..i18n import N_, fmt, tr
from .plan_review_compare import render_diff
from .plan_review_notes import SelectionError, range_to_doc, selection_to_range
from .plan_review_view import Segment, render
from ..design import scale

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
MAX_NOTES = 5000
MAX_VERSIONS = 1000
ACTOR = "user"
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
NOTE_STATES = {
    "opened": N_("open"),
    "addressed": N_("answered by the agent"),
    "resolved": N_("resolved"),
    "withdrawn": N_("withdrawn"),
}
PLACES = {
    "own": N_("here"),
    "carried": N_("carried here"),
    "reanchored_by_user": N_("placed by you"),
    "needs_reanchor": N_("needs a new place"),
    "orphaned": N_("text not found"),
}
PLACED = ("own", "carried", "reanchored_by_user")
SELECTION_ERRORS = {
    "empty": N_("Select some text first."),
    "outside": N_("The selection is not in text that can carry a note (tables and quotes can not)."),
    "sections": N_("A note stays inside one section."),
    "too_long": N_("The selection is too long for a note."),
}
RESOLUTIONS = (("accepted", N_("Accepted")), ("rejected", N_("Rejected")), ("deferred", N_("Deferred")))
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


def _dict(value: Any) -> dict[str, Any]:
    return value if isinstance(value, dict) else {}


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
        self.segments: list[Segment] = []
        self.version_id = ""
        self.plan_id = ""
        self.notes: list[dict[str, Any]] = []
        self.versions: list[dict[str, Any]] = []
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
        self._build_notes()
        self._build_compare()
        tabs = QTabWidget(self)
        tabs.setObjectName("planreview.tabs")
        tabs.addTab(self.context, tr("Context"))
        tabs.addTab(self.notes_tab, tr("Annotations"))
        tabs.addTab(self.compare_tab, tr("Compare versions"))
        left = QSplitter(Qt.Orientation.Vertical, self)
        left.addWidget(self.plans)
        left.addWidget(self.outline)
        main = QSplitter(Qt.Orientation.Horizontal, self)
        main.addWidget(left)
        main.addWidget(self.document)
        main.addWidget(tabs)
        main.setSizes([200, 480, 280])
        layout = QVBoxLayout(self)
        layout.setContentsMargins(scale.px(4), scale.px(4), scale.px(4), scale.px(4))
        layout.addWidget(self.status)
        layout.addWidget(main, 1)
        self.plans.currentItemChanged.connect(self._plan_selected)
        self.outline.currentItemChanged.connect(self._section_selected)
        self.document.selectionChanged.connect(self._selection_changed)
        self.status.setText(tr("No plans yet."))

    # ----- the annotations tab -----
    # The widgets that write have no object name: no automation id, so ``ui.click`` can not press them.
    def _build_notes(self) -> None:
        self.notes_tab = QWidget(self)
        self.note_list = QListWidget(self.notes_tab)
        self.note_list.setObjectName("planreview.notes")
        self.note_history = QTextBrowser(self.notes_tab)
        self.note_history.setObjectName("planreview.noteHistory")
        self.note_history.setOpenLinks(False)
        self.note_history.setOpenExternalLinks(False)
        self.note_kind = QComboBox(self.notes_tab)
        for key, label in KINDS:
            self.note_kind.addItem(tr(label), key)
        self.note_body = QPlainTextEdit(self.notes_tab)
        self.note_body.setPlaceholderText(tr("Your comment on the selected text"))
        self.note_resolution = QComboBox(self.notes_tab)
        for key, label in RESOLUTIONS:
            self.note_resolution.addItem(tr(label), key)
        self.note_hint = QLabel(self.notes_tab)
        self.note_hint.setWordWrap(True)
        self.add_button = QPushButton(tr("Add note on selection"), self.notes_tab)
        self.save_button = QPushButton(tr("Save comment"), self.notes_tab)
        self.place_button = QPushButton(tr("Place on selection"), self.notes_tab)
        self.resolve_button = QPushButton(tr("Resolve"), self.notes_tab)
        self.withdraw_button = QPushButton(tr("Withdraw"), self.notes_tab)
        self.delete_button = QPushButton(tr("Delete"), self.notes_tab)
        layout = QVBoxLayout(self.notes_tab)
        layout.setContentsMargins(scale.px(2), scale.px(2), scale.px(2), scale.px(2))
        layout.addWidget(self.note_list, 2)
        layout.addWidget(self.note_hint)
        row = QHBoxLayout()
        row.addWidget(self.note_kind)
        row.addWidget(self.add_button)
        layout.addLayout(row)
        layout.addWidget(self.note_body, 1)
        row = QHBoxLayout()
        row.addWidget(self.save_button)
        row.addWidget(self.place_button)
        layout.addLayout(row)
        row = QHBoxLayout()
        row.addWidget(self.note_resolution)
        row.addWidget(self.resolve_button)
        row.addWidget(self.withdraw_button)
        row.addWidget(self.delete_button)
        layout.addLayout(row)
        layout.addWidget(self.note_history, 2)
        self.note_list.currentItemChanged.connect(self._note_selected)
        self.add_button.clicked.connect(self.add_note)
        self.save_button.clicked.connect(self.save_note)
        self.place_button.clicked.connect(self.place_note)
        self.resolve_button.clicked.connect(lambda: self.note_event("resolved"))
        self.withdraw_button.clicked.connect(lambda: self.note_event("withdrawn"))
        self.delete_button.clicked.connect(lambda: self.note_event("deleted"))
        self._buttons_changed()

    def _build_compare(self) -> None:
        self.compare_tab = QWidget(self)
        self.compare_with = QComboBox(self.compare_tab)
        self.compare_with.setObjectName("planreview.compareWith")
        self.compare_button = QPushButton(tr("Compare with this version"), self.compare_tab)
        self.compare_button.setObjectName("planreview.compare")
        self.compare_view = QTextBrowser(self.compare_tab)
        self.compare_view.setObjectName("planreview.compareView")
        self.compare_view.setOpenLinks(False)
        self.compare_view.setOpenExternalLinks(False)
        self.compare_view.setDocument(QTextDocument(self.compare_view))
        layout = QVBoxLayout(self.compare_tab)
        layout.setContentsMargins(scale.px(2), scale.px(2), scale.px(2), scale.px(2))
        row = QHBoxLayout()
        row.addWidget(self.compare_with, 1)
        row.addWidget(self.compare_button)
        layout.addLayout(row)
        layout.addWidget(self.compare_view, 1)
        self.compare_button.clicked.connect(self.compare)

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
        self.notes = []
        self.versions = []
        self.compare_with.clear()
        self.compare_view.document().clear()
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
        plan_id = version.get("planId") if isinstance(version, dict) else None
        self.plan_id = plan_id if isinstance(plan_id, str) else ""
        if self.plan_id and getattr(self.engine, "running", False):
            self.engine.call(
                "plan.versions",
                {"planId": self.plan_id},
                on_reply=lambda r, _b: self.set_versions(r),
                on_error=self.set_error,
            )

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
        self.segments = []
        self.anchors = render(self.document.document() or QTextDocument(), sections, self.segments)
        self._highlight()
        self._load_notes()

    def _section_selected(self, item: QTreeWidgetItem | None) -> None:
        if item is None:
            return
        pos = self.anchors.get(str(item.data(0, Qt.ItemDataRole.UserRole) or ""))
        if pos is not None:
            cursor = QTextCursor(self.document.document())
            cursor.setPosition(pos)
            self.document.setTextCursor(cursor)
            self.document.ensureCursorVisible()

    # ----- annotations -----
    def _load_notes(self) -> None:
        if self.version_id and getattr(self.engine, "running", False):
            self.engine.call(
                "plan.annotation.list",
                {"versionId": self.version_id},
                on_reply=lambda r, _b: self.set_notes(r),
                on_error=self.set_error,
            )

    def set_notes(self, reply: Any) -> None:
        rows = reply.get("annotations") if isinstance(reply, dict) else None
        self.notes = [r for r in (rows[:MAX_NOTES] if isinstance(rows, list) else []) if isinstance(r, dict)]
        keep = self._current_note_id()
        self.note_list.clear()
        for note in self.notes:
            place = _dict(note.get("place"))
            state = str(note.get("state", ""))
            where = str(place.get("status", ""))
            head = str(note.get("body", "")).replace("\n", " ")[:60]
            item = QListWidgetItem(f"[{tr(NOTE_STATES.get(state, state))}] {head}  ·  {tr(PLACES.get(where, where))}")
            item.setData(Qt.ItemDataRole.UserRole, str(note.get("annotationId", "")))
            self.note_list.addItem(item)
            if item.data(Qt.ItemDataRole.UserRole) == keep:
                self.note_list.setCurrentItem(item)
        self._highlight()
        self._buttons_changed()

    def _current_note_id(self) -> str:
        item = self.note_list.currentItem()
        return str(item.data(Qt.ItemDataRole.UserRole) or "") if item is not None else ""

    def _current_note(self) -> dict[str, Any] | None:
        wanted = self._current_note_id()
        return next((n for n in self.notes if n.get("annotationId") == wanted), None) if wanted else None

    def _highlight(self) -> None:
        """Mark the placed notes in the document; a note that needs a place or lost its text is only in the list."""
        marks: list[QTextEdit.ExtraSelection] = []
        doc = self.document.document()
        for note in self.notes:
            place = _dict(note.get("place"))
            if place.get("status") not in PLACED or note.get("state") == "withdrawn":
                continue
            start, end, key = place.get("start"), place.get("end"), place.get("sectionKey")
            if not (isinstance(start, int) and isinstance(end, int) and isinstance(key, str)):
                continue
            span = range_to_doc(self.segments, key, start, end)
            if span is None or doc is None:
                continue
            mark = QTextEdit.ExtraSelection()
            cursor = QTextCursor(doc)
            cursor.setPosition(span[0])
            cursor.setPosition(span[1], QTextCursor.MoveMode.KeepAnchor)
            mark.cursor = cursor
            mark.format.setBackground(QColor(*CP.PLAN_MARK_YELLOW))
            marks.append(mark)
        self.document.setExtraSelections(marks)

    def _selection_changed(self) -> None:
        self._buttons_changed()

    def _selection(self) -> Any:
        """The usable selection of the document, or ``None`` (the reason is shown in the hint)."""
        cursor = self.document.textCursor()
        try:
            return selection_to_range(self.segments, cursor.selectionStart(), cursor.selectionEnd())
        except SelectionError as exc:
            self.note_hint.setText(tr(SELECTION_ERRORS.get(exc.code, "")))
            return None

    def _buttons_changed(self) -> None:
        note = self._current_note()
        running = bool(self.version_id) and bool(getattr(self.engine, "running", False))
        self.note_hint.setText("")
        has_selection = running and self._selection() is not None
        live = note is not None and running and note.get("state") not in ("withdrawn",)
        mine = live and note is not None and note.get("madeInVersionId") == self.version_id
        self.add_button.setEnabled(has_selection)
        self.save_button.setEnabled(bool(mine))
        self.place_button.setEnabled(
            bool(
                has_selection
                and note is not None
                and _dict(note.get("place")).get("status") in ("needs_reanchor", "orphaned")
            )
        )
        self.resolve_button.setEnabled(bool(live))
        self.withdraw_button.setEnabled(bool(live))
        self.delete_button.setEnabled(note is not None and running)

    def _note_selected(self, item: QListWidgetItem | None) -> None:
        note = self._current_note()
        self.note_body.setPlainText(str(note.get("body", "")) if note else "")
        self.note_history.document().clear()
        self._buttons_changed()
        if item is None or note is None or not getattr(self.engine, "running", False):
            return
        self.engine.call(
            "plan.annotation.history",
            {"annotationId": note.get("annotationId")},
            on_reply=lambda r, _b: self.set_history(r),
            on_error=self.set_error,
        )

    def set_history(self, reply: Any) -> None:
        """Show the comment revisions, the events and the agent's answers of the selected note, oldest first."""
        history = reply.get("history") if isinstance(reply, dict) else None
        history = history if isinstance(history, dict) else {}
        lines: list[str] = []
        for rev in history.get("revisions", []) if isinstance(history.get("revisions"), list) else []:
            if isinstance(rev, dict):
                lines.append(fmt("Comment {n}: {body}", n=rev.get("revNo", ""), body=str(rev.get("body", ""))))
        for ev in history.get("events", []) if isinstance(history.get("events"), list) else []:
            if isinstance(ev, dict):
                who = tr("Agent") if ev.get("actorKind") == "agent" else tr("You")
                state = str(ev.get("event", ""))
                line = f"{who}: {tr(NOTE_STATES.get(state, state))}"
                if ev.get("agentResponse"):
                    line += f" – {ev['agentResponse']}"
                lines.append(line)
        for link in history.get("links", []) if isinstance(history.get("links"), list) else []:
            if isinstance(link, dict):
                where = str(link.get("outcome", ""))
                lines.append(fmt("New version: {place}", place=tr(PLACES.get(where, where))))
        self.note_history.setPlainText("\n".join(lines))

    def _done(self, _reply: Any, _body: Any = None) -> None:
        self._load_notes()

    def add_note(self) -> None:
        chosen = self._selection()
        body = self.note_body.toPlainText()
        if chosen is None or not body.strip() or not self.version_id:
            if chosen is not None:
                self.note_hint.setText(tr("Write a comment first."))
            return
        self.engine.call(
            "plan.annotation.add",
            {
                "versionId": self.version_id,
                "sectionKey": chosen.section_key,
                "kind": str(self.note_kind.currentData()),
                "start": chosen.start,
                "end": chosen.end,
                "body": body,
                "authorRef": ACTOR,
            },
            on_reply=self._done,
            on_error=self.set_error,
        )

    def save_note(self) -> None:
        note = self._current_note()
        if note is not None and self.note_body.toPlainText().strip():
            self.engine.call(
                "plan.annotation.edit",
                {"annotationId": note.get("annotationId"), "body": self.note_body.toPlainText(), "authorRef": ACTOR},
                on_reply=self._done,
                on_error=self.set_error,
            )

    def note_event(self, event: str) -> None:
        note = self._current_note()
        if note is None:
            return
        resolution = str(self.note_resolution.currentData()) if event == "resolved" else "none"
        self.engine.call(
            "plan.annotation.event",
            {
                "annotationId": note.get("annotationId"),
                "event": event,
                "resolution": resolution,
                "actorKind": "user",
                "actorRef": ACTOR,
            },
            on_reply=self._done,
            on_error=self.set_error,
        )

    def place_note(self) -> None:
        """Give a note that needs a place (or lost its text) the selected text in this version."""
        note, chosen = self._current_note(), self._selection()
        if note is None or chosen is None:
            return
        self.engine.call(
            "plan.annotation.reanchor",
            {
                "annotationId": note.get("annotationId"),
                "toVersionId": self.version_id,
                "sectionKey": chosen.section_key,
                "start": chosen.start,
                "end": chosen.end,
                "actorRef": ACTOR,
            },
            on_reply=self._done,
            on_error=self.set_error,
        )

    # ----- compare versions -----
    def set_versions(self, reply: Any) -> None:
        rows = reply.get("versions") if isinstance(reply, dict) else None
        self.versions = [r for r in (rows[:MAX_VERSIONS] if isinstance(rows, list) else []) if isinstance(r, dict)]
        self.compare_with.clear()
        for row in self.versions:
            vid = str(row.get("versionId", ""))
            if vid and vid != self.version_id:
                self.compare_with.addItem(
                    fmt("Version {n}: {title}", n=row.get("versionNo", ""), title=str(row.get("title", ""))), vid
                )
        self.compare_button.setEnabled(self.compare_with.count() > 0)

    def compare(self) -> None:
        other = self.compare_with.currentData()
        if isinstance(other, str) and other and self.version_id and getattr(self.engine, "running", False):
            self.engine.call(
                "plan.diff",
                {"fromVersionId": other, "toVersionId": self.version_id},
                on_reply=lambda r, _b: self.set_diff(r),
                on_error=self.set_error,
            )

    def set_diff(self, reply: Any) -> None:
        render_diff(self.compare_view.document() or QTextDocument(), reply)
