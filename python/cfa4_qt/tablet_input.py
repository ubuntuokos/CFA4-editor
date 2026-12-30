"""Pen input samples for the editor (CFA4-DIGITAL-DRAWING-001 D3, sections 5.1 and 5.4).

Pure logic, no widgets: it turns the numbers of a Qt tablet event (or a mouse fallback) into a validated
:class:`TabletSample`, and collects a stroke with a bounded point count. Every number is hostile input
(R2.4): NaN/inf positions are rejected, the pressure is clamped to 0..1, and a capability the device does
not report stays ``None`` (not 0, not 1). A mouse sample never carries a measured pressure.
"""

from __future__ import annotations

import math
from collections.abc import Iterable
from dataclasses import dataclass, field
from typing import Any, Literal

MAX_POINTS_PER_STROKE = 20_000  # plan 14.2 proposal, approved 2026-12-23
MAX_ABS_COORD = 1.0e7  # far outside any screen or image; larger values are corrupt input

Source = Literal["tablet", "mouse"]


@dataclass(frozen=True)
class TabletSample:
    """One pen (or mouse) point. ``None`` means "not reported", never a made-up value."""

    x: float
    y: float
    pressure: float | None
    tilt_x: float | None
    tilt_y: float | None
    rotation: float | None
    eraser: bool
    source: Source
    t_ms: int


def _finite(v: Any) -> float | None:
    try:
        f = float(v)
    except (TypeError, ValueError, OverflowError):
        return None
    return f if math.isfinite(f) else None


def _opt(v: Any, has: bool, lo: float, hi: float) -> float | None:
    """A capability value: ``None`` if the device lacks it or the value is not a finite number."""
    if not has:
        return None
    f = _finite(v)
    return None if f is None else min(max(f, lo), hi)


def sample_from_tablet(
    x: Any,
    y: Any,
    pressure: Any,
    tilt_x: Any = 0.0,
    tilt_y: Any = 0.0,
    rotation: Any = 0.0,
    *,
    caps: Iterable[str] = ("pressure",),
    eraser: bool = False,
    t_ms: Any = 0,
) -> TabletSample | None:
    """A validated tablet sample, or ``None`` when the position is not a usable finite number.

    ``caps`` names what the device reports: ``pressure``, ``tilt``, ``rotation``. A missing capability
    gives ``None`` for that field (plan 5.1).
    """
    fx, fy = _finite(x), _finite(y)
    if fx is None or fy is None or abs(fx) > MAX_ABS_COORD or abs(fy) > MAX_ABS_COORD:
        return None
    have = set(caps)
    t = _finite(t_ms)
    return TabletSample(
        fx, fy,
        _opt(pressure, "pressure" in have, 0.0, 1.0),
        _opt(tilt_x, "tilt" in have, -90.0, 90.0),
        _opt(tilt_y, "tilt" in have, -90.0, 90.0),
        _opt(rotation, "rotation" in have, 0.0, 360.0),
        bool(eraser), "tablet", int(t) if t is not None and 0 <= t < 2**53 else 0,
    )


def sample_from_mouse(x: Any, y: Any, t_ms: Any = 0) -> TabletSample | None:
    """The mouse fallback: positions only; a mouse never provides a measured pressure (plan 5.1)."""
    s = sample_from_tablet(x, y, 0.0, caps=(), t_ms=t_ms)
    if s is None:
        return None
    return TabletSample(s.x, s.y, None, None, None, None, False, "mouse", s.t_ms)


def is_synthetic_mouse(source: Any) -> bool:
    """True for a mouse event Qt or the system made from a pen or touch event.

    ``source`` is ``QMouseEvent.source()``; its enum names start with ``MouseEventSynthesized``. A drawing
    surface that already handled the tablet event ignores these, so a stroke is not drawn twice (plan 5.1).
    """
    name = getattr(source, "name", None)
    if isinstance(name, str):
        return name.startswith("MouseEventSynthesized")
    return False


@dataclass
class Stroke:
    """The points of one stroke, bounded by :data:`MAX_POINTS_PER_STROKE` (the original points are kept)."""

    limit: int = MAX_POINTS_PER_STROKE
    points: list[TabletSample] = field(default_factory=list)
    truncated: bool = False

    def add(self, sample: TabletSample | None) -> bool:
        """Add a point; ``False`` if it was dropped (invalid, or the stroke is full)."""
        if sample is None:
            return False
        if len(self.points) >= max(self.limit, 0):
            self.truncated = True
            return False
        self.points.append(sample)
        return True

    @property
    def measured_pressure(self) -> bool:
        """True only if at least one point came from a pen that reported pressure."""
        return any(p.source == "tablet" and p.pressure is not None for p in self.points)


