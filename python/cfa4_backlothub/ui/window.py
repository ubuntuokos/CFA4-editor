"""The BacklotHub window: a production, a filtered task tree, and the task panel."""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import Qt
from PySide6.QtGui import QKeySequence, QShortcut
from PySide6.QtWidgets import (
    QCheckBox, QComboBox, QHBoxLayout, QLabel, QMainWindow, QPushButton, QSplitter, QTabWidget, QTreeWidget, QTreeWidgetItem, QVBoxLayout, QWidget,
)

from cfa4_qt.i18n import N_, tr

from .backend import Backend, BackendError
from .dashboard import DashboardPage
from .planning import PlanningPage
from .prodcal import CalendarPage
from .timetrack import TimePage
from .detail import TaskPanel
from .dialogs import AssignDialog, NewPersonDialog, NewTaskDialog
from .search import SearchPage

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
        self.tasks_page = split
        self.search = SearchPage(backend)
        self.overview = DashboardPage(backend, "overview")
        self.dashboard = DashboardPage(backend, "production")
        self.planning = PlanningPage(backend)
        self.planning.failed.connect(self.say)
        self.time = TimePage(backend)
        self.time.failed.connect(self.say)
        self.calendar = CalendarPage(backend)
        self.calendar.failed.connect(self.say)
        self.drill_filter: dict[str, Any] = {}
        self.drill_label = QLabel()
        self.drill_label.setObjectName("backlot.drill_label")
        self.drill_clear = QPushButton(tr(N_("Clear filter")))
        self.drill_clear.setObjectName("backlot.drill_clear")
        self.drill_clear.clicked.connect(lambda: self.set_drill({}))
        self.drill_row = QWidget()
        row = QHBoxLayout(self.drill_row)
        row.setContentsMargins(0, 0, 0, 0)
        row.addWidget(self.drill_label, 1)
        row.addWidget(self.drill_clear)
        self.drill_row.hide()
        lay.insertWidget(1, self.drill_row)
        self.tabs = QTabWidget()
        self.tabs.setObjectName("backlot.tabs")
        for page, name in ((self.overview, N_("Overview")), (self.dashboard, N_("Dashboard")), (self.planning, N_("Planning")), (self.time, N_("Time")), (self.calendar, N_("Calendar")), (self.search, N_("Search")), (split, N_("Tasks"))):
            self.tabs.addTab(page, tr(name))
        self.setCentralWidget(self.tabs)
        for page in (self.overview, self.dashboard):
            page.drill.connect(self._drill)
            page.failed.connect(self.say)
        self.overview.open_production.connect(self._open_production)
        self.search.open_hit.connect(self._open_hit)
        self.search.failed.connect(self.say)
        self.find_shortcut = QShortcut(QKeySequence("Ctrl+K"), self)  # the search box, from anywhere in the window
        self.find_shortcut.activated.connect(self._focus_search)
        self.resize(1100, 640)

        self.production.currentIndexChanged.connect(lambda _i: self._production_changed())
        for box in (self.mine, self.overdue):
            box.toggled.connect(lambda _c: self.refresh())
        self.category.currentIndexChanged.connect(lambda _i: self.refresh())
        self.refresh_btn.clicked.connect(lambda: self._refresh_all())
        self.tree.currentItemChanged.connect(self._selected)
        self.new_task.clicked.connect(lambda: self._new(False))
        self.new_sub.clicked.connect(lambda: self._new(True))
        self.assign_btn.clicked.connect(self._assign)
        self.person_btn.clicked.connect(self._new_person)
        self.retire_btn.clicked.connect(self._retire)
        self.panel.changed.connect(lambda: self.refresh())
        self.panel.failed.connect(self.say)

        self._load_productions(production_id)
        self.overview.set_production(None)
        self.dashboard.set_production(self.production.currentData())
        self.planning.set_production(self.production.currentData())
        self.time.set_production(self.production.currentData())
        self.calendar.set_production(self.production.currentData())
        self.search.set_production(self.production.currentData())
        if task_id:
            self.tabs.setCurrentWidget(split)
            self.select(task_id)

    # --- dashboard glue
    def _production_changed(self) -> None:
        self.set_drill({}, refresh=False)
        self.dashboard.set_production(self.production.currentData())
        self.planning.set_production(self.production.currentData())
        self.time.set_production(self.production.currentData())
        self.calendar.set_production(self.production.currentData())
        self.search.set_production(self.production.currentData())
        self.refresh()

    def _focus_search(self) -> None:
        self.tabs.setCurrentWidget(self.search)
        self.search.focus_text()

    def _open_hit(self, kind: str, ident: str, production_id: object) -> None:
        """A search hit was opened: a task in the task list, an element as a task filter, a production on its dashboard."""
        if isinstance(production_id, str) and self.production.currentData() != production_id:
            index = self.production.findData(production_id)
            if index >= 0:
                self.production.setCurrentIndex(index)
        if kind == "production":
            self._open_production(ident)
        elif kind in ("task", "entity"):
            self.set_drill({"under_entity_id": ident} if kind == "entity" else {})
            self.tabs.setCurrentWidget(self.tasks_page)
            if kind == "task":
                self.select(ident)
        else:
            self.say(tr(N_("There is nothing to open for this kind of object.")))

    def _refresh_all(self) -> None:
        self.overview.refresh(force=True)
        self.dashboard.refresh(force=True)
        self.refresh()

    def _open_production(self, production_id: str) -> None:
        index = self.production.findData(production_id)
        if index >= 0:
            self.production.setCurrentIndex(index)
            self.tabs.setCurrentWidget(self.dashboard)

    def _drill(self, drill: dict[str, Any]) -> None:
        """A number of a tile was clicked: show the task list that makes exactly that number."""
        if drill.get("command") != "backlot.task.list":
            return
        wanted = {k: v for k, v in drill.get("params", {}).items() if k not in ("production_id", "limit", "offset")}
        production = drill.get("params", {}).get("production_id")
        if production and self.production.currentData() != production:
            self._open_production(str(production))
        self.set_drill(wanted)
        self.tabs.setCurrentIndex(self.tabs.count() - 1)

    def set_drill(self, params: dict[str, Any], refresh: bool = True) -> None:
        self.drill_filter = dict(params)
        self.drill_row.setVisible(bool(params))
        self.drill_label.setText(tr(N_("Filter from the dashboard:")) + " " + ", ".join(f"{k}={v}" for k, v in params.items()))
        if refresh:
            self.refresh()

    # --- helpers
    def say(self, text: str) -> None:
        self.statusBar().showMessage(text, 8000)

    def ui_state(self) -> dict[str, Any]:
        return {"production_id": self.production.currentData(), "tasks": list(self._items), "mine": self.mine.isChecked(),
                "overdue": self.overdue.isChecked(), "category": self.category.currentData(), "panel": self.panel.ui_state(),
                "drill": self.drill_filter, "dashboard": self.dashboard.ui_state(), "overview": self.overview.ui_state(), "planning": self.planning.ui_state(), "time": self.time.ui_state(), "calendar": self.calendar.ui_state(), "search": self.search.ui_state()}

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
        params.update(self.drill_filter)  # a dashboard number's own filter wins over the boxes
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
