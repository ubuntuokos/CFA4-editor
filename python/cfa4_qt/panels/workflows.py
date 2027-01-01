"""Workflows (CFA4-DONOR-UPSTASH-WORKFLOW-001, UI-1): the durable WorkPlan runs of the open
project and the steps of the selected run, from ``workflow.list`` and ``workflow.get``.

Read only: this editor has no executor for these runs yet, so the panel offers no action on them
(the plan allows only buttons the backend can carry out). Everything the engine sends is
untrusted: lists are bounded and a value of the wrong type is shown as empty.
"""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import Qt, QTimer
from PySide6.QtWidgets import QAbstractItemView, QLabel, QSplitter, QTreeWidget, QTreeWidgetItem, QVBoxLayout, QWidget

from ..design import scale
from ..i18n import N_, tr
from .export import format_eta

POLL_MS = 2000
MAX_ROWS = 1000
RUN_COLUMNS = (N_("Workflow"), N_("State"), N_("Current step"))
STEP_COLUMNS = (N_("Step"), N_("State"), N_("Attempt"), N_("Depends on"), N_("Resources"), N_("Duration"), N_("Checkpoint"), N_("Result"))
STATES = {
    "DRAFT": N_("Planned"),
    "VALIDATED": N_("Planned"),
    "PENDING": N_("Planned"),
    "READY": N_("Ready"),
    "RUNNING": N_("Running"),
    "WAITING": N_("Waiting for resources"),
    "RECOVERY_REQUIRED": N_("Needs your decision"),
    "REQUIRES_RECONCILIATION": N_("Needs your decision"),
    "SUCCEEDED": N_("Done"),
    "FAILED": N_("Failed"),
    "CANCELLED": N_("Cancelled"),
}


def _text(value: Any) -> str:
    return value[:500] if isinstance(value, str) else ""


def _number(value: Any) -> float | None:
    return float(value) if isinstance(value, (int, float)) and not isinstance(value, bool) else None


def _dicts(value: Any) -> list[dict[str, Any]]:
    return [v for v in value if isinstance(v, dict)][:MAX_ROWS] if isinstance(value, list) else []


def state_text(state: Any) -> str:
    raw = _text(state)
    return tr(STATES[raw]) if raw in STATES else raw


def resources_text(request: Any) -> str:
    """``CPU 2 · RAM 1.0 GB · VRAM 4.0 GB`` of a task's resource request; empty when unknown."""
    if not isinstance(request, dict):
        return ""
    parts = []
    cpu = _number(request.get("cpuMilli"))
    if cpu:
        parts.append(f"CPU {cpu / 1000:g}")
    ram = _number(request.get("ramBytes"))
    if ram:
        parts.append(f"RAM {ram / 1e9:.1f} GB")
    gpu = request.get("gpu")
    if isinstance(gpu, dict):
        vram = _number(gpu.get("vramBytes"))
        parts.append(f"VRAM {vram / 1e9:.1f} GB" if vram else "GPU")
    return " · ".join(parts)


def attempt_cells(attempt: dict[str, Any]) -> list[str]:
    """The cells of one attempt: state, attempt, (depends), resources, duration, checkpoint, result."""
    asked = resources_text(attempt.get("requested"))
    granted = resources_text(attempt.get("granted"))
    resources = f"{asked} → {granted}" if asked and granted and asked != granted else asked or granted
    started, finished = _number(attempt.get("startedAt")), _number(attempt.get("finishedAt"))
    duration = format_eta(max(finished - started, 0.0) / 1000) if started is not None and finished is not None else ""
    checkpoint = _number(attempt.get("checkpoint"))
    failure = " ".join(t for t in (_text(attempt.get("failureClass")), _text(attempt.get("failureCode")), _text(attempt.get("failureDetail"))) if t)
    output = attempt.get("output")
    result = failure or (_text(output.get("asset")) if isinstance(output, dict) else "")
    number = _number(attempt.get("attempt"))
    return [state_text(attempt.get("state")), "" if number is None else f"{number:g}", "", resources, duration, "" if checkpoint is None else f"{checkpoint:g}", result]