MAX_STROKES_PER_LAYER = 5_000  # plan 14.2 proposal, approved 2026-12-23

_CAP_NAMES = (("Pressure", "pressure"), ("XTilt", "tilt"), ("Rotation", "rotation"))


def device_caps(device: Any) -> tuple[str, ...]:
    """The capabilities (``pressure``, ``tilt``, ``rotation``) a ``QPointingDevice`` reports.

    Unknown or failing devices report nothing, so no value is invented (plan 5.1).
    """
    try:
        caps = device.capabilities()
    except Exception:  # a foreign object must never crash the GUI (R2.1)
        return ()
    found: list[str] = []
    for member_name, key in _CAP_NAMES:
        member = getattr(type(caps), member_name, None)
        try:
            if member is not None and member in caps:
                found.append(key)
        except TypeError:
            continue
    return tuple(found)


def sample_from_qt_tablet_event(event: Any, scale: tuple[float, float] = (1.0, 1.0)) -> TabletSample | None:
    """A validated sample from a ``QTabletEvent`` (duck-typed: position, pressure, tilt, rotation).

    ``scale`` is the widget-to-image factor; the position is converted by the caller's mapping when it is
    richer than a scale (plan 5.1: coordinates are in the media image space).
    """
    try:
        pos = event.position()
        sx, sy = scale
        eraser = getattr(getattr(event, "pointerType", lambda: None)(), "name", "") == "Eraser"
        return sample_from_tablet(
            pos.x() * sx,
            pos.y() * sy,
            event.pressure(),
            event.xTilt(),
            event.yTilt(),
            event.rotation(),
            caps=device_caps(event.pointingDevice()),
            eraser=eraser,
            t_ms=event.timestamp(),
        )
    except Exception:  # hostile or incomplete event object: drop the sample, keep running (R2.1, R2.4)
        return None


@dataclass
class LayerStrokes:
    """The strokes of one layer, at most :data:`MAX_STROKES_PER_LAYER` (the finished ones are kept)."""

    limit: int = MAX_STROKES_PER_LAYER
    strokes: list[Stroke] = field(default_factory=list)
    rejected: int = 0

    def finish(self, stroke: Stroke) -> bool:
        """Keep a finished, non-empty stroke; ``False`` if it was empty or the layer is full."""
        if not stroke.points:
            return False
        if len(self.strokes) >= max(self.limit, 0):
            self.rejected += 1
            return False
        self.strokes.append(stroke)
        return True


class PenTracker:
    """Press/move/release logic for one drawing surface: tablet first, mouse as fallback.

    * A tablet stroke ignores every mouse event until it ends, and a synthesized mouse event (made by Qt or
      the system from a pen or touch event) is always ignored: no double stroke (plan 5.1).
    * A real mouse draws without measured pressure.
    * ``release`` returns the finished stroke; the caller sends it to the engine as one command.
    """

    def __init__(self, limit: int = MAX_POINTS_PER_STROKE) -> None:
        self._limit = limit
        self._stroke: Stroke | None = None
        self._source: Source | None = None

    @property
    def active(self) -> bool:
        return self._stroke is not None

    def points(self) -> list[TabletSample]:
        """The points of the stroke being drawn (empty between strokes), for a preview."""
        return self._stroke.points if self._stroke is not None else []

    def _accepts(self, source: Source, synthetic: bool) -> bool:
        if source == "mouse" and synthetic:
            return False
        return self._source in (None, source)

    def press(self, sample: TabletSample | None, synthetic: bool = False) -> bool:
        if sample is None or self._stroke is not None or not self._accepts(sample.source, synthetic):
            return False
        self._stroke = Stroke(limit=self._limit)
        self._source = sample.source
        self._stroke.add(sample)
        return True

    def move(self, sample: TabletSample | None, synthetic: bool = False) -> bool:
        if sample is None or self._stroke is None or not self._accepts(sample.source, synthetic):
            return False
        return self._stroke.add(sample)

    def release(self, sample: TabletSample | None = None, synthetic: bool = False) -> Stroke | None:
        if self._stroke is None or (sample is not None and not self._accepts(sample.source, synthetic)):
            return None
        if sample is not None:
            self._stroke.add(sample)
        done, self._stroke, self._source = self._stroke, None, None
        return done if done.points else None

    def cancel(self) -> None:
        self._stroke = None
        self._source = None
