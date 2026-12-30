"""The Event List and the controller lane of the Music Score panel
(CFA4-AUDIO-LAYER-MASTER-PLAN-001, M4)."""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from PySide6.QtCore import QPointF, QRectF, Qt, Signal
from PySide6.QtGui import QMouseEvent, QPainter, QPaintEvent, QPen
from PySide6.QtWidgets import (
    QAbstractItemView,
    QComboBox,
    QHBoxLayout,
    QHeaderView,
    QPushButton,
    QTableWidget,
    QTableWidgetItem,
    QVBoxLayout,
    QWidget,
)

from ..i18n import tr
from .score_time import TICKS_PER_SECOND, quarters, ticks
from .score_views import _ScoreView
from ..interaction.spin import CalcSpinBox

# lane or list kind -> (label, lowest value, highest value)
KINDS = {
    "velocity": ("Key Velocity", 1, 127),
    "cc": ("Controller", 0, 127),
    "bend": ("Pitch Bend", -8192, 8191),
    "pressure": ("Aftertouch", 0, 127),
}
LISTS = {"controls": "cc", "bends": "bend", "pressures": "pressure"}


def track_of(score: dict[str, Any] | None, track: int) -> dict[str, Any]:
    tracks = (score or {}).get("tracks") or []
    return tracks[track] if 0 <= track < len(tracks) else {}


def event_rows(score: dict[str, Any] | None, track: int) -> list[tuple[int, str, int, int | None, int]]:
    """(tick, kind, index in its list, key or controller number, value) of a track, in time order."""
    data = track_of(score, track)
    rows: list[tuple[int, str, int, int | None, int]] = [
        (int(n["start"]), "velocity", i, int(n["pitch"]), int(n["velocity"])) for i, n in enumerate(data.get("notes") or [])
    ]
    for field, kind in LISTS.items():
        for i, e in enumerate(data.get(field) or []):
            number = e.get("controller", e.get("key"))
            rows.append((int(e["at"]), kind, i, None if number is None else int(number), int(e["value"])))
    return sorted(rows, key=lambda r: r[0])


class EventList(QWidget):
    """Every note and event of the track; the time and the value are edited in place."""

    command = Signal(str, dict)

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("score.events")
        self.rows: list[tuple[int, str, int, int | None, int]] = []
        self.track = 0
        self.playhead: Callable[[], int] = lambda: 0
        self.table = QTableWidget(0, 4, self)
        self.table.setObjectName("score.events.table")
        self.table.setHorizontalHeaderLabels([tr("Time (s)"), tr("Type"), tr("Number"), tr("Value")])
        self.table.horizontalHeader().setSectionResizeMode(QHeaderView.ResizeMode.Stretch)
        self.table.verticalHeader().setVisible(False)
        self.table.setSelectionBehavior(QAbstractItemView.SelectionBehavior.SelectRows)
        self.table.setSelectionMode(QAbstractItemView.SelectionMode.SingleSelection)
        self.table.itemChanged.connect(self._changed)
        self.kind = QComboBox(self)
        self.kind.setObjectName("score.events.kind")
        for kind in ("cc", "bend", "pressure"):
            self.kind.addItem(tr(KINDS[kind][0]), kind)
        self.number = CalcSpinBox(self)
        self.number.setObjectName("score.events.number")
        self.number.setRange(0, 127)
        self.number.setValue(64)  # the sustain pedal
        self.number.setToolTip(tr("Controller number"))
        self.value = CalcSpinBox(self)
        self.value.setObjectName("score.events.value")
        self.value.setToolTip(tr("Value"))
        self.kind.currentIndexChanged.connect(lambda _i: self._range())
        self._range()
        self.add = QPushButton(tr("Add at Playhead"), self)
        self.add.setObjectName("score.events.add")
        self.add.clicked.connect(lambda _c: self._add())
        self.delete = QPushButton(tr("Delete Event"), self)
        self.delete.setObjectName("score.events.delete")
        self.delete.clicked.connect(lambda _c: self._delete())
        row = QHBoxLayout()
        for widget in (self.kind, self.number, self.value, self.add):
            row.addWidget(widget)
        row.addStretch(1)
        row.addWidget(self.delete)
        layout = QVBoxLayout(self)
        layout.addWidget(self.table, 1)
        layout.addLayout(row)

    def _range(self) -> None:
        kind = self.kind.currentData()
        _, low, high = KINDS[kind]
        self.value.setRange(low, high)
        self.number.setEnabled(kind == "cc")

    def set_score(self, score: dict[str, Any] | None, track: int) -> None:
        self.track = track
        self.rows = event_rows(score, track)
        self.table.blockSignals(True)
        self.table.setRowCount(len(self.rows))
        for r, (tick, kind, _index, number, value) in enumerate(self.rows):
            label = tr("Musical Note") if kind == "velocity" else tr(KINDS[kind][0])
            cells = (f"{tick / TICKS_PER_SECOND:.3f}", label, "" if number is None else str(number), str(value))
            for c, text in enumerate(cells):
                item = QTableWidgetItem(text)
                if c in (1, 2):
                    item.setFlags(item.flags() & ~Qt.ItemFlag.ItemIsEditable)
                self.table.setItem(r, c, item)
        self.table.blockSignals(False)
        self.add.setEnabled(bool(track_of(score, track)))
        self.delete.setEnabled(bool(self.rows))

    def _changed(self, item: QTableWidgetItem) -> None:
        tick, kind, index, _number, value = self.rows[item.row()]
        try:
            entered = float(item.text().replace(",", "."))
            if item.column() == 0:
                tick = max(0, round(entered * TICKS_PER_SECOND))
            else:
                _, low, high = KINDS[kind]
                value = max(low, min(high, int(entered)))
        except (ValueError, OverflowError):
            self.table.blockSignals(True)  # not a number: show what the score holds
            old = f"{tick / TICKS_PER_SECOND:.3f}" if item.column() == 0 else str(value)
            item.setText(old)
            self.table.blockSignals(False)
            return
        if kind == "velocity":
            key = "start" if item.column() == 0 else "velocity"
            self.command.emit("score.note.edit", {"track": self.track, "index": index, key: tick if key == "start" else value})
        else:
            self.command.emit("score.event.edit", {"track": self.track, "kind": kind, "index": index, "at": tick, "value": value})

    def _add(self) -> None:
        kind = self.kind.currentData()
        params = {"track": self.track, "kind": kind, "at": self.playhead(), "value": self.value.value()}
        if kind == "cc":
            params["controller"] = self.number.value()
        self.command.emit("score.event.add", params)

    def _delete(self) -> None:
        row = self.table.currentRow()
        if not 0 <= row < len(self.rows):
            return
        _tick, kind, index, _number, _value = self.rows[row]
        if kind == "velocity":
            self.command.emit("score.note.delete", {"track": self.track, "index": index})
        else:
            self.command.emit("score.event.delete", {"track": self.track, "kind": kind, "index": index})


