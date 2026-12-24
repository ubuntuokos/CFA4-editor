# SPDX-License-Identifier: GPL-3.0-or-later
"""The interface size (CFA4-DESIGN-SYSTEM-001, DS6): one multiplier from ``appearance.uiFontSize`` that scales the
font sizes, spacings, radii and the control height of the Qt6 GUI.

The setting is whole points from 7 to 24; 13 is today's size and gives the multiplier 1.0, so nothing moves at
the default (the same range and default as ``crates/engine/src/settings.rs``). No Qt import: tests read it without a
display.
"""

from __future__ import annotations

from typing import Any, Final

MIN_PT: Final = 7
MAX_PT: Final = 24
BASE_PT: Final = 13
#: the smallest label, in pixels, at the default size; labels that the scale would make smaller than this
#: at 13 pt stay at it, and nothing goes below :data:`MIN_PT` at any size (D-DS6)
MIN_LABEL_PX: Final = 10

_pt: int = BASE_PT


def clamp(value: Any) -> int:
    """The size a stored value stands for: a whole number from 7 to 24, otherwise the default (a missing key
    of an old settings file, or a value of the wrong type, means 13)."""
    if isinstance(value, bool) or not isinstance(value, (int, float)) or value != int(value):
        return BASE_PT
    return max(MIN_PT, min(MAX_PT, int(value)))


def factor(pt: int | None = None) -> float:
    """The multiplier of a size: ``pt / 13`` (54 % at 7 pt, 185 % at 24 pt)."""
    return (_pt if pt is None else clamp(pt)) / BASE_PT


def set_size(value: Any) -> int:
    """Make ``value`` (``appearance.uiFontSize``) the interface size; returns the size in effect."""
    global _pt
    _pt = clamp(value)
    return _pt


def size() -> int:
    return _pt


def px(n: float, minimum: int = 1, pt: int | None = None) -> int:
    """``n`` logical pixels at the default size, scaled; never below ``minimum``. At 13 pt it is ``n`` itself."""
    return max(minimum, round(n * factor(pt)))


def font_px(n: float, pt: int | None = None) -> int:
    """A font size in pixels: a label smaller than :data:`MIN_LABEL_PX` at the default size is first raised to it
    (D-DS6), then the size is scaled; nothing goes below :data:`MIN_PT`."""
    return max(MIN_PT, round(max(n, MIN_LABEL_PX) * factor(pt)))
