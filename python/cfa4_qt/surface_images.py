"""Key images for the LCD keys of a control surface (CFA4-HW-CONTROL-SURFACES-001 §5.3 ``SetKeyImage``).

:func:`render_key` draws one key (a label, an optional icon and a state) with QPainter and returns the
pixels as straight (not premultiplied) RGBA8, rows top to bottom, ``width * height * 4`` bytes. That
is the payload the Qt side writes to the image ring; this module knows nothing about the ring, its
slots or the engine calls (the ring format is agreed in
``CFA4-HW-CONTROL-SURFACES-001-QT-OLDAL-GOMBKEP-GYURU-KERDESEK.md``). Nothing here touches a device.

The size comes from the caller (the catalogue). It is clamped to 1..:data:`MAX_SIDE` per side, the
same bound the engine checks, so a hostile catalogue cannot make Qt allocate a huge image.
"""

from __future__ import annotations

from dataclasses import dataclass

from PySide6.QtCore import QRectF, Qt
from PySide6.QtGui import QColor, QFont, QImage, QPainter, QPen

MAX_SIDE = 1024
MAX_LABEL = 64  # characters drawn; a longer label is cut


@dataclass(frozen=True)
class KeyStyle:
    """How one key state looks. Colours are ``#rrggbb``; the state is never shown by colour alone: an
    active key also gets a frame, a disabled one a dimmed label."""

    background: str = "#202225"
    foreground: str = "#f2f2f2"
    accent: str = "#4f9dff"


STATES = ("normal", "active", "disabled")


@dataclass(frozen=True)
class KeyImage:
    width: int
    height: int
    rgba: bytes


def clamp_side(n: int) -> int:
    return max(1, min(MAX_SIDE, int(n)))


def render_key(width: int, height: int, label: str = "", state: str = "normal", icon: QImage | None = None, style: KeyStyle | None = None) -> KeyImage:
    """Draw a key. An unknown ``state`` is drawn as ``normal``; a null ``icon`` is skipped."""
    w, h = clamp_side(width), clamp_side(height)
    style = style or KeyStyle()
    img = QImage(w, h, QImage.Format.Format_RGBA8888)
    img.fill(QColor(style.background))
    p = QPainter(img)
    try:
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        p.setRenderHint(QPainter.RenderHint.TextAntialiasing)
        p.setRenderHint(QPainter.RenderHint.SmoothPixmapTransform)
        fg = QColor(style.foreground)
        if state == "disabled":
            fg.setAlphaF(0.4)
        text = " ".join(label.split())[:MAX_LABEL]
        pad = max(1, w // 12)
        area = QRectF(pad, pad, w - 2 * pad, h - 2 * pad)
        text_h = h * 0.28 if text else 0.0
        if icon is not None and not icon.isNull():
            box = QRectF(area.left(), area.top(), area.width(), max(1.0, area.height() - text_h))
            scaled = icon.scaled(max(1, int(box.width())), max(1, int(box.height())), Qt.AspectRatioMode.KeepAspectRatio,
                                 Qt.TransformationMode.SmoothTransformation)
            if state == "disabled":
                p.setOpacity(0.4)
            p.drawImage(int(box.center().x() - scaled.width() / 2), int(box.center().y() - scaled.height() / 2), scaled)
            p.setOpacity(1.0)
        if text:
            font = QFont()
            font.setPixelSize(max(6, int(h * 0.2)))
            p.setFont(font)
            p.setPen(QPen(fg))
            rect = QRectF(area.left(), area.bottom() - text_h if icon is not None and not icon.isNull() else area.top(), area.width(),
                          text_h if icon is not None and not icon.isNull() else area.height())
            p.drawText(rect, int(Qt.AlignmentFlag.AlignCenter | Qt.TextFlag.TextWordWrap), text)
        if state == "active":
            pen = QPen(QColor(style.accent))
            pen.setWidth(max(2, w // 24))
            p.setPen(pen)
            half = pen.width() / 2
            p.drawRect(QRectF(half, half, w - pen.width(), h - pen.width()))
    finally:
        p.end()
    # RGBA8888 is straight alpha; rows may be padded, so copy row by row
    stride = img.bytesPerLine()
    raw = bytes(img.constBits())
    row = w * 4
    return KeyImage(w, h, b"".join(raw[y * stride:y * stride + row] for y in range(h)))
