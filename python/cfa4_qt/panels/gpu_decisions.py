"""GPU Decisions (CFA4-DONOR-UPSTASH-WORKFLOW-001, UI-3): why each GPU decision of the local AI
service was made, what came of it, what earlier runs showed and the proposed rules.

Read through ``gpuDecisions.*``; nothing is stored here. A verdict on a rule is the person's own
(``human_only``, ADR 0026): those buttons have no automation id. Everything the service sends is
untrusted: lists are bounded and a value of the wrong type is shown as empty.
"""

from __future__ import annotations

from datetime import datetime
from typing import Any

from PySide6.QtCore import Qt, Signal
from PySide6.QtWidgets import (
    QAbstractItemView,
    QFileDialog,
    QHBoxLayout,
    QInputDialog,
    QLabel,
    QPushButton,
    QSplitter,
    QTabWidget,
    QTreeWidget,
    QTreeWidgetItem,
    QVBoxLayout,
    QWidget,
)

from ..ai_runtime_errors import error_text
from ..design import scale
from ..human_only import HUMAN_ONLY_PROPERTY
from ..i18n import N_, tr

MAX_ROWS = 1000
DECISION_COLUMNS = (N_("Time"), N_("Task"), N_("Method"), N_("Device"), N_("State"), N_("Result"))
EXPERIENCE_COLUMNS = (N_("Method"), N_("Device"), N_("Runs"), N_("Failed"), N_("Peak video memory"), N_("Duration"))
RULE_COLUMNS = (N_("Rule"), N_("State"), N_("Proposed by"), N_("Evidence"), N_("Reason"))
DEVICE_COLUMNS = (N_("Device"), N_("Driver"), N_("Video memory"), N_("Available"))
STATES = {
    "preliminary": N_("Planned"),
    "final": N_("Running"),
    "closed": N_("Done"),
    "validated": N_("Validated"),
    "rejected": N_("Rejected"),
    "proposed": N_("Proposed"),
    "approved": N_("Approved"),
    "revoked": N_("Revoked"),
    "succeeded": N_("Done"),
    "failed": N_("Failed"),
    "cancelled": N_("Cancelled"),
}


def _text(value: Any) -> str:
    return value[:500] if isinstance(value, str) else ""


def _number(value: Any) -> float | None:
    return float(value) if isinstance(value, (int, float)) and not isinstance(value, bool) else None


def _dicts(value: Any) -> list[dict[str, Any]]:
    return [v for v in value if isinstance(v, dict)][:MAX_ROWS] if isinstance(value, list) else []


def _state(value: Any) -> str:
    raw = _text(value)
    return tr(STATES[raw]) if raw in STATES else raw


def _bytes(value: Any) -> str:
    number = _number(value)
    return "" if number is None else f"{number / 1e9:.2f} GB"


def _ms(value: Any) -> str:
    number = _number(value)
    return "" if number is None else f"{number / 1000:.1f} s"


def _count(value: Any) -> str:
    number = _number(value)
    return "" if number is None else f"{number:g}"


def _time(value: Any) -> str:
    number = _number(value)
    if number is None:
        return ""
    try:
        return datetime.fromtimestamp(number / 1000).strftime("%Y-%m-%d %H:%M:%S")
    except (OverflowError, OSError, ValueError):
        return ""


def detail_rows(detail: dict[str, Any]) -> list[tuple[str, str]]:
    """Why, on what, and what came of it: the estimate stands next to the measured value."""
    record = detail.get("record")
    record = record if isinstance(record, dict) else {}
    rows = [(tr("Reason"), _text(record.get("rationale"))), (tr("State"), _state(detail.get("state")))]
    rejected = record.get("rejected_candidates")
    if isinstance(rejected, list) and rejected:
        rows.append((tr("Alternatives"), ", ".join(_text(c) for c in rejected[:20])))
    inputs = record.get("inputs")
    if isinstance(inputs, dict):
        rows.extend((_text(k), _text(v)) for k, v in sorted(inputs.items(), key=lambda kv: str(kv[0]))[:100])
    for outcome in _dicts(detail.get("outcomes")):
        rows.append((f"{tr('Attempt')} {_count(outcome.get('attempt'))}", " ".join(t for t in (_state(outcome.get("status")), _text(outcome.get("failure_class"))) if t)))
        rows.append((tr("Estimated video memory"), _bytes(outcome.get("estimated_vram_bytes"))))
        rows.append((tr("Peak video memory"), _bytes(outcome.get("peak_vram_bytes"))))
        rows.append((tr("Duration"), _ms(outcome.get("run_ms"))))
    for review in _dicts(detail.get("reviews")):
        rows.append((tr("Review"), f"{_state(review.get('verdict'))}: {_text(review.get('reason'))}"))
    return rows


