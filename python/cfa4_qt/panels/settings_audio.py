"""Hardware & Devices ▸ **Audio Hardware** on the device page pattern (CFA4-SETTINGS-HW-008 M,
``docs/plans/CFA4-SETTINGS-HW-008.md`` §3).

* The devices come from Qt's ``QMediaDevices`` (outputs and inputs, read only) and follow
  ``audioOutputsChanged`` / ``audioInputsChanged`` (a USB sound card plugged in or out). A device the
  settings name that is not connected now stays as an "offline" row.
* Header: Detect Again, Test, the time of the last detection, the sound server (PipeWire, the PulseAudio
  fallback ``audio_backend`` chose, or another) and that playback runs at the media's sample rate.
* Tabs: Details (description, id, channels, sample rates, sample formats, preferred format), Capabilities
  (48 kHz stereo float playback, 96 kHz, more than two output channels, recording), Settings (the CFA4
  fields that take effect in the Qt GUI: Default Output, Default Input, Output Mapping, and any other row
  the engine adds; Device Class, I/O Buffer Size, Sample Rate and Force document rate are left out, D2),
  Diagnostics (a time-stamped log).
* Test: an output plays a 1 kHz tone at −18 dBFS, one second on the left, one on the right, through the
  output mapping (D4); an input is measured for three seconds (peak and RMS). Nothing on the system
  changes; the button is off while the editor plays.

``layout`` and ``spread`` place the programme's left and right on a device with more than two channels
(``audioHardware.mapLeft`` / ``mapRight``, D4); the monitors use them too.

Object names: ``settings.audio.devices`` (``.list``, ``.tabs``, ``.tab.<key>``, ``.empty``),
``settings.audio.refresh``, ``settings.audio.test``, ``settings.audio.backend``, ``settings.audio.detected``,
``settings.audio.details``, ``settings.audio.capabilities``, ``settings.audio.result``, ``settings.audio.log``.
"""

from __future__ import annotations

import ctypes.util
import datetime
import math
import os
from array import array
from collections.abc import Callable
from dataclasses import dataclass
from typing import Any

from PySide6.QtCore import QObject, QTimer
from PySide6.QtWidgets import QHBoxLayout, QLabel, QPushButton, QVBoxLayout, QWidget

from ..audio_mapping import layout, spread
from ..i18n import fmt, tr
from .device_page import CAPABILITIES, DETAILS, DIAGNOSTICS, SETTINGS, DeviceEntry, DevicePage, rows_widget
from ..design import scale

AUDIO_PAGE = "audioHardware"
# the Qt GUI does not use these (D2): they stay in the schema for egui
HIDDEN_KEYS = frozenset({"audioHardware.deviceClass", "audioHardware.bufferSize", "audioHardware.sampleRate", "audioHardware.forceDocumentRate"})
LOG_LINES = 200
TEST_TONE_HZ = 1000.0
TEST_TONE_DBFS = -18.0
TEST_INPUT_S = 3.0


@dataclass(frozen=True)
class AudioDevice:
    id: str
    name: str
    output: bool
    default: bool = False
    min_channels: int = 0
    max_channels: int = 0
    min_rate: int = 0
    max_rate: int = 0
    formats: tuple[str, ...] = ()
    preferred: str = ""
    config: str = ""
    online: bool = True

    @property
    def key(self) -> str:
        return ("out:" if self.output else "in:") + (self.id or self.name)


def _format_name(f: Any) -> str:
    return str(getattr(f, "name", f)).replace("SampleFormat.", "")


