"""F7: the Sound Effects panel: load a catalogue folder, search, details and Place, against a fake
engine (the Rust side is tested in `crates/engine`)."""

from __future__ import annotations

import os
from collections.abc import Iterator
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
QtCore = pytest.importorskip("PySide6.QtCore")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")

from PySide6.QtCore import QObject, Signal  # noqa: E402

from cfa4_qt.panels import sfx as sp  # noqa: E402

SOUNDS = [
    {"id": "door-slam", "name": "Door slam", "tags": ["door"], "license": {"spdx": "CC-BY-4.0", "source": "https://example.org/a", "attribution": "Door by A"}},
    {"id": "whoosh-1", "name": "Whoosh", "tags": ["air"], "license": {"spdx": "CC0-1.0", "source": "https://example.org/b", "attribution": None}},
]


class FakeEngine:
    running = True

    def __init__(self) -> None:
        self.calls: list[tuple[str, dict[str, Any]]] = []
        self.fail: dict[str, str] = {}

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        params = params or {}
        self.calls.append((command, params))
        if command in self.fail:
            if on_error:
                on_error(self.fail[command])
            return 0
        reply: Any = {}
        if command == "sfx.loadDir":
            reply = {"name": "Mine", "sounds": 2, "rejected": [{"id": "bad", "reason": "the file is missing"}]}
        elif command == "sfx.search":
            q = str(params.get("query", "")).lower()
            rows = [s for s in SOUNDS if q in str(s["name"]).lower() or q in str(s["id"])]
            reply = {"sounds": rows, "total": len(rows)}
        elif command == "sfx.get":
            reply = next(dict(s, sha256="0" * 64, file="/sounds/" + str(s["id"]) + ".wav") for s in SOUNDS if s["id"] == params["sfx"])
        if on_reply:
            on_reply(reply, None)
        return len(self.calls)

    def last(self, command: str) -> dict[str, Any]:
        return next(p for c, p in reversed(self.calls) if c == command)


@pytest.fixture(scope="module")
def app() -> Iterator[Any]:
    yield QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def panel(engine: FakeEngine) -> sp.SfxPanel:
    p = sp.SfxPanel(engine)
    p.show()
    return p


def test_loading_a_folder_fills_the_list_and_reports_refusals(app: Any) -> None:
    e = FakeEngine()
    p = panel(e)
    p.load_folder("/sounds")
    assert e.last("sfx.loadDir") == {"path": "/sounds"}
    assert p.list.count() == 2
    assert p.count.text() == "2 sounds"
    assert "2 sounds loaded." in p.note.text() and "bad" in p.note.text() and "the file is missing" in p.note.text()
    assert p.folder_label.text() == "/sounds"
    assert {part[0] for part in p.automation_parts()} == {"sfx.item.door-slam", "sfx.item.whoosh-1"}


def test_search_goes_to_the_engine(app: Any) -> None:
    e = FakeEngine()
    p = panel(e)
    p.load_folder("/sounds")
    p.search.setText("whoosh")
    assert e.last("sfx.search")["query"] == "whoosh"
    assert p.list.count() == 1


def test_choosing_a_sound_shows_its_licence_and_place_sends_the_command(app: Any) -> None:
    e = FakeEngine()
    p = panel(e)
    got: list[tuple[str, dict[str, Any]]] = []
    p.command.connect(lambda c, d: got.append((c, d)))
    p.load_folder("/sounds")
    assert not p.place_button.isEnabled()
    p.select("door-slam")
    assert p.name.text() == "Door slam"
    assert "CC-BY-4.0" in p.license.text() and "example.org/a" in p.source.text() and "Door by A" in p.credit.text()
    assert p.place_button.isEnabled()
    p.place()
    assert got == [("sfx.place", {"sfx": "door-slam"})]
    p.select("whoosh-1")
    assert p.credit.text() == ""


def test_an_engine_error_is_shown_not_raised(app: Any) -> None:
    e = FakeEngine()
    e.fail["sfx.loadDir"] = "no such folder"
    p = panel(e)
    p.load_folder("/nowhere")
    assert p.note.text() == "no such folder"
    e.running = False
    p.load_folder("/x")
    assert "not running" in p.note.text()


def test_the_folder_is_remembered_and_loaded_on_first_show(app: Any) -> None:
    e = FakeEngine()
    p = panel(e)
    s = QtCore.QSettings(QtCore.QSettings.Format.IniFormat, QtCore.QSettings.Scope.UserScope, "cfa4-test", "sfx-panel")
    s.setValue(sp.SETTINGS_KEY, "/saved")
    p.attach_settings(s)
    p.watch(True)
    assert e.last("sfx.loadDir") == {"path": "/saved"}
    n = len(e.calls)
    p.watch(True)
    assert len(e.calls) == n, "loaded once"
    s.remove(sp.SETTINGS_KEY)


class FakePlayer(QObject):
    playbackStateChanged = Signal(object)

    def __init__(self) -> None:
        super().__init__()
        self.log: list[str] = []

    def setSource(self, url: Any) -> None:
        self.log.append("source " + url.toLocalFile())

    def play(self) -> None:
        self.log.append("play")

    def stop(self) -> None:
        self.log.append("stop")


def test_listen_plays_the_chosen_sound_and_stops_on_a_second_click(app: Any) -> None:
    e = FakeEngine()
    p = panel(e)
    player = FakePlayer()
    p.make_player = lambda: player
    p.load_folder("/sounds")
    assert not p.listen_button.isEnabled()
    p.select("door-slam")
    assert p.listen_button.isEnabled() and p.listen_button.text() == "Listen"
    p.listen_button.click()
    assert player.log[-2:] == ["source /sounds/door-slam.wav", "play"] and p.listen_button.text() == "Stop"
    p.listen_button.click()
    assert player.log[-1] == "stop" and p.listen_button.text() == "Listen"
    # the sound ends by itself
    p.listen_button.click()
    player.playbackStateChanged.emit(0)
    assert p.listen_button.text() == "Listen"
    # choosing another sound stops the playing one; nothing is placed or sent to the project
    p.listen_button.click()
    p.select("whoosh-1")
    assert player.log[-1] == "stop"
    assert not any(c == "sfx.place" for c, _ in e.calls)


def test_listen_is_off_without_an_audio_output(app: Any) -> None:
    e = FakeEngine()
    p = panel(e)
    p.make_player = lambda: None
    p.load_folder("/sounds")
    p.select("door-slam")
    assert p.place_button.isEnabled() and not p.listen_button.isEnabled()
    p.listen()  # no player: nothing happens
