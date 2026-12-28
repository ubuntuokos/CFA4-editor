"""Creative Skill Library (CFA4-CREATIVE-AI-WORKFLOW-001 P0).

Lists skill versions and states. Untrusted or quarantined skills are marked blocked.
"""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import Qt, Signal
from PySide6.QtWidgets import QHBoxLayout, QLabel, QLineEdit, QPushButton, QTreeWidget, QTreeWidgetItem, QVBoxLayout, QWidget

from ..i18n import fmt, tr
from ..design import scale

MAX_ROWS = 500
def skill_rows(state: dict[str, Any] | None) -> list[tuple[str, int, str, str, bool]]:
    """Pure parser: (id, version, name, state, blocked)."""
    if not isinstance(state, dict):
        return []
    skills = state.get("skills")
    if not isinstance(skills, list):
        return []
    rows: list[tuple[str, int, str, str, bool]] = []
    for item in skills[:MAX_ROWS]:
        if not isinstance(item, dict):
            continue
        version = item.get("version")
        state_name = str(item.get("state") or "")
        blocked = bool(item.get("blocked")) or state_name != "AVAILABLE"
        rows.append((str(item.get("id") or ""), int(version) if isinstance(version, int) else 0, str(item.get("name") or ""), state_name, blocked))
    return rows


class CreativeSkillsPanel(QWidget):
    """Window ▸ Creative Skill Library."""

    command = Signal(str, dict)
    human_command = Signal(str, dict)

    def __init__(self, engine: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.engine = engine
        self.setObjectName("panel.CreativeSkillLibrary")
        self.status = QLabel(tr("No skills yet."), self)
        self.status.setObjectName("creativeSkills.status")
        self.id_edit = QLineEdit(self)
        self.id_edit.setObjectName("creativeSkills.id")
        self.id_edit.setPlaceholderText(tr("Skill id"))
        self.name_edit = QLineEdit(self)
        self.name_edit.setObjectName("creativeSkills.name")
        self.name_edit.setPlaceholderText(tr("Skill name"))
        self.import_btn = QPushButton(tr("Import skill"), self)
        self.import_btn.setObjectName("creativeSkills.import")
        self.import_btn.clicked.connect(self._import)
        self.review_btn = QPushButton(tr("Review selected"), self)
        self.review_btn.setObjectName("creativeSkills.review")
        self.review_btn.clicked.connect(self._review)
        self.available_btn = QPushButton(tr("Make available"), self)
        # human_only: no automation id
        self.available_btn.clicked.connect(self._make_available)
        self.tree = QTreeWidget(self)
        self.tree.setObjectName("creativeSkills.tree")
        self.tree.setHeaderLabels([tr("Skill"), tr("Version"), tr("State"), tr("Blocked")])

        form = QHBoxLayout()
        for w in (self.id_edit, self.name_edit, self.import_btn, self.review_btn, self.available_btn):
            form.addWidget(w)
        root = QVBoxLayout(self)
        root.setContentsMargins(scale.px(8), scale.px(6), scale.px(8), scale.px(6))
        root.addWidget(self.status)
        root.addLayout(form)
        root.addWidget(self.tree)

    def watch(self, shown: bool) -> None:
        if shown:
            self.refresh()

    def refresh(self) -> None:
        if not getattr(self.engine, "running", False):
            return
        self.engine.execute("creative.skill.list", {}, on_reply=self._got, on_error=self._fail)

    def _selected(self) -> tuple[str, int]:
        items = self.tree.selectedItems()
        if not items:
            return "", 0
        try:
            version = int(items[0].text(1))
        except ValueError:
            version = 0
        sid = items[0].data(0, Qt.ItemDataRole.UserRole)
        return (str(sid) if sid else items[0].text(0)), version

    def _import(self) -> None:
        sid = self.id_edit.text().strip()
        name = self.name_edit.text().strip()
        if not sid or not name:
            self.status.setText(tr("Skill id and name are required."))
            return
        self.command.emit("creative.skill.import", {"id": sid, "name": name, "license": "user", "origin": "USER", "body": name})

    def _review(self) -> None:
        sid, version = self._selected()
        if sid:
            self.command.emit("creative.skill.review", {"id": sid, "version": version})

    def _make_available(self) -> None:
        sid, version = self._selected()
        if sid:
            self.human_command.emit("creative.skill.makeAvailable", {"id": sid, "version": version, "user": "gui"})

    def _got(self, result: Any, _binary: bytes | None = None) -> None:
        self.tree.clear()
        rows = skill_rows(result if isinstance(result, dict) else None)
        blocked_n = 0
        for sid, version, name, state, blocked in rows:
            item = QTreeWidgetItem([name or sid, str(version), state, tr("Blocked") if blocked else tr("Available")])
            item.setData(0, Qt.ItemDataRole.UserRole, sid)
            if blocked:
                blocked_n += 1
                item.setData(0, Qt.ItemDataRole.UserRole, "blocked")
            self.tree.addTopLevelItem(item)
        self.status.setText(fmt("{n} skill versions, {blocked} blocked", n=len(rows), blocked=blocked_n))

    def _fail(self, message: str) -> None:
        self.status.setText(fmt("Not available: {why}", why=str(message)))
