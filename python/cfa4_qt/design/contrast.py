# SPDX-License-Identifier: GPL-3.0-or-later
"""WCAG 2.x contrast of ``#rrggbb`` colours (CFA4-DESIGN-SYSTEM-001, DS4).

No Qt import: the contrast test, the accessible-contrast layer of the theme and tools read it without a display.
"""

from __future__ import annotations


def _channels(colour: str) -> tuple[float, float, float]:
    h = colour.strip().lstrip("#")
    if len(h) != 6:
        raise ValueError(f"not a #rrggbb colour: {colour!r}")
    return int(h[0:2], 16) / 255, int(h[2:4], 16) / 255, int(h[4:6], 16) / 255


def luminance(colour: str) -> float:
    """Relative luminance of a ``#rrggbb`` colour (WCAG 2.x)."""

    def lin(c: float) -> float:
        return c / 12.92 if c <= 0.03928 else ((c + 0.055) / 1.055) ** 2.4

    r, g, b = _channels(colour)
    return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)


def ratio(a: str, b: str) -> float:
    """Contrast ratio of two colours, 1.0 to 21.0."""
    hi, lo = sorted((luminance(a), luminance(b)), reverse=True)
    return (hi + 0.05) / (lo + 0.05)


def ensure_contrast(fg: str, bg: str, minimum: float = 4.5) -> str:
    """``fg`` itself when it reads on ``bg`` with ``minimum``; otherwise ``fg`` moved towards white (a dark ``bg``) or
    black (a light ``bg``) in 1/32 steps until it does (the hue is kept as far as the blend allows)."""
    if ratio(fg, bg) >= minimum:
        return fg
    r, g, b = (round(c * 255) for c in _channels(fg))
    target = 255 if luminance(bg) < 0.5 else 0
    for step in range(1, 33):
        t = step / 32
        out = "#{:02x}{:02x}{:02x}".format(*(round(c + (target - c) * t) for c in (r, g, b)))
        if ratio(out, bg) >= minimum:
            return out
    return "#ffffff" if target else "#000000"
