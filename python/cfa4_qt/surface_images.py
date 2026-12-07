"""Key images for display control surfaces (CFA4-HW-CONTROL-SURFACES-001, Qt side, E3/E4).

The Qt GUI renders the picture of one surface key (label, optional icon, state) with QPainter and
hands back RGBA8 bytes. The ring that carries the bytes to the engine is a separate step; this
module does not depend on its format. Output: straight (non-premultiplied) RGBA8, row-major, top
to bottom, ``width * height * 4`` bytes, in the orientation of the picture as the user sees it.
Any rotation or mirroring a model needs is applied by the caller, not here.

Every input is untrusted: sizes are clamped, text is cut, a bad request returns a blank key.
"""

from __future__ import annotations

from dataclasses import dataclass
from enum import Enum

from PySide6.QtCore import QRectF, Qt
from PySide6.QtGui import QColor, QFont, QImage, QPainter

MIN_SIDE = 1
MAX_SIDE = 1024
MAX_LABEL_CHARS = 64


class KeyState(Enum):
    NORMAL = "normal"
    ACTIVE = "active"
    DISABLED = "disabled"


_COLOURS: dict[KeyState, tuple[QColor, QColor]] = {
    # (background, foreground)
    KeyState.NORMAL: (QColor(32, 34, 38), QColor(235, 237, 240)),
    KeyState.ACTIVE: (QColor(0, 120, 215), QColor(255, 255, 255)),
    KeyState.DISABLED: (QColor(20, 21, 23), QColor(110, 113, 118)),
}


@dataclass(frozen=True)
class KeySpec:
    """What one key shows."""

    label: str = ""
    state: KeyState = KeyState.NORMAL
    icon: QImage | None = None  # an openly licensed or CFA4-own picture (AGENTS.md R4)


def clamp_side(value: object) -> int:
    """A usable side length in pixels from any input."""
    if isinstance(value, bool) or not isinstance(value, int):
        return MIN_SIDE
    return max(MIN_SIDE, min(MAX_SIDE, value))


def render_key_image(spec: KeySpec, width: int, height: int) -> QImage:
    """The key picture as a straight-alpha RGBA8 ``QImage`` of exactly ``width`` x ``height``
    (each clamped to 1..1024)."""
    w, h = clamp_side(width), clamp_side(height)
    canvas = QImage(w, h, QImage.Format.Format_ARGB32_Premultiplied)
    background, foreground = _COLOURS.get(spec.state, _COLOURS[KeyState.NORMAL])
    canvas.fill(background)
    painter = QPainter(canvas)
    try:
        painter.setRenderHint(QPainter.RenderHint.Antialiasing, True)
        painter.setRenderHint(QPainter.RenderHint.TextAntialiasing, True)
        painter.setRenderHint(QPainter.RenderHint.SmoothPixmapTransform, True)
        margin = max(1.0, min(w, h) * 0.06)
        area = QRectF(margin, margin, max(1.0, w - 2 * margin), max(1.0, h - 2 * margin))
        label = spec.label[:MAX_LABEL_CHARS] if isinstance(spec.label, str) else ""
        text_h = 0.0
        if label:
            text_h = area.height() * (0.34 if spec.icon is not None else 1.0)
        icon = spec.icon
        if icon is not None and not icon.isNull():
            icon_area = QRectF(area.x(), area.y(), area.width(), area.height() - text_h)
            side = max(1.0, min(icon_area.width(), icon_area.height()))
            target = QRectF(icon_area.center().x() - side / 2, icon_area.center().y() - side / 2, side, side)
            painter.drawImage(target, icon)
        if label:
            text_area = QRectF(area.x(), area.bottom() - text_h, area.width(), text_h)
            font = QFont()
            font.setPixelSize(max(1, int(min(text_area.height() * 0.6, area.width() / 5))))
            font.setBold(True)
            painter.setFont(font)
            painter.setPen(foreground)
            painter.drawText(
                text_area,
                int(Qt.AlignmentFlag.AlignCenter | Qt.TextFlag.TextWordWrap),
                label,
            )
    finally:
        painter.end()
    return canvas.convertToFormat(QImage.Format.Format_RGBA8888)


def render_key_rgba(spec: KeySpec, width: int, height: int) -> bytes:
    """Same picture as tightly packed RGBA8 bytes (no row padding)."""
    image = render_key_image(spec, width, height)
    w, h = image.width(), image.height()
    row = w * 4
    raw = bytes(image.constBits())
    stride = image.bytesPerLine()
    if stride == row:
        return raw[: row * h]
    return b"".join(raw[y * stride : y * stride + row] for y in range(h))
