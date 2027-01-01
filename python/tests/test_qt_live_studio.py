"""Live studio preview (CFA4-LIVE-STUDIO-001 S0): the Qt6 window starts the engine's live studio
host and shows the empty scene's program frames; a crashed host is restarted by the engine and
the window keeps showing frames, without an error of its own."""

from __future__ import annotations

import os
import signal
from collections.abc import Callable, Iterator
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
QtCore = pytest.importorskip("PySide6.QtCore")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")
QtGui = pytest.importorskip("PySide6.QtGui")

from cfa4_qt.engine import EngineClient, locate_engine
from cfa4_qt.panels.live_studio import LiveStudioPreview, rgba_image, status_text
from cfa4_qt.panels.live_studio_mixer import mix_of
from cfa4_qt.panels.live_studio_workspace import (
    SOURCE_TYPES,
    StudioWorkspace,
    devices_of,
    level_percent,
    scenes_of,
    source_type_label,
    sources_of,
    state_label,
)

REAL = locate_engine()


@pytest.fixture(scope="module")
def app() -> Iterator[Any]:
    yield QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def wait_until(app: Any, predicate: Callable[[], object], timeout_ms: int = 15_000) -> bool:
    timer = QtCore.QElapsedTimer()
    timer.start()
    while not predicate():
        if timer.elapsed() > timeout_ms:
            return False
        app.processEvents(QtCore.QEventLoop.ProcessEventsFlag.AllEvents, 20)
    return True


def test_frames_are_checked_before_they_are_shown(app: Any) -> None:
    meta = {"w": 4, "h": 2, "format": "rgba8"}
    image = rgba_image(meta, bytes([10, 20, 30, 255]) * 8)
    assert image is not None and (image.width(), image.height()) == (4, 2)
    assert image.pixelColor(0, 0).red() == 10
    cases: list[tuple[Any, bytes | None]] = [
        (meta, bytes(31)),  # short
        ({**meta, "format": "bgra8"}, bytes(32)),
        ({**meta, "w": 0}, bytes(0)),
        ({**meta, "w": True}, bytes(32)),
        ({**meta, "h": 100_000}, bytes(32)),
        ("frame", bytes(32)),
        (meta, None),
    ]
    for bad_meta, data in cases:
        assert rgba_image(bad_meta, data) is None


def test_status_lines() -> None:
    assert "stopped" in status_text(None).lower() or "leállítva" in status_text(None)
    line = status_text(
        {"state": "running", "backend": "libobs", "version": "33.0.1", "crashes": 2, "lastExit": "signal: 9 (SIGKILL)"}
    )
    assert "libobs 33.0.1" in line and "SIGKILL" in line
    assert "nope" in status_text({"state": "running", "backend": "software", "fallbackReason": "nope"})
    assert "gave up" in status_text({"state": "failed", "error": "gave up"})


@pytest.mark.skipif(REAL is None, reason="needs a built cfa4-cli (and cfa4-studio-host next to it)")
def test_the_window_shows_the_empty_scene_and_survives_a_host_crash(app: Any) -> None:
    assert REAL is not None
    engine = EngineClient(REAL)
    engine.start()
    window = LiveStudioPreview(engine)
    try:
        window.backend.setCurrentIndex(window.backend.findData("software"))
        window.resize(480, 320)
        window.show()
        window.start_button.click()
        assert wait_until(app, lambda: window._frame is not None), window.status.text()
        frame = window._frame
        assert frame is not None and (frame.width(), frame.height()) == (1920, 1080)
        assert frame.pixelColor(10, 10).black() == 255, "the empty scene is black"
        assert not window.picture.pixmap().isNull()

        # kill the host: the engine restarts it, the window carries on showing frames
        status: dict[str, Any] = {}
        engine.call("live.studio.host.status", {}, on_reply=lambda r, _b: status.update(r))
        assert wait_until(app, lambda: isinstance(status.get("pid"), int))
        os.kill(status["pid"], signal.SIGKILL)
        assert wait_until(app, lambda: "1" in window.status.text() and "SIGKILL" in window.status.text()), (
            window.status.text()
        )
        seen = window._last_seq
        assert wait_until(app, lambda: window._last_seq != seen), "frames again after the restart"
        assert engine.running, "the engine is unaffected"

        window.stop_button.click()
        assert wait_until(app, lambda: not window.frame_timer.isActive())
    finally:
        window.close()
        engine.stop()


# ----- S1c: the Live Studio workspace -----


