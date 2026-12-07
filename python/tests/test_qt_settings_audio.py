"""Hardware & Devices ▸ Audio Hardware on the device page pattern (CFA4-SETTINGS-HW-008 M,
docs/plans/CFA4-SETTINGS-HW-008.md §3): fake Qt audio devices; the list with the offline row, the tabs,
the Settings tab without the fields that do nothing in the Qt GUI (D2), the Test signal path and the
output mapping (D4), the input level, the voice-over's Default Input (D3) and the Overview row."""

from __future__ import annotations

import math
import os
from array import array
from typing import TYPE_CHECKING, Any, cast

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtCore, QtWidgets
else:
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)
    QtCore = pytest.importorskip("PySide6.QtCore", exc_type=ImportError)

from cfa4_qt.audio_mapping import layout, spread  # noqa: E402
from cfa4_qt.panels.settings import PreferencesDialog  # noqa: E402
from cfa4_qt.panels.settings_audio import AudioDevice, levels, sound_server, tone_signal  # noqa: E402

from test_qt_settings_hardware import SCHEMA, StubEngine  # noqa: E402

AUDIO_CATEGORY = {"id": "audioHardware", "group": "hardware", "title": "Audio Hardware", "rows": [
    {"type": "field", "field": {"key": "audioHardware.deviceClass", "label": "Device Class", "kind": {"type": "device", "list": "hosts"}}},
    {"type": "field", "field": {"key": "audioHardware.defaultInput", "label": "Default Input", "kind": {"type": "device", "list": "inputs"}}},
    {"type": "field", "field": {"key": "audioHardware.defaultOutput", "label": "Default Output", "kind": {"type": "device", "list": "outputs"}}},
    {"type": "field", "field": {"key": "audioHardware.bufferSize", "label": "I/O Buffer Size", "kind": {"type": "choice", "options": [["512", "512"]]}}},
    {"type": "field", "field": {"key": "audioHardware.sampleRate", "label": "Sample Rate", "kind": {"type": "choice", "options": [["48000", "48000"]]}}},
    {"type": "field", "field": {"key": "audioHardware.forceDocumentRate", "label": "Force", "kind": {"type": "bool"}}},
    {"type": "group", "title": "Output Mapping", "rows": [
        {"type": "field", "field": {"key": "audioHardware.mapLeft", "label": "Left", "kind": {"type": "int", "min": 0, "max": 63}}},
        {"type": "field", "field": {"key": "audioHardware.mapRight", "label": "Right", "kind": {"type": "int", "min": 0, "max": 63}}},
        {"type": "custom", "id": "outputMapping"},
    ]},
]}
DEVICES = [
    AudioDevice("alsa_output.pci", "Built-in Audio", True, True, 1, 2, 8000, 192000, ("Int16", "Float"), "48000 Hz, 2 ch, Float", "Stereo"),
    AudioDevice("alsa_output.usb", "Studio Interface", True, False, 1, 8, 44100, 96000, ("Int32", "Float"), "48000 Hz, 8 ch, Float", "Unknown"),
    AudioDevice("alsa_input.usb", "USB Mic", False, True, 1, 2, 44100, 48000, ("Float",), "48000 Hz, 1 ch, Float", "Mono"),
]


class Engine(StubEngine):
    def __init__(self, values: dict[str, Any]) -> None:
        super().__init__()
        self.values = values

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        if command == "prefs.schema" and on_reply:
            self.sent.append((command, params or {}))
            schema = {**SCHEMA, "categories": [*SCHEMA["categories"], AUDIO_CATEGORY]}
            on_reply(schema, None)
            return len(self.sent)
        return super().execute(command, params, on_reply, on_error)


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def find(d: Any, kind: Any, name: str) -> Any:
    QtWidgets.QApplication.sendPostedEvents(None, 52)  # DeferredDelete
    w = d.findChild(kind, name)
    assert w is not None, name
    return w


def values(**audio: Any) -> dict[str, Any]:
    return {"audioHardware": {"defaultOutput": "", "defaultInput": "", "mapLeft": 0, "mapRight": 1, **audio}}


def test_mapping_and_signals() -> None:
    assert layout(2, 4, 5) == (2, 0, 1)  # two-channel devices keep the stereo path
    assert layout(8, 2, 3) == (8, 2, 3)
    assert layout(8, 9, 3) == (8, 0, 1) and layout(8, 3, 3) == (8, 0, 1)  # beyond the device, or both on one: 1–2
    stereo = array("f", [0.5, -0.5, 0.25, -0.25]).tobytes()
    assert spread(stereo, 2, 0, 1) is stereo
    out = array("f")
    out.frombytes(spread(stereo, 4, 2, 3))
    assert list(out) == [0, 0, 0.5, -0.5, 0, 0, 0.25, -0.25]
    tone = array("f")
    tone.frombytes(tone_signal(48000, 0.1))
    n = len(tone) // 4
    left_first, right_first = tone[0 : 2 * n : 2], tone[1 : 2 * n : 2]
    left_then, right_then = tone[2 * n :: 2], tone[2 * n + 1 :: 2]
    assert max(map(abs, right_first)) == 0 and max(map(abs, left_then)) == 0
    peak, rms = levels(left_first)
    assert abs(peak - -18.0) < 0.1 and abs(rms - -21.0) < 0.2
    assert levels(right_then)[0] > -18.1
    assert levels(array("f", [0.0, 0.0])) == (-math.inf, -math.inf)
    assert sound_server({}, lambda _n: None) == "None found"
    assert sound_server({}, lambda _n: "libpipewire-0.3.so.0") == "PipeWire"
    assert sound_server({"QT_AUDIO_BACKEND": "alsa"}, lambda _n: None) == "ALSA"


