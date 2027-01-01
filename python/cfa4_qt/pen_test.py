"""Live pen test of Settings ▸ Hardware & Devices ▸ Drawing Tablets ▸ Diagnostics
(CFA4-DIGITAL-DRAWING-001 D2, plan 6.1).

:class:`PenTestState` is pure logic: it follows the pen events, keeps a bounded, timestamped list of state
changes, the strongest pressure seen and whether pressure or tilt were *measured* (a mouse never measures
pressure), and writes a copyable report. The report holds no personal identifier: no serial number, user,
host or seat name, only counts, measured facts and the USB vendor:product ids and kernel driver the caller
passes in. :class:`PenTestWidget` is the box the user draws in; it shows the pressure, the line the pen drew
and the state log.
"""

from __future__ import annotations

from PySide6.QtCore import QEvent, QPointF, Qt
from PySide6.QtGui import QMouseEvent, QPainter, QPaintEvent, QPen, QTabletEvent
from PySide6.QtWidgets import QProgressBar, QPushButton, QVBoxLayout, QWidget

from .i18n import tr
from .tablet_input import PenTracker, TabletSample, is_synthetic_mouse, sample_from_mouse, sample_from_qt_tablet_event

MAX_LOG = 50
MAX_DRAWN_POINTS = 4000


class PenTestState:
    def __init__(self) -> None:
        self.tracker = PenTracker()
        self.log: list[str] = []
        self.first_ms: int | None = None
        self.tablet_points = 0
        self.mouse_points = 0
        self.max_pressure: float | None = None
        self.tilt_seen = False
        self.strokes = 0
        self.dropped = 0
        self.points: list[tuple[float, float]] = []
        self.pressure: float | None = None

    def _note(self, t_ms: int, text: str) -> None:
        if self.first_ms is None:
            self.first_ms = t_ms
        self.log.append(f"+{max(t_ms - self.first_ms, 0)} ms {text}")
        del self.log[:-MAX_LOG]

    def _count(self, s: TabletSample) -> None:
        if s.source == "tablet":
            self.tablet_points += 1
        else:
            self.mouse_points += 1
        self.pressure = s.pressure
        if s.pressure is not None and (self.max_pressure is None or s.pressure > self.max_pressure):
            self.max_pressure = s.pressure
        if s.tilt_x is not None or s.tilt_y is not None:
            self.tilt_seen = True
        if len(self.points) < MAX_DRAWN_POINTS:
            self.points.append((s.x, s.y))

    def proximity(self, entering: bool, t_ms: int) -> None:
        self._note(t_ms, "pen near" if entering else "pen away")
        if not entering:
            self.pressure = None

    def press(self, s: TabletSample | None, synthetic: bool = False) -> bool:
        if s is None:
            self.dropped += 1
            return False
        if not self.tracker.press(s, synthetic):
            return False
        self.strokes += 1
        self.points.clear()
        self._count(s)
        self._note(s.t_ms, f"pressed ({s.source})")
        return True

    def move(self, s: TabletSample | None, synthetic: bool = False) -> bool:
        if s is None:
            self.dropped += 1
            return False
        ok = self.tracker.move(s, synthetic)
        if ok:
            self._count(s)
        return ok

    def release(self, s: TabletSample | None, t_ms: int, synthetic: bool = False) -> bool:
        stroke = self.tracker.release(s, synthetic)
        self.pressure = None
        if stroke is None:
            return False
        self._note(t_ms, f"released ({len(stroke.points)} points{', truncated' if stroke.truncated else ''})")
        return True

    def report(self, devices: list[str]) -> str:
        """The copyable report: English, no personal identifiers. ``devices`` are lines like ``056a:0374 wacom``."""
        measured = "measured" if self.max_pressure is not None else "not measured"
        lines = [
            "CFA4 pen test report",
            f"Devices: {', '.join(devices) if devices else 'none listed'}",
            f"Strokes: {self.strokes}; tablet points: {self.tablet_points}; mouse points: {self.mouse_points}; dropped: {self.dropped}",
            f"Pressure: {measured}" + (f", max {self.max_pressure:.2f}" if self.max_pressure is not None else ""),
            f"Tilt: {'reported' if self.tilt_seen else 'not reported'}",
            "State changes:",
            *self.log,
        ]
        return "\n".join(lines)