def audio_devices() -> list[AudioDevice]:
    """The outputs and inputs Qt reports; [] without Qt Multimedia."""
    try:
        from PySide6.QtMultimedia import QMediaDevices
    except ImportError:
        return []
    out: list[AudioDevice] = []
    for output, devs, default in ((True, QMediaDevices.audioOutputs(), QMediaDevices.defaultAudioOutput()),
                                  (False, QMediaDevices.audioInputs(), QMediaDevices.defaultAudioInput())):
        for d in devs:
            pf = d.preferredFormat()
            preferred = f"{pf.sampleRate()} Hz, {pf.channelCount()} ch, {_format_name(pf.sampleFormat())}" if pf.isValid() else ""
            out.append(AudioDevice(bytes(d.id().data()).decode("utf-8", "replace"), d.description(), output,
                                   not default.isNull() and d.id() == default.id(), d.minimumChannelCount(), d.maximumChannelCount(),
                                   d.minimumSampleRate(), d.maximumSampleRate(), tuple(_format_name(f) for f in d.supportedSampleFormats()),
                                   preferred, _format_name(d.channelConfiguration())))
    return out


def sound_server(environ: dict[str, str] | None = None, find_library: Callable[[str], str | None] = ctypes.util.find_library) -> str:
    """Which sound server Qt Multimedia talks to (``audio_backend`` sets the fallback)."""
    from .. import audio_backend

    env = dict(os.environ) if environ is None else environ
    chosen = env.get("QT_AUDIO_BACKEND", "").strip()
    if chosen == audio_backend.FALLBACK and audio_backend.last_choice == audio_backend.FALLBACK:
        return tr("PulseAudio fallback (PipeWire cannot start here)")
    if chosen and chosen != "pipewire":
        return {"pulseaudio": "PulseAudio", "alsa": "ALSA"}.get(chosen, chosen)
    if find_library("pipewire-0.3"):
        return "PipeWire"
    return tr("None found")


def tone_signal(rate: int, seconds: float = 1.0) -> bytes:
    """Stereo float32: ``seconds`` of 1 kHz at −18 dBFS on the left, then as long on the right."""
    n = max(1, int(rate * seconds))
    amp = 10 ** (TEST_TONE_DBFS / 20)
    buf = array("f", bytes(4 * 2 * 2 * n))
    for i in range(n):
        v = amp * math.sin(2 * math.pi * TEST_TONE_HZ * i / rate)
        buf[2 * i] = v
        buf[2 * (n + i) + 1] = v
    return buf.tobytes()


def levels(samples: array[float]) -> tuple[float, float]:
    """Peak and RMS of float samples in dBFS (−inf for silence)."""
    if not samples:
        return -math.inf, -math.inf
    peak = max(abs(x) for x in samples)
    rms = math.sqrt(sum(x * x for x in samples) / len(samples))

    def db(v: float) -> float:
        return 20 * math.log10(v) if v > 0 else -math.inf

    return db(peak), db(rms)


def _db_text(v: float) -> str:
    return "−∞ dBFS" if v == -math.inf else f"{v:.1f} dBFS"