def test_audio_page(app: Any) -> None:
    played: list[tuple[str, int, tuple[int, int, int]]] = []
    eng = Engine(values(defaultOutput="Studio Interface", defaultInput="Old Mic", mapLeft=2, mapRight=3))
    d = PreferencesDialog(None, eng, "audioHardware", audio=lambda: list(DEVICES))
    def play(dev: AudioDevice, data: bytes, rate: int, lay: tuple[int, int, int]) -> str:
        played.append((dev.name, len(data), lay))
        return ""

    d.audio.play = play
    lst = find(d, QtWidgets.QListWidget, "settings.audio.devices.list")
    texts = [lst.item(i).text() for i in range(lst.count())]
    assert texts == ["Built-in Audio\nOutput · system default", "Studio Interface\nOutput · used by CFA4", "USB Mic\nInput · system default · used by CFA4",
                     "Old Mic\nInput · offline"]
    assert find(d, QtWidgets.QLabel, "settings.audio.backend").text().startswith("Sound server: ")
    labels = [w.text() for w in find(d, QtWidgets.QWidget, "settings.audio.details").findChildren(QtWidgets.QLabel)]
    assert "8000–192000 Hz" in labels and "Int16, Float" in labels
    page = find(d, QtWidgets.QWidget, "settings.audio.devices")
    page.select("out:alsa_output.usb")
    tabs = find(d, QtWidgets.QTabWidget, "settings.audio.devices.tabs")
    tabs.setCurrentIndex(1)
    caps = [w.text() for w in find(d, QtWidgets.QWidget, "settings.audio.capabilities").findChildren(QtWidgets.QLabel)]
    assert caps.count("✓") == 3  # 48 kHz float stereo, 96 kHz, more than two channels; not recording
    tabs.setCurrentIndex(2)
    # Settings: only the fields that take effect in the Qt GUI (D2)
    assert d.findChild(QtWidgets.QComboBox, "settings.audioHardware.defaultOutput") is not None
    assert d.findChild(QtWidgets.QWidget, "settings.audioHardware.mapLeft") is not None
    for hidden in ("deviceClass", "bufferSize", "sampleRate", "forceDocumentRate"):
        assert d.findChild(QtWidgets.QWidget, f"settings.audioHardware.{hidden}") is None, hidden
    # Test on the 8-channel interface: the tone goes to outputs 3 and 4
    find(d, QtWidgets.QPushButton, "settings.audio.test").click()
    assert played == [("Studio Interface", 2 * 48000 * 2 * 4, (8, 2, 3))]
    assert "left on output 3, then right on output 4" in find(d, QtWidgets.QLabel, "settings.audio.result").text()
    assert not find(d, QtWidgets.QPushButton, "settings.audio.test").isEnabled()  # until it ends
    d.audio._done()
    # an input: three seconds measured
    d.audio.record = lambda dev, s, done: done(array("f", [0.5, -0.25, 0.0, 0.1]), "")
    find(d, QtWidgets.QWidget, "settings.audio.devices").select("in:alsa_input.usb")
    find(d, QtWidgets.QPushButton, "settings.audio.test").click()
    assert find(d, QtWidgets.QLabel, "settings.audio.result").text() == "Input level: peak -6.0 dBFS, RMS -10.9 dBFS"
    find(d, QtWidgets.QTabWidget, "settings.audio.devices.tabs").setCurrentIndex(3)
    assert "Measuring USB Mic" in find(d, QtWidgets.QLabel, "settings.audio.log").text()
    # the offline row
    find(d, QtWidgets.QWidget, "settings.audio.devices").select("offline:in:Old Mic")
    find(d, QtWidgets.QTabWidget, "settings.audio.devices.tabs").setCurrentIndex(0)
    # while the editor plays, Test is off
    d.audio.busy = lambda: True
    d.select_page("audioHardware")
    assert not find(d, QtWidgets.QPushButton, "settings.audio.test").isEnabled()
    d.close()


def test_overview_row(app: Any) -> None:
    d = PreferencesDialog(None, Engine(values(defaultOutput="Gone Speakers")), "hardwareOverview", audio=lambda: list(DEVICES))
    assert find(d, QtWidgets.QLabel, "settings.overview.audioHardware.summary").text() == "2 output(s), 1 input(s)"
    assert "Gone Speakers is not connected" in find(d, QtWidgets.QLabel, "settings.overview.audioHardware.warning").text()
    d.close()


def test_voiceover_default_input(app: Any) -> None:
    from cfa4_qt.panels.voiceover import VoiceOverRecorder

    opened: list[str] = []
    messages: list[str] = []

    def capture(name: str) -> Any:
        opened.append(name)
        raise RuntimeError("stop here")

    class StubMonitor(QtCore.QObject):
        playback_stopped = QtCore.Signal()
        playing = False

    window = QtWidgets.QWidget()
    monitor = StubMonitor(window)
    vo = VoiceOverRecorder(cast(Any, StubEngine()), monitor, window)
    vo.capture_factory = capture
    vo.devices = lambda: [("USB Mic", 2), ("Built-in", 1)]
    vo.message.connect(lambda text, _err: messages.append(text))
    vo.preferred_input = "USB Mic"
    vo._open({"settings": {"source": ""}}, None)
    vo._open({"settings": {"source": "Built-in"}}, None)  # a device chosen in the voice-over settings wins
    vo.preferred_input = "Old Mic"
    vo._open({"settings": {"source": ""}}, None)
    assert opened == ["USB Mic", "Built-in", ""]
    assert any("Old Mic is not connected" in m for m in messages)
    window.deleteLater()
