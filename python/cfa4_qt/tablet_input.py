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
