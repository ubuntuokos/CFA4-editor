"""The time page (G2-16 section 5.1): the stopper, the week's timesheet, and the report. Everything goes through the commands; the page keeps no
time of its own: the running time shown is what the database says (``running_seconds``), so a restart loses nothing."""

from __future__ import annotations

from datetime import date, timedelta
from typing import Any

from PySide6.QtCore import QDate, Qt, QTimer, Signal
from PySide6.QtWidgets import (
    QComboBox, QDateEdit, QHBoxLayout, QLabel, QLineEdit, QPushButton, QSpinBox, QTableWidget, QTableWidgetItem, QTabWidget, QVBoxLayout, QWidget,
)

from cfa4_qt.i18n import N_, fmt, tr

from .backend import Backend, BackendError

REPORT_WEEKS = 8
GROUPS = (("week", N_("Week")), ("person", N_("Person")), ("category", N_("Category")), ("task", N_("Task")))


def monday_of(day: date) -> date:
    return day - timedelta(days=day.weekday())


def clock(seconds: int) -> str:
    """``h:mm:ss`` of a running time."""
    s = max(int(seconds), 0)
    return f"{s // 3600}:{s % 3600 // 60:02d}:{s % 60:02d}"


def _table(columns: tuple[str, ...], name: str) -> QTableWidget:
    table = QTableWidget(0, len(columns))
    table.setObjectName(name)
    table.setHorizontalHeaderLabels([tr(c) for c in columns])
    table.setEditTriggers(QTableWidget.EditTrigger.NoEditTriggers)
    table.horizontalHeader().setStretchLastSection(True)
    return table


def _cell(value: Any) -> QTableWidgetItem:
    item = QTableWidgetItem("" if value is None else str(value))
    if isinstance(value, int):
        item.setTextAlignment(int(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter))
    return item


