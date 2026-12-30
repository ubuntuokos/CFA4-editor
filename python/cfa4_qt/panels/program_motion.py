"""The Program monitor's motion path and Corner Pin handles, as the upstream editor's.

Both are drawn from the engine's ``program.overlay`` query:

* Motion path: a selected clip with two or more Motion > Position keyframes shows the route through
  them: a square per keyframe, an arrow on each leg for the direction of travel, a dot for the
  playhead. A Hold leg is a faint line without an arrow (the value jumps). Display only.
* Corner Pin (selected in Effect Controls): a handle on each corner; drag one to move it, or drag
  inside the outline to move all four. One drag is one undo step (``effects.setParam`` with a
  ``merge`` key).

Automation: ``overlay.hit(name)`` locates ``cornerPin.box|handle.<n>`` (0-3: Upper Left, Upper
Right, Lower Right, Lower Left) and ``motionPath.<clip>.keyframe.<n>``.
"""

from __future__ import annotations

import math
from collections.abc import Callable
from typing import Any

from PySide6.QtCore import QPointF, QRectF, Qt
from PySide6.QtGui import QColor, QPainter, QPen, QPolygonF

from .. import theme
from ..design import content_panels as CP

CORNERS = ("upper_left", "upper_right", "lower_right", "lower_left")
MERGE = "programCornerPin"
GRAB = 8.0
HANDLE = 5.0
REACH_INSET = 17.0
# a leg shorter than this on screen has no room for an arrow
MIN_ARROW_LEG = 24.0
MAX_VALUE = 100_000.0


def travel_dir(a: QPointF, b: QPointF, reverse: bool) -> QPointF | None:
    """Unit direction of travel along the leg ``a``-``b``; a reversed clip travels ``b``-``a``."""
    d = a - b if reverse else b - a
    n = math.hypot(d.x(), d.y())
    return QPointF(d.x() / n, d.y() / n) if math.isfinite(n) and n >= MIN_ARROW_LEG else None


def moved_corners(start: list[QPointF], n: int | None, off: QPointF) -> list[tuple[str, list[float]]]:
    """The parameters a drag sets: corner ``n`` (all four for None) moved by ``off`` (clip pixels)."""
    changes = []
    for k, (name, p) in enumerate(zip(CORNERS, start, strict=False)):
        v = p + off
        if (n is None or n == k) and math.isfinite(v.x()) and math.isfinite(v.y()):
            changes.append((name, [max(-MAX_VALUE, min(MAX_VALUE, v.x())), max(-MAX_VALUE, min(MAX_VALUE, v.y()))]))
    return changes


def pin_geometry(overlay: Any) -> dict[str, Any] | None:
    """Corner Pin's corners on the view: where they are, and where their handles stay in reach."""
    from .program_overlay import points  # program_overlay imports this module

    c = (overlay.data or {}).get("cornerPin")
    if not isinstance(c, dict) or not overlay.enabled or overlay.pen is not None:
        return None
    to_screen = overlay.to_view(c.get("toFrame"))
    clip = points(c.get("points"))
    if to_screen is None or len(clip) != 4:
        return None
    at = [to_screen.map(p) for p in clip]
    reach = QRectF(overlay.view.rect()).adjusted(REACH_INSET, REACH_INSET, -REACH_INSET, -REACH_INSET)
    handles = at
    if reach.width() > 0 and reach.height() > 0:
        handles = [QPointF(min(max(p.x(), reach.left()), reach.right()), min(max(p.y(), reach.top()), reach.bottom()))
                   for p in at]
    return {"c": c, "toScreen": to_screen, "clip": clip, "at": at, "handles": handles}


def pin_grab(g: dict[str, Any], p: QPointF) -> int | str | None:
    """The corner (0-3) under ``p``, ``"all"`` inside the outline, or None."""
    for n, h in enumerate(g["handles"]):
        if abs(h.x() - p.x()) <= GRAB and abs(h.y() - p.y()) <= GRAB:
            return n
    return "all" if QPolygonF(g["at"]).containsPoint(p, Qt.FillRule.WindingFill) else None


def pin_move(d: dict[str, Any], cur: QPointF, send: Callable[[str, dict[str, Any]], None]) -> None:
    from .program_overlay import unscale

    off = unscale(d["toScreen"], cur - d["press"])
    for name, value in moved_corners(d["clip"], d["n"], off):
        if d["sent"].get(name) == value:
            continue
        d["sent"][name] = value
        send("effects.setParam", {"clip": d["target"].get("clip"), "effect": d["target"].get("effect"), "param": name,
                                  "value": value, "merge": MERGE, "begin": d["begin"]})
        d["begin"] = False


def paths(overlay: Any) -> list[dict[str, Any]]:
    """The motion paths on the view."""
    from .program_overlay import point

    data = overlay.data or {}
    frame = overlay.frame_to_view()
    if frame is None or overlay.pen is not None or not overlay.enabled:
        return []
    out = []
    for path in data.get("motionPaths") or []:
        if not isinstance(path, dict):
            continue
        keys = []
        for k in path.get("keys") or []:
            p = point(k.get("at")) if isinstance(k, dict) else None
            if p is not None:
                keys.append((frame.map(p), k.get("hold") is True))
        now = point(path.get("now"))
        out.append({"clip": path.get("clip"), "keys": keys, "reverse": path.get("reverse") is True,
                    "now": None if now is None else frame.map(now)})
    return out


def paint(overlay: Any, p: QPainter) -> None:
    accent = theme.current().c("accent")
    faint = QColor(accent)
    faint.setAlphaF(0.35)
    white = QColor(CP.WHITE)
    for path in paths(overlay):
        keys = path["keys"]
        for (a, hold), (b, _) in zip(keys, keys[1:], strict=False):
            p.setPen(QPen(faint if hold else accent, 1.5, Qt.PenStyle.DotLine))
            p.drawLine(a, b)
            d = None if hold else travel_dir(a, b, path["reverse"])
            if d is None:
                continue
            m, side = (a + b) / 2, QPointF(-d.y(), d.x()) * 4.0
            p.setPen(QPen(accent, 1.5))
            p.drawLine(m - d * 6.0 + side, m + d * 3.0)
            p.drawLine(m - d * 6.0 - side, m + d * 3.0)
        p.setPen(QPen(accent, 1.5))
        p.setBrush(white)
        for at, _ in keys:
            p.drawRect(QRectF(at.x() - 3.0, at.y() - 3.0, 6.0, 6.0))
        if path["now"] is not None:
            p.setPen(QPen(white, 1))
            p.setBrush(accent)
            p.drawEllipse(path["now"], 3.5, 3.5)
        p.setBrush(Qt.BrushStyle.NoBrush)
    g = pin_geometry(overlay)
    if g is None:
        return
    p.setPen(QPen(accent, 1))
    p.setBrush(Qt.BrushStyle.NoBrush)
    p.drawPolygon(QPolygonF(g["at"]))
    p.setBrush(white)
    for h in g["handles"]:
        p.drawRect(QRectF(h.x() - HANDLE / 2, h.y() - HANDLE / 2, HANDLE, HANDLE))
    p.setBrush(Qt.BrushStyle.NoBrush)
