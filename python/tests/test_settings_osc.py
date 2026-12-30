"""CFA4-CONTROL-SURFACE-001 F-OSC-5: the pure helpers of the OSC card (the module imports PySide6, so
the test skips where it is missing)."""

from __future__ import annotations

import pytest

pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.panels.settings_osc import parse_senders, status_text  # noqa: E402


def test_senders_are_split_on_lines_spaces_and_commas_and_kept_once() -> None:
    assert parse_senders("192.168.1.20\n192.168.1.21, 10.0.0.5;192.168.1.20  \n\n") == ["192.168.1.20", "192.168.1.21", "10.0.0.5"]
    assert parse_senders("") == []


def test_the_status_is_off_unless_the_source_runs() -> None:
    assert status_text(None) == status_text({"running": False})
    on = status_text({"running": True, "address": "127.0.0.1:9000", "messages": 3, "rejected": 1, "malformed": "x"})
    assert "127.0.0.1:9000" in on and "3" in on and "1" in on