class TimePage(QWidget):
    """The stopper on top; the week's timesheet and the report below."""

    failed = Signal(str)

    def __init__(self, backend: Backend, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("backlot.time")
        self.backend = backend
        self.production_id: str | None = None
        self.week = monday_of(date.today())
        self.sheet: dict[str, Any] | None = None
        self.running_seconds = 0
        # the stopper
        self.category = QComboBox()
        self.category.setObjectName("backlot.time.category")
        self.task = QComboBox()
        self.task.setObjectName("backlot.time.task")
        self.note = QLineEdit()
        self.note.setObjectName("backlot.time.note")
        self.note.setPlaceholderText(tr(N_("Note")))
        self.start_btn = QPushButton(tr(N_("Start")))
        self.start_btn.setObjectName("backlot.time.start")
        self.stop_btn = QPushButton(tr(N_("Stop")))
        self.stop_btn.setObjectName("backlot.time.stop")
        self.discard_btn = QPushButton(tr(N_("Discard")))
        self.discard_btn.setObjectName("backlot.time.discard")
        self.running = QLabel()
        self.running.setObjectName("backlot.time.running")
        top = QHBoxLayout()
        top_widgets: list[QWidget] = [QLabel(tr(N_("Category:"))), self.category, QLabel(tr(N_("Task:"))), self.task, self.note, self.start_btn, self.stop_btn, self.discard_btn]
        for w in top_widgets:
            top.addWidget(w)
        # the timesheet
        self.prev_btn = QPushButton("<")
        self.prev_btn.setObjectName("backlot.time.prev")
        self.next_btn = QPushButton(">")
        self.next_btn.setObjectName("backlot.time.next")
        self.week_label = QLabel()
        self.week_label.setObjectName("backlot.time.week")
        self.status = QLabel()
        self.status.setObjectName("backlot.time.status")
        self.submit_btn = QPushButton(tr(N_("Submit timesheet")))
        self.submit_btn.setObjectName("backlot.time.submit")
        nav = QHBoxLayout()
        for w in (self.prev_btn, self.week_label, self.next_btn):
            nav.addWidget(w)
        nav.addWidget(self.status, 1)
        nav.addWidget(self.submit_btn)
        self.entries = _table((N_("Date"), N_("Minutes"), N_("Category"), N_("Note")), "backlot.time.entries")
        self.day = QDateEdit(QDate.currentDate())
        self.day.setObjectName("backlot.time.day")
        self.day.setCalendarPopup(True)
        self.minutes = QSpinBox()
        self.minutes.setObjectName("backlot.time.minutes")
        self.minutes.setRange(1, 1440)
        self.minutes.setSuffix(" " + tr(N_("min")))
        self.add_btn = QPushButton(tr(N_("Add entry")))
        self.add_btn.setObjectName("backlot.time.add")
        self.total = QLabel()
        self.total.setObjectName("backlot.time.total")
        add = QHBoxLayout()
        for w in (self.day, self.minutes, self.add_btn):
            add.addWidget(w)
        add.addWidget(self.total, 1)
        sheet = QWidget()
        lay = QVBoxLayout(sheet)
        lay.addLayout(nav)
        lay.addWidget(self.entries, 1)
        lay.addLayout(add)
        # the report
        self.group = QComboBox()
        self.group.setObjectName("backlot.time.group")
        for name, label in GROUPS:
            self.group.addItem(tr(label), name)
        self.report = _table((N_("Group"), N_("Minutes"), N_("Entries"), N_("Approved"), N_("Open")), "backlot.time.report")
        self.report_total = QLabel()
        self.report_total.setObjectName("backlot.time.report_total")
        rep = QWidget()
        rlay = QVBoxLayout(rep)
        bar = QHBoxLayout()
        bar.addWidget(QLabel(tr(N_("Group by:"))))
        bar.addWidget(self.group)
        bar.addWidget(self.report_total, 1)
        rlay.addLayout(bar)
        rlay.addWidget(self.report, 1)
        self.tabs = QTabWidget()
        self.tabs.addTab(sheet, tr(N_("Timesheet")))
        self.tabs.addTab(rep, tr(N_("Time report")))
        main = QVBoxLayout(self)
        main.addLayout(top)
        main.addWidget(self.running)
        main.addWidget(self.tabs, 1)
        self.ticker = QTimer(self)  # shows the passing seconds; the truth is re-read from the database on every refresh
        self.ticker.setInterval(1000)
        self.ticker.timeout.connect(self._tick)
        self.start_btn.clicked.connect(self._start)
        self.stop_btn.clicked.connect(self._stop)
        self.discard_btn.clicked.connect(self._discard)
        self.prev_btn.clicked.connect(lambda: self._move(-7))
        self.next_btn.clicked.connect(lambda: self._move(7))
        self.submit_btn.clicked.connect(self._submit)
        self.add_btn.clicked.connect(self._add)
        self.group.currentIndexChanged.connect(lambda _i: self.refresh_report())

    # --- state
    def ui_state(self) -> dict[str, Any]:
        sheet = self.sheet or {}
        return {"production_id": self.production_id, "week": self.week.isoformat(), "running": self.ticker.isActive(), "running_seconds": self.running_seconds,
                "entries": self.entries.rowCount(), "status": sheet.get("status"), "week_minutes": sheet.get("week_minutes"), "report_rows": self.report.rowCount(),
                "can_submit": self.submit_btn.isEnabled()}

    def set_production(self, production_id: str | None) -> None:
        self.production_id = production_id
        self.refresh()

    def _call(self, command: str, params: dict[str, Any]) -> Any | None:
        try:
            return self.backend.call(command, params)
        except BackendError as exc:
            self.failed.emit(exc.message())
            return None

    # --- the stopper
    def refresh(self) -> None:
        keep_category, keep_task = self.category.currentData(), self.task.currentData()  # a refresh must not reset the person's choice
        self.category.clear()
        self.task.clear()
        self.task.addItem(tr(N_("(no task)")), None)
        if not self.production_id:
            self.sheet = None
            self._show_timer(None)
            self.entries.setRowCount(0)
            self.report.setRowCount(0)
            return
        for c in self._call("backlot.time_category.list", {"production_id": self.production_id}) or []:
            self.category.addItem(c.get("name") or tr(c["label_key"]), c["id"])
        found = self._call("backlot.task.list", {"production_id": self.production_id, "limit": 200})
        for t in (found or {}).get("tasks", []):
            self.task.addItem(str(t["title"])[:60], t["id"])
        for box, wanted in ((self.category, keep_category), (self.task, keep_task)):
            if wanted is not None and box.findData(wanted) >= 0:
                box.setCurrentIndex(box.findData(wanted))
        self._show_timer(self._call("backlot.time.timer.get", {}))
        self.refresh_sheet()
        self.refresh_report()

    def _show_timer(self, timer: dict[str, Any] | None) -> None:
        on = timer is not None
        self.start_btn.setEnabled(not on and self.production_id is not None)
        self.stop_btn.setEnabled(on)
        self.discard_btn.setEnabled(on)
        if timer is None:
            self.ticker.stop()
            self.running_seconds = 0
            self.running.setText(tr(N_("No timer running.")))
            return
        self.running_seconds = int(timer["running_seconds"])
        if timer.get("stale"):
            self.running.setText(fmt("The timer is more than {h} hours old: discard it and add the entry by hand.", h=16))
            self.stop_btn.setEnabled(False)
        else:
            self.running.setText(fmt("Running: {t}", t=clock(self.running_seconds)))
        self.ticker.start()

    def _tick(self) -> None:
        self.running_seconds += 1
        if self.stop_btn.isEnabled():
            self.running.setText(fmt("Running: {t}", t=clock(self.running_seconds)))

    def _start(self) -> None:
        params: dict[str, Any] = {"production_id": self.production_id, "category_id": self.category.currentData(), "switch": True}
        if self.task.currentData():
            params["task_id"] = self.task.currentData()
        if self.note.text().strip():
            params["note"] = self.note.text().strip()
        out = self._call("backlot.time.start", params)
        if out is not None:
            self.note.clear()
            self._show_timer(out["timer"])
            self.refresh_sheet()

    def _stop(self) -> None:
        if self._call("backlot.time.stop", {}) is not None:
            self._show_timer(None)
            self.refresh_sheet()
            self.refresh_report()

    def _discard(self) -> None:
        if self._call("backlot.time.timer.discard", {}) is not None:
            self._show_timer(None)

    # --- the timesheet
    def _move(self, days: int) -> None:
        self.week += timedelta(days=days)
        self.refresh_sheet()

    def refresh_sheet(self) -> None:
        self.week_label.setText(fmt("Week of {d}", d=self.week.isoformat()))
        self.entries.setRowCount(0)
        self.sheet = None
        self.total.setText("")
        self.status.setText("")
        self.submit_btn.setEnabled(False)
        if not self.production_id:
            return
        try:
            sheet = self.backend.call("backlot.timesheet.get", {"production_id": self.production_id, "week_start": self.week.isoformat()})
        except BackendError as exc:
            if exc.code != "TIME_TIMESHEET_NOT_FOUND":  # no entry that week: there is no sheet yet, and that is fine
                self.failed.emit(exc.message())
            return
        self.sheet = sheet
        names = {c["id"]: c.get("name") or tr(c["label_key"]) for c in self._call("backlot.time_category.list", {"production_id": self.production_id}) or []}
        for e in sheet.get("entries", []):
            row = self.entries.rowCount()
            self.entries.insertRow(row)
            for col, value in enumerate((e["work_date"], int(e["minutes"]), names.get(e["category_id"], ""), e.get("note") or "")):
                self.entries.setItem(row, col, _cell(value))
        self.total.setText(fmt("Total: {m} min", m=sheet["week_minutes"]))
        self.status.setText(fmt("Status: {s}", s=sheet["status"]))
        self.submit_btn.setEnabled(any(t["transition"] == "submit" and t["enabled"] for t in sheet.get("transitions", [])))

    def _submit(self) -> None:
        if self.sheet and self._call("backlot.timesheet.submit", {"id": self.sheet["id"]}) is not None:
            self.refresh_sheet()

    def _add(self) -> None:
        params: dict[str, Any] = {"production_id": self.production_id, "category_id": self.category.currentData(), "work_date": self.day.date().toString("yyyy-MM-dd"),
                                  "minutes": self.minutes.value()}  # fmt: skip
        if self.task.currentData():
            params["task_id"] = self.task.currentData()
        if self._call("backlot.time.entry.add", params) is not None:
            self.week = monday_of(date.fromisoformat(params["work_date"]))
            self.refresh_sheet()
            self.refresh_report()

    # --- the report
    def refresh_report(self) -> None:
        self.report.setRowCount(0)
        self.report_total.clear()
        if not self.production_id:
            return
        end = date.today()
        params = {"production_id": self.production_id, "date_from": (monday_of(end) - timedelta(weeks=REPORT_WEEKS)).isoformat(), "date_to": end.isoformat(),
                  "group_by": [self.group.currentData()]}  # fmt: skip
        out = self._call("backlot.time.report", params)
        if out is None:
            return
        for r in out["rows"]:
            row = self.report.rowCount()
            self.report.insertRow(row)
            g = r["group"]
            label = g.get(f"{self.group.currentData()}_label") or next(iter(g.values()), "")
            for col, value in enumerate((label, r["logged_minutes"], r["entries"], r["approved_minutes"], r["open_minutes"])):
                self.report.setItem(row, col, _cell(value))
        self.report_total.setText(fmt("Total: {m} min", m=out["totals"]["logged_minutes"]))
