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


# SMPTE RP 2046-2:2009, Safe Areas for Protection of Alternate Aspect Ratios, 4.1 and Table 1 (DOI
# 10.5594/SMPTE.RP2046-2.2009; the text is in CFA4-private, not here, R4.6). For a 16:9 picture shown on 4:3
# displays as well ("16:9 with alternative 4:3 centre", AFD '1111'): the 4:3 centre cut is 3/4 of the picture
# width (RP 221), and the protected area is 90 % of its width and 90 % of its height. The letterbox case (4.2,
# AFD '1010') is the ST 2046-1 16:9 title area, which the ST 2046-1 overlay already draws. Not done: the 14:9
# AFD states (ITU-R BT.1379-2). The ``min`` guard for pictures that are not 16:9 is a CFA4 extension: the
# practice only covers 16:9 pictures. Coordinates are in display space (the picture rect of the monitor), so
# non-square-pixel formats (720 x 576) work out the same as in the table.
RP2046_2_AREA = 0.90
RP2046_2_ASPECT = 4.0 / 3.0


def centre_cut_rect(w: float, h: float, aspect: float = RP2046_2_ASPECT) -> tuple[float, float, float, float]:
    """The ``aspect`` (width / height) area (x0, y0, x1, y1) cut from the sides of a ``w`` × ``h`` picture."""
    cw = min(w, h * aspect)
    dx = (w - cw) / 2.0
    return (dx, 0.0, w - dx, h)


def protected_rects(w: float, h: float) -> list[tuple[float, float, float, float]]:
    """RP 2046-2 frames of a ``w`` × ``h`` picture: the 4:3 centre-cut area, and in it the 90 % x 90 % area."""
    x0, y0, x1, y1 = centre_cut_rect(w, h)
    ix0, iy0, ix1, iy1 = area_rect(x1 - x0, y1 - y0, RP2046_2_AREA)
    return [(x0, y0, x1, y1), (x0 + ix0, y0 + iy0, x0 + ix1, y0 + iy1)]


def is_st2046(title: tuple[float, float], action: tuple[float, float]) -> bool:
    """Whether the project's title and action safe margins are the ST 2046-1 ones."""
    return _close(title, ST2046_TITLE_SAFE) and _close(action, ST2046_ACTION_SAFE)


def _close(a: tuple[float, float], b: tuple[float, float]) -> bool:
    return abs(a[0] - b[0]) < 1e-6 and abs(a[1] - b[1]) < 1e-6


def area_rect(w: float, h: float, fraction: float) -> tuple[float, float, float, float]:
    """The concentric area (x0, y0, x1, y1) covering ``fraction`` of a ``w`` × ``h`` picture."""
    dx, dy = w * (1.0 - fraction) / 2.0, h * (1.0 - fraction) / 2.0
    return (dx, dy, w - dx, h - dy)
