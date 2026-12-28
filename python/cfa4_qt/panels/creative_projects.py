"""Creative Projects & Workflow Monitor (CFA4-CREATIVE-AI-WORKFLOW-001 P0).

Shows the active step, execution mode (Manual / AI / Hybrid), waiting approvals, and
manual override plus Kill Switch. Manual editing stays available when the AI runtime is
stopped. Approval buttons are ``human_only`` and have no automation ids (ADR 0017).
"""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import Signal
from PySide6.QtWidgets import (
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QPushButton,
    QTreeWidget,
    QTreeWidgetItem,
    QVBoxLayout,
    QWidget,
)

from ..i18n import N_, fmt, tr
from .creative_model_card import ModelRecommendCard
from ..design import scale

MODES = {"MANUAL": N_("Manual"), "AI_ASSISTED": N_("AI"), "HYBRID": N_("Hybrid")}
MAX_ROWS = 500


def step_rows(state: dict[str, Any] | None) -> list[tuple[str, str, str, str]]:
    """Pure parser: (id, label, mode, state) for the monitor tree."""
    if not isinstance(state, dict):
        return []
    execution = state.get("execution") if isinstance(state.get("execution"), dict) else None
    steps = (execution or state).get("steps") if isinstance(execution or state, dict) else None
    if not isinstance(steps, list):
        return []
    rows: list[tuple[str, str, str, str]] = []
    for item in steps[:MAX_ROWS]:
        if not isinstance(item, dict):
            continue
        rows.append((str(item.get("id") or ""), str(item.get("label") or ""), str(item.get("mode") or ""), str(item.get("state") or "")))
    return rows