def test_scene_and_source_replies_are_read_defensively() -> None:
    assert scenes_of(None) == ([], None)
    assert scenes_of({"scenes": "x"}) == ([], None)
    scenes, current = scenes_of({"current": 2, "scenes": [{"id": 2, "name": "A"}, "junk", {"name": "no id"}]})
    assert [s["id"] for s in scenes] == [2] and current == 2
    assert scenes_of({"current": True, "scenes": []})[1] is None
    # the stack is listed bottom first; the list shows the top first
    assert [s["id"] for s in sources_of({"sources": [{"id": 1}, {"id": 2}, 3]})] == [2, 1]
    assert sources_of(None) == []


class FakeEngine:
    """Answers ``live.studio.*`` commands from a small in-memory studio, like the engine does."""

    def __init__(self) -> None:
        self.running = True
        self.calls: list[tuple[str, dict[str, Any]]] = []
        self.scenes: list[dict[str, Any]] = []
        self.current: int | None = None
        self.next_id = 1
        self.no_host = False
        self.device_lists: dict[str, list[dict[str, str]]] = {}
        self.status: dict[int, dict[str, Any]] = {}
        self.engine_event = type("Sig", (), {"connect": lambda self, f: None})()
        self.frames = type("F", (), {"enabled": False})()

    def call(self, *_a: Any, **_k: Any) -> int:
        return 0

    def execute(
        self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None
    ) -> int:
        params = params or {}
        self.calls.append((command, params))
        result: Any = {}
        if command == "live.studio.scene.add":
            sid = self.next_id
            self.next_id += 1
            self.scenes.append({"id": sid, "name": params.get("name") or f"Scene {sid}", "sources": []})
            self.current = self.current or sid
        elif command == "live.studio.scene.select":
            self.current = params["id"]
        elif command == "live.studio.source.add":
            sid = self.next_id
            self.next_id += 1
            kind = {
                "type": params["type"],
                **{
                    k: v
                    for k, v in params.items()
                    if k in ("path", "color", "device", "width", "height", "fps", "sdp", "linkOffsetUs")
                },
            }
            mix = {"volumeDb": 0.0, "muted": False, "syncOffsetMs": 0}
            src = {
                "id": sid,
                "name": params["type"],
                "type": params["type"],
                "kind": kind,
                "visible": True,
                "transform": {"x": 0.0, "y": 0.0, "scaleX": 1.0, "scaleY": 1.0, "rotation": 0.0, "crop": [0, 0, 0, 0]},
            }
            if params["type"] in ("audioInput", "audioOutput"):
                src["mix"] = mix
            next(s for s in self.scenes if s["id"] == self.current)["sources"].append(src)
            result = {"source": src}
        elif command == "live.studio.source.set":
            for sc in self.scenes:
                for src in sc["sources"]:
                    if src["id"] == params["id"]:
                        if "visible" in params:
                            src["visible"] = params["visible"]
                        if "name" in params:
                            src["name"] = params["name"]
                        for key in ("device", "width", "height", "fps", "target", "cursor", "sdp", "linkOffsetUs"):
                            if key in params:
                                src["kind"][key] = params[key]
                        src["transform"].update(params.get("transform", {}))
                        for key in ("volumeDb", "muted", "syncOffsetMs"):
                            if key in params:
                                src["mix"][key] = params[key]
        elif command == "live.studio.source.remove":
            for sc in self.scenes:
                sc["sources"] = [s for s in sc["sources"] if s["id"] != params["id"]]
        elif command == "live.studio.device.list":
            if self.no_host:
                if on_error is not None:
                    on_error("the studio host is not running")
                return 0
            result = {"kind": params["kind"], "devices": self.device_lists.get(params["kind"], [])}
        elif command == "live.studio.source.status":
            result = self.status.get(params["id"], {"id": params["id"], "state": "idle", "message": ""})
        elif command == "live.studio.scenes":
            result = {"current": self.current, "scenes": self.scenes}
        if on_reply is not None:
            on_reply(result, None)
        return 0


