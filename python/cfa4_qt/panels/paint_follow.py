"""Following a tracked surface with Paint strokes (CFA4-IMAGE-INTELLIGENCE-001 K3), under the
Paint effect's stroke list.

"Track and Follow" follows the surface around the selected stroke with the existing plane tracker
(``tracking.plane``, forward and backward from the playhead) and hands the result to
``paint.follow``. The frames the track does not cover are named (there the stroke is hidden), and
the position can be corrected by hand at the current frame (``paint.setTrackKey``).

Automation: ``effectControls.<i>.paint.<track|unfollow|offset_x|offset_y|move|follow_status>``.
"""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from PySide6.QtCore import QTimer
from PySide6.QtWidgets import QHBoxLayout, QLabel, QPushButton, QVBoxLayout, QWidget

from ..design import scale
from ..i18n import fmt, tr
from ..interaction.spin import CalcDoubleSpinBox

# the surface tracked around a stroke: at least this far beyond it, source pixels
MIN_MARGIN = 40.0
MAX_GAPS_SHOWN = 4


def tracked_corners(bounds: Any, size: float) -> list[list[float]] | None:
    """The corners of the area to track for a stroke with ``bounds`` [x0, y0, x1, y1] and brush
    ``size``: the stroke with a margin of surface around it, so there is detail to hold on to."""
    if not (isinstance(bounds, list) and len(bounds) == 4 and all(isinstance(v, (int, float)) for v in bounds)):
        return None
    x0, y0, x1, y1 = (float(v) for v in bounds)
    m = max(MIN_MARGIN, 1.5 * size)
    return [[x0 - m, y0 - m], [x1 + m, y0 - m], [x1 + m, y1 + m], [x0 - m, y1 + m]]


def gap_text(missing: Any) -> str:
    """``paint.list``'s untracked frame spans as "3–7, 12"; anything malformed is left out."""
    spans = []
    for g in missing if isinstance(missing, list) else []:
        if isinstance(g, list) and len(g) == 2 and all(isinstance(v, int) for v in g):
            spans.append(str(g[0]) if g[0] == g[1] else f"{g[0]}–{g[1]}")
    more = ", …" if len(spans) > MAX_GAPS_SHOWN else ""
    return ", ".join(spans[:MAX_GAPS_SHOWN]) + more