class LaneView(_ScoreView):
    """Bars for one kind of value under the Piano Roll: a click sets the velocity of the nearest
    note, or puts a controller, pitch-bend or aftertouch event on the grid."""

    command = Signal(str, dict)

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(24, 0, parent)
        self.setObjectName("score.lane")
        self.kind = "velocity"
        self.controller = 64
        self.grid = 4
        self.setFixedHeight(80)

    def points(self) -> list[tuple[int, int]]:
        """(tick, value) of what the lane shows."""
        return [
            (tick, value)
            for tick, kind, _i, number, value in event_rows(self.score, self.track)
            if kind == self.kind and (kind != "cc" or number == self.controller) and (kind != "pressure" or number is None)
        ]

    def value_at(self, y: float) -> int:
        _, low, high = KINDS[self.kind]
        share = 1.0 - min(max(y / max(self.height() - 1, 1), 0.0), 1.0)
        return round(low + share * (high - low))

    def y_of(self, value: int) -> float:
        _, low, high = KINDS[self.kind]
        return (self.height() - 1) * (1.0 - (value - low) / (high - low))

    def mousePressEvent(self, e: QMouseEvent) -> None:
        if e.button() != Qt.MouseButton.LeftButton or not track_of(self.score, self.track):
            return
        quarter = self.quarter_at(e.position().x())
        value = self.value_at(e.position().y())
        if self.kind == "velocity":
            notes = self.notes()
            if notes:
                index = min(range(len(notes)), key=lambda i: abs(quarters(self.segments, int(notes[i]["start"])) - quarter))
                self.command.emit("score.note.edit", {"track": self.track, "index": index, "velocity": value})
            return
        step = 4 / self.grid
        params = {"track": self.track, "kind": self.kind, "at": ticks(self.segments, (quarter // step) * step), "value": value}
        if self.kind == "cc":
            params["controller"] = self.controller
        self.command.emit("score.event.add", params)

    def paintEvent(self, e: QPaintEvent) -> None:
        p = QPainter(self)
        area = QRectF(e.rect())
        palette = self.palette()
        p.fillRect(area, palette.base())
        zero = self.y_of(max(KINDS[self.kind][1], 0))
        p.setPen(QPen(palette.mid().color(), 1))
        p.drawLine(QPointF(area.left(), zero), QPointF(area.right(), zero))
        p.setPen(QPen(palette.link().color(), 3))
        for tick, value in self.points():
            x = self.x_of(quarters(self.segments, tick)) + 2
            if area.left() - 3 <= x <= area.right() + 3:
                p.drawLine(QPointF(x, zero), QPointF(x, self.y_of(value)))
        p.end()