def test_workspace_edits_through_engine_commands(app: Any) -> None:
    engine = FakeEngine()
    ws = StudioWorkspace(engine, auto_start=False)  # type: ignore[arg-type]
    try:
        ws.refresh()
        assert ws.scene_list.count() == 0 and not ws.source_add.isEnabled()
        ws.add_scene("Opening")
        assert wait_until(app, lambda: ws.scene_list.count() == 1)
        assert ws.source_add.isEnabled()
        ws.add_source("color")
        ws.add_source("text")
        assert wait_until(app, lambda: ws.source_list.count() == 2)
        assert ws.source_list.item(0).text() == "text", "the newest source is on top"
        assert ws.props.isEnabled() and ws.selected_source == engine.scenes[0]["sources"][1]["id"]
        # visibility goes through the checkbox of the list row
        ws.source_list.item(0).setCheckState(QtCore.Qt.CheckState.Unchecked)
        assert engine.scenes[0]["sources"][1]["visible"] is False
        # a transform edit is one merged undo step
        ws.transform_widgets["x"].setValue(120.0)
        cmd, params = engine.calls[-1]
        assert (
            cmd == "live.studio.source.set" and params["transform"] == {"x": 120.0} and params["merge"] == "transform.x"
        )
        # a type-specific form per source type
        ws.source_list.setCurrentRow(1)
        assert "color" in ws.kind_widgets and "text" not in ws.kind_widgets
        ws.remove_source()
        assert wait_until(app, lambda: ws.source_list.count() == 1)
        # selecting another scene puts it on the program
        ws.add_scene("Second")
        assert wait_until(app, lambda: ws.scene_list.count() == 2)
        ws.scene_list.setCurrentRow(1)
        assert ("live.studio.scene.select", {"id": engine.scenes[1]["id"]}) in engine.calls
        assert engine.current == engine.scenes[1]["id"]
    finally:
        ws.close()


@pytest.mark.skipif(
    REAL is None or not (os.environ.get("CFA4_STUDIO_HOST") or (REAL.parent / "cfa4-studio-host").exists()),
    reason="needs a built cfa4-cli and cfa4-studio-host",
)
def test_workspace_with_the_real_engine(app: Any) -> None:
    assert REAL is not None
    engine = EngineClient(REAL)
    engine.start()
    ws = StudioWorkspace(engine, auto_start=False)
    try:
        ws.preview.backend.setCurrentIndex(ws.preview.backend.findData("software"))
        ws.resize(900, 600)
        ws.show()
        ws.add_scene("One")
        assert wait_until(app, lambda: ws.scene_list.count() == 1)
        ws.add_source("color")
        assert wait_until(app, lambda: ws.source_list.count() == 1 and ws.selected_source is not None), (
            ws.message.text()
        )
        ws.visible_box.setChecked(False)
        assert wait_until(app, lambda: ws.source_list.item(0).checkState() == QtCore.Qt.CheckState.Unchecked)
        ws.add_source("image")  # needs a file: the engine says so, the workspace shows it and stays usable
        assert wait_until(app, lambda: bool(ws.message.text()))
        assert ws.source_list.count() == 1 and engine.running
        # undo from outside (the main window's Edit menu) refreshes the lists on projectChanged
        engine.execute("edit.undo")
        engine.execute("edit.undo")
        assert wait_until(app, lambda: ws.source_list.count() == 0), "undo of the source is shown"
        ws.preview.start_button.click()
        assert wait_until(app, lambda: ws.preview._frame is not None), ws.preview.status.text()
    finally:
        ws.close()
        engine.stop()


# ----- S2: the capture sources in the workspace -----


def test_capture_source_replies_are_read_defensively() -> None:
    assert [s for s in ("camera", "screen", "audioInput", "audioOutput") if s not in SOURCE_TYPES] == []
    assert devices_of(None) == [] and devices_of({"devices": "x"}) == []
    reply = {"devices": [{"id": "/dev/v4l/by-id/a", "name": "Cam A"}, {"id": ""}, {"name": "no id"}, 7, {"id": "b"}]}
    assert devices_of(reply) == [("/dev/v4l/by-id/a", "Cam A"), ("b", "b")]
    assert level_percent(0.0) == 100 and level_percent(-60.0) == 0 and level_percent(-30.0) == 50
    assert level_percent(-200.0) == 0 and level_percent(12.0) == 100, "clamped to the bar"
    for junk in (None, "x", True, float("nan"), float("-inf")):
        assert level_percent(junk) == 0
    assert source_type_label("camera") and source_type_label("screen") != "screen"
    assert state_label("lost") and state_label("unheard-of") == "unheard-of"