class AudioPages(QObject):
    """The page's data and its Test. ``values()`` is the dialog's draft; ``busy()`` says whether the
    editor plays (Test is off then); ``changed(page)`` runs when something to show changed."""

    def __init__(self, parent: QObject | None, changed: Callable[[str], None], devices_fn: Callable[[], list[AudioDevice]] = audio_devices,
                 values: Callable[[], dict[str, Any]] = dict, server: Callable[[], str] = sound_server) -> None:
        super().__init__(parent)
        self.changed = changed
        self.devices_fn = devices_fn
        self.values = values
        self.server = server
        self.devices: list[AudioDevice] | None = None
        self.detected = ""
        self.log: list[str] = []
        self.selected = ""
        self.result = ""
        self.busy: Callable[[], bool] = lambda: False
        self.testing = False
        # the test's output and input: (device, stereo float32 bytes) -> None and (device, seconds, done(samples))
        self.play: Callable[[AudioDevice, bytes, int, tuple[int, int, int]], Any] = play_tone
        self.record: Callable[[AudioDevice, float, Callable[[array[float] | None, str], None]], Any] = record_level
        self._watching = False
        self._test_obj: Any = None

    def value(self, key: str) -> Any:
        cur: Any = self.values() or {}
        for part in key.split("."):
            cur = cur.get(part) if isinstance(cur, dict) else None
        return cur

    def load(self, page: str, refresh: bool = False) -> None:
        if page != AUDIO_PAGE or (self.devices is not None and not refresh):
            return
        self._read()
        self._watch()

    def _read(self) -> None:
        try:
            self.devices = self.devices_fn()
        except Exception as e:  # noqa: BLE001 - a broken multimedia backend must not take the dialog down
            self.devices = []
            self._note(fmt("Reading the audio devices failed: {error}", error=str(e)))
        self.detected = datetime.datetime.now().strftime("%H:%M:%S")
        outs = sum(d.output for d in self.devices)
        self._note(fmt("{outputs} output(s), {inputs} input(s) found", outputs=outs, inputs=len(self.devices) - outs))
        self.changed(AUDIO_PAGE)

    def _watch(self) -> None:
        if self._watching:
            return
        self._watching = True
        try:
            from PySide6.QtMultimedia import QMediaDevices
        except ImportError:
            return
        self._media = QMediaDevices(self)
        self._media.audioOutputsChanged.connect(self._read)
        self._media.audioInputsChanged.connect(self._read)

    def _note(self, text: str) -> None:
        self.log.append(f"{datetime.datetime.now().strftime('%H:%M:%S')}  {text}")
        del self.log[:-LOG_LINES]

    def note(self, text: str) -> None:
        """A line from elsewhere in this session (a monitor's "Audio output is not responding")."""
        self._note(text)
        self.changed(AUDIO_PAGE)

    def rows(self) -> list[AudioDevice]:
        """The devices, then an offline row for each configured device that is not connected."""
        devs = list(self.devices or [])
        for key, output in (("audioHardware.defaultOutput", True), ("audioHardware.defaultInput", False)):
            name = self.value(key)
            if isinstance(name, str) and name and not any(d.name == name and d.output == output for d in devs):
                devs.append(AudioDevice("", name, output, online=False))
        return devs

    def used(self, d: AudioDevice) -> bool:
        """Whether CFA4 plays (records) through it: the Default Output (Input), else the system default."""
        name = self.value("audioHardware.defaultOutput" if d.output else "audioHardware.defaultInput")
        if isinstance(name, str) and name and any(x.name == name and x.output == d.output for x in self.devices or []):
            return d.name == name
        return d.default

    # ----- the page -----
    def page(self, parent: QWidget, label: Callable[..., QLabel], settings_tab: Callable[[QWidget], QWidget]) -> QWidget:
        box = QWidget(parent)
        col = QVBoxLayout(box)
        col.setContentsMargins(0, 0, 0, 0)
        col.setSpacing(scale.px(8))
        head = QHBoxLayout()
        refresh = QPushButton(tr("Detect Again"), box)
        refresh.setObjectName("settings.audio.refresh")
        refresh.setAutoDefault(False)
        refresh.clicked.connect(lambda _c=False: self.load(AUDIO_PAGE, refresh=True))
        head.addWidget(refresh)
        test = QPushButton(tr("Test"), box)
        test.setObjectName("settings.audio.test")
        test.setAutoDefault(False)
        busy = self.busy()
        test.setEnabled(not busy and not self.testing and bool(self.rows()))
        test.setToolTip(tr("Stop playback to test a device.") if busy else "")
        test.clicked.connect(lambda _c=False: self.test())
        head.addWidget(test)
        head.addWidget(label(box, fmt("Last detected: {time}", time=self.detected) if self.detected else tr("Detecting…"), "settings.audio.detected", dim=True))
        head.addStretch(1)
        col.addLayout(head)
        col.addWidget(label(box, fmt("Sound server: {server}", server=self.server()), "settings.audio.backend"))
        col.addWidget(label(box, tr("Playback runs at the sample rate of the media; the buffer follows the sound server."), dim=True))
        if self.result:
            col.addWidget(label(box, self.result, "settings.audio.result"))
        entries = []
        for d in self.rows():
            parts = [tr("Output") if d.output else tr("Input")]
            if not d.online:
                parts.append(tr("offline"))
            if d.default:
                parts.append(tr("system default"))
            if d.online and self.used(d):
                parts.append(tr("used by CFA4"))
            entries.append(DeviceEntry(d.key if d.online else "offline:" + d.key, d.name, " · ".join(parts), warn=not d.online))
        devices = DevicePage(box, "settings.audio.devices", entries, lambda k, e, p: self._tab(k, e, p, label, settings_tab),
                             (DETAILS, CAPABILITIES, SETTINGS, DIAGNOSTICS), self.selected, lambda i: setattr(self, "selected", i),
                             tr("No audio device found: playback is silent."))
        # the Settings tab holds the fields and the output mapping: room for them without a scroll bar
        if devices.list is not None:
            devices.list.setMinimumHeight(max(devices.list.minimumHeight(), 340))
        col.addWidget(devices)
        return box

    def _device(self, key: str) -> AudioDevice | None:
        return next((d for d in self.rows() if (d.key if d.online else "offline:" + d.key) == key), None)

    def _tab(self, key: str, e: DeviceEntry, parent: QWidget, label: Callable[..., QLabel], settings_tab: Callable[[QWidget], QWidget]) -> QWidget:
        if key == "settings":
            return settings_tab(parent)
        if key == "diagnostics":
            return label(parent, "\n".join(self.log) or tr("Nothing to report."), "settings.audio.log")
        d = self._device(e.id)
        if d is None or not d.online:
            return label(parent, tr("Not connected now. The setting is kept; the system default plays until it is back."), dim=True)
        if key == "details":
            return rows_widget(parent, [(tr("Description"), d.name), (tr("Device"), d.id), (tr("Direction"), tr("Output") if d.output else tr("Input")),
                                        (tr("Channels"), f"{d.min_channels}–{d.max_channels}"), (tr("Sample rate"), f"{d.min_rate}–{d.max_rate} Hz"),
                                        (tr("Sample formats"), ", ".join(d.formats) or tr("Not known")), (tr("Preferred format"), d.preferred or tr("Not known")),
                                        (tr("Channel configuration"), d.config or tr("Not known"))], "settings.audio.details")
        floats = "Float" in d.formats

        def mark(ok: bool) -> str:
            return "✓" if ok else "✗"

        rows = [(tr("Playback at 48 kHz, stereo, float"), mark(d.output and floats and d.min_rate <= 48000 <= d.max_rate and d.max_channels >= 2)),
                (tr("96 kHz"), mark(d.min_rate <= 96000 <= d.max_rate)),
                (tr("More than two output channels"), mark(d.output and d.max_channels > 2)),
                (tr("Recording"), mark(not d.output))]
        return rows_widget(parent, rows, "settings.audio.capabilities")

    # ----- Test -----
    def test(self) -> None:
        """Test the selected device (or the one CFA4 plays through)."""
        if self.testing or self.busy():
            return
        d = self._device(self.selected) if self.selected else None
        if d is None:
            d = next((x for x in self.devices or [] if x.output and self.used(x)), None) or next(iter(self.devices or []), None)
        if d is None or not d.online:
            self.result = tr("No connected device to test.")
            self.changed(AUDIO_PAGE)
            return
        self.testing = True
        if d.output:
            left = int(self.value("audioHardware.mapLeft") or 0)
            right = int(self.value("audioHardware.mapRight") or 1)
            lay = layout(d.max_channels, left, right)
            self.result = fmt("Playing a 1 kHz tone at −18 dBFS on {name}: left on output {l}, then right on output {r}.",
                              name=d.name, l=lay[1] + 1, r=lay[2] + 1)
            self._note(self.result)
            err = self.play(d, tone_signal(48000), 48000, lay)
            self._finish_later(2300, err if isinstance(err, str) else "")
        else:
            self.result = fmt("Measuring {name} for 3 seconds…", name=d.name)
            self._note(self.result)
            self.record(d, TEST_INPUT_S, self._measured)
        self.changed(AUDIO_PAGE)

    def _finish_later(self, ms: int, error: str) -> None:
        if error:
            self.testing = False
            self.result = fmt("The test failed: {error}", error=error)
            self._note(self.result)
            self.changed(AUDIO_PAGE)
            return
        QTimer.singleShot(ms, self._done)

    def _done(self) -> None:
        self.testing = False
        self.changed(AUDIO_PAGE)

    def _measured(self, samples: array[float] | None, error: str) -> None:
        self.testing = False
        if samples is None:
            self.result = fmt("The test failed: {error}", error=error)
        else:
            peak, rms = levels(samples)
            self.result = fmt("Input level: peak {peak}, RMS {rms}", peak=_db_text(peak), rms=_db_text(rms))
        self._note(self.result)
        self.changed(AUDIO_PAGE)


