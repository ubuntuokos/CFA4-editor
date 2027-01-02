"""CFA4-BUI-ADAPTATION-001 N3: units typed into number fields."""

from __future__ import annotations

import math

import pytest
from cfa4_qt.interaction.units import evaluate_in_unit, unit_of
from cfa4_qt.timecode import TICKS_PER_SECOND

FRAME = TICKS_PER_SECOND // 25


@pytest.mark.parametrize(
    ("text", "unit", "value"),
    [
        ("10px", "px", 10), ("10 px * 2", "px", 20), ("2s", "ms", 2000), ("500ms", "s", 0.5),
        ("1000ms + 500ms", "s", 1.5), ("1kHz", "hz", 1000), ("8000 kb/s", "mbps", 8), ("2 Mbit/s", "kbps", 2000),
        (f"{math.pi} rad", "deg", 180), ("90°", "rad", math.pi / 2), ("2s", "frame", 50), ("50fr", "s", 2),
        ("00:00:02:00", "frame", 50), ("00:00:02:00", "s", 2), ("*2", "s", 8), ("1.5×", "times", 1.5),
        ("(50+10)*1.5 %", "%", 90), ("3*4", None, 12),
    ],
)
def test_units_are_converted_to_the_fields_own(text: str, unit: str | None, value: float) -> None:
    assert evaluate_in_unit(text, 4.0, unit, frame=FRAME) == pytest.approx(value)


@pytest.mark.parametrize(
    ("text", "unit"),
    [
        ("2s", "px"), ("10 dB", "times"), ("10 px", None), ("5 apples", "s"), ("1s + 500ms", "s"),
        ("*2 ms", "s"), ("1e3", "s"), ("10x20", "px"), ("1920 1080", "px"), ("00:00:01:00", "px"),
        ("2s", "db"), ("x" * 300, "s"), ("", "s"),
    ],
)
def test_an_unknown_or_unrelated_unit_is_refused(text: str, unit: str | None) -> None:
    assert evaluate_in_unit(text, 4.0, unit, frame=FRAME) is None


def test_frames_need_the_sequence_rate() -> None:
    assert evaluate_in_unit("2s", 0, "frame") is None
    assert evaluate_in_unit("00:00:01:00", 0, "s") is None


def test_a_translated_suffix_is_the_fields_own_unit() -> None:
    assert evaluate_in_unit("12 képkocka", 0, None, own=" képkocka") == 12
    assert unit_of(" Mbit/s") == "mbps" and unit_of(" X") is None and unit_of(" fr") == "frame"


def test_a_dialog_box_reads_calculations_and_units() -> None:
    QtWidgets = pytest.importorskip("PySide6.QtWidgets")
    from cfa4_qt.interaction.spin import CalcDoubleSpinBox, CalcSpinBox

    app = QtWidgets.QApplication.instance() or QtWidgets.QApplication([])
    seconds = CalcDoubleSpinBox()
    seconds.setRange(0, 100)
    seconds.setSuffix(" s")
    seconds.setValue(3)
    for text, want in (("500ms", 0.5), ("*4", 2.0), ("1000", 100.0), ("7 px", 100.0)):
        seconds.lineEdit().setText(text)
        seconds.interpretText()
        assert seconds.value() == want, text
    rate = CalcSpinBox()
    rate.setRange(0, 400)
    rate.setSuffix(" Mbit/s")
    rate.lineEdit().setText("80000 kbps")
    rate.interpretText()
    assert rate.value() == 80
    assert app is not None
