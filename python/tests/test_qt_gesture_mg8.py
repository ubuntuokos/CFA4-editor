"""Qt6 side of MG8 (CFA4-CONTROL-SURFACE-GESTURE-001, plan ``CFA4-CONTROL-SURFACE-GESTURE-001-MG8-TERV.md``).

F1: the HUD shows the engine's error for a binding that needs a keyframe target and found none
([DÖNTÉS 9, t155u]) in the user's language. The engine side is covered by the Rust tests
(``gesture_ui::mg8_tests``).
"""

from __future__ import annotations

import os
from typing import TYPE_CHECKING

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtWidgets
else:
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.gesture_hud import HUD_ERRORS, _lines  # noqa: E402
from cfa4_qt.i18n import TR  # noqa: E402

NO_KEYFRAME = "No keyframe under the pointer"


def test_the_hud_error_is_shown_in_the_users_language() -> None:
    assert NO_KEYFRAME in HUD_ERRORS
    assert _lines({"error": NO_KEYFRAME}) == [NO_KEYFRAME]
    TR.set_language("hu")
    try:
        assert _lines({"error": NO_KEYFRAME}) == ["Nincs kulcskocka a mutató alatt"]
        # a text the catalogue does not know is shown as the engine sent it
        assert _lines({"error": "something else"}) == ["something else"]
    finally:
        TR.set_language("en")
    assert _lines({"error": ""}) == []
