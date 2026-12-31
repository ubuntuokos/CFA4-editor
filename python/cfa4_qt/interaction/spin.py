"""Number boxes that read calculations and units (CFA4-BUI-ADAPTATION-001 N3 / N4). ``HotSpin``
(``cfa4_qt.hot_number``) reads its text through :func:`read`; dialogs use the two classes here in
place of Qt's spin boxes."""

from __future__ import annotations

from typing import Any

from PySide6.QtGui import QValidator
from PySide6.QtWidgets import QDoubleSpinBox, QSpinBox, QWidget

from .units import evaluate_in_unit, unit_of


def read(box: Any, text: str) -> float | None:
    """What ``text`` means in ``box``, clamped to its range; ``None`` when it means nothing."""
    special = box.specialValueText()
    if special and text == special:
        return float(box.minimum())
    text = text.removeprefix(box.prefix())
    suffix = box.suffix()
    v = evaluate_in_unit(text, float(box.value()), box.unit or unit_of(suffix), suffix, box.frame_ticks, box.drop_frame)
    return None if v is None else max(float(box.minimum()), min(float(box.maximum()), v))


class _UnitInput:
    unit: str | None = None  # set when the suffix does not name it (a translated word)
    frame_ticks: int | None = None  # the sequence's frame length, for frames and timecode
    drop_frame: bool = False


class CalcDoubleSpinBox(_UnitInput, QDoubleSpinBox):
    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setKeyboardTracking(False)  # "*2" applies once, to the value before the typing

    def validate(self, text: str, pos: int) -> tuple[QValidator.State, str, int]:
        state = QValidator.State.Intermediate if read(self, text) is None else QValidator.State.Acceptable
        return (state, text, pos)

    def valueFromText(self, text: str) -> float:
        v = read(self, text)
        return self.value() if v is None else v


class CalcSpinBox(_UnitInput, QSpinBox):
    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setKeyboardTracking(False)

    def validate(self, text: str, pos: int) -> tuple[QValidator.State, str, int]:
        state = QValidator.State.Intermediate if read(self, text) is None else QValidator.State.Acceptable
        return (state, text, pos)

    def valueFromText(self, text: str) -> int:
        v = read(self, text)
        return self.value() if v is None else round(v)
