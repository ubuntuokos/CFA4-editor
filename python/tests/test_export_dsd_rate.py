"""The export dialog's DSD rate row shows the rate the engine writes (DSD64 or DSD128) for any
stored ``audio.dsd`` value, with the engine's own rounding (``dsd_multiple``)."""

from __future__ import annotations

import pytest

pytest.importorskip("PySide6.QtWidgets")

from cfa4_qt.panels.export_rows import dsd_multiple  # noqa: E402


def test_stored_dsd_rates_round_like_the_engine() -> None:
    assert [dsd_multiple(v) for v in (64, 128, 95, 96, 256, 512, 0)] == [64, 128, 64, 128, 128, 128, 64]
    assert dsd_multiple(96.0) == 128


def test_non_numbers_are_kept() -> None:
    assert dsd_multiple(None) is None
    assert dsd_multiple(True) is True
    assert dsd_multiple("128") == "128"