def rule_text(content: Any) -> str:
    """``Exclude · technology · device`` of a proposed rule."""
    if not isinstance(content, dict):
        return ""
    return " · ".join(f"{_text(k)}: {v}"[:200] for k, v in list(content.items())[:8] if isinstance(v, (str, int, dict)))


class GpuDecisionsPanel(QWidget):
    """Window ▸ GPU Decisions."""

    human_command = Signal(str, dict)

    def __init__(self, engine: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("panel.GPUDecisions")
        self.engine = engine
        self.next = ""
        self.selected = ""
        self.status = QLabel(self)
        self.status.setObjectName("gpuDecisions.status")
        self.status.setWordWrap(True)
        self.status.hide()

        self.decisions = self._tree("gpuDecisions.decisions", DECISION_COLUMNS)
        self.decisions.itemSelectionChanged.connect(self._selected)
        self.detail = self._tree("gpuDecisions.detail", (N_("Name"), N_("Value")))
        self.more = self._button("gpuDecisions.more", tr("Older decisions"), lambda: self._page(self.next))
        self.more.setEnabled(False)
        split = QSplitter(Qt.Orientation.Vertical, self)
        split.addWidget(self.decisions)
        split.addWidget(self.detail)
        history = QWidget(self)
        history_layout = QVBoxLayout(history)
        history_layout.setContentsMargins(0, 0, 0, 0)
        history_layout.addWidget(split, 1)
        history_layout.addWidget(self.more)

        self.experience = self._tree("gpuDecisions.experience", EXPERIENCE_COLUMNS)
        self.rules = self._tree("gpuDecisions.rules", RULE_COLUMNS)
        self.rules.itemSelectionChanged.connect(self._rule_selected)
        rules = QWidget(self)
        rules_layout = QVBoxLayout(rules)
        rules_layout.setContentsMargins(0, 0, 0, 0)
        rules_layout.addWidget(self.rules, 1)
        buttons = QHBoxLayout()
        self.verdicts: dict[str, QPushButton] = {}
        for action, label in (("approve", tr("Approve")), ("reject", tr("Reject")), ("revoke", tr("Revoke"))):
            button = QPushButton(label, rules)
            # human_only: no automation id (ADR 0026 §3)
            button.setProperty(HUMAN_ONLY_PROPERTY, True)
            button.setEnabled(False)
            button.clicked.connect(lambda _=False, a=action: self._verdict(a))
            buttons.addWidget(button)
            self.verdicts[action] = button
        buttons.addStretch(1)
        rules_layout.addLayout(buttons)

        self.devices = self._tree("gpuDecisions.devices", DEVICE_COLUMNS)
        self.tabs = QTabWidget(self)
        self.tabs.setObjectName("gpuDecisions.tabs")
        self.tabs.addTab(history, tr("Decisions"))
        self.tabs.addTab(self.experience, tr("Experience"))
        self.tabs.addTab(rules, tr("Rules"))
        self.tabs.addTab(self.devices, tr("Devices"))

        top = QHBoxLayout()
        top.addWidget(self._button("gpuDecisions.refresh", tr("Refresh"), self.refresh))
        top.addWidget(self._button("gpuDecisions.export", tr("Export…"), self._export))
        top.addStretch(1)
        layout = QVBoxLayout(self)
        layout.setContentsMargins(scale.px(8), scale.px(6), scale.px(8), scale.px(6))
        layout.addLayout(top)
        layout.addWidget(self.status)
        layout.addWidget(self.tabs, 1)

    def _tree(self, name: str, columns: tuple[str, ...]) -> QTreeWidget:
        tree = QTreeWidget(self)
        tree.setObjectName(name)
        tree.setColumnCount(len(columns))
        tree.setHeaderLabels([tr(c) for c in columns])
        tree.setSelectionMode(QAbstractItemView.SelectionMode.SingleSelection)
        tree.setRootIsDecorated(False)
        tree.setUniformRowHeights(True)
        return tree

    def _button(self, name: str, label: str, run: Any) -> QPushButton:
        button = QPushButton(label, self)
        button.setObjectName(name)
        button.clicked.connect(lambda _=False: run())
        return button

    # ----- reading the engine -----
    def watch(self, shown: bool) -> None:
        """Read when the panel is opened; Refresh reads again."""
        if shown:
            self.refresh()

    def _read(self, cmd: str, params: dict[str, Any], take: Any) -> None:
        if not getattr(self.engine, "running", False):
            return
        self.engine.execute(cmd, params, on_reply=lambda r, _b: take(r), on_error=lambda m: self.say(error_text(m)))

    def say(self, message: str) -> None:
        self.status.setText(message[:500])
        self.status.setVisible(bool(message))

    def refresh(self) -> None:
        self.say("")
        for tree in (self.decisions, self.detail, self.experience, self.rules, self.devices):
            tree.clear()
        self.selected = ""
        self._page("")
        self._read("gpuDecisions.experience", {}, self.set_experience)
        self._read("gpuDecisions.policies", {}, self.set_rules)
        self._read("aiRuntime.devices", {}, self.set_devices)

    def _page(self, before: str) -> None:
        self.more.setEnabled(False)
        self._read("gpuDecisions.list", {"before": before} if before else {}, self.add_decisions)

    def add_decisions(self, result: Any) -> None:
        result = result if isinstance(result, dict) else {}
        for row in _dicts(result.get("decisions")):
            cells = [_time(row.get("decided_at_ms")), _text(row.get("task")), _text(row.get("chosen_backend")), _text(row.get("device_id"))]
            item = QTreeWidgetItem([*cells, _state(row.get("state")), _state(row.get("outcome"))])
            item.setData(0, Qt.ItemDataRole.UserRole, _text(row.get("decision_id")))
            self.decisions.addTopLevelItem(item)
        self.next = _text(result.get("next"))
        self.more.setEnabled(bool(self.next))
        if not self.decisions.topLevelItemCount():
            self.say(tr("No GPU decisions yet."))

    def _selected(self) -> None:
        items = self.decisions.selectedItems()
        self.selected = str(items[0].data(0, Qt.ItemDataRole.UserRole)) if items else ""
        self.detail.clear()
        if self.selected:
            self._read("gpuDecisions.get", {"id": self.selected}, self.set_detail)

    def set_detail(self, result: Any) -> None:
        record = result.get("record") if isinstance(result, dict) else None
        if not isinstance(record, dict) or record.get("decision_id") != self.selected:
            return  # an answer for a decision no longer selected
        self.detail.clear()
        for name, value in detail_rows(result):
            item = QTreeWidgetItem([name, value])
            item.setToolTip(1, value)
            self.detail.addTopLevelItem(item)

    def set_experience(self, result: Any) -> None:
        self.experience.clear()
        for row in _dicts(result.get("rows") if isinstance(result, dict) else None):
            cells = [_text(row.get("technology")), _text(row.get("device_fingerprint")), _count(row.get("runs")), _count(row.get("failed"))]
            self.experience.addTopLevelItem(QTreeWidgetItem([*cells, _bytes(row.get("max_peak_vram_bytes")), _ms(row.get("mean_run_ms"))]))

    def set_rules(self, result: Any) -> None:
        self.rules.clear()
        for rule in _dicts(result.get("candidates") if isinstance(result, dict) else None):
            evidence = rule.get("evidence")
            cells = [rule_text(rule.get("content")), _state(rule.get("state")), _text(rule.get("proposed_by"))]
            item = QTreeWidgetItem([*cells, str(len(evidence)) if isinstance(evidence, list) else "", _text(rule.get("reason"))])
            item.setData(0, Qt.ItemDataRole.UserRole, (_text(rule.get("candidate_id")), _text(rule.get("state"))))
            item.setToolTip(0, item.text(0))
            self.rules.addTopLevelItem(item)
        self._rule_selected()

    def set_devices(self, result: Any) -> None:
        self.devices.clear()
        for device in _dicts(result.get("devices") if isinstance(result, dict) else None):
            memory = device.get("memory")
            vram = memory.get("dedicated_vram_total_bytes") if isinstance(memory, dict) else None
            available = tr("Yes") if device.get("is_available") is True else tr("No")
            name = _text(device.get("model")) or _text(device.get("id"))
            self.devices.addTopLevelItem(QTreeWidgetItem([name, _text(device.get("driver_version")), _bytes(vram), available]))

    # ----- the person's verdict and the export -----
    def _rule(self) -> tuple[str, str]:
        items = self.rules.selectedItems()
        data = items[0].data(0, Qt.ItemDataRole.UserRole) if items else None
        return (str(data[0]), str(data[1])) if data else ("", "")

    def _rule_selected(self) -> None:
        state = self._rule()[1]
        for action, button in self.verdicts.items():
            button.setEnabled(state == ("approved" if action == "revoke" else "proposed"))

    def ask_reason(self) -> str:
        reason, accepted = QInputDialog.getText(self, tr("GPU Decisions"), tr("Reason"))
        return reason.strip() if accepted else ""

    def _verdict(self, action: str) -> None:
        candidate, _state_of_rule = self._rule()
        reason = self.ask_reason() if candidate else ""
        if reason:
            self.human_command.emit("gpuDecisions.decidePolicy", {"candidateId": candidate, "action": action, "reason": reason})
            # the engine answers in order, so this reads the rules after the verdict
            self._read("gpuDecisions.policies", {}, self.set_rules)

    def _export(self) -> None:
        folder = QFileDialog.getExistingDirectory(self, tr("Export…"))
        if folder:
            self._read("gpuDecisions.export", {"folder": folder}, lambda r: self.say(_text(r.get("folder")) if isinstance(r, dict) else ""))