def _qt_device(d: AudioDevice) -> Any:
    from PySide6.QtMultimedia import QMediaDevices

    devs = QMediaDevices.audioOutputs() if d.output else QMediaDevices.audioInputs()
    return next((x for x in devs if x.description() == d.name), None)


_RUNNING: list[Any] = []  # the test's sink or source, alive until it ends


def play_tone(d: AudioDevice, tone: bytes, rate: int, lay: tuple[int, int, int]) -> str:
    """Play the stereo ``tone`` on ``d`` through the output mapping; an error text, or ""."""
    try:
        from PySide6.QtMultimedia import QAudioFormat, QAudioSink
    except ImportError:
        return tr("Qt Multimedia is not available")
    dev = _qt_device(d)
    if dev is None:
        return tr("The device is gone.")
    channels, left, right = lay
    f = QAudioFormat()
    f.setSampleRate(rate)
    f.setChannelCount(channels)
    f.setSampleFormat(QAudioFormat.SampleFormat.Float)
    if not dev.isFormatSupported(f):
        channels, left, right = 2, 0, 1
        f.setChannelCount(2)
        if not dev.isFormatSupported(f):
            return tr("The device does not take 48 kHz float.")
    data = spread(tone, channels, left, right)
    sink = QAudioSink(dev, f)
    sink.setBufferSize(len(data))
    io = sink.start()
    if io is None:
        return tr("The device could not be opened.")
    io.write(data)
    _RUNNING.append(sink)

    def stop() -> None:
        sink.stop()
        if sink in _RUNNING:
            _RUNNING.remove(sink)

    QTimer.singleShot(2200, stop)
    return ""


