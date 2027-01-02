"""The calendar page (G2-17 section 7): day, week, month and a timeline per resource, drawn with ``QPainter`` (no new graphics dependency).

The page reads everything with ``backlot.calendar.range`` and ``.conflicts`` and keeps no data of its own; a drag calls the *source's*
command (task, milestone, event, shooting day) with its own rules. A drag of an event first asks for a preview of the conflicts the
move would cause and asks the person to confirm when there are some; a refused command puts the item back and says why.
"""

from __future__ import annotations

from datetime import date, datetime, timedelta
from typing import Any

from PySide6.QtCore import QDate, QDateTime, QPointF, QRectF, Qt, QTime, Signal
from PySide6.QtGui import QColor, QFontMetrics, QMouseEvent, QPainter, QPaintEvent, QPen
from PySide6.QtWidgets import (
    QCheckBox, QComboBox, QDateTimeEdit, QDialog, QDialogButtonBox, QFormLayout, QHBoxLayout, QLabel, QLineEdit, QListWidget, QListWidgetItem,
    QMessageBox, QPushButton, QVBoxLayout, QWidget,
)

from cfa4_qt.i18n import N_, fmt, tr

from ..prodcal.events import system_zone
from .backend import Backend, BackendError

MODES = (("day", N_("Day")), ("week", N_("Week")), ("month", N_("Month")), ("timeline", N_("Timeline")))
COLORS = {"deadlines": "#c0582b", "milestones": "#7a4cc4", "assignments": "#2b7bc0", "unavailability": "#8a8a8a", "events": "#2b9a5e", "shooting_days": "#c09a2b"}
LABELS = {"deadlines": N_("Deadlines"), "milestones": N_("Milestones"), "assignments": N_("Assignments"), "unavailability": N_("Unavailability"),
          "events": N_("Events"), "shooting_days": N_("Shooting days")}  # fmt: skip
DRAGGABLE = {"task", "assignment", "milestone", "shooting_day", "event"}
HOUR_H = 40
SNAP = 15  # minutes
TIMELINE_DAYS = 28
CONFLICT_TEXT = {"event_overlap": N_("Two events of one person overlap"), "participant_on_leave": N_("A participant is on leave"),
                 "shooting_on_holiday": N_("Shooting on a public holiday"), "participant_overload_day": N_("The participant is overloaded that day")}  # fmt: skip


def monday_of(day: date) -> date:
    return day - timedelta(days=day.weekday())


def span_of(mode: str, anchor: date) -> tuple[date, date]:
    """The days the view shows (a month shows whole weeks)."""
    if mode == "day":
        return anchor, anchor
    if mode == "week":
        first = monday_of(anchor)
        return first, first + timedelta(days=6)
    if mode == "timeline":
        first = monday_of(anchor)
        return first, first + timedelta(days=TIMELINE_DAYS - 1)
    first = monday_of(anchor.replace(day=1))
    return first, first + timedelta(days=41)


