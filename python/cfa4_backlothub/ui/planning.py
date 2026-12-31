"""The planning page (G2-15 section 5.1): a Gantt chart and a resource load view, both painted with QPainter (no chart module).

Both widgets draw only what the exposed rectangle shows (rows and days outside it are skipped), so thousands of tasks scroll smoothly
(the measurement is in the step's report). The data comes from the commands ``backlot.schedule.gantt`` and ``backlot.resource.load``;
the chart knows nothing the commands do not.
"""

from __future__ import annotations

from datetime import date, timedelta
from typing import Any

from PySide6.QtCore import QPointF, QRect, Qt, Signal
from PySide6.QtGui import QColor, QPainter, QPen
from PySide6.QtWidgets import QComboBox, QHBoxLayout, QLabel, QPushButton, QScrollArea, QTabWidget, QVBoxLayout, QWidget

from cfa4_qt import theme
from cfa4_qt.i18n import N_, fmt, tr

from .backend import Backend, BackendError

ROW_PX = 22
HEAD_PX = 26
LABEL_PX = 230
ZOOMS = {"day": 24, "week": 8, "month": 3}  # pixels per day
LOAD_DAYS = 56


def visible_range(top: int, bottom: int, row_px: int, head_px: int, rows: int) -> range:
    """The row indexes that touch the vertical span ``top..bottom`` (clamped to ``rows``)."""
    first = max(0, (top - head_px) // row_px)
    last = min(rows, (bottom - head_px) // row_px + 1)
    return range(first, max(first, last))


def day_x(day: date, first: date, day_px: int, left: int) -> int:
    return left + (day - first).days * day_px


class GanttView(QWidget):
    """One row per dated task: a bar from start to due, critical ones outlined, violated dependencies drawn red."""

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("backlot.planning.gantt")
        self.tasks: list[dict[str, Any]] = []
        self.deps: list[dict[str, Any]] = []
        self.bad: set[tuple[str, str]] = set()
        self.off: set[date] = set()
        self.first = date.today()
        self.last = date.today()
        self.day_px = ZOOMS["day"]
        self.painted_rows = 0  # the rows the last paint drew (a test reads it: only the visible ones)

    def set_data(self, data: dict[str, Any]) -> None:
        self.tasks = list(data.get("tasks", []))
        self.deps = list(data.get("dependencies", []))
        self.bad = {(v["predecessor_id"], v["successor_id"]) for v in data.get("violations", [])}
        self.off = {date.fromisoformat(d) for d in data.get("non_working_days", [])}
        if self.tasks:
            self.first = date.fromisoformat(data["date_from"])
            self.last = date.fromisoformat(data["date_to"])
        self._resize()
        self.update()

    def set_zoom(self, name: str) -> None:
        self.day_px = ZOOMS.get(name, ZOOMS["day"])
        self._resize()
        self.update()

    def _resize(self) -> None:
        days = (self.last - self.first).days + 1
        self.setMinimumSize(LABEL_PX + days * self.day_px + 20, HEAD_PX + len(self.tasks) * ROW_PX + 10)

    def ui_state(self) -> dict[str, Any]:
        return {"tasks": len(self.tasks), "dependencies": len(self.deps), "violations": len(self.bad), "day_px": self.day_px, "painted_rows": self.painted_rows}

    def paintEvent(self, event: Any) -> None:  # noqa: N802
        t = theme.current()
        p = QPainter(self)
        rect: QRect = event.rect()
        p.fillRect(rect, QColor(t.panel_bg))
        rows = visible_range(rect.top(), rect.bottom(), ROW_PX, HEAD_PX, len(self.tasks))
        self.painted_rows = len(rows)
        first_day = max(0, (rect.left() - LABEL_PX) // self.day_px)
        last_day = (rect.right() - LABEL_PX) // self.day_px + 1
        total_days = (self.last - self.first).days + 1
        for i in range(first_day, min(last_day, total_days) + 1):
            day = self.first + timedelta(days=i)
            px = day_x(day, self.first, self.day_px, LABEL_PX)
            if day in self.off:
                p.fillRect(QRect(px, HEAD_PX, self.day_px, self.height() - HEAD_PX), QColor(t.app_bg))
            if day == date.today():
                p.setPen(QPen(QColor(t.accent), 2))
                p.drawLine(px, 0, px, self.height())
            marker = day.day == 1 or (self.day_px >= ZOOMS["week"] and day.weekday() == 0 and self.day_px < ZOOMS["day"] * 2)
            if marker and (self.day_px >= ZOOMS["week"] or day.day == 1):
                p.setPen(QColor(t.text))
                p.drawText(px + 2, 11, day.strftime("%m-%d"))
            if self.day_px >= ZOOMS["day"]:
                p.setPen(QColor(t.text_faint))
                p.drawText(px + 2, HEAD_PX - 4, str(day.day))
        index = {tk["task_id"]: n for n, tk in enumerate(self.tasks)}
        for n in rows:
            task = self.tasks[n]
            y = HEAD_PX + n * ROW_PX
            p.setPen(QColor(t.text))
            p.drawText(QRect(4, y, LABEL_PX - 8, ROW_PX), int(Qt.AlignmentFlag.AlignVCenter), str(task["title"])[:34])
            start, due = date.fromisoformat(task["start"]), date.fromisoformat(task["due"])
            left = day_x(start, self.first, self.day_px, LABEL_PX)
            width = max((due - start).days + 1, 1) * self.day_px
            colour = QColor("#3d8bd9" if task["status_category"] != "closed" else "#4caf70")
            p.fillRect(QRect(left, y + 4, width, ROW_PX - 8), colour)
            if task.get("critical"):
                p.setPen(QPen(QColor("#d94a3d"), 2))
                p.drawRect(QRect(left, y + 4, width, ROW_PX - 8))
        for dep in self.deps:
            a, b = index.get(dep["predecessor_id"]), index.get(dep["successor_id"])
            if a is None or b is None or not (a in rows or b in rows):
                continue
            ta, tb = self.tasks[a], self.tasks[b]
            x1 = day_x(date.fromisoformat(ta["due"]), self.first, self.day_px, LABEL_PX) + self.day_px
            x2 = day_x(date.fromisoformat(tb["start"]), self.first, self.day_px, LABEL_PX)
            bad = (dep["predecessor_id"], dep["successor_id"]) in self.bad
            p.setPen(QPen(QColor("#d94a3d" if bad else t.text_dim), 1))
            y1, y2 = HEAD_PX + a * ROW_PX + ROW_PX // 2, HEAD_PX + b * ROW_PX + ROW_PX // 2
            p.drawLine(QPointF(x1, y1), QPointF(x1 + 6, y1))
            p.drawLine(QPointF(x1 + 6, y1), QPointF(x1 + 6, y2))
            p.drawLine(QPointF(x1 + 6, y2), QPointF(x2, y2))
        p.end()


class LoadView(QWidget):
    """One row per resource and one cell per day: the shade is load over capacity, red where the load is over the capacity."""

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("backlot.planning.load")
        self.rows: list[dict[str, Any]] = []
        self.names: dict[str, str] = {}
        self.first = date.today()
        self.days = 0
        self.day_px = ZOOMS["day"]
        self.painted_rows = 0

    def set_data(self, data: dict[str, Any], names: dict[str, str]) -> None:
        self.rows = list(data.get("resources", []))
        self.names = names
        self.first = date.fromisoformat(data["date_from"]) if self.rows else date.today()
        self.days = len(self.rows[0]["days"]) if self.rows else 0
        self.setMinimumSize(LABEL_PX + self.days * self.day_px + 20, HEAD_PX + len(self.rows) * ROW_PX + 10)
        self.update()

    def ui_state(self) -> dict[str, Any]:
        over = sum(1 for r in self.rows if any(d["overloaded"] for d in r["days"]))
        return {"resources": len(self.rows), "overloaded_resources": over, "painted_rows": self.painted_rows}

    def paintEvent(self, event: Any) -> None:  # noqa: N802
        t = theme.current()
        p = QPainter(self)
        rect: QRect = event.rect()
        p.fillRect(rect, QColor(t.panel_bg))
        rows = visible_range(rect.top(), rect.bottom(), ROW_PX, HEAD_PX, len(self.rows))
        self.painted_rows = len(rows)
        for n in rows:
            r = self.rows[n]
            y = HEAD_PX + n * ROW_PX
            p.setPen(QColor(t.text))
            p.drawText(QRect(4, y, LABEL_PX - 8, ROW_PX), int(Qt.AlignmentFlag.AlignVCenter), self.names.get(r["resource_id"], r["resource_id"][:8]))
            for i, d in enumerate(r["days"]):
                x = LABEL_PX + i * self.day_px
                if x + self.day_px < rect.left() or x > rect.right():
                    continue
                cap, load = d["capacity_minutes"], d["load_minutes"]
                if d["overloaded"]:
                    colour = QColor("#d94a3d")
                elif cap <= 0:
                    colour = QColor(t.app_bg)
                else:
                    shade = min(load / cap, 1.0)
                    colour = QColor(61, 139, 217, int(40 + 190 * shade))
                p.fillRect(QRect(x, y + 2, self.day_px - 1, ROW_PX - 4), colour)
        p.end()


class PlanningPage(QWidget):
    """The Gantt chart and the resource load of the chosen production."""

    failed = Signal(str)

    def __init__(self, backend: Backend, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("backlot.planning")
        self.backend = backend
        self.production_id: str | None = None
        self.gantt = GanttView()
        self.load = LoadView()
        self.zoom = QComboBox()
        self.zoom.setObjectName("backlot.planning.zoom")
        for name, label in (("day", N_("Day")), ("week", N_("Week")), ("month", N_("Month"))):
            self.zoom.addItem(tr(label), name)
        self.refresh_btn = QPushButton(tr(N_("Refresh")))
        self.refresh_btn.setObjectName("backlot.planning.refresh")
        self.summary = QLabel()
        self.summary.setObjectName("backlot.planning.summary")
        bar = QHBoxLayout()
        for w in (QLabel(tr(N_("Zoom:"))), self.zoom, self.refresh_btn):
            bar.addWidget(w)
        bar.addWidget(self.summary, 1)
        self.tabs = QTabWidget()
        for view, name in ((self.gantt, N_("Gantt")), (self.load, N_("Resources"))):
            area = QScrollArea()
            area.setWidget(view)
            area.setWidgetResizable(True)  # the chart fills the viewport; its minimum size makes the scroll bars
            self.tabs.addTab(area, tr(name))
        lay = QVBoxLayout(self)
        lay.addLayout(bar)
        lay.addWidget(self.tabs, 1)
        self.zoom.currentIndexChanged.connect(lambda _i: self.gantt.set_zoom(self.zoom.currentData()))
        self.refresh_btn.clicked.connect(self.refresh)

    def ui_state(self) -> dict[str, Any]:
        return {"production_id": self.production_id, "gantt": self.gantt.ui_state(), "load": self.load.ui_state(), "summary": self.summary.text()}

    def set_production(self, production_id: str | None) -> None:
        self.production_id = production_id
        self.refresh()

    def refresh(self) -> None:
        if not self.production_id:
            self.gantt.set_data({})
            self.load.set_data({}, {})
            self.summary.clear()
            return
        try:
            gantt = self.backend.call("backlot.schedule.gantt", {"production_id": self.production_id})
            today = date.today().isoformat()
            load = self.backend.call("backlot.resource.load", {"production_id": self.production_id, "date_from": today, "date_to": (date.today() + timedelta(days=LOAD_DAYS - 1)).isoformat()})
            names = {r["id"]: r.get("display_name") or r["id"][:8] for r in self.backend.call("backlot.resource.list", {})}
        except BackendError as exc:
            self.failed.emit(exc.message())
            return
        self.gantt.set_data(gantt)
        self.load.set_data(load, names)
        critical = sum(1 for x in gantt.get("tasks", []) if x.get("critical"))
        self.summary.setText(fmt("{n} tasks, {c} critical, {v} dependency violations", n=len(gantt.get("tasks", [])), c=critical, v=len(gantt.get("violations", []))))