class PaintFollow(QWidget):
    """``engine()`` gives the running engine (or None), ``send`` runs a command through the panel,
    ``selected()`` the stroke of ``paint.list`` picked in the list."""

    def __init__(self, parent: QWidget, clip: int, effect: int, name: str, engine: Callable[[], Any],
                 send: Callable[[str, dict[str, Any]], None], selected: Callable[[], dict[str, Any] | None]) -> None:
        super().__init__(parent)
        self.clip, self.effect = clip, effect
        self.engine, self.send, self.selected = engine, send, selected
        self.tracks: dict[int, dict[str, Any]] = {}
        self.job: int | None = None
        self.jobs: list[int] = []
        self.left: list[str] = []  # directions still to track
        self.pending: tuple[int, list[list[float]]] | None = None  # stroke id, corners
        v = QVBoxLayout(self)
        v.setContentsMargins(0, 0, 0, 0)
        v.setSpacing(scale.px(3))
        row = QHBoxLayout()
        self.track = QPushButton(tr("Track and Follow"), self)
        self.track.setObjectName(f"{name}.paint.track")
        self.track.clicked.connect(self.start)
        self.unfollow = QPushButton(tr("Stop Following"), self)
        self.unfollow.setObjectName(f"{name}.paint.unfollow")
        self.unfollow.clicked.connect(self._unfollow)
        row.addWidget(self.track)
        row.addWidget(self.unfollow)
        v.addLayout(row)
        correct = QHBoxLayout()
        self.offsets: list[CalcDoubleSpinBox] = []
        for field, label in (("offset_x", "X"), ("offset_y", "Y")):
            box = CalcDoubleSpinBox(self)
            box.setObjectName(f"{name}.paint.{field}")
            box.setRange(-10_000.0, 10_000.0)
            box.setDecimals(1)
            box.setPrefix(f"{label} ")
            correct.addWidget(box)
            self.offsets.append(box)
        self.move_button = QPushButton(tr("Move Track at This Frame"), self)
        self.move_button.setObjectName(f"{name}.paint.move")
        self.move_button.clicked.connect(self._move)
        correct.addWidget(self.move_button)
        v.addLayout(correct)
        self.status = QLabel(self)
        self.status.setObjectName(f"{name}.paint.follow_status")
        self.status.setWordWrap(True)
        v.addWidget(self.status)
        self.timer = QTimer(self, interval=300)
        self.timer.timeout.connect(self.poll)
        self.refresh()

    def _target(self) -> dict[str, Any]:
        return {"clip": self.clip, "effect": self.effect}

    def set_tracks(self, tracks: Any) -> None:
        """``paint.list``'s ``tracks``."""
        self.tracks = {t["id"]: t for t in tracks if isinstance(t, dict) and isinstance(t.get("id"), int)} \
            if isinstance(tracks, list) else {}
        self.refresh()

    def refresh(self) -> None:
        """Match the buttons and the note to the selected stroke."""
        stroke = self.selected()
        track = stroke.get("follow") if stroke else None
        running = self.pending is not None
        self.track.setEnabled(stroke is not None and not running)
        self.unfollow.setEnabled(track is not None and not running)
        self.move_button.setEnabled(track is not None and not running)
        if running:
            return
        missing = gap_text(self.tracks[track].get("missing")) if track in self.tracks else ""
        self.status.setText(
            fmt("Not tracked on frames {frames}: the stroke is hidden there.", frames=missing) if missing else "")

    def start(self) -> None:
        stroke = self.selected()
        engine = self.engine()
        if stroke is None or engine is None or not getattr(engine, "running", False):
            return
        brush = stroke.get("brush")
        size = float(brush.get("size", 0.0)) if isinstance(brush, dict) else 0.0
        corners = tracked_corners(stroke.get("bounds"), size)
        if corners is None:
            return
        self.pending = (int(stroke["id"]), corners)
        self.jobs, self.left = [], ["forward", "backward"]
        self.error = ""
        self.refresh()
        self._next()

    def _next(self) -> None:
        engine = self.engine()
        if engine is None or self.pending is None:
            self._stop("")
            return
        if not self.left:
            self._follow()
            return
        direction = self.left.pop(0)
        engine.execute("tracking.plane", {"clip": self.clip, "corners": self.pending[1], "direction": direction},
                       on_reply=self._started, on_error=self._skipped)

    def _started(self, reply: Any, _blob: Any = None) -> None:
        job = reply.get("job") if isinstance(reply, dict) else None
        if not isinstance(job, int) or job < 0:
            self._skipped("")
            return
        self.job = job
        self.timer.start()

    def _skipped(self, message: Any = "") -> None:
        # e.g. already at the clip's first frame: the other direction may still work
        self.error = str(message)
        self._next()

    def poll(self) -> None:
        engine = self.engine()
        if engine is None or self.job is None:
            self._stop("")
            return
        engine.execute("jobs.list", {}, on_reply=self.polled, on_error=self._stop)

    def polled(self, reply: Any, _blob: Any = None) -> None:
        job = next((j for j in reply if isinstance(j, dict) and j.get("id") == self.job), None) \
            if isinstance(reply, list) else None
        if job is None:
            self._stop("")
            return
        if not job.get("finished"):
            self.status.setText(fmt("Tracking {done}/{total}", done=job.get("done", 0), total=job.get("total", 0)))
            return
        # a lost plane still has the frames before the loss
        result = job.get("result")
        if isinstance(result, dict) and result.get("error"):
            self.error = str(result["error"])
        self.timer.stop()
        self.jobs.append(int(job["id"]))
        self.job = None
        self._next()

    def _follow(self) -> None:
        pending, self.pending = self.pending, None
        if pending is None or not self.jobs:
            self._stop(self.error)
            return
        self.send("paint.follow", {**self._target(), "ids": [pending[0]], "plane": self.jobs})
        self.refresh()

    def _stop(self, message: Any = "") -> None:
        self.timer.stop()
        self.job, self.pending = None, None
        self.refresh()
        self.status.setText(str(message))

    def _unfollow(self) -> None:
        stroke = self.selected()
        if stroke is not None:
            self.send("paint.unfollow", {**self._target(), "ids": [stroke["id"]]})

    def _move(self) -> None:
        stroke = self.selected()
        if stroke is None or stroke.get("follow") is None:
            return
        offset = [box.value() for box in self.offsets]
        if any(offset):
            self.send("paint.setTrackKey", {**self._target(), "track": stroke["follow"], "offset": offset})
            for box in self.offsets:
                box.setValue(0.0)
