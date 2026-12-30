"""CFA4-CONTROL-SURFACE-001 F-TC-C: the template rules of the timecode card (the module imports PySide6, so
the test skips where it is missing)."""

from __future__ import annotations

import pytest

pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.panels.settings_surfaces_timecode import carrier_of, interval_of, template_ok  # noqa: E402


def test_a_template_needs_f0_f7_one_marker_and_data_bytes() -> None:
    assert template_ok("F0 7D 01 {tc} F7")
    assert template_ok("f0 {tc} f7")
    assert not template_ok("")
    assert not template_ok("F0 F7")
    assert not template_ok("F0 7D F7")
    assert not template_ok("F0 {tc} {tc} F7")
    assert not template_ok("7D {tc} F7")
    assert not template_ok("F0 {tc} 7D")
    assert not template_ok("F0 80 {tc} F7")
    assert not template_ok("F0 7 {tc} F7")
    assert not template_ok("F0 " + "7D " * 70 + "{tc} F7")


def test_the_carrier_and_the_interval_are_read_defensively() -> None:
    assert carrier_of({}) == {}
    assert carrier_of({"feedbackTimecode": "x"}) == {}
    assert interval_of({}) == 100
    assert interval_of({"minIntervalMs": 5}) == 20
    assert interval_of({"minIntervalMs": 5000}) == 1000
    assert interval_of({"minIntervalMs": True}) == 100
