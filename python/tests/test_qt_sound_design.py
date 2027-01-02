"""M5: the Sound Design panel against a fake engine (the Rust side is tested in `crates/engine`)."""

from __future__ import annotations

import os
from collections.abc import Iterator
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")

from cfa4_qt.panels import sound_design as sd  # noqa: E402

GENERATORS = [
    {"kind": "wind", "params": [{"name": "intensity", "min": 0.0, "max": 1.0, "default": 0.55, "integer": False}]},
    {"kind": "engine_rpm", "params": [{"name": "cylinders", "min": 1.0, "max": 12.0, "default": 4.0, "integer": True}]},
]


class FakeEngine:
    running = True

    def __init__(self) -> None:
        self.calls: list[tuple[str, dict[str, Any]]] = []
        self.peak = 0.5

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        self.calls.append((command, params or {}))
        reply: dict[str, Any] = {}
        if command == "soundDesign.generators":
            reply = {"generators": GENERATORS, "maxLayers": 2}
        elif command == "soundDesign.preview":
            reply = {"path": "/tmp/p.wav", "peak": self.peak}
        if on_reply:
            on_reply(reply, None)
        return len(self.calls)


class FakePlayer:
    def __init__(self) -> None:
        self.played: list[str] = []
        self.source = ""

    def stop(self) -> None: ...

    def setSource(self, url: Any) -> None:
        self.source = url.toLocalFile()

    def play(self) -> None:
        self.played.append(self.source)


@pytest.fixture(scope="module")
def app() -> Iterator[Any]:
    yield QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def panel(engine: FakeEngine) -> Any:
    p = sd.SoundDesignPanel(engine)
    p.watch(True)
    return p


def add(p: Any, kind: str) -> None:
    p.kind.setCurrentIndex(p.kind.findData(kind))
    p.add_layer()


def test_layers_are_edited_and_sent_in_milliseconds(app: Any) -> None:
    engine = FakeEngine()
    p = panel(engine)
    assert not p.place_button.isEnabled()
    add(p, "wind")
    add(p, "engine_rpm")
    assert not p.add_button.isEnabled()  # the engine's layer limit
    p.fields["startMs"].setValue(0.25)
    p.fields["gain"].setValue(0.8)
    p._param_boxes["cylinders"].setValue(8)
    p.list.setCurrentRow(0)
    p.fields["durationMs"].setValue(1.5)
    p.fields["durationMs"].setValue(0)  # back to "to the end": not sent
    sent: list[tuple[str, dict[str, Any]]] = []
    p.command.connect(lambda c, a: sent.append((c, a)))
    p.place()
    command, args = sent[0]
    assert command == "soundDesign.create"
    wind, engine_layer = args["scene"]["layers"]
    assert args["scene"]["durationMs"] == 2000 and args["scene"]["channels"] == 2
    assert wind == {"kind": "wind", "seed": 1, "gain": 0.5, "intensity": 0.55}
    assert engine_layer == {"kind": "engine_rpm", "seed": 2, "cylinders": 8, "startMs": 250, "gain": 0.8}
    p.remove_layer()
    assert len(p.layers) == 1 and p.list.count() == 1


def test_listen_plays_the_preview_and_warns_when_it_clips(app: Any) -> None:
    engine = FakeEngine()
    engine.peak = 1.4
    p = panel(engine)
    player = FakePlayer()
    p.make_player = lambda: player
    add(p, "wind")
    p.listen()
    assert player.played == ["/tmp/p.wav"]
    assert p.note.text()


def test_without_an_engine_nothing_is_asked(app: Any) -> None:
    engine = FakeEngine()
    engine.running = False
    p = sd.SoundDesignPanel(engine)
    p.watch(True)
    p.listen()
    assert engine.calls == []