def test_workspace_adds_and_shows_capture_sources(app: Any) -> None:
    engine = FakeEngine()
    engine.device_lists = {
        "camera": [{"id": "/dev/v4l/by-id/usb-A", "name": "Cam A"}, {"id": "/dev/v4l/by-id/usb-B", "name": "Cam B"}],
        "audioInput": [{"id": "mic1", "name": "Mic"}],
    }
    ws = StudioWorkspace(engine, auto_start=False)  # type: ignore[arg-type]
    try:
        ws.show()
        ws.refresh()
        ws.add_scene("Studio")
        assert wait_until(app, lambda: ws.scene_list.count() == 1)
        for kind in ("camera", "screen", "audioInput", "audioOutput"):
            action = ws.source_add.menu().findChild(QtGui.QAction, f"live_studio.source.add.{kind}")
            assert action is not None, kind
        # camera: the device list comes from the host, the choice and the mode are source fields
        ws.add_source("camera")
        assert wait_until(app, lambda: ws.source_list.count() == 1)
        combo: Any = ws.kind_widgets["device"]
        assert [combo.itemData(i) for i in range(combo.count())] == ["", "/dev/v4l/by-id/usb-A", "/dev/v4l/by-id/usb-B"]
        assert combo.currentData() == "", "no camera chosen yet"
        combo.setCurrentIndex(2)
        combo.activated.emit(2)
        assert engine.calls[-1][1]["device"] == "/dev/v4l/by-id/usb-B"
        ws.kind_widgets["fps"].setValue(30)
        assert engine.calls[-1][1]["fps"] == 30 and engine.calls[-1][1]["merge"] == "fps"
        assert ws.kind_widgets["width"].value() == 0 and ws.kind_widgets["width"].specialValueText(), (
            "0 reads Automatic"
        )
        assert ws.camera_button.isVisibleTo(ws) and ws.status_row.isVisibleTo(ws)
        assert not ws.level_bar.isVisibleTo(ws), "a camera has no level"
        # the host loses the camera: the poll shows it, in the list and in the form
        selected = ws.selected_source
        assert selected is not None
        engine.status[selected] = {"id": selected, "state": "lost", "message": "gone"}
        ws.poll_status()
        assert "gone" in ws.status_label.text()
        assert state_label("lost") in ws.source_list.item(0).toolTip()
        # a device that is not on the list any more stays shown under its own id
        engine.scenes[0]["sources"][0]["kind"]["device"] = "/dev/v4l/by-id/usb-GONE"
        ws.schedule_refresh()
        assert wait_until(app, lambda: ws.kind_widgets["device"].currentData() == "/dev/v4l/by-id/usb-GONE")
        # screen: the portal chooses the picture, the source only says what to offer
        ws.add_source("screen")
        assert wait_until(app, lambda: ws.source_list.count() == 2)
        assert "target" in ws.kind_widgets and "device" not in ws.kind_widgets and not ws.camera_button.isVisibleTo(ws)
        target: Any = ws.kind_widgets["target"]
        target.setCurrentIndex(target.findData("window"))
        target.activated.emit(target.currentIndex())
        assert engine.calls[-1][1]["target"] == "window"
        ws.kind_widgets["cursor"].setChecked(True)
        assert engine.calls[-1][1]["cursor"] is True
        # sound: the default device is the first entry, and the level bar follows the host's peak
        ws.add_source("audioInput")
        assert wait_until(app, lambda: ws.source_list.count() == 3)
        mic: Any = ws.kind_widgets["device"]
        assert mic.itemData(0) == "" and mic.findData("mic1") == 1
        selected = ws.selected_source
        assert selected is not None
        engine.status[selected] = {"id": selected, "state": "ok", "message": "", "peakDb": -30.0}
        ws.poll_status()
        assert ws.level_bar.isVisibleTo(ws) and ws.level_bar.value() == 50
        # without a running host there is no list and the status is "idle": nothing breaks
        engine.no_host = True
        ws.load_devices("audioInput")
        assert ws.kind_widgets["device"].count() == 1
        ws.add_source("audioOutput")
        assert wait_until(app, lambda: ws.source_list.count() == 4)
        ws.poll_status()
        assert state_label("idle") in ws.source_list.item(0).toolTip()
    finally:
        ws.close()


