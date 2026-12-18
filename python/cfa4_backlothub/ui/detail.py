"""The task panel: the fields, the workflow buttons (from ``backlot.wf.available``), assignments, dependencies, comments, history."""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import Signal
from PySide6.QtWidgets import (
    QComboBox, QFormLayout, QHBoxLayout, QLabel, QLineEdit, QListWidget, QPlainTextEdit, QPushButton, QSpinBox, QTabWidget,
    QVBoxLayout, QWidget,
)

from cfa4_qt.i18n import N_, fmt, tr

from .backend import Backend, BackendError
from .diagram import FlowDiagram

PRIORITIES = ("low", "normal", "high", "urgent")
_LABELS = {
    "low": N_("Low"), "normal": N_("Normal"), "high": N_("High"), "urgent": N_("Urgent"),
    "make_ready": N_("Make ready"), "start": N_("Start"), "submit": N_("Submit for review"), "approve": N_("Approve"),
    "request_changes": N_("Request changes"), "omit": N_("Omit"),
}


def label(code: str) -> str:
    return tr(_LABELS[code]) if code in _LABELS else code


class TaskPanel(QWidget):
    changed = Signal()  # the task was changed: the window refreshes its list
    failed = Signal(str)  # a refused command: the sentence for the status line

    def __init__(self, backend: Backend, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("backlot.task_panel")
        self.backend = backend
        self.task: dict[str, Any] | None = None
        self._buttons: dict[str, QPushButton] = {}

        self.title = QLineEdit()
        self.title.setObjectName("backlot.task.title")
        self.description = QPlainTextEdit()
        self.description.setObjectName("backlot.task.description")
        self.description.setMaximumHeight(70)
        self.priority = QComboBox()
        self.priority.setObjectName("backlot.task.priority")
        for p in PRIORITIES:
            self.priority.addItem(label(p), p)
        self.estimate = QSpinBox()
        self.estimate.setObjectName("backlot.task.estimate")
        self.estimate.setRange(0, 100000)
        self.estimate.setSuffix(" " + tr(N_("min")))
        self.due = QLineEdit()
        self.due.setObjectName("backlot.task.due")
        self.due.setPlaceholderText("YYYY-MM-DD")
        self.status = QLabel()
        self.status.setObjectName("backlot.task.status")
        self.save = QPushButton(tr(N_("Save")))
        self.save.setObjectName("backlot.task.save")
        self.save.clicked.connect(self._save)

        form = QFormLayout()
        form.addRow(tr(N_("Title")), self.title)
        form.addRow(tr(N_("Description")), self.description)
        form.addRow(tr(N_("Priority")), self.priority)
        form.addRow(tr(N_("Estimate")), self.estimate)
        form.addRow(tr(N_("Due date")), self.due)
        form.addRow(tr(N_("Status")), self.status)

        self.comment_box = QPlainTextEdit()
        self.comment_box.setObjectName("backlot.task.comment_box")
        self.comment_box.setMaximumHeight(60)
        self.comment_box.setPlaceholderText(tr(N_("Comment (needed by some steps)")))
        self.add_comment = QPushButton(tr(N_("Add comment")))
        self.add_comment.setObjectName("backlot.task.add_comment")
        self.add_comment.clicked.connect(self._add_comment)
        self.buttons = QHBoxLayout()

        self.assignments = QListWidget()
        self.assignments.setObjectName("backlot.task.assignments")
        self.dependencies = QListWidget()
        self.dependencies.setObjectName("backlot.task.dependencies")
        self.comments = QListWidget()
        self.comments.setObjectName("backlot.task.comments")
        self.history = QListWidget()
        self.history.setObjectName("backlot.task.history")
        self.diagram = FlowDiagram()
        tabs = QTabWidget()
        tabs.setObjectName("backlot.task.tabs")
        for name, widget in ((N_("Comments"), self.comments), (N_("History"), self.history), (N_("People"), self.assignments),
                             (N_("Dependencies"), self.dependencies), (N_("Flow"), self.diagram)):
            tabs.addTab(widget, tr(name))

        outer = QVBoxLayout(self)
        outer.addLayout(form)
        outer.addWidget(self.save)
        outer.addLayout(self.buttons)
        outer.addWidget(self.comment_box)
        outer.addWidget(self.add_comment)
        outer.addWidget(tabs, 1)
        self.set_task(None)

    # --- state
    def ui_state(self) -> dict[str, Any]:
        return {"task_id": self.task["id"] if self.task else None, "title": self.title.text(), "status": self.status.text(),
                "buttons": {c: b.isEnabled() for c, b in self._buttons.items()}}

    def set_task(self, task_id: str | None) -> None:
        self.setEnabled(task_id is not None)
        if task_id is None:
            self.task = None
            self.title.clear()
            self.description.clear()
            self.status.clear()
            for lst in (self.comments, self.history, self.assignments, self.dependencies):
                lst.clear()
            self._clear_buttons()
            return
        try:
            self.task = self.backend.call("backlot.task.get", {"id": task_id})
            self._fill()
        except BackendError as exc:
            self.failed.emit(exc.message())

    def _clear_buttons(self) -> None:
        while self.buttons.count():
            item = self.buttons.takeAt(0)
            widget = item.widget() if item is not None else None
            if widget is not None:
                widget.deleteLater()
        self._buttons = {}

    def _fill(self) -> None:
        task = self.task or {}
        self.title.setText(str(task.get("title", "")))
        self.description.setPlainText(str(task.get("description") or ""))
        self.priority.setCurrentIndex(max(0, self.priority.findData(task.get("priority", "normal"))))
        self.estimate.setValue(int(task.get("estimate_minutes") or 0))
        self.due.setText(str(task.get("due_date") or ""))
        self.status.setText(str(task.get("status", "")))
        self.assignments.clear()
        for a in task.get("assignments", []):
            self.assignments.addItem(f"{a['display_name']} ({a['role']})")
        self.dependencies.clear()
        for d in task.get("predecessors", []):
            self.dependencies.addItem(fmt("waits for {id} ({kind})", id=d["task_id"][:8], kind=d["kind"]))
        for d in task.get("successors", []):
            self.dependencies.addItem(fmt("{id} waits for this ({kind})", id=d["task_id"][:8], kind=d["kind"]))
        self._fill_buttons()
        self._fill_lists()
        self._fill_flow()

    def _fill_buttons(self) -> None:
        self._clear_buttons()
        task_id = (self.task or {}).get("id")
        try:
            available = self.backend.call("backlot.wf.available", {"subject_kind": "task", "subject_id": task_id})["transitions"]
        except BackendError as exc:
            self.failed.emit(exc.message())
            return
        for tr_ in available:
            code = str(tr_["transition"])
            button = QPushButton(label(code))
            button.setObjectName(f"backlot.task.step.{code}")
            button.setEnabled(bool(tr_["enabled"]))
            if tr_.get("reason"):
                button.setToolTip(str(tr_["reason"]))
            need = bool(tr_.get("comment_required"))
            button.clicked.connect(lambda _=False, c=str(tr_["command"]), n=need: self._step(c, n))
            self.buttons.addWidget(button)
            self._buttons[code] = button

    def _fill_lists(self) -> None:
        task_id = (self.task or {}).get("id")
        self.comments.clear()
        self.history.clear()
        try:
            for c in self.backend.call("backlot.comment.list", {"subject_kind": "task", "subject_id": task_id}):
                self.comments.addItem(tr(N_("(deleted)")) if c.get("deleted") else f"{(c.get('author') or {}).get('display_name') or ''}: {c.get('body', '')}")
            for e in self.backend.call("backlot.task.history", {"id": task_id, "limit": 200})["entries"]:
                self.history.addItem(f"{str(e['at'])[:19]}  {e['action']}")
        except BackendError as exc:
            self.failed.emit(exc.message())

    def _fill_flow(self) -> None:
        try:
            defs = self.backend.call("backlot.wf.definition.list", {"code": "task_default", "state": "active"})
        except BackendError:
            return
        if defs:
            self.diagram.set_flow(defs[0].get("definition", {}), (self.task or {}).get("status"))

    # --- actions
    def _step(self, command: str, comment_required: bool) -> None:
        text = self.comment_box.toPlainText().strip()
        if comment_required and not text:
            self.failed.emit(tr(N_("This step needs a comment.")))
            return
        params: dict[str, Any] = {"id": (self.task or {})["id"]}
        if text:
            params["comment"] = text
        try:
            self.backend.call(command, params)
        except BackendError as exc:
            self.failed.emit(exc.message())
            return
        self.comment_box.clear()
        self.set_task(params["id"])
        self.changed.emit()

    def _add_comment(self) -> None:
        text = self.comment_box.toPlainText().strip()
        if not text or self.task is None:
            return
        try:
            self.backend.call("backlot.comment.add", {"subject_kind": "task", "subject_id": self.task["id"], "body": text})
        except BackendError as exc:
            self.failed.emit(exc.message())
            return
        self.comment_box.clear()
        self.set_task(self.task["id"])

    def _save(self) -> None:
        if self.task is None:
            return
        params: dict[str, Any] = {
            "id": self.task["id"], "row_version": self.task["row_version"], "title": self.title.text().strip(),
            "description": self.description.toPlainText(), "priority": self.priority.currentData(),
            "estimate_minutes": self.estimate.value() or None, "due_date": self.due.text().strip() or None,
        }
        try:
            self.backend.call("backlot.task.update", params)
        except BackendError as exc:
            self.failed.emit(exc.message())
            return
        self.set_task(self.task["id"])
        self.changed.emit()
