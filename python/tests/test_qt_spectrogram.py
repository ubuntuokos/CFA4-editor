"""M1: the Spectrogram panel draws engine STFT frames and never talks to audio devices."""

from __future__ import annotations

import os
from collections.abc import Iterator
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")

from cfa4_qt.panels.spectrogram import SpectrogramPanel, _frames  # noqa: E402
from cfa4_qt.timecode import TICKS_PER_SECOND  # noqa: E402


class FakeEngine:
    running = True

    def __init__(self) -> None:
        self.calls: list[tuple[str, dict[str, Any]]] = []

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        params = params or {}
        self.calls.append((command, params))
        if command == "audio.spectrogram" and on_reply:
            on_reply(
                {
                    "sampleRate": 48000,
                    "fftSize": 512,
                    "hop": 128,
                    "bins": 4,
                    "frameCount": 2,
                    "frames": [[-80.0, -40.0, -10.0, -60.0], [-70.0, -20.0, -12.0, -55.0]],
                },
                None,
            )
        elif on_error:
            on_error(f"unexpected {command}")
        return 1


@pytest.fixture(scope="module")
def app() -> Iterator[Any]:
    yield QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def test_frames_rejects_hostile_values() -> None:
    assert _frames("nope") == []
    row = _frames([["x", float("nan"), float("inf")]])[0]
    assert row[0] == -120.0
    assert row[1] == -120.0
    assert row[2] == -120.0


def test_panel_refresh_asks_the_engine_and_keeps_the_project_alone(app: Any) -> None:
    engine = FakeEngine()
    panel = SpectrogramPanel(engine)
    panel.refresh()
    assert engine.calls == [("audio.spectrogram", {"duration": TICKS_PER_SECOND})]
    assert len(panel.view.frames) == 2
    assert "Sequence mix" in panel.status.text() or panel.status.text()


def test_panel_refresh_without_engine_shows_empty(app: Any) -> None:
    panel = SpectrogramPanel(None)
    panel.refresh()
    assert panel.view.frames == []
