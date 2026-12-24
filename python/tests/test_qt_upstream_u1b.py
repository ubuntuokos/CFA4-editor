"""CFA4-UPSTREAM-SYNC-001 U1-B: upstream UI fixes rewritten for Qt6 (#2106, #2223)."""

from __future__ import annotations

import os
from types import SimpleNamespace
from typing import Any, cast

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
pytest.importorskip("PySide6.QtWidgets")

from cfa4_qt.panels.clip_dialogs import finish
from cfa4_qt.panels.project import BinView
from cfa4_qt.panels.timeline import Row, TimelineCanvas


def test_track_select_skips_locked_tracks() -> None:
    clips = [{"clip": 1, "start": 0, "end": 10}]
    free = SimpleNamespace(track={"items": clips})
    locked = SimpleNamespace(track={"items": [{"clip": 2, "start": 0, "end": 10}], "locked": True})
    view = cast(TimelineCanvas, SimpleNamespace(rows=[free, locked]))
    assert TimelineCanvas.track_select(view, cast(Row, free), 0, True, False) == [1]
    assert TimelineCanvas.track_select(view, cast(Row, locked), 0, True, True) == []


class _Button:
    enabled: bool | None = None

    def setEnabled(self, on: bool) -> None:
        self.enabled = on


@pytest.mark.parametrize(
    ("items", "bin_id", "automate", "clear"),
    [([], None, False, False), ([3], None, True, True), ([], 7, False, True)],
)
def test_footer_buttons_follow_the_selection(items: list[int], bin_id: int | None, automate: bool, clear: bool) -> None:
    buttons = {"clip.automateToSequence": _Button(), "project.delete": _Button()}
    view: Any = SimpleNamespace(footer_buttons=buttons, selected_bin=bin_id, selected_items=lambda: items)
    BinView.update_footer(view)
    assert buttons["clip.automateToSequence"].enabled is automate
    assert buttons["project.delete"].enabled is clear


def test_untouched_maintain_pitch_is_not_sent() -> None:
    info = {"maintainPitch": False}
    assert "maintainPitch" not in finish("clip.speedDuration", {"speed": 150, "maintainPitch": False}, info)
    assert finish("clip.speedDuration", {"maintainPitch": True}, info)["maintainPitch"] is True
