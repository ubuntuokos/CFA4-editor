"""The Paint effect in Effect Controls (CFA4-IMAGE-INTELLIGENCE-001 K2.4/2): the switch that arms
painting on the Program monitor, the brush and clone settings, and the stroke list.

The settings are the monitor's (``overlay.brush.settings``), shared by every Paint effect; the
strokes are the project's, read with ``paint.list`` and edited with the ``paint.*`` commands.

Automation: ``effectControls.<i>.paint.<toggle|tool|size|…|strokes|delete|clear|source>``.
"""

from __future__ import annotations

import os
from collections.abc import Callable
from typing import Any

from PySide6.QtCore import Qt
from PySide6.QtGui import QColor
from PySide6.QtWidgets import (
    QCheckBox,
    QColorDialog,
    QComboBox,
    QDoubleSpinBox,
    QFileDialog,
    QFormLayout,
    QHBoxLayout,
    QLabel,
    QListWidget,
    QListWidgetItem,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from ..design import scale
from ..i18n import N_, fmt, tr
from .program_paint import (
    BRUSHES,
    MAX_COPIES,
    MAX_SIZE,
    MAX_TAPER,
    SYMMETRIES,
    BrushSettings,
    load_myb,
)
from ..interaction.spin import CalcDoubleSpinBox, CalcSpinBox

# (settings field, label, lowest, highest, step, decimals)
NUMBERS: tuple[tuple[str, str, float, float, float, int], ...] = (
    ("size", N_("Size"), 1.0, MAX_SIZE, 1.0, 0),
    ("hardness", N_("Hardness"), 0.0, 1.0, 0.05, 2),
    ("opacity", N_("Opacity"), 0.0, 1.0, 0.05, 2),
    ("flow", N_("Flow"), 0.0, 1.0, 0.05, 2),
    ("spacing", N_("Spacing"), 0.01, 10.0, 0.05, 2),
    ("scale", N_("Source scale"), 0.01, 100.0, 0.05, 2),
    ("rotation", N_("Source rotation"), -360.0, 360.0, 1.0, 1),
    ("smoothing", N_("Smoothing"), 0.0, 1.0, 0.05, 2),
    ("taper_in", N_("Taper in (px)"), 0.0, MAX_TAPER, 5.0, 0),
    ("taper_out", N_("Taper out (px)"), 0.0, MAX_TAPER, 5.0, 0),
    ("pressure_curve", N_("Pressure curve"), 0.1, 10.0, 0.1, 2),
    ("center_x", N_("Symmetry centre X (%)"), -100.0, 200.0, 1.0, 1),
    ("center_y", N_("Symmetry centre Y (%)"), -100.0, 200.0, 1.0, 1),
)
FLAGS: tuple[tuple[str, str], ...] = (
    ("aligned", N_("Aligned")),
    ("include_strokes", N_("Sample earlier strokes")),
    ("mirror", N_("Mirror source")),
    ("preview", N_("Show source under the pointer")),
    ("pressure_size", N_("Size follows pressure")),
    ("pressure_opacity", N_("Opacity follows pressure")),
    ("this_frame", N_("Paint this frame only")),
)
TOOL_NAMES = {"clone": N_("Clone"), "erase": N_("Erase"), "brush": N_("Brush")}
BRUSH_NAMES = {"pen": N_("Pen"), "pencil": N_("Pencil"), "airbrush": N_("Airbrush"),
               "wet": N_("Soft wet brush")}
SYMMETRY_NAMES = {"none": N_("None"), "horizontal": N_("Mirror left to right"),
                  "vertical": N_("Mirror top to bottom"), "radial": N_("Radial")}


class PaintControls(QWidget):
    """One Paint effect of one clip. ``brush()`` gives the monitor's paint tool (None without a
    Program monitor), ``send`` runs an engine command through the panel."""

    def __init__(self, parent: QWidget, clip: int, effect: int, name: str,
                 overlay: Callable[[], Any], send: Callable[[str, dict[str, Any]], None]) -> None:
        super().__init__(parent)
        self.clip, self.effect = clip, effect
        self.overlay, self.send = overlay, send
        self.setObjectName(f"{name}.paint")
        self.settings = self._settings()
        v = QVBoxLayout(self)
        v.setContentsMargins(scale.px(30), scale.px(2), scale.px(6), scale.px(4))
        v.setSpacing(scale.px(3))

        self.toggle = QPushButton(tr("Paint on monitor"), self)
        self.toggle.setObjectName(f"{name}.paint.toggle")
        self.toggle.setCheckable(True)
        self.toggle.toggled.connect(self._arm)
        v.addWidget(self.toggle)

        self.source = QLabel(self)
        self.source.setObjectName(f"{name}.paint.source")
        self.source.setWordWrap(True)
        v.addWidget(self.source)

        form = QFormLayout()
        form.setContentsMargins(0, 0, 0, 0)
        form.setVerticalSpacing(scale.px(2))
        self.tool = QComboBox(self)
        self.tool.setObjectName(f"{name}.paint.tool")
        for key, label in TOOL_NAMES.items():
            self.tool.addItem(tr(label), key)
        self.tool.setCurrentIndex(max(0, self.tool.findData(self.settings.tool)))
        self.tool.currentIndexChanged.connect(lambda _i: self._set("tool", str(self.tool.currentData())))
        form.addRow(tr("Tool"), self.tool)
        self.brush_kind = QComboBox(self)
        self.brush_kind.setObjectName(f"{name}.paint.brush")
        for key in BRUSHES:
            self.brush_kind.addItem(tr(BRUSH_NAMES[key]), key)
        if self.settings.myb:
            self.brush_kind.addItem(self.settings.myb_name, "file")
        self.brush_kind.setCurrentIndex(max(0, self.brush_kind.findData(self.settings.brush)))
        self.brush_kind.currentIndexChanged.connect(lambda _i: self._choose_brush(str(self.brush_kind.currentData())))
        form.addRow(tr("Brush"), self.brush_kind)
        self.load = QPushButton(tr("Load Brush File…"), self)
        self.load.setObjectName(f"{name}.paint.load_brush")
        self.load.clicked.connect(self._ask_brush_file)
        form.addRow(self.load)
        self.color = QPushButton(self)
        self.color.setObjectName(f"{name}.paint.color")
        self.color.clicked.connect(self._ask_color)
        form.addRow(tr("Color"), self.color)
        self._show_color()
        self.numbers: dict[str, QDoubleSpinBox] = {}
        for field, label, lo, hi, step, decimals in NUMBERS:
            box = CalcDoubleSpinBox(self)
            box.setObjectName(f"{name}.paint.{field}")
            box.setRange(lo, hi)
            box.setDecimals(decimals)
            box.setSingleStep(step)
            box.setKeyboardTracking(False)
            box.setValue(float(getattr(self.settings, field)))
            box.valueChanged.connect(lambda value, f=field: self._set(f, float(value)))
            form.addRow(tr(label), box)
            self.numbers[field] = box
        self.offset = CalcSpinBox(self)
        self.offset.setObjectName(f"{name}.paint.frame_offset")
        self.offset.setRange(-100_000, 100_000)
        self.offset.setKeyboardTracking(False)
        self.offset.setValue(self.settings.frame_offset)
        self.offset.valueChanged.connect(lambda value: self._set("frame_offset", int(value)))
        form.addRow(tr("Source frame offset"), self.offset)
        self.symmetry = QComboBox(self)
        self.symmetry.setObjectName(f"{name}.paint.symmetry")
        for key in SYMMETRIES:
            self.symmetry.addItem(tr(SYMMETRY_NAMES[key]), key)
        self.symmetry.setCurrentIndex(max(0, self.symmetry.findData(self.settings.symmetry)))
        self.symmetry.currentIndexChanged.connect(lambda _i: self._set("symmetry", str(self.symmetry.currentData())))
        form.addRow(tr("Symmetry"), self.symmetry)
        self.copies = CalcSpinBox(self)
        self.copies.setObjectName(f"{name}.paint.copies")
        self.copies.setRange(2, MAX_COPIES)
        self.copies.setKeyboardTracking(False)
        self.copies.setValue(self.settings.copies)
        self.copies.valueChanged.connect(lambda value: self._set("copies", int(value)))
        form.addRow(tr("Radial copies"), self.copies)
        v.addLayout(form)

        self.flags: dict[str, QCheckBox] = {}
        for field, label in FLAGS:
            check = QCheckBox(tr(label), self)
            check.setObjectName(f"{name}.paint.{field}")
            check.setChecked(bool(getattr(self.settings, field)))
            check.toggled.connect(lambda on, f=field: self._set(f, bool(on)))
            v.addWidget(check)
            self.flags[field] = check

        hint = QLabel(tr("Shift+drag draws a straight line."), self)
        hint.setWordWrap(True)
        v.addWidget(hint)

        v.addWidget(QLabel(tr("Strokes"), self))
        self.strokes = QListWidget(self)
        self.strokes.setObjectName(f"{name}.paint.strokes")
        self.strokes.setMaximumHeight(scale.px(120))
        self.strokes.itemChanged.connect(self._enable_stroke)
        v.addWidget(self.strokes)
        row = QHBoxLayout()
        self.delete = QPushButton(tr("Delete Stroke"), self)
        self.delete.setObjectName(f"{name}.paint.delete")
        self.delete.clicked.connect(self._delete_stroke)
        self.clear = QPushButton(tr("Clear All Strokes"), self)
        self.clear.setObjectName(f"{name}.paint.clear")
        self.clear.clicked.connect(lambda: self.send("paint.clear", self._target()))
        row.addWidget(self.delete)
        row.addWidget(self.clear)
        v.addLayout(row)
        self.show_source()

    def _settings(self) -> BrushSettings:
        overlay = self.overlay()
        return overlay.brush.settings if overlay is not None else BrushSettings()

    def _target(self) -> dict[str, Any]:
        return {"clip": self.clip, "effect": self.effect}

    def _set(self, field: str, value: Any) -> None:
        setattr(self.settings, field, value)
        overlay = self.overlay()
        if overlay is not None:
            overlay.view.update()

    def _choose_brush(self, key: str) -> None:
        """Take the brush and the settings it starts from."""
        self._set("brush", key)
        self._show_brush_settings(BRUSHES.get(key))

    def _show_brush_settings(self, start: dict[str, float] | None) -> None:
        for field, value in (start or {}).items():
            self.numbers[field].setValue(value)

    def _ask_brush_file(self) -> None:
        path, _ = QFileDialog.getOpenFileName(self, tr("Load Brush File…"), "", "MyPaint (*.myb)")
        if path:
            self.load_brush(path)

    def load_brush(self, path: str) -> bool:
        """Paint with the brush of a ``.myb`` file; False (and a message) when it cannot be read."""
        try:
            text, start = load_myb(path)
        except (OSError, ValueError):
            self.source.setText(tr("This file is not a brush that can be read."))
            return False
        name = os.path.splitext(os.path.basename(path))[0]
        self._set("myb", text)
        self._set("myb_name", name)
        self.brush_kind.blockSignals(True)
        at = self.brush_kind.findData("file")
        if at < 0:
            self.brush_kind.addItem(name, "file")
            at = self.brush_kind.count() - 1
        else:
            self.brush_kind.setItemText(at, name)
        self.brush_kind.setCurrentIndex(at)
        self.brush_kind.blockSignals(False)
        self._set("brush", "file")
        self._show_brush_settings(start)
        self.tool.setCurrentIndex(self.tool.findData("brush"))
        return True

    def _ask_color(self) -> None:
        color = QColorDialog.getColor(QColor.fromRgbF(*self.settings.color), self, tr("Color"))
        if color.isValid():
            self.set_color(color)

    def set_color(self, color: QColor) -> None:
        self._set("color", (color.redF(), color.greenF(), color.blueF()))
        self._show_color()

    def _show_color(self) -> None:
        color = QColor.fromRgbF(*self.settings.color)
        text = QColor(Qt.GlobalColor.black if color.lightnessF() > 0.5 else Qt.GlobalColor.white)
        self.color.setText(color.name())
        self.color.setStyleSheet(f"background-color: {color.name()}; color: {text.name()}")

    def _arm(self, on: bool) -> None:
        overlay = self.overlay()
        if overlay is None:
            return
        if on:
            overlay.start_paint(self.clip, self.effect)
        elif overlay.brush.target == (self.clip, self.effect):
            overlay.brush.stop()
        self.show_source()

    def set_armed(self, on: bool) -> None:
        """Show whether this effect is being painted (without arming or disarming)."""
        self.toggle.blockSignals(True)
        self.toggle.setChecked(on)
        self.toggle.blockSignals(False)

    def show_source(self) -> None:
        overlay = self.overlay()
        at = overlay.brush.source if overlay is not None and overlay.brush.target == (self.clip, self.effect) else None
        if at is None:
            self.source.setText(tr("No clone source: Ctrl+click on the picture."))
        else:
            self.source.setText(fmt("Clone source: {x}, {y}", x=round(at.x()), y=round(at.y())))

    def set_strokes(self, strokes: Any) -> None:
        """``paint.list``'s ``strokes``, newest last; anything malformed is left out."""
        selected = self._selected()
        self.strokes.blockSignals(True)
        self.strokes.clear()
        for s in strokes if isinstance(strokes, list) else []:
            if not isinstance(s, dict) or not isinstance(s.get("id"), int):
                continue
            label = TOOL_NAMES.get(str(s.get("tool")))
            item = QListWidgetItem(fmt("Stroke {n}: {tool}", n=s["id"], tool=tr(label) if label else str(s.get("tool"))))
            item.setData(Qt.ItemDataRole.UserRole, s["id"])
            item.setFlags(item.flags() | Qt.ItemFlag.ItemIsUserCheckable)
            item.setCheckState(Qt.CheckState.Checked if s.get("enabled", True) else Qt.CheckState.Unchecked)
            self.strokes.addItem(item)
            if s["id"] == selected:
                self.strokes.setCurrentItem(item)
        self.strokes.blockSignals(False)
        self.delete.setEnabled(self.strokes.count() > 0)
        self.clear.setEnabled(self.strokes.count() > 0)

    def _selected(self) -> int | None:
        item = self.strokes.currentItem()
        return int(item.data(Qt.ItemDataRole.UserRole)) if item is not None else None

    def _enable_stroke(self, item: QListWidgetItem) -> None:
        self.send("paint.setStroke", {**self._target(), "id": int(item.data(Qt.ItemDataRole.UserRole)),
                                      "enabled": item.checkState() == Qt.CheckState.Checked})

    def _delete_stroke(self) -> None:
        stroke = self._selected()
        if stroke is not None:
            self.send("paint.removeStroke", {**self._target(), "id": stroke})
