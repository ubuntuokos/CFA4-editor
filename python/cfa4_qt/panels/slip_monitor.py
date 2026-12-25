"""The Slip Monitor: while the Slip tool drags a clip, the Program monitor shows four frames on a
black canvas the shape of the sequence frame: the slipped clip's new first and last frames large,
side by side, with their source timecodes, and the previous clip's last frame and the next clip's
first frame half that size above their outer corners. Below are the slip offset as a signed
timecode and in frames.

Everything comes from the engine's ``timeline.slipPreview``, which applies the same clamp as
``timeline.slip`` on release, so what is shown is what is committed; the project is not touched
while dragging. One preview and one frame per picture are asked for at a time, and only the newest
position is kept, so a fast drag never queues up stale decodes.

Automation id: ``slipMonitor``; its pictures and texts are in ``shown`` under the ids
``slipMonitor.previous``, ``.in``, ``.out``, ``.next``, ``.offsetTimecode`` and ``.offset``.
"""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import QPointF, QRectF, Qt
from PySide6.QtGui import QColor, QFont, QImage, QPainter, QPaintEvent, QPen
from PySide6.QtWidgets import QWidget

from .. import theme
from ..design import scale
from ..engine import EngineClient
from ..i18n import fmt, tr
from ..timecode import drop_frame, format_timecode, frame_ticks
from .trim_monitor import shift_text

SIDES = ("previous", "in", "out", "next")
SMALL = 0.5  # the neighbours' size relative to the slipped clip's two pictures
BAR = 46  # the offset texts under the canvas, unscaled pixels


def slots(area: QRectF, aspect: float) -> list[QRectF]:
    """``[previous, in, out, next]``: In and Out across the canvas, the neighbours at half size
    above their outer corners, the group centred in ``area``."""
    big_w = area.width() / 2.0
    if big_w / aspect * (1.0 + SMALL) > area.height():
        big_w = area.height() / (1.0 + SMALL) * aspect
    big_h = big_w / aspect
    small_w, small_h = big_w * SMALL, big_h * SMALL
    left = area.center().x() - big_w
    top = area.center().y() - big_h * (1.0 + SMALL) / 2.0
    return [
        QRectF(left, top, small_w, small_h),
        QRectF(left, top + small_h, big_w, big_h),
        QRectF(left + big_w, top + small_h, big_w, big_h),
        QRectF(left + 2.0 * big_w - small_w, top, small_w, small_h),
    ]


