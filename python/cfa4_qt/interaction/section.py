"""The one collapsible section header (CFA4-BUI-ADAPTATION-001 P): a chevron and a title; a click,
Space or Enter asks the panel to open or shut the section. Panels add their switch or button."""

from __future__ import annotations

from PySide6.QtCore import QPointF, QRectF, Qt, Signal
from PySide6.QtGui import QFont, QKeyEvent, QMouseEvent, QPainter, QPaintEvent, QPen
from PySide6.QtWidgets import QWidget

from .. import theme
from ..design import scale
from ..i18n import tr


class CollapsibleHeader(QWidget):
    twirled = Signal(str)

    top = 0  # empty space above the separator line
    chevron_x = 6.0  # the chevron's centre
    text_x = 20
    reserve = 60  # width kept free at the right for a switch or button
    chevron_colour = "text_dim"

    def __init__(self, title: str, height: int, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.title = title
        self.open = False
        self.setFixedHeight(scale.px(height))
        self.setFocusPolicy(Qt.FocusPolicy.TabFocus)
        self.setAccessibleName(tr(title))

    def paintEvent(self, _e: QPaintEvent) -> None:
        t = theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        p.setPen(t.c("separator"))
        p.drawLine(0, self.top, self.width(), self.top)
        h = self.height() - self.top
        mid, x = self.top + h / 2, self.chevron_x
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(t.c(self.chevron_colour))
        if self.open:
            p.drawPolygon([QPointF(x - 5, mid - 3), QPointF(x + 5, mid - 3), QPointF(x, mid + 3)])
        else:
            p.drawPolygon([QPointF(x - 3, mid - 5), QPointF(x + 3, mid), QPointF(x - 3, mid + 5)])
        font = QFont(self.font())
        font.setPixelSize(scale.font_px(13))
        font.setWeight(QFont.Weight.DemiBold)
        p.setFont(font)
        p.setPen(t.c("text"))
        p.drawText(QRectF(self.text_x, self.top, self.width() - self.reserve, h), Qt.AlignmentFlag.AlignVCenter, tr(self.title))
        if self.hasFocus():
            p.setBrush(Qt.BrushStyle.NoBrush)
            p.setPen(QPen(t.c("accent"), 1))
            p.drawRect(QRectF(0.5, self.top + 1.5, self.width() - 1, h - 2))
        p.end()

    def keyPressEvent(self, e: QKeyEvent) -> None:
        if e.key() in (Qt.Key.Key_Space, Qt.Key.Key_Return, Qt.Key.Key_Enter):
            self.twirled.emit(self.title)
        else:
            super().keyPressEvent(e)

    def mousePressEvent(self, e: QMouseEvent) -> None:
        if e.button() == Qt.MouseButton.LeftButton:
            self.twirled.emit(self.title)
