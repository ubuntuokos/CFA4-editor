"""The BacklotHub window: a production, a filtered task tree, and the task panel."""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import Qt
from PySide6.QtWidgets import (
    QCheckBox, QComboBox, QHBoxLayout, QMainWindow, QPushButton, QSplitter, QTreeWidget, QTreeWidgetItem, QVBoxLayout, QWidget,
)

from cfa4_qt.i18n import N_, tr

from .backend import Backend, BackendError
from .detail import TaskPanel
from .dialogs import AssignDialog, NewPersonDialog, NewTaskDialog

PAGE, MAX_PAGES = 500, 100
CATEGORIES = ("", "planned", "active", "on_hold", "closed", "cancelled")


class BacklotWindow(QMainWindow):
    def __init__(self, backend: Backend, production_id: str | None = None, task_id: str | None = None) -> None:
        super().__init__()
        self.setObjectName("backlot.window")
        self.setWindowTitle(tr(N_("BacklotHub")))
        self.backend = backend
        self._items: dict[str, QTreeWidgetItem] = {}

        self.production = QComboBox()
        self.production.setObjectName("backlot.production")
        self.mine = QCheckBox(tr(N_("Mine")))
        self.mine.setObjectName("backlot.filter.mine")
        self.overdue = QCheckBox(tr(N_("Overdue")))
        self.overdue.setObjectName("backlot.filter.overdue")
        self.category = QComboBox()
        self.category.setObjectName("backlot.filter.category")
        for c in CATEGORIES:
            self.category.addItem(c or tr(N_("All states")), c)
        self.tree = QTreeWidget()
        self.tree.setObjectName("backlot.tasks")
        self.tree.setHeaderLabels([tr(N_("Title")), tr(N_("Type")), tr(N_("Status")), tr(N_("Due date"))])
        self.panel = TaskPanel(backend)
        self.new_task = QPushButton(tr(N_("New task")))
        self.new_task.setObjectName("backlot.new_task")
        self.new_sub = QPushButton(tr(N_("New subtask")))
        self.new_sub.setObjectName("backlot.new_subtask")
        self.assign_btn = QPushButton(tr(N_("Assign")))
        self.assign_btn.setObjectName("backlot.assign")
        self.person_btn = QPushButton(tr(N_("New person")))
        self.person_btn.setObjectName("backlot.new_person")
        self.retire_btn = QPushButton(tr(N_("Retire")))
        self.retire_btn.setObjectName("backlot.retire")
        self.refresh_btn = QPushButton(tr(N_("Refresh")))
        self.refresh_btn.setObjectName("backlot.refresh")

        bar = QHBoxLayout()
        for w in (self.production, self.mine, self.overdue, self.category, self.refresh_btn):
            bar.addWidget(w)
        buttons = QHBoxLayout()
        for w in (self.new_task, self.new_sub, self.assign_btn, self.person_btn, self.retire_btn):
            buttons.addWidget(w)
        left = QWidget()
        lay = QVBoxLayout(left)
        lay.addLayout(bar)
        lay.addWidget(self.tree, 1)
        lay.addLayout(buttons)
        split = QSplitter(Qt.Orientation.Horizontal)
        split.addWidget(left)
        split.addWidget(self.panel)
        split.setSizes([520, 480])
        self.setCentralWidget(split)
        self.resize(1100, 640)

        self.production.currentIndexChanged.connect(lambda _i: self.refresh())
        for box in (self.mine, self.overdue):
            box.toggled.connect(lambda _c: self.refresh())
        self.category.currentIndexChanged.connect(lambda _i: self.refresh())
        self.refresh_btn.clicked.connect(lambda: self.refresh())
        self.tree.currentItemChanged.connect(self._selected)
        self.new_task.clicked.connect(lambda: self._new(False))
        self.new_sub.clicked.connect(lambda: self._new(True))
        self.assign_btn.clicked.connect(self._assign)
        self.person_btn.clicked.connect(self._new_person)
        self.retire_btn.clicked.connect(self._retire)
        self.panel.changed.connect(lambda: self.refresh())
        self.panel.failed.connect(self.say)

        self._load_productions(production_id)
        if task_id:
            self.select(task_id)

    # --- helpers
    def say(self, text: str) -> None:
        self.statusBar().showMessage(text, 8000)

    def ui_state(self) -> dict[str, Any]:
        return {"production_id": self.production.currentData(), "tasks": list(self._items), "mine": self.mine.isChecked(),
                "overdue": self.overdue.isChecked(), "category": self.category.currentData(), "panel": self.panel.ui_state()}

    def _load_productions(self, wanted: str | None) -> None:
        try:
            productions = self.backend.call("backlot.production.list", {})
        except BackendError as exc:
            self.say(exc.message())
            return
        self.production.blockSignals(True)
        self.production.clear()
        for p in productions:
            self.production.addItem(f"{p.get('code', '')} {p.get('title', '')}".strip(), p["id"])
        if wanted:
            self.production.setCurrentIndex(max(0, self.production.findData(wanted)))
        self.production.blockSignals(False)
        self.refresh()

    def refresh(self) -> None:
        keep = self.current_id()
        self.tree.clear()
        self._items = {}
        pid = self.production.currentData()
        if pid is None:
            self.panel.set_task(None)
            return
        params: dict[str, Any] = {"production_id": pid, "limit": PAGE}
        if self.mine.isChecked():
            params["mine"] = True
        if self.overdue.isChecked():
            params["overdue"] = True
        if self.category.currentData():
            params["status_category"] = self.category.currentData()
        tasks: list[dict[str, Any]] = []
        try:
            for _page in range(MAX_PAGES):  # the service pages at 500; the list stays bounded
                got = self.backend.call("backlot.task.list", {**params, "offset": len(tasks)})
                tasks += got["tasks"]
                if not got["tasks"] or len(tasks) >= int(got["total"]):
                    break
        except BackendError as exc:
            self.say(exc.message())
            return
        for task in tasks:
            self._items[task["id"]] = QTreeWidgetItem([task["title"], task["task_type"], task["status"], str(task.get("due_date") or "")])
            self._items[task["id"]].setData(0, Qt.ItemDataRole.UserRole, task["id"])
        for task in tasks:
            parent = self._items.get(task.get("parent_task_id") or "")
            (parent.addChild if parent else self.tree.addTopLevelItem)(self._items[task["id"]])
        self.tree.expandAll()
        if keep and keep in self._items:
            self.tree.setCurrentItem(self._items[keep])
        else:
            self.panel.set_task(None)

    def current_id(self) -> str | None:
        item = self.tree.currentItem()
        return str(item.data(0, Qt.ItemDataRole.UserRole)) if item else None

    def select(self, task_id: str) -> None:
        item = self._items.get(task_id)
        if item:
            self.tree.setCurrentItem(item)

    def _selected(self, item: QTreeWidgetItem | None, _prev: object = None) -> None:
        self.panel.set_task(str(item.data(0, Qt.ItemDataRole.UserRole)) if item else None)

    # --- actions
    def _new(self, sub: bool) -> None:
        pid = self.production.currentData()
        if pid is None:
            return
        parent_id = self.current_id() if sub else None
        if sub and parent_id is None:
            self.say(tr(N_("Select the parent task first.")))
            return
        try:
            types = self.backend.call("backlot.task.type.list", {})
        except BackendError as exc:
            self.say(exc.message())
            return
        dlg = NewTaskDialog(types, None, self)
        if dlg.exec() != NewTaskDialog.DialogCode.Accepted or not dlg.values()["title"]:
            return
        params: dict[str, Any] = {"production_id": pid, **dlg.values()}
        if parent_id:
            params["parent_task_id"] = parent_id
        try:
            made = self.backend.call("backlot.task.create", params)
        except BackendError as exc:
            self.say(exc.message())
            return
        self.refresh()
        self.select(made["id"])

    def _new_person(self) -> None:
        dlg = NewPersonDialog(self)
        if dlg.exec() == NewPersonDialog.DialogCode.Accepted and dlg.values()["display_name"]:
            try:
                self.backend.call("backlot.person.create", dlg.values())
            except BackendError as exc:
                self.say(exc.message())

    def _assign(self) -> None:
        tid = self.current_id()
        if tid is None:
            return
        try:
            persons = self.backend.call("backlot.person.list", {})
        except BackendError as exc:
            self.say(exc.message())
            return
        persons = persons.get("persons", persons) if isinstance(persons, dict) else persons
        dlg = AssignDialog(persons, self)
        if dlg.exec() != AssignDialog.DialogCode.Accepted:
            return
        try:
            self.backend.call("backlot.task.assign", {"task_id": tid, **dlg.values()})
        except BackendError as exc:
            self.say(exc.message())
            return
        self.panel.set_task(tid)

    def _retire(self) -> None:
        tid = self.current_id()
        if tid is None:
            return
        try:
            self.backend.call("backlot.task.retire", {"id": tid})
        except BackendError as exc:
            self.say(exc.message())
            return
        self.refresh()
