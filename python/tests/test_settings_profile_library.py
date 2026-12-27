"""CFA4-CONTROL-SURFACE-001 F2-C: the pure helpers of the profile library card (no Qt import needed
for the logic; the module itself imports PySide6, so the test skips where it is missing)."""

from __future__ import annotations

import pytest

pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.panels.settings_profile_library import ProfileLibrary, bank_step, can_flags  # noqa: E402


def test_bank_step_wraps_round_both_ways() -> None:
    assert bank_step(4, 3, 1) == 0
    assert bank_step(4, 0, -1) == 3
    assert bank_step(1, 0, 1) == 0
    assert bank_step(0, 5, 1) == 0


def test_can_flags_read_only_real_booleans() -> None:
    assert can_flags({"canUndo": True, "canRedo": False}) == (True, False)
    assert can_flags({"canUndo": 1, "canRedo": "yes"}) == (False, False)
    assert can_flags(None) == (False, False)
    assert can_flags([]) == (False, False)


def test_a_new_library_state_is_idle() -> None:
    state = ProfileLibrary()
    assert (state.editing, state.can_undo, state.can_redo, state.bank, state.banks) == (False, False, False, 0, 1)
