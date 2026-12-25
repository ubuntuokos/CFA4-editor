"""Safe action and safe title areas of SMPTE ST 2046-1:2009 (clause 5), without any Qt.

The standard gives both areas as a percentage of the full image, concentric with it: the Safe Action
Area is 93 % of the width and height, the Safe Title Area 90 %. The project setting "Action and Title
Safe Areas" stores the *margins* instead (percent of the width / height left uncovered in total), so
the ST 2046-1 values are 7 % and 10 %. The older SMPTE RP 218 areas (90 % and 80 %, margins 10 % and
20 %) are what the Safe Margins overlay of the monitors draws.
"""

from __future__ import annotations

# the areas as fractions of the picture (width, height alike)
ST2046_ACTION_AREA = 0.93
ST2046_TITLE_AREA = 0.90
# the same as project-setting margins in percent: (horizontal, vertical)
ST2046_ACTION_SAFE: tuple[float, float] = (7.0, 7.0)
ST2046_TITLE_SAFE: tuple[float, float] = (10.0, 10.0)


def is_st2046(title: tuple[float, float], action: tuple[float, float]) -> bool:
    """Whether the project's title and action safe margins are the ST 2046-1 ones."""
    return _close(title, ST2046_TITLE_SAFE) and _close(action, ST2046_ACTION_SAFE)


def _close(a: tuple[float, float], b: tuple[float, float]) -> bool:
    return abs(a[0] - b[0]) < 1e-6 and abs(a[1] - b[1]) < 1e-6


def area_rect(w: float, h: float, fraction: float) -> tuple[float, float, float, float]:
    """The concentric area (x0, y0, x1, y1) covering ``fraction`` of a ``w`` × ``h`` picture."""
    dx, dy = w * (1.0 - fraction) / 2.0, h * (1.0 - fraction) / 2.0
    return (dx, dy, w - dx, h - dy)