def test_workspace_adds_an_st2110_source_from_an_sdp_file(app: Any, tmp_path: Any) -> None:
    engine = FakeEngine()
    ws = StudioWorkspace(engine, auto_start=False)  # type: ignore[arg-type]
    try:
        ws.show()
        ws.refresh()
        ws.add_scene("Studio")
        assert wait_until(app, lambda: ws.scene_list.count() == 1)
        action = ws.source_add.menu().findChild(QtGui.QAction, "live_studio.source.add.st2110")
        assert action is not None and action.text() == "ST 2110…", "a file is asked for first"
        sdp_file = tmp_path / "cam.sdp"
        sdp_file.write_text("v=0\r\ns=cam\r\n", encoding="utf-8")
        sdp = ws.read_sdp(str(sdp_file))
        assert sdp == "v=0\r\ns=cam\r\n", "the text goes to the engine, not the path"
        ws.add_source("st2110", {"sdp": sdp})
        assert wait_until(app, lambda: ws.source_list.count() == 1)
        added = [params for command, params in engine.calls if command == "live.studio.source.add"]
        assert added[-1] == {"type": "st2110", "sdp": sdp}
        # the form: the Link Offset Delay (0: the receiver's default) and the file again, but no path row
        assert "path" not in ws.kind_widgets and "linkOffsetUs" in ws.kind_widgets
        box: Any = ws.kind_widgets["linkOffsetUs"]
        assert box.value() == 0 and box.specialValueText()
        box.setValue(3000)
        assert engine.calls[-1][1]["linkOffsetUs"] == 3000 and engine.calls[-1][1]["merge"] == "linkOffsetUs"
        # it has a status like a capture source
        selected = ws.selected_source
        assert selected is not None
        engine.status[selected] = {"id": selected, "state": "waiting", "message": "no complete picture has arrived yet"}
        ws.poll_status()
        assert "no complete picture" in ws.status_label.text()
        # a file that cannot be read adds nothing and says so
        count = len(engine.calls)
        assert ws.read_sdp(str(tmp_path / "missing.sdp")) is None
        big = tmp_path / "big.sdp"
        big.write_bytes(b"v" * 20000)
        assert ws.read_sdp(str(big)) is None
        assert len(engine.calls) == count and ws.hint.isVisibleTo(ws)
    finally:
        ws.close()


def test_workspace_mixer_edits_sound_sources_and_shows_their_levels(app: Any) -> None:
    engine = FakeEngine()
    ws = StudioWorkspace(engine, auto_start=False)  # type: ignore[arg-type]
    try:
        ws.show()
        ws.refresh()
        ws.add_scene("Studio")
        assert wait_until(app, lambda: ws.scene_list.count() == 1)
        ws.add_source("color")
        assert wait_until(app, lambda: ws.source_list.count() == 1)
        assert not ws.mixer.strips and ws.mixer.empty.isVisibleTo(ws), "a picture source has no strip"
        ws.add_source("audioInput")
        assert wait_until(app, lambda: len(ws.mixer.strips) == 1)
        (source_id, strip) = next(iter(ws.mixer.strips.items()))
        assert not ws.mixer.empty.isVisibleTo(ws)
        assert (strip.db.value(), strip.mute.isChecked(), strip.sync.value()) == (0.0, False, 0)

        # the fader and the box move together; a drag is one undo step
        strip.fader.setValue(-125)
        assert strip.db.value() == -12.5
        assert engine.calls[-1] == ("live.studio.source.set", {"id": source_id, "volumeDb": -12.5, "merge": "volumeDb"})
        strip.db.setValue(6.0)
        assert strip.fader.value() == 60 and engine.calls[-1][1]["volumeDb"] == 6.0
        strip.mute.click()
        assert engine.calls[-1] == ("live.studio.source.set", {"id": source_id, "muted": True})
        strip.sync.setValue(120)
        assert engine.calls[-1][1] == {"id": source_id, "syncOffsetMs": 120, "merge": "syncOffsetMs"}

        # the refresh keeps the same strip and shows the project's values without sending them back
        engine.scenes[0]["sources"][1]["mix"] = {"volumeDb": -3.0, "muted": False, "syncOffsetMs": -40}
        count = len(engine.calls)
        ws.refresh()
        assert ws.mixer.strips[source_id] is strip
        assert (strip.db.value(), strip.fader.value(), strip.sync.value()) == (-3.0, -30, -40)
        assert not strip.mute.isChecked()
        assert [c for c, _p in engine.calls[count:]] == ["live.studio.scenes"]

        # the meter follows the host's peak, also when the source is not the selected one
        ws.source_list.setCurrentRow(1)
        engine.status[source_id] = {"id": source_id, "state": "ok", "peakDb": -15.0}
        ws.poll_levels()
        assert strip.meter.value() == 75
        engine.status[source_id] = {"id": source_id, "state": "idle"}
        ws.poll_levels()
        assert strip.meter.value() == 0

        ws.source_list.setCurrentRow(0)
        ws.remove_source()
        assert wait_until(app, lambda: not ws.mixer.strips)
        assert ws.mixer.empty.isVisibleTo(ws)
    finally:
        ws.close()


def test_a_bad_mix_is_shown_as_the_default() -> None:
    assert mix_of({}) == (0.0, False, 0)
    assert mix_of({"mix": "x"}) == (0.0, False, 0)
    assert mix_of({"mix": {"volumeDb": float("nan"), "muted": 1, "syncOffsetMs": True}}) == (0.0, False, 0)
    assert mix_of({"mix": {"volumeDb": 99, "muted": True, "syncOffsetMs": 10**9}}) == (20.0, True, 20000)