def step_of(mode: str, anchor: date, direction: int) -> date:
    if mode == "day":
        return anchor + timedelta(days=direction)
    if mode == "month":
        month = anchor.month - 1 + direction
        return anchor.replace(year=anchor.year + month // 12, month=month % 12 + 1, day=1)
    return anchor + timedelta(days=7 * direction)


def item_days(item: dict[str, Any]) -> list[date]:
    """The local days an item covers."""
    try:
        if item["kind"] == "event":
            first = datetime.fromisoformat(item["start_local"])
            last = datetime.fromisoformat(item["end_local"]) - timedelta(seconds=1)
            a, b = first.date(), max(last.date(), first.date())
        else:
            a, b = date.fromisoformat(item["date_from"]), date.fromisoformat(item["date_to"])
    except (KeyError, ValueError):
        return []
    return [a + timedelta(days=i) for i in range(min((b - a).days + 1, 400))]


class CalendarCanvas(QWidget):
    """Paints the items of the chosen layers; remembers where everything is, for clicks and drags."""

    moved = Signal(object, int, int)  # item, days, minutes
    activated = Signal(object)
    empty_clicked = Signal(object)  # a date

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("backlot.calendar.canvas")
        self.setMinimumHeight(260)
        self.setMouseTracking(True)
        self.mode = "month"
        self.anchor = date.today()
        self.layers: dict[str, Any] = {}
        self.conflict_days: dict[str, int] = {}
        self.hits: list[tuple[QRectF, dict[str, Any]]] = []
        self.day_rects: list[tuple[QRectF, date]] = []
        self._press: tuple[dict[str, Any], QPointF] | None = None
        self._now: QPointF | None = None

    # --- layout of the drawn things
    def first_last(self) -> tuple[date, date]:
        return span_of(self.mode, self.anchor)

    def _by_day(self) -> dict[date, list[dict[str, Any]]]:
        out: dict[date, list[dict[str, Any]]] = {}
        for layer, body in self.layers.items():
            for item in body.get("items", []):
                for d in item_days(item):
                    out.setdefault(d, []).append({**item, "layer": layer})
        return out

    def paintEvent(self, _event: QPaintEvent) -> None:  # noqa: N802 - Qt name
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        pal = self.palette()
        p.fillRect(self.rect(), pal.base())
        self.hits, self.day_rects = [], []
        if self.mode == "month":
            self._paint_month(p)
        elif self.mode == "timeline":
            self._paint_timeline(p)
        else:
            self._paint_week(p)
        if self._press is not None and self._now is not None:
            p.setPen(QPen(QColor("#ffffff"), 1, Qt.PenStyle.DashLine))
            p.drawLine(self._press[1], self._now)
        p.end()

    def _chip(self, p: QPainter, rect: QRectF, item: dict[str, Any], label: str) -> None:
        color = QColor(COLORS.get(item["layer"], "#555555"))
        if item.get("done"):
            color.setAlpha(110)
        p.fillRect(rect, color)
        p.setPen(QColor("#ffffff"))
        p.drawText(rect.adjusted(3, 0, -2, 0), int(Qt.AlignmentFlag.AlignVCenter | Qt.AlignmentFlag.AlignLeft), QFontMetrics(p.font()).elidedText(label, Qt.TextElideMode.ElideRight, int(rect.width()) - 5))
        self.hits.append((rect, item))

    def _paint_month(self, p: QPainter) -> None:
        first, _last = self.first_last()
        w, h = self.width() / 7.0, (self.height() - 18) / 6.0
        pal = self.palette()
        by_day = self._by_day()
        row_h = 15
        p.setPen(pal.text().color())
        for i, name in enumerate(("Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun")):
            p.drawText(QRectF(i * w + 4, 0, w, 16), tr(name))
        for n in range(42):
            day = first + timedelta(days=n)
            col, row = n % 7, n // 7
            cell = QRectF(col * w, 18 + row * h, w, h)
            self.day_rects.append((cell, day))
            p.setPen(pal.mid().color())
            p.drawRect(cell)
            dim = day.month != self.anchor.month
            p.setPen(pal.placeholderText().color() if dim else pal.text().color())
            p.drawText(cell.adjusted(4, 2, -4, 0), int(Qt.AlignmentFlag.AlignTop | Qt.AlignmentFlag.AlignLeft), str(day.day))
            if day == date.today():
                p.setPen(QPen(pal.highlight().color(), 2))
                p.drawRect(cell.adjusted(1, 1, -1, -1))
            if self.conflict_days.get(day.isoformat()):
                p.setPen(QColor("#d23030"))
                p.drawText(cell.adjusted(0, 2, -5, 0), int(Qt.AlignmentFlag.AlignTop | Qt.AlignmentFlag.AlignRight), "!")
            items = by_day.get(day, [])
            room = max(int((h - 20) // row_h), 1)
            for k, item in enumerate(items[:room]):
                self._chip(p, QRectF(cell.left() + 2, cell.top() + 18 + k * row_h, w - 4, row_h - 1), item, self._label(item))
            if len(items) > room:
                p.setPen(pal.text().color())
                p.drawText(cell.adjusted(4, 0, -4, -1), int(Qt.AlignmentFlag.AlignBottom | Qt.AlignmentFlag.AlignRight), f"+{len(items) - room}")

    def _label(self, item: dict[str, Any]) -> str:
        title = str(item.get("title") or item.get("display_name") or item["kind"])
        if item["kind"] == "event" and not item.get("all_day"):
            title = f"{item['start_local'][11:16]} {title}"
        if item["kind"] == "event" and item.get("tz") and item["tz"] != system_zone():
            title += f" ({item['tz']})"  # an event in another zone says so
        return title

    def _paint_week(self, p: QPainter) -> None:
        first, last = self.first_last()
        days = (last - first).days + 1
        left, top = 38.0, 20.0
        w = (self.width() - left) / days
        pal = self.palette()
        by_day = self._by_day()
        strip = 16 * max((len([i for i in v if i.get("all_day") or i["kind"] != "event"]) for v in by_day.values()), default=0)
        body_top = top + min(strip, 80)
        p.setPen(pal.mid().color())
        for hour in range(0, 24):
            y = body_top + hour * HOUR_H * 0.5  # half height: 24 hours fit a normal window; the scroll area of the page handles small ones
            p.drawLine(QPointF(left, y), QPointF(self.width(), y))
            p.drawText(QRectF(0, y - 1, left - 2, 14), int(Qt.AlignmentFlag.AlignRight), f"{hour:02d}")
        for i in range(days):
            day = first + timedelta(days=i)
            col = QRectF(left + i * w, top, w, body_top - top + 24 * HOUR_H * 0.5)
            self.day_rects.append((col, day))
            p.setPen(pal.text().color())
            p.drawText(QRectF(col.left() + 2, 0, w, top), f"{tr(['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'][day.weekday()])} {day.day}")
            p.setPen(pal.mid().color())
            p.drawLine(QPointF(col.left(), 0), QPointF(col.left(), self.height()))
            if self.conflict_days.get(day.isoformat()):
                p.setPen(QColor("#d23030"))
                p.drawText(QRectF(col.right() - 14, 0, 12, top), "!")
            k = 0
            for item in by_day.get(day, []):
                if item["kind"] == "event" and not item.get("all_day"):
                    start = datetime.fromisoformat(item["start_local"])
                    end = datetime.fromisoformat(item["end_local"])
                    y0 = body_top + (start.hour * 60 + start.minute) / 60.0 * HOUR_H * 0.5 if start.date() == day else body_top
                    y1 = body_top + (end.hour * 60 + end.minute) / 60.0 * HOUR_H * 0.5 if end.date() == day else body_top + 24 * HOUR_H * 0.5
                    self._chip(p, QRectF(col.left() + 2, y0, w - 4, max(y1 - y0, 12)), item, self._label(item))
                elif k * 16 < 80:
                    self._chip(p, QRectF(col.left() + 2, top + k * 16, w - 4, 15), item, self._label(item))
                    k += 1

    def _paint_timeline(self, p: QPainter) -> None:
        first, last = self.first_last()
        days = (last - first).days + 1
        left, top, row_h = 120.0, 20.0, 22.0
        w = (self.width() - left) / days
        pal = self.palette()
        rows: dict[str, str] = {"": tr(N_("Events"))}
        for body in self.layers.values():
            for item in body.get("items", []):
                if item.get("resource_id"):
                    rows.setdefault(item["resource_id"], str(item.get("display_name") or item.get("title") or tr(N_("Resource"))))
        names = dict(rows)
        for body in (self.layers.get("assignments", {}),):
            for item in body.get("items", []):
                names[item["resource_id"]] = str(item.get("display_name") or names.get(item["resource_id"], ""))
        order = [""] + sorted((k for k in names if k), key=lambda k: names[k].lower())
        for i in range(days):
            day = first + timedelta(days=i)
            cell = QRectF(left + i * w, top, w, len(order) * row_h)
            self.day_rects.append((cell, day))
            p.setPen(pal.mid().color())
            p.drawLine(QPointF(cell.left(), top), QPointF(cell.left(), top + len(order) * row_h))
            p.setPen(pal.text().color())
            if w > 18 or day.weekday() == 0:
                p.drawText(QRectF(cell.left() + 1, 0, max(w, 24), top), str(day.day))
            if self.conflict_days.get(day.isoformat()):
                p.setPen(QColor("#d23030"))
                p.drawText(QRectF(cell.left(), top + len(order) * row_h, max(w, 12), 14), "!")
        for r, key in enumerate(order):
            y = top + r * row_h
            p.setPen(pal.text().color())
            p.drawText(QRectF(2, y, left - 4, row_h), int(Qt.AlignmentFlag.AlignVCenter), QFontMetrics(p.font()).elidedText(names[key], Qt.TextElideMode.ElideRight, int(left) - 6))
            p.setPen(pal.mid().color())
            p.drawLine(QPointF(0, y + row_h), QPointF(self.width(), y + row_h))
            for layer, body in self.layers.items():
                for item in body.get("items", []):
                    on_row = (item.get("resource_id") or "") == key
                    if not on_row or (key == "" and layer not in ("events", "shooting_days", "milestones", "deadlines")):
                        continue
                    ds = [d for d in item_days(item) if first <= d <= last]
                    if not ds:
                        continue
                    x0 = left + (ds[0] - first).days * w
                    x1 = left + ((ds[-1] - first).days + 1) * w
                    self._chip(p, QRectF(x0, y + 2, max(x1 - x0, 4), row_h - 4), {**item, "layer": layer}, self._label(item))

    # --- the mouse: a click opens, a drag moves (by whole days; timed events also by quarter hours)
    def _day_at(self, pos: QPointF) -> date | None:
        for rect, day in self.day_rects:
            if rect.contains(pos):
                return day
        return None

    def _item_at(self, pos: QPointF) -> dict[str, Any] | None:
        for rect, item in reversed(self.hits):
            if rect.contains(pos):
                return dict(item)
        return None

    def mousePressEvent(self, event: QMouseEvent) -> None:  # noqa: N802
        item = self._item_at(event.position())
        self._press = (item, event.position()) if item is not None and item["kind"] in DRAGGABLE and item.get("edit", {}).get("fields") else None

    def mouseMoveEvent(self, event: QMouseEvent) -> None:  # noqa: N802
        if self._press is not None:
            self._now = event.position()
            self.update()

    def mouseReleaseEvent(self, event: QMouseEvent) -> None:  # noqa: N802
        press, self._press, self._now = self._press, None, None
        self.update()
        if press is None:
            return
        item, start = press
        end = event.position()
        if abs(end.x() - start.x()) + abs(end.y() - start.y()) < 5:
            return
        a, b = self._day_at(start), self._day_at(end)
        days = (b - a).days if a is not None and b is not None else 0
        minutes = 0
        if self.mode in ("day", "week") and item["kind"] == "event" and not item.get("all_day"):
            minutes = round((end.y() - start.y()) / (HOUR_H * 0.5) * 60 / SNAP) * SNAP
        if days or minutes:
            self.moved.emit(item, days, minutes)

    def mouseDoubleClickEvent(self, event: QMouseEvent) -> None:  # noqa: N802
        item = self._item_at(event.position())
        if item is not None:
            self.activated.emit(item)
            return
        day = self._day_at(event.position())
        if day is not None:
            self.empty_clicked.emit(day)


class EventDialog(QDialog):
    """A new event, or the change of one (the scope of a recurring event's change is asked here)."""

    def __init__(self, people: list[dict[str, Any]], day: date, event: dict[str, Any] | None = None, occurrence: dict[str, Any] | None = None, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("backlot.calendar.event_dialog")
        self.setWindowTitle(tr(N_("Event")))
        self.ev = event
        self.occurrence = occurrence
        self.action = "save"
        form = QFormLayout()
        self.title = QLineEdit(str((occurrence or {}).get("title") or (event or {}).get("title") or ""))
        self.title.setObjectName("backlot.calendar.event.title")
        self.place = QLineEdit(str((occurrence or {}).get("location_text") or (event or {}).get("location_text") or ""))
        self.place.setObjectName("backlot.calendar.event.place")
        self.all_day = QCheckBox(tr(N_("All day")))
        self.all_day.setObjectName("backlot.calendar.event.all_day")
        start = datetime.fromisoformat((occurrence or {}).get("start_local") or (event or {}).get("start_local") or datetime.combine(day, datetime.min.time()).replace(hour=9).isoformat())
        end = datetime.fromisoformat((occurrence or {}).get("end_local") or (event or {}).get("end_local") or (start + timedelta(hours=1)).isoformat())
        self.all_day.setChecked(bool(event and event.get("all_day")))
        self.start = QDateTimeEdit(QDateTime(QDate(start.year, start.month, start.day), QTime(start.hour, start.minute)))
        self.start.setObjectName("backlot.calendar.event.start")
        self.start.setDisplayFormat("yyyy-MM-dd HH:mm")
        self.end = QDateTimeEdit(QDateTime(QDate(end.year, end.month, end.day), QTime(end.hour, end.minute)))
        self.end.setObjectName("backlot.calendar.event.end")
        self.end.setDisplayFormat("yyyy-MM-dd HH:mm")
        self.zone = QLineEdit(str((event or {}).get("tz") or system_zone()))
        self.zone.setObjectName("backlot.calendar.event.tz")
        self.repeat = QComboBox()
        self.repeat.setObjectName("backlot.calendar.event.repeat")
        for label, rule in ((N_("Does not repeat"), ""), (N_("Every day"), "FREQ=DAILY"), (N_("Every week"), "FREQ=WEEKLY"), (N_("Every month"), "FREQ=MONTHLY")):
            self.repeat.addItem(tr(label), rule)
        current = (event or {}).get("rrule") or ""
        if current and self.repeat.findData(current) < 0:
            self.repeat.addItem(current, current)
        self.repeat.setCurrentIndex(max(self.repeat.findData(current), 0))
        self.busy = QCheckBox(tr(N_("Busy (counts as a conflict)")))
        self.busy.setObjectName("backlot.calendar.event.busy")
        self.busy.setChecked(bool(event.get("busy", True)) if event else True)
        self.scope = QComboBox()
        self.scope.setObjectName("backlot.calendar.event.scope")
        self.people = QListWidget()
        self.people.setObjectName("backlot.calendar.event.people")
        chosen = set((event or {}).get("participants", []))
        for pr in people:
            li = QListWidgetItem(str(pr.get("display_name") or pr["id"]))
            li.setData(Qt.ItemDataRole.UserRole, pr["id"])
            li.setFlags(li.flags() | Qt.ItemFlag.ItemIsUserCheckable)
            li.setCheckState(Qt.CheckState.Checked if pr["id"] in chosen else Qt.CheckState.Unchecked)
            self.people.addItem(li)
        for label, widget in ((N_("Title"), self.title), (N_("Location"), self.place), (N_("Start"), self.start), (N_("End"), self.end), (N_("Time zone"), self.zone), (N_("Repeat"), self.repeat)):
            form.addRow(tr(label), widget)
        form.addRow("", self.all_day)
        form.addRow("", self.busy)
        recurring = bool(event and event.get("rrule"))
        if event is not None and recurring:
            for label, key in ((N_("This occurrence"), "occurrence"), (N_("This and the following"), "following"), (N_("The whole series"), "all")):
                self.scope.addItem(tr(label), key)
            form.addRow(tr(N_("Change")), self.scope)
        form.addRow(tr(N_("Participants")), self.people)
        box = QDialogButtonBox(QDialogButtonBox.StandardButton.Ok | QDialogButtonBox.StandardButton.Cancel)
        box.setObjectName("backlot.calendar.event.buttons")
        box.accepted.connect(self.accept)
        box.rejected.connect(self.reject)
        outer = QVBoxLayout(self)
        outer.addLayout(form)
        if event is not None:
            row = QHBoxLayout()
            if recurring:
                cancel = QPushButton(tr(N_("Cancel this occurrence")))
                cancel.setObjectName("backlot.calendar.event.cancel_occurrence")
                cancel.clicked.connect(lambda: self._act("cancel_occurrence"))
                row.addWidget(cancel)
            retire = QPushButton(tr(N_("Remove the event")))
            retire.setObjectName("backlot.calendar.event.retire")
            retire.clicked.connect(lambda: self._act("retire"))
            row.addWidget(retire)
            outer.addLayout(row)
        outer.addWidget(box)

    def _act(self, action: str) -> None:
        self.action = action
        self.accept()

    def values(self) -> dict[str, Any]:
        def local(edit: QDateTimeEdit) -> str:
            return edit.dateTime().toString("yyyy-MM-ddTHH:mm")

        all_day = self.all_day.isChecked()
        out: dict[str, Any] = {"title": self.title.text().strip(), "start_local": local(self.start)[:10] if all_day else local(self.start),
                               "end_local": local(self.end)[:10] if all_day else local(self.end), "all_day": all_day, "busy": self.busy.isChecked(),
                               "tz": self.zone.text().strip(), "location_text": self.place.text().strip() or None}  # fmt: skip
        if all_day and out["end_local"] <= out["start_local"]:
            out["end_local"] = (date.fromisoformat(out["start_local"]) + timedelta(days=1)).isoformat()
        return out

    def chosen_people(self) -> list[str]:
        return [str(self.people.item(i).data(Qt.ItemDataRole.UserRole)) for i in range(self.people.count()) if self.people.item(i).checkState() == Qt.CheckState.Checked]


class CalendarPage(QWidget):
    """The toolbar, the layers, the canvas and the list of conflicts of the visible days."""

    failed = Signal(str)

    def __init__(self, backend: Backend, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("backlot.calendar")
        self.backend = backend
        self.production_id: str | None = None
        self.enabled: dict[str, bool] = {}
        self.conflicts: list[dict[str, Any]] = []
        self.canvas = CalendarCanvas()
        self.mode = QComboBox()
        self.mode.setObjectName("backlot.calendar.mode")
        for key, label in MODES:
            self.mode.addItem(tr(label), key)
        self.mode.setCurrentIndex(self.mode.findData("month"))
        self.prev_btn = QPushButton("<")
        self.prev_btn.setObjectName("backlot.calendar.prev")
        self.today_btn = QPushButton(tr(N_("Today")))
        self.today_btn.setObjectName("backlot.calendar.today")
        self.next_btn = QPushButton(">")
        self.next_btn.setObjectName("backlot.calendar.next")
        self.title = QLabel()
        self.title.setObjectName("backlot.calendar.title")
        self.new_event = QPushButton(tr(N_("New event")))
        self.new_event.setObjectName("backlot.calendar.new_event")
        self.new_day = QPushButton(tr(N_("New shooting day")))
        self.new_day.setObjectName("backlot.calendar.new_shooting_day")
        bar = QHBoxLayout()
        for w in (self.prev_btn, self.today_btn, self.next_btn, self.mode):
            bar.addWidget(w)
        bar.addWidget(self.title, 1)
        bar.addWidget(self.new_event)
        bar.addWidget(self.new_day)
        self.layer_bar = QHBoxLayout()
        self.conflict_list = QListWidget()
        self.conflict_list.setObjectName("backlot.calendar.conflicts")
        self.conflict_list.setMaximumHeight(90)
        self.notice = QLabel()
        self.notice.setObjectName("backlot.calendar.notice")
        main = QVBoxLayout(self)
        main.addLayout(bar)
        main.addLayout(self.layer_bar)
        main.addWidget(self.canvas, 1)
        main.addWidget(self.notice)
        main.addWidget(self.conflict_list)
        self.prev_btn.clicked.connect(lambda: self._step(-1))
        self.next_btn.clicked.connect(lambda: self._step(1))
        self.today_btn.clicked.connect(self._today)
        self.mode.currentIndexChanged.connect(lambda _i: self._mode_changed())
        self.canvas.moved.connect(self._moved)
        self.canvas.activated.connect(self._activated)
        self.canvas.empty_clicked.connect(self._new_event_on)
        self.new_event.clicked.connect(lambda: self._new_event_on(self.canvas.anchor))
        self.new_day.clicked.connect(self._new_shooting_day)
        self._build_layer_boxes()

    # --- state
    def ui_state(self) -> dict[str, Any]:
        first, last = self.canvas.first_last()
        return {"production_id": self.production_id, "mode": self.canvas.mode, "anchor": self.canvas.anchor.isoformat(), "date_from": first.isoformat(), "date_to": last.isoformat(),
                "layers": {k: v for k, v in self.enabled.items()}, "items": {k: len(b.get("items", [])) for k, b in self.canvas.layers.items()},
                "failed_layers": sorted(k for k, b in self.canvas.layers.items() if "error" in b), "conflicts": len(self.conflicts), "notice": self.notice.text()}  # fmt: skip

    def _call(self, command: str, params: dict[str, Any]) -> Any | None:
        try:
            return self.backend.call(command, params)
        except BackendError as exc:
            self.failed.emit(exc.message())
            return None

    def _build_layer_boxes(self) -> None:
        try:
            layers = self.backend.call("backlot.calendar.layers", {})
        except BackendError:
            layers = []
        for lay in layers:
            box = QCheckBox(tr(LABELS.get(lay["id"], lay["id"])))
            box.setObjectName(f"backlot.calendar.layer.{lay['id']}")
            box.setChecked(True)
            self.enabled[lay["id"]] = True
            box.toggled.connect(lambda on, key=lay["id"]: self._layer_toggled(key, on))
            self.layer_bar.addWidget(box)
        self.layer_bar.addStretch(1)

    def _layer_toggled(self, key: str, on: bool) -> None:
        self.enabled[key] = on  # the view setting is the user's own, not business data: nothing is audited
        self.refresh()

    def set_production(self, production_id: str | None) -> None:
        self.production_id = production_id
        self.refresh()

    def _mode_changed(self) -> None:
        self.canvas.mode = self.mode.currentData()
        self.refresh()

    def _step(self, direction: int) -> None:
        self.canvas.anchor = step_of(self.canvas.mode, self.canvas.anchor, direction)
        self.refresh()

    def _today(self) -> None:
        self.canvas.anchor = date.today()
        self.refresh()

    def refresh(self) -> None:
        first, last = self.canvas.first_last()
        self.title.setText(f"{first.isoformat()} – {last.isoformat()}")
        self.conflict_list.clear()
        self.conflicts = []
        self.canvas.conflict_days = {}
        if not self.production_id:
            self.canvas.layers = {}
            self.canvas.update()
            return
        wanted = [k for k, on in self.enabled.items() if on]
        out = self._call("backlot.calendar.range", {"production_id": self.production_id, "date_from": first.isoformat(), "date_to": last.isoformat(), "layers": wanted})
        self.canvas.layers = (out or {}).get("layers", {})
        failed = [k for k, b in self.canvas.layers.items() if "error" in b]
        self.notice.setText(fmt("These layers could not be shown: {names}", names=", ".join(tr(LABELS.get(k, k)) for k in failed)) if failed else "")
        found = self._call("backlot.calendar.conflicts", {"production_id": self.production_id, "date_from": first.isoformat(), "date_to": last.isoformat()})
        self.conflicts = (found or {}).get("conflicts", [])
        for c in self.conflicts:
            self.canvas.conflict_days[c["date"]] = self.canvas.conflict_days.get(c["date"], 0) + 1
            self.conflict_list.addItem(f"{c['date']} · {tr(CONFLICT_TEXT.get(c['kind'], c['kind']))}")
        self.canvas.update()

    # --- edits: the source's own command does the work
    def _confirm(self, text: str) -> bool:
        return QMessageBox.question(self, tr(N_("Conflicts")), text) == QMessageBox.StandardButton.Yes

    def _moved(self, item: dict[str, Any], days: int, minutes: int) -> None:
        kind, delta = item["kind"], timedelta(days=days)
        try:
            if kind in ("task", "assignment"):
                params: dict[str, Any] = {"id": item["id"], "row_version": item["row_version"], "due_date": (date.fromisoformat(item["due_date"]) + delta).isoformat()}
                if item.get("start_date"):
                    params["start_date"] = (date.fromisoformat(item["start_date"]) + delta).isoformat()
                self._call("backlot.task.update", params)
            elif kind == "milestone":
                self._call("backlot.production.milestone.update", {"id": item["id"], "row_version": item["row_version"], "due_date": (date.fromisoformat(item["date_from"]) + delta).isoformat()})
            elif kind == "shooting_day":
                self._call("backlot.calendar.shooting_day.update", {"id": item["id"], "row_version": item["row_version"], "shoot_date": (date.fromisoformat(item["date_from"]) + delta).isoformat()})
            elif kind == "event":
                self._move_event(item, delta + timedelta(minutes=minutes))
        finally:
            self.refresh()  # an accepted move shows its result, a refused one puts the item back

    def _move_event(self, item: dict[str, Any], delta: timedelta) -> None:
        start, end = datetime.fromisoformat(item["start_local"]) + delta, datetime.fromisoformat(item["end_local"]) + delta
        fmt_ = "%Y-%m-%d" if item.get("all_day") else "%Y-%m-%dT%H:%M"
        params: dict[str, Any] = {"id": item["event_id"], "row_version": item["row_version"], "start_local": start.strftime(fmt_), "end_local": end.strftime(fmt_)}
        if item.get("recurring"):
            params.update(update_scope="occurrence", occurrence_local=item["occurrence_local"])
        shown = self._call("backlot.calendar.event.update", {**params, "preview": True})  # the conflicts first, nothing written
        if shown is None:
            return
        if shown.get("conflicts") and not self._confirm(fmt("This move causes {n} conflict(s). Move it anyway?", n=len(shown["conflicts"]))):
            return
        self._call("backlot.calendar.event.update", params)

    def _people(self) -> list[dict[str, Any]]:
        out = self._call("backlot.person.list", {"limit": 200})
        return out if isinstance(out, list) else (out or {}).get("persons", [])

    def _new_event_on(self, day: date) -> None:
        if not self.production_id:
            return
        dlg = EventDialog(self._people(), day, parent=self)
        if dlg.exec() != QDialog.DialogCode.Accepted or not dlg.title.text().strip():
            return
        params = {"production_id": self.production_id, **dlg.values(), "participants": dlg.chosen_people()}
        if dlg.repeat.currentData():
            params["rrule"] = dlg.repeat.currentData()
        out = self._call("backlot.calendar.event.create", params)
        if out is not None and out.get("conflicts"):
            self.notice.setText(fmt("Saved. {n} conflict(s): see the list below.", n=len(out["conflicts"])))
        self.refresh()

    def _new_shooting_day(self) -> None:
        if self.production_id and self._call("backlot.calendar.shooting_day.create", {"production_id": self.production_id, "shoot_date": self.canvas.anchor.isoformat()}) is not None:
            self.refresh()

    def _activated(self, item: dict[str, Any]) -> None:
        if item["kind"] != "event":
            return
        event = self._call("backlot.calendar.event.get", {"id": item["event_id"]})
        if event is None:
            return
        dlg = EventDialog(self._people(), date.fromisoformat(item["start_local"][:10]), event, item, parent=self)
        if dlg.exec() != QDialog.DialogCode.Accepted:
            return
        if dlg.action == "retire":
            self._call("backlot.calendar.event.retire", {"id": event["id"]})
        elif dlg.action == "cancel_occurrence":
            self._call("backlot.calendar.event.cancel_occurrence", {"id": event["id"], "occurrence_local": item["occurrence_local"]})
        else:
            params = dlg.values()
            scope = dlg.scope.currentData() if event.get("rrule") else "all"
            if scope != "all":
                params.update(update_scope=scope, occurrence_local=item["occurrence_local"])
            self._call("backlot.calendar.event.update", {"id": event["id"], "row_version": event["row_version"], **params})
            chosen, had = set(dlg.chosen_people()), set(event.get("participants", []))
            if scope == "all" and chosen != had:
                if chosen - had:
                    self._call("backlot.calendar.event.participant.add", {"id": event["id"], "person_ids": sorted(chosen - had)})
                if had - chosen:
                    self._call("backlot.calendar.event.participant.remove", {"id": event["id"], "person_ids": sorted(had - chosen)})
        self.refresh()


