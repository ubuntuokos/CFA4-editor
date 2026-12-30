"""The visible part of a time or value axis (CFA4-BUI-ADAPTATION-001 G1): zoom about a point,
pan, fit. View settings only; the project knows nothing about them."""

from __future__ import annotations

from dataclasses import dataclass

MIN_SPAN = 1.0 / 512  # the closest zoom: 1/512 of the whole axis
WHEEL_NOTCH = 120
ZOOM_PER_NOTCH = 1.25


def zoom_factor(delta: float) -> float:
    """The new span as a factor of the old one for a wheel ``delta`` (up zooms in)."""
    return float(ZOOM_PER_NOTCH ** (-max(-8.0, min(8.0, delta / WHEEL_NOTCH))))


@dataclass
class TimeView:
    """The shown window [lo, hi] of an axis that is 0..1 as a whole."""

    lo: float = 0.0
    hi: float = 1.0

    @property
    def span(self) -> float:
        return self.hi - self.lo

    @property
    def fitted(self) -> bool:
        return self.lo <= 0.0 and self.hi >= 1.0

    def shown(self, fraction: float) -> float:
        """Where ``fraction`` of the whole is, as a fraction of the window."""
        return (fraction - self.lo) / self.span

    def whole(self, shown: float) -> float:
        return self.lo + shown * self.span

    def _place(self, lo: float, span: float) -> None:
        span = max(MIN_SPAN, min(1.0, span))
        lo = max(0.0, min(1.0 - span, lo))
        self.lo, self.hi = lo, lo + span

    def zoom(self, at: float, factor: float) -> None:
        """``factor`` times the span, keeping the point shown at ``at`` (0..1) where it is."""
        fixed = self.whole(at)
        span = max(MIN_SPAN, min(1.0, self.span * factor))
        self._place(fixed - at * span, span)

    def pan(self, shown: float) -> None:
        """Move by ``shown`` window widths."""
        self._place(self.lo + shown * self.span, self.span)

    def fit(self) -> None:
        self.lo, self.hi = 0.0, 1.0


def zoom_range(rng: tuple[float, float], at: float, factor: float) -> tuple[float, float]:
    """A value range zoomed about ``at`` (0 = bottom, 1 = top), kept finite and non-empty."""
    lo, hi = rng
    fixed = lo + at * (hi - lo)
    span = max(1e-6, min(1e12, (hi - lo) * factor))
    return fixed - at * span, fixed + (1.0 - at) * span