class SlipMonitor(QWidget):
    """The four-up view over the Program monitor, shown for as long as a Slip drag lasts."""

    def __init__(self, engine: EngineClient, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("slipMonitor")
        self.setAttribute(Qt.WidgetAttribute.WA_TransparentForMouseEvents)
        self.engine = engine
        self.sequence: dict[str, Any] | None = None
        self.info: dict[str, Any] = {}
        self.shown: dict[str, str] = {}  # automation id → the text painted or the side's timecode
        self._drag: tuple[int, int] | None = None  # (clip, delta) of the drag in progress
        self._drags = 0  # counts drags, so replies of an earlier one are dropped
        self._asked: tuple[int, int] | None = None
        self._busy = False
        self._images: dict[str, QImage] = {}
        self._frame_key: dict[str, tuple[Any, ...]] = {}
        self._frame_busy: set[str] = set()
        self.hide()

    def drag(self, state: tuple[int, int] | None, sequence: dict[str, Any] | None) -> None:
        """The Timeline's Slip drag moved (``(clip, delta)``) or ended (``None``)."""
        if state is None:
            self._drags += 1
            self._drag = self._asked = None
            self.info = {}
            self.shown = {}
            self._images = {}
            self._frame_key = {}
            self.hide()
            return
        self._drag = state
        self.sequence = sequence
        self._ask()

    def _ask(self) -> None:
        if self._busy or self._drag is None or self._drag == self._asked or not self.engine.running:
            return
        self._busy, self._asked = True, self._drag
        n = self._drags
        clip, delta = self._drag
        self.engine.execute(
            "timeline.slipPreview",
            {"clip": clip, "delta": delta},
            on_reply=lambda r, _b: self._on_preview(n, r),
            on_error=lambda _m: self._on_preview(n, None),
        )

    def _on_preview(self, drag: int, result: Any) -> None:
        self._busy = False
        # a preview that can't be worked out (a locked track) leaves the Program monitor as it is
        if drag == self._drags and self._drag is not None and isinstance(result, dict):
            self.info = result
            parent = self.parentWidget()
            if parent is not None:
                self.setGeometry(parent.rect())
            self.show()
            self.raise_()
            self._describe()
            self._request_frames()
            self.update()
        self._ask()

    def _describe(self) -> None:
        settings = (self.sequence or {}).get("settings") or {}
        n = self.info.get("offsetFrames")
        n = n if isinstance(n, int) else 0
        frame = frame_ticks(settings)
        timecode = ("-" if n < 0 else "+") + format_timecode(abs(n) * frame, frame, drop_frame(settings))
        offset = fmt("Slip: {offset} frame" if abs(n) == 1 else "Slip: {offset} frames", offset=shift_text(n))
        if self.info.get("atLimit"):
            offset = f"{offset}  ·  {tr('at the media limit')}"
        shown = {"slipMonitor.offsetTimecode": timecode, "slipMonitor.offset": offset}
        for key in SIDES:
            side = self.info.get(key)
            shown[f"slipMonitor.{key}"] = str(side.get("sourceTimecode") or "") if isinstance(side, dict) else tr("(gap)")
        self.shown = shown

    def _slots(self) -> list[QRectF]:
        settings = (self.sequence or {}).get("settings") or {}
        w, h = settings.get("width"), settings.get("height")
        aspect = w / h if isinstance(w, int) and isinstance(h, int) and w > 0 and h > 0 else 16.0 / 9.0
        area = QRectF(8, 8, max(0, self.width() - 16), max(0, self.height() - 8 - scale.px(BAR)))
        return slots(area, aspect)

    def _request_frames(self) -> None:
        for key, slot in zip(SIDES, self._slots(), strict=True):
            side = self.info.get(key)
            if not isinstance(side, dict) or not side.get("video"):
                self._images.pop(key, None)
                self._frame_key.pop(key, None)
                continue
            item, time = side.get("item"), side.get("mediaTime")
            if not isinstance(item, int) or not isinstance(time, int) or key in self._frame_busy or not self.engine.running:
                continue
            w, h = max(16, int(slot.width())), max(9, int(slot.height()))
            wanted = (item, time, w, h)
            if self._frame_key.get(key) == wanted:
                continue
            self._frame_key[key] = wanted
            self._frame_busy.add(key)
            self._render(key, {"target": "source", "item": item, "time": time, "maxWidth": w, "maxHeight": h})

    def _render(self, key: str, params: dict[str, Any]) -> None:
        drag = self._drags
        self.engine.call(
            "frame.render",
            params,
            on_reply=lambda res, data: self._on_frame(drag, key, res, data),
            on_error=lambda _m: self._on_frame(drag, key, None, None),
        )

    def _on_frame(self, drag: int, key: str, result: Any, data: bytes | None) -> None:
        self._frame_busy.discard(key)
        if self._drag is None:
            return
        if drag == self._drags and isinstance(result, dict) and data:
            w, h = result.get("w"), result.get("h")
            if isinstance(w, int) and isinstance(h, int) and w > 0 and h > 0 and len(data) == w * h * 4:
                self._images[key] = QImage(data, w, h, w * 4, QImage.Format.Format_RGBA8888).copy()
                self.update()
        self._request_frames()  # the newest position, if the drag moved on meanwhile

    def paintEvent(self, _e: QPaintEvent) -> None:
        T = theme.current()
        p = QPainter(self)
        p.fillRect(self.rect(), T.c("panel_bg"))
        rects = self._slots()
        canvas = rects[0].united(rects[2]).united(rects[3])
        p.fillRect(canvas, QColor("black"))
        font = QFont(p.font())
        for key, slot in zip(SIDES, rects, strict=True):
            side = self.info.get(key)
            text = self.shown.get(f"slipMonitor.{key}", "")
            font.setPixelSize(max(9, min(40, int(slot.height() * 0.11))))
            p.setFont(font)
            if not isinstance(side, dict):
                p.setPen(QPen(QColor(48, 48, 48), 1.0))
                p.drawRect(slot.adjusted(0.5, 0.5, -0.5, -0.5))
                p.setPen(T.c("text_faint"))
                p.drawText(slot, Qt.AlignmentFlag.AlignCenter, text)
                continue
            image = self._images.get(key)
            if image is not None and not image.isNull():
                size = image.size().toSizeF().scaled(slot.size(), Qt.AspectRatioMode.KeepAspectRatio)
                at = slot.center() - QPointF(size.width() / 2.0, size.height() / 2.0)
                p.drawImage(QRectF(at, size), image)
            line = slot.adjusted(6, 0, -6, -4)
            align = Qt.AlignmentFlag.AlignBottom | Qt.AlignmentFlag.AlignHCenter
            p.setPen(QColor(0, 0, 0, 200))
            p.drawText(line.translated(1.5, 1.5), align, text)
            p.setPen(QColor("white"))
            p.drawText(line, align, text)
        font.setPixelSize(scale.font_px(14))
        font.setBold(True)
        p.setFont(font)
        row = self.height() - scale.px(BAR)
        half = scale.px(BAR) / 2.0
        p.setPen(T.c("text"))
        p.drawText(QRectF(0, row, self.width(), half), Qt.AlignmentFlag.AlignCenter, self.shown.get("slipMonitor.offsetTimecode", ""))
        p.setPen(T.c("text_dim"))
        p.drawText(QRectF(0, row + half, self.width(), half), Qt.AlignmentFlag.AlignCenter, self.shown.get("slipMonitor.offset", ""))
