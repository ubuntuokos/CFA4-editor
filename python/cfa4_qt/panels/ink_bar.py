"""Essential Graphics ▸ Edit ▸ Draw: the controls of the Program monitor's drawing tool
(CFA4-DIGITAL-DRAWING-001 D4, ``program_ink``)."""

from __future__ import annotations

from typing import TYPE_CHECKING

from PySide6.QtWidgets import QCheckBox, QDoubleSpinBox, QHBoxLayout, QLabel, QPushButton, QVBoxLayout, QWidget

from ..design import scale
from ..i18n import tr

if TYPE_CHECKING:
    from .essential_graphics import EssentialGraphicsPanel
    from .program_ink import InkTool


class InkBar(QWidget):
    def __init__(self, panel: EssentialGraphicsPanel, tool: InkTool) -> None:
        from .essential_graphics import ColorButton

        super().__init__(panel)
        self.tool = tool
        col = QVBoxLayout(self)
        col.setContentsMargins(scale.px(8), scale.px(2), scale.px(6), scale.px(4))
        top = QHBoxLayout()
        self.draw = QPushButton(tr("Draw"), self)
        self.draw.setObjectName("graphics.ink.draw")
        self.draw.setCheckable(True)
        self.draw.setToolTip(tr("Draw on the Program monitor with a pen or the mouse (Esc stops)"))
        self.draw.toggled.connect(lambda on: tool.start() if on else tool.stop())
        top.addWidget(self.draw)
        self.undo_stroke = QPushButton(tr("Remove last stroke"), self)
        self.undo_stroke.setObjectName("graphics.ink.removeStroke")
        self.undo_stroke.clicked.connect(lambda _c=False: panel.send("graphics.ink.removeStroke", {}))
        top.addWidget(self.undo_stroke)
        top.addStretch(1)
        col.addLayout(top)

        self.options = QWidget(self)
        options = QVBoxLayout(self.options)
        options.setContentsMargins(0, 0, 0, 0)
        brush = QHBoxLayout()
        self.color = ColorButton("graphics.ink.color", self.options)
        self.color.set_color(tool.settings.color)
        self.color.picked.connect(lambda c: setattr(tool.settings, "color", c))
        brush.addWidget(self.color)
        self.width_spin = self._spin(brush, "graphics.ink.width", tr("Width"), 0.5, 500.0, tool.settings.width, " px")
        self.width_spin.valueChanged.connect(lambda v: setattr(tool.settings, "width", float(v)))
        self.opacity_spin = self._spin(brush, "graphics.ink.opacity", tr("Opacity"), 0.0, 100.0, tool.settings.opacity * 100.0, " %")
        self.opacity_spin.valueChanged.connect(lambda v: setattr(tool.settings, "opacity", float(v) / 100.0))
        brush.addStretch(1)
        options.addLayout(brush)
        pressure = QHBoxLayout()
        pressure.addWidget(QLabel(tr("Pressure changes:"), self.options))
        for name, text, attr in (("graphics.ink.pressureWidth", tr("Width"), "pressure_width"),
                                 ("graphics.ink.pressureOpacity", tr("Opacity"), "pressure_opacity")):
            box = QCheckBox(text, self.options)
            box.setObjectName(name)
            box.setChecked(getattr(tool.settings, attr))
            box.toggled.connect(lambda on, a=attr: setattr(tool.settings, a, on))
            pressure.addWidget(box)
        pressure.addStretch(1)
        options.addLayout(pressure)
        col.addWidget(self.options)
        self.options.setVisible(False)
        tool.armed.connect(self._armed)

    def _spin(self, row: QHBoxLayout, name: str, text: str, lo: float, hi: float, value: float, suffix: str) -> QDoubleSpinBox:
        row.addWidget(QLabel(text, self.options))
        spin = QDoubleSpinBox(self.options)
        spin.setObjectName(name)
        spin.setRange(lo, hi)
        spin.setDecimals(1)
        spin.setSuffix(suffix)
        spin.setValue(value)
        row.addWidget(spin)
        return spin

    def _armed(self, on: bool) -> None:
        self.draw.setChecked(on)
        self.options.setVisible(on)