class WorkflowsPanel(QWidget):
    """Window ▸ Workflows."""

    def __init__(self, engine: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("panel.Workflows")
        self.engine = engine
        self.pending: set[str] = set()
        self.selected = ""
        self.status = QLabel(self)
        self.status.setObjectName("workflows.status")
        self.status.setWordWrap(True)
        note = QLabel(tr("Read only: running workflows cannot be changed from here yet."), self)
        note.setObjectName("workflows.note")
        note.setWordWrap(True)
        self.runs = self._tree("workflows.runs", RUN_COLUMNS)
        self.runs.setRootIsDecorated(False)
        self.runs.itemSelectionChanged.connect(self._selected)
        self.steps = self._tree("workflows.steps", STEP_COLUMNS)
        split = QSplitter(Qt.Orientation.Vertical, self)
        split.addWidget(self.runs)
        split.addWidget(self.steps)
        layout = QVBoxLayout(self)
        layout.setContentsMargins(scale.px(8), scale.px(6), scale.px(8), scale.px(6))
        layout.addWidget(self.status)
        layout.addWidget(split, 1)
        layout.addWidget(note)
        self.poll = QTimer(self)
        self.poll.setInterval(POLL_MS)
        self.poll.timeout.connect(self.refresh)

    def _tree(self, name: str, columns: tuple[str, ...]) -> QTreeWidget:
        tree = QTreeWidget(self)
        tree.setObjectName(name)
        tree.setColumnCount(len(columns))
        tree.setHeaderLabels([tr(c) for c in columns])
        tree.setSelectionMode(QAbstractItemView.SelectionMode.SingleSelection)
        tree.setUniformRowHeights(True)
        return tree

    # ----- reading the engine -----
    def watch(self, shown: bool) -> None:
        """Poll while the panel is open."""
        if shown:
            self.refresh()
            self.poll.start()
        else:
            self.poll.stop()

    def refresh(self) -> None:
        if not getattr(self.engine, "running", False):
            return
        self._read("list", "workflow.list", {}, self.set_runs)
        if self.selected:
            self._read("get", "workflow.get", {"runId": self.selected}, self.set_run)

    def _read(self, key: str, cmd: str, params: dict[str, Any], take: Any) -> None:
        if key in self.pending:
            return  # one request of a kind at a time
        self.pending.add(key)

        def reply(result: Any, _binary: Any) -> None:
            self.pending.discard(key)
            take(result)

        def error(message: Any) -> None:
            self.pending.discard(key)
            self.set_unavailable(str(message))

        self.engine.execute(cmd, params, on_reply=reply, on_error=error)

    def set_unavailable(self, message: str) -> None:
        self.runs.clear()
        self.steps.clear()
        self.selected = ""
        self.status.setText(message[:500])
        self.status.setVisible(True)

    def set_runs(self, result: Any) -> None:
        runs = _dicts(result.get("runs") if isinstance(result, dict) else None)
        ids = [_text(r.get("runId")) for r in runs]
        self.status.setText("" if runs else tr("No workflows in this project."))
        self.status.setVisible(not runs)
        if self.selected not in ids:
            self.selected = ""
            self.steps.clear()
        self.runs.blockSignals(True)
        self.runs.clear()
        for run, run_id in zip(runs, ids, strict=True):
            active = run.get("activeSteps")
            current = ", ".join(_text(s) for s in active[:5]) if isinstance(active, list) else ""
            state = state_text(run.get("state"))
            reason = _text(run.get("waitReason"))
            item = QTreeWidgetItem([_text(run.get("workplanId")) or run_id, f"{state} ({reason})" if reason else state, current])
            item.setData(0, Qt.ItemDataRole.UserRole, run_id)
            item.setToolTip(0, run_id)
            self.runs.addTopLevelItem(item)
            if run_id == self.selected:
                item.setSelected(True)
        self.runs.blockSignals(False)

    def _selected(self) -> None:
        items = self.runs.selectedItems()
        run_id = str(items[0].data(0, Qt.ItemDataRole.UserRole)) if items else ""
        if run_id == self.selected:
            return
        self.selected = run_id
        self.steps.clear()
        self.pending.discard("get")
        self.refresh()

    def set_run(self, result: Any) -> None:
        if not isinstance(result, dict) or result.get("runId") != self.selected:
            return  # an answer for a run no longer selected
        shown = (self.steps.topLevelItem(i) for i in range(self.steps.topLevelItemCount()))
        expanded = {item.text(0) for item in shown if item is not None and item.isExpanded()}
        self.steps.clear()
        for step in _dicts(result.get("steps")):
            attempts = _dicts(step.get("attempts"))
            depends = step.get("dependsOn")
            cells = attempt_cells(attempts[-1]) if attempts else [state_text("PENDING"), "", "", "", "", "", ""]
            cells[2] = ", ".join(_text(d) for d in depends[:20]) if isinstance(depends, list) else ""
            item = QTreeWidgetItem([_text(step.get("id")), *cells])
            item.setToolTip(7, cells[6])
            item.setToolTip(0, _text(step.get("capability")))
            for older in reversed(attempts[:-1]):
                item.addChild(QTreeWidgetItem(["", *attempt_cells(older)]))
            self.steps.addTopLevelItem(item)
            item.setExpanded(item.text(0) in expanded)