class CreativeProjectsPanel(QWidget):
    """Window ▸ Creative Projects: create, monitor, pause, cancel and kill creative work."""

    command = Signal(str, dict)
    human_command = Signal(str, dict)

    def __init__(self, engine: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.engine = engine
        self.setObjectName("panel.CreativeProjects")

        self.status = QLabel(tr("No creative project yet."), self)
        self.status.setObjectName("creativeProjects.status")
        self.id_edit = QLineEdit(self)
        self.id_edit.setObjectName("creativeProjects.id")
        self.id_edit.setPlaceholderText(tr("Project id"))
        self.title_edit = QLineEdit(self)
        self.title_edit.setObjectName("creativeProjects.title")
        self.title_edit.setPlaceholderText(tr("Title"))
        self.create_btn = QPushButton(tr("Create project"), self)
        self.create_btn.setObjectName("creativeProjects.create")
        self.create_btn.clicked.connect(self._create)
        self.refresh_btn = QPushButton(tr("Refresh"), self)
        self.refresh_btn.setObjectName("creativeProjects.refresh")
        self.refresh_btn.clicked.connect(self.refresh)
        self.pause_btn = QPushButton(tr("Pause"), self)
        self.pause_btn.setObjectName("creativeProjects.pause")
        self.pause_btn.clicked.connect(lambda: self.command.emit("creative.execution.pause", {}))
        self.resume_btn = QPushButton(tr("Resume"), self)
        self.resume_btn.setObjectName("creativeProjects.resume")
        self.resume_btn.clicked.connect(lambda: self.command.emit("creative.execution.resume", {}))
        self.cancel_btn = QPushButton(tr("Cancel execution"), self)
        self.cancel_btn.setObjectName("creativeProjects.cancel")
        self.cancel_btn.clicked.connect(lambda: self.command.emit("creative.execution.cancel", {}))
        self.kill_btn = QPushButton(tr("Kill Switch"), self)
        self.kill_btn.setObjectName("creativeProjects.killSwitch")
        self.kill_btn.clicked.connect(lambda: self.command.emit("creative.killSwitch", {}))
        self.approve_btn = QPushButton(tr("Approve project"), self)
        # human_only: no automation id (ADR 0017 §3)
        self.approve_btn.clicked.connect(lambda: self.human_command.emit("creative.project.approve", {"confirmed": True, "user": "gui"}))

        self.tree = QTreeWidget(self)
        self.tree.setObjectName("creativeProjects.steps")
        self.tree.setHeaderLabels([tr("Step"), tr("Mode"), tr("State")])
        self.proposals = QTreeWidget(self)
        self.proposals.setObjectName("creativeProjects.proposals")
        self.proposals.setHeaderLabels([tr("Proposal"), tr("Target"), tr("Summary")])
        for _t in (self.tree, self.proposals):
            _t.header().setDefaultSectionSize(scale.px(100))

        self.model_card = ModelRecommendCard(engine, self)

        form = QHBoxLayout()
        form.addWidget(self.id_edit)
        form.addWidget(self.title_edit)
        form.addWidget(self.create_btn)
        form.addWidget(self.refresh_btn)
        actions = QHBoxLayout()
        for btn in (self.pause_btn, self.resume_btn, self.cancel_btn, self.kill_btn, self.approve_btn):
            actions.addWidget(btn)
        root = QVBoxLayout(self)
        root.setContentsMargins(scale.px(8), scale.px(6), scale.px(8), scale.px(6))
        root.addWidget(self.status)
        root.addLayout(form)
        root.addLayout(actions)
        root.addWidget(self.tree)
        root.addWidget(QLabel(tr("Waiting for approval"), self))
        root.addWidget(self.proposals)
        root.addWidget(self.model_card)

    def watch(self, shown: bool) -> None:
        if shown:
            self.refresh()

    def refresh(self) -> None:
        if not getattr(self.engine, "running", False):
            return
        self.engine.execute("creative.project.state", {}, on_reply=self._got_project, on_error=self._fail)
        self.engine.execute("creative.workflow.state", {}, on_reply=self._got_workflow, on_error=lambda _m: None)
        self.engine.execute("creative.proposal.list", {}, on_reply=self._got_proposals, on_error=lambda _m: None)
        self.model_card.refresh()

    def _create(self) -> None:
        pid = self.id_edit.text().strip()
        title = self.title_edit.text().strip()
        if not pid or not title:
            self.status.setText(tr("Project id and title are required."))
            return
        self.command.emit("creative.project.create", {"id": pid, "title": title, "goal": title})

    def _got_project(self, result: Any, _binary: bytes | None = None) -> None:
        if not isinstance(result, dict) or not result.get("id"):
            self.status.setText(tr("No creative project yet."))
            return
        self.status.setText(
            fmt(
                "{title} · {state} · runtime {runtime}",
                title=str(result.get("title") or result.get("id")),
                state=str(result.get("state") or ""),
                runtime=str(result.get("runtime") or ""),
            )
        )

    def _got_workflow(self, result: Any, _binary: bytes | None = None) -> None:
        self.tree.clear()
        for sid, label, mode, state in step_rows(result if isinstance(result, dict) else None):
            item = QTreeWidgetItem([label or sid, tr(MODES.get(mode, mode)), state])
            self.tree.addTopLevelItem(item)
        if isinstance(result, dict):
            execution = result.get("execution") if isinstance(result.get("execution"), dict) else {}
            active = execution.get("activeStep") if isinstance(execution, dict) else None
            waiting = execution.get("waitingApproval") if isinstance(execution, dict) else None
            extra = []
            if active:
                extra.append(fmt("Active step: {id}", id=str(active)))
            if isinstance(waiting, list) and waiting:
                extra.append(fmt("Waiting for approval: {ids}", ids=", ".join(str(x) for x in waiting[:20])))
            if extra:
                self.status.setText(self.status.text() + " · " + " · ".join(extra))

    def _got_proposals(self, result: Any, _binary: bytes | None = None) -> None:
        self.proposals.clear()
        rows = result.get("proposals") if isinstance(result, dict) else None
        if not isinstance(rows, list):
            return
        for item in rows[:MAX_ROWS]:
            if not isinstance(item, dict):
                continue
            self.proposals.addTopLevelItem(
                QTreeWidgetItem([str(item.get("id") or ""), str(item.get("target_id") or item.get("targetId") or ""), str(item.get("summary") or "")])
            )

    def _fail(self, message: str) -> None:
        self.status.setText(fmt("Not available: {why}", why=str(message)))
