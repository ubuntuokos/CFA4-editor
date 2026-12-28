"""The Paint effect's brush settings and stroke list in Effect Controls (CFA4-IMAGE-INTELLIGENCE-001
K2). The widgets edit the panel's :class:`~.program_paint.PaintSettings`; the list sends
``paint.setStroke``, ``paint.removeStroke`` and ``paint.clear``."""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from PySide6.QtCore import QSignalBlocker, Qt
from PySide6.QtWidgets import (
    QCheckBox,
    QComboBox,
    QDoubleSpinBox,
    QFormLayout,
    QHBoxLayout,
    QListWidget,
    QListWidgetItem,
    QPushButton,
    QSpinBox,
    QWidget,
)

from ..design import scale
from ..i18n import N_, fmt, tr
from .program_paint import MAX_SIZE, MIN_SIZE, PaintSettings

TOOLS = (("clone", N_("Clone stamp")), ("erase", N_("Eraser")))


class PaintRow(QWidget):
    def __init__(self, parent: QWidget, settings: PaintSettings, send: Callable[[str, dict[str, Any]], None],
                 clip: int, effect: int, name: str) -> None:
        super().__init__(parent)
        self.setObjectName(f"{name}.paint")
        self.settings = settings
        self.send = send
        self.target = {"clip": clip, "effect": effect}
        form = QFormLayout(self)
        form.setContentsMargins(scale.px(30), scale.px(2), scale.px(4), scale.px(4))
        form.setVerticalSpacing(scale.px(2))

        self.tool = QComboBox(self)
        self.tool.setObjectName(f"{name}.paint.tool")
        for key, label in TOOLS:
            self.tool.addItem(tr(label), key)
        self.tool.setCurrentIndex(max(0, self.tool.findData(settings.tool)))
        self.tool.currentIndexChanged.connect(lambda _i: self._set("tool", str(self.tool.currentData())))
        form.addRow(tr("Tool"), self.tool)

        self.size_box = self._number(form, name, "size", tr("Size"), (MIN_SIZE, MAX_SIZE), 1.0)
        self._number(form, name, "hardness", tr("Hardness"), (0.0, 100.0), 100.0)
        self._number(form, name, "opacity", tr("Opacity"), (0.0, 100.0), 100.0)
        self._number(form, name, "flow", tr("Flow"), (0.0, 100.0), 100.0)
        self._number(form, name, "scale", tr("Source scale"), (10.0, 1000.0), 100.0)
        self._number(form, name, "rotation", tr("Source rotation"), (-360.0, 360.0), 1.0)

        self.offset = QSpinBox(self)
        self.offset.setObjectName(f"{name}.paint.frameOffset")
        self.offset.setRange(-100_000, 100_000)
        self.offset.setValue(settings.frame_offset)
        self.offset.valueChanged.connect(lambda v: self._set("frame_offset", int(v)))
        form.addRow(tr("Source frame offset"), self.offset)

        self._check(form, name, "aligned", tr("Aligned source"))
        self._check(form, name, "mirror", tr("Mirror source"))
        self._check(form, name, "include_strokes", tr("Sample earlier strokes"))
        self._check(form, name, "this_frame", tr("Paint this frame only"))

        self.strokes = QListWidget(self)
        self.strokes.setObjectName(f"{name}.paint.strokes")
        self.strokes.setFixedHeight(scale.px(72))
        self.strokes.itemChanged.connect(self._toggled)
        form.addRow(self.strokes)

        buttons = QHBoxLayout()
        self.remove = QPushButton(tr("Remove stroke"), self)
        self.remove.setObjectName(f"{name}.paint.remove")
        self.remove.clicked.connect(self._remove)
        self.clear = QPushButton(tr("Clear all strokes"), self)
        self.clear.setObjectName(f"{name}.paint.clear")
        self.clear.clicked.connect(lambda _c=False: self.send("paint.clear", dict(self.target)))
        buttons.addWidget(self.remove)
        buttons.addWidget(self.clear)
        buttons.addStretch(1)
        form.addRow(buttons)

    def _set(self, field: str, value: Any) -> None:
        setattr(self.settings, field, value)

    def _number(self, form: QFormLayout, name: str, field: str, label: str, limits: tuple[float, float],
                shown: float) -> QDoubleSpinBox:
        """A spin box for ``settings.<field>``, shown ``shown`` times as large (percent)."""
        box = QDoubleSpinBox(self)
        box.setObjectName(f"{name}.paint.{field}")
        box.setRange(*limits)
        box.setDecimals(1)
        box.setValue(float(getattr(self.settings, field)) * shown)
        if shown == 100.0:
            box.setSuffix(" %")
        box.valueChanged.connect(lambda v: self._set(field, v / shown))
        form.addRow(label, box)
        return box

    def _check(self, form: QFormLayout, name: str, field: str, label: str) -> None:
        box = QCheckBox(label, self)
        box.setObjectName(f"{name}.paint.{field}")
        box.setChecked(bool(getattr(self.settings, field)))
        box.toggled.connect(lambda on: self._set(field, bool(on)))
        form.addRow(box)

    def set_strokes(self, strokes: list[Any]) -> None:
        """The stroke list, newest last; the size box follows the ``[`` and ``]`` keys."""
        with QSignalBlocker(self.size_box):
            self.size_box.setValue(self.settings.size)
        current = self.strokes.currentItem()
        selected = current.data(Qt.ItemDataRole.UserRole) if current else None
        with QSignalBlocker(self.strokes):
            self.strokes.clear()
            for n, stroke in enumerate(strokes, 1):
                if not isinstance(stroke, dict) or not isinstance(stroke.get("id"), int):
                    continue
                label = dict(TOOLS).get(str(stroke.get("tool")), TOOLS[0][1])
                item = QListWidgetItem(fmt("Stroke {n}: {tool}", n=n, tool=tr(label)), self.strokes)
                item.setData(Qt.ItemDataRole.UserRole, stroke["id"])
                item.setFlags(item.flags() | Qt.ItemFlag.ItemIsUserCheckable)
                item.setCheckState(Qt.CheckState.Checked if stroke.get("enabled") is not False else Qt.CheckState.Unchecked)
                if stroke["id"] == selected:
                    self.strokes.setCurrentItem(item)

    def _toggled(self, item: QListWidgetItem) -> None:
        on = item.checkState() == Qt.CheckState.Checked
        self.send("paint.setStroke", {**self.target, "id": item.data(Qt.ItemDataRole.UserRole), "enabled": on})

    def _remove(self) -> None:
        item = self.strokes.currentItem() or self.strokes.item(self.strokes.count() - 1)
        if item is not None:
            self.send("paint.removeStroke", {**self.target, "id": item.data(Qt.ItemDataRole.UserRole)})