class PenTestWidget(QWidget):
    """The test box: draw in it with the pen (or the mouse), read the pressure and the log."""

    def __init__(self, parent: QWidget | None, devices: list[str] | None = None) -> None:
        super().__init__(parent)
        self.state = PenTestState()
        self.devices = devices or []
        self.setObjectName("settings.tablets.pentest")
        self.setMinimumSize(280, 160)
        self.setMouseTracking(False)
        self.setAttribute(Qt.WidgetAttribute.WA_TabletTracking, True)
        col = QVBoxLayout(self)
        col.setContentsMargins(0, 0, 0, 0)
        self.hint = QPushButton(tr("Draw here with the pen to test it."), self)
        self.hint.setFlat(True)
        self.hint.setEnabled(False)
        self.bar = QProgressBar(self)
        self.bar.setObjectName("settings.tablets.pentest.pressure")
        self.bar.setRange(0, 100)
        self.bar.setFormat(tr("Pressure") + " %p%")
        self.copy = QPushButton(tr("Copy the report"), self)
        self.copy.setObjectName("settings.tablets.pentest.copy")
        self.copy.clicked.connect(self.copy_report)
        col.addWidget(self.hint)
        col.addStretch(1)
        col.addWidget(self.bar)
        col.addWidget(self.copy)

    def report(self) -> str:
        return self.state.report(self.devices)

    def copy_report(self) -> None:
        from PySide6.QtGui import QGuiApplication

        clip = QGuiApplication.clipboard()
        if clip is not None:
            clip.setText(self.report())

    def _refresh(self) -> None:
        p = self.state.pressure
        self.bar.setValue(0 if p is None else int(round(min(max(p, 0.0), 1.0) * 100)))
        self.update()

    def tabletEvent(self, event: QTabletEvent) -> None:  # noqa: N802 - Qt override
        kind = event.type()
        sample = sample_from_qt_tablet_event(event)
        t = int(event.timestamp()) if isinstance(event.timestamp(), int) else 0
        if kind == QEvent.Type.TabletEnterProximity:
            self.state.proximity(True, t)
        elif kind == QEvent.Type.TabletLeaveProximity:
            self.state.proximity(False, t)
        elif kind == QEvent.Type.TabletPress:
            self.state.press(sample)
        elif kind == QEvent.Type.TabletMove:
            self.state.move(sample)
        elif kind == QEvent.Type.TabletRelease:
            self.state.release(sample, t)
        event.accept()
        self._refresh()

    def _mouse(self, event: QMouseEvent, phase: str) -> None:
        p = event.position()
        s = sample_from_mouse(p.x(), p.y(), int(event.timestamp()))
        synthetic = is_synthetic_mouse(event.source())
        if phase == "press":
            self.state.press(s, synthetic)
        elif phase == "move":
            self.state.move(s, synthetic)
        else:
            self.state.release(s, int(event.timestamp()), synthetic)
        event.accept()
        self._refresh()

    def mousePressEvent(self, event: QMouseEvent) -> None:  # noqa: N802 - Qt override
        self._mouse(event, "press")

    def mouseMoveEvent(self, event: QMouseEvent) -> None:  # noqa: N802 - Qt override
        self._mouse(event, "move")

    def mouseReleaseEvent(self, event: QMouseEvent) -> None:  # noqa: N802 - Qt override
        self._mouse(event, "release")

    def paintEvent(self, event: QPaintEvent) -> None:  # noqa: N802 - Qt override
        super().paintEvent(event)
        pts: list[tuple[float, float]] = self.state.points
        if len(pts) < 2:
            return
        painter = QPainter(self)
        painter.setRenderHint(QPainter.RenderHint.Antialiasing)
        painter.setPen(QPen(self.palette().highlight().color(), 2))
        for (x0, y0), (x1, y1) in zip(pts, pts[1:], strict=False):
            painter.drawLine(QPointF(x0, y0), QPointF(x1, y1))
        painter.end()

