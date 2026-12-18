"""Small dialogs: a new task, a new person, assigning a person."""

from __future__ import annotations

from typing import Any

from PySide6.QtWidgets import QComboBox, QDialog, QDialogButtonBox, QFormLayout, QLineEdit, QVBoxLayout, QWidget

from cfa4_qt.i18n import N_, tr


class _Form(QDialog):
    def __init__(self, name: str, title: str, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName(f"backlot.{name}")
        self.setWindowTitle(title)
        self.form = QFormLayout()
        box = QDialogButtonBox(QDialogButtonBox.StandardButton.Ok | QDialogButtonBox.StandardButton.Cancel)
        box.setObjectName(f"backlot.{name}.buttons")
        box.accepted.connect(self.accept)
        box.rejected.connect(self.reject)
        outer = QVBoxLayout(self)
        outer.addLayout(self.form)
        outer.addWidget(box)


class NewTaskDialog(_Form):
    def __init__(self, types: list[dict[str, Any]], parent_title: str | None = None, parent: QWidget | None = None) -> None:
        super().__init__("new_task", tr(N_("New task")), parent)
        self.title = QLineEdit()
        self.title.setObjectName("backlot.new_task.title")
        self.kind = QComboBox()
        self.kind.setObjectName("backlot.new_task.type")
        for item in types:
            self.kind.addItem(str(item.get("name") or item["code"]), item["code"])
        self.form.addRow(tr(N_("Title")), self.title)
        self.form.addRow(tr(N_("Type")), self.kind)

    def values(self) -> dict[str, Any]:
        return {"title": self.title.text().strip(), "task_type": self.kind.currentData()}


class NewPersonDialog(_Form):
    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__("new_person", tr(N_("New person")), parent)
        self.name = QLineEdit()
        self.name.setObjectName("backlot.new_person.name")
        self.form.addRow(tr(N_("Name")), self.name)

    def values(self) -> dict[str, Any]:
        return {"display_name": self.name.text().strip()}


class AssignDialog(_Form):
    def __init__(self, persons: list[dict[str, Any]], parent: QWidget | None = None) -> None:
        super().__init__("assign", tr(N_("Assign")), parent)
        self.person = QComboBox()
        self.person.setObjectName("backlot.assign.person")
        for p in persons:
            self.person.addItem(str(p["display_name"]), p["id"])
        self.role = QComboBox()
        self.role.setObjectName("backlot.assign.role")
        for r in ("assignee", "contributor", "reviewer"):
            self.role.addItem(r, r)
        self.form.addRow(tr(N_("Person")), self.person)
        self.form.addRow(tr(N_("Role")), self.role)

    def values(self) -> dict[str, Any]:
        return {"person_id": self.person.currentData(), "role": self.role.currentData()}