def record_level(d: AudioDevice, seconds: float, done: Callable[[array[float] | None, str], None]) -> None:
    """Record ``seconds`` from ``d`` and hand the float samples to ``done``."""
    try:
        from PySide6.QtMultimedia import QAudioFormat, QAudioSource
    except ImportError:
        done(None, tr("Qt Multimedia is not available"))
        return
    dev = _qt_device(d)
    if dev is None:
        done(None, tr("The device is gone."))
        return
    f = dev.preferredFormat()
    f.setSampleFormat(QAudioFormat.SampleFormat.Float)
    if not dev.isFormatSupported(f):
        done(None, tr("The device does not record float samples."))
        return
    source = QAudioSource(dev, f)
    io = source.start()
    if io is None:
        done(None, tr("The device could not be opened."))
        return
    got = bytearray()
    io.readyRead.connect(lambda: got.extend(bytes(io.readAll().data())))
    _RUNNING.append(source)

    def stop() -> None:
        got.extend(bytes(io.readAll().data()))
        source.stop()
        if source in _RUNNING:
            _RUNNING.remove(source)
        samples = array("f")
        samples.frombytes(bytes(got[: len(got) // 4 * 4]))
        done(samples, "")

    QTimer.singleShot(int(seconds * 1000), stop)


__all__ = ["AUDIO_PAGE", "AudioDevice", "AudioPages", "HIDDEN_KEYS", "audio_devices", "layout", "levels", "sound_server", "spread", "tone_signal"]
