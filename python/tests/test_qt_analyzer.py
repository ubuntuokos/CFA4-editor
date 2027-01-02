"""M3: the Audio Analyzer draws what the monitor plays; the sidechain dialog sends the engine's
parameters. No audio device is touched."""

from __future__ import annotations

import os
from collections import deque
from typing import Any

import pytest

pytest.importorskip("PySide6")
os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from PySide6.QtWidgets import QApplication  # noqa: E402

from cfa4_qt.panels.analyzer import FLOOR_DB, AudioAnalyzerPanel, heard  # noqa: E402
from cfa4_qt.panels.mixer_sidechain import SidechainDialog  # noqa: E402

APP = QApplication.instance() or QApplication([])
SPECTRUM = {"minHz": 20.0, "maxHz": 20000.0, "frames": [[4, [-10.0, -20.0]], [9, [-30.0, -40.0]]]}
BLOCKS = [(1000, 480, [None, 0.5, 0.5, 0.5, 0.5, -0.25, 0.5, 0.5, 0.5, 0.5], SPECTRUM)]


class FakeMonitor:
    playing = True

    def __init__(self) -> None:
        self.analyzer_blocks: deque[Any] = deque(BLOCKS)
        self.now = 1000 + 5 * 480

    def play_sample(self) -> int:
        return self.now


def test_heard_picks_the_block_and_frame_at_the_playhead() -> None:
    assert heard(BLOCKS, 999) is None
    assert heard(BLOCKS, 1000 + 10 * 480) is None
    assert heard(BLOCKS, 1000) == (None, [-10.0, -20.0], 20.0, 20000.0)
    assert heard(BLOCKS, 1000 + 5 * 480) == (-0.25, [-30.0, -40.0], 20.0, 20000.0)
    assert heard([(0, 480, ["x"], {"frames": [[0, ["y"]]]})], 0) == (None, [FLOOR_DB], 20.0, 20000.0)


def test_panel_follows_the_monitor_and_falls_when_it_stops() -> None:
    panel = AudioAnalyzerPanel()
    mon = FakeMonitor()
    panel.watch(mon)
    panel.tick()
    assert panel.correlation.value == -0.25
    assert panel.spectrum.levels == [-30.0, -40.0]
    panel.resize(300, 200)
    assert not panel.grab().isNull()
    mon.playing = False
    panel.tick()
    assert panel.correlation.value is None
    assert all(FLOOR_DB <= v <= -30.0 for v in panel.spectrum.levels)


def test_sidechain_dialog_offers_valid_keys_and_returns_parameters() -> None:
    strips = [
        {"id": 1, "ref": "A1", "name": "Music", "kind": "audio", "sidechain": {"source": 2, "depthDb": 9.0}},
        {"id": 2, "ref": "A2", "name": "Voice", "kind": "audio", "sidechain": None},
        {"id": 3, "ref": "S1", "name": "Bus", "kind": "submix", "sidechain": None},
        {"id": 4, "ref": "Mix", "name": "Mix", "kind": "mix", "sidechain": None},
    ]
    dialog = SidechainDialog(strips)
    assert [dialog.strip.itemData(i) for i in range(dialog.strip.count())] == [1, 2, 3]
    assert [dialog.source.itemData(i) for i in range(dialog.source.count())] == [None, 2]
    assert dialog.params() == {"strip": 1, "source": 2, "thresholdDb": -30.0, "depthDb": 9.0, "attackMs": 20.0, "releaseMs": 300.0}
    dialog.source.setCurrentIndex(0)
    assert dialog.params() == {"strip": 1, "source": None}
