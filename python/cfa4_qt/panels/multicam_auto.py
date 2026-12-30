"""Clip ▸ Multi-Camera ▸ Automatic Switching…: the camera follows whoever speaks.

Everything is the engine's (``multicam.autoSwitch``): the dialog assigns a camera to each
microphone or transcript speaker, shows the proposed cuts and applies them as one undo step.
Listening to the microphones is a background job the dialog follows with ``jobs.list`` and stops
with ``jobs.cancel``.

Automation ids: ``autoSwitch.source.<microphones|speakers>``, ``autoSwitch.track.<n>``,
``autoSwitch.speaker.<n>``, ``autoSwitch.wide``, ``autoSwitch.minShot``, ``autoSwitch.preRoll``,
``autoSwitch.preview``, ``autoSwitch.progress``, ``autoSwitch.summary``, ``autoSwitch.cuts``,
``autoSwitch.apply``, ``autoSwitch.cancel``.
"""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from PySide6.QtCore import QTimer
from PySide6.QtWidgets import (
    QButtonGroup,
    QComboBox,
    QDialog,
    QDoubleSpinBox,
    QFormLayout,
    QHBoxLayout,
    QLabel,
    QListWidget,
    QProgressBar,
    QPushButton,
    QRadioButton,
    QVBoxLayout,
    QWidget,
)

from ..design import content_panels as CP
from ..engine import EngineClient
from ..i18n import fmt, tr
from ..timecode import drop_frame, format_timecode, frame_ticks
from ..interaction.spin import CalcDoubleSpinBox

COMMAND = "multicam.autoSwitch"


def _whole(value: Any) -> int | None:
    return value if isinstance(value, int) and not isinstance(value, bool) else None


class AutoSwitchDialog(QDialog):
    def __init__(self, parent: QWidget, engine: EngineClient, settings: Any, done: Callable[[str], None]) -> None:
        super().__init__(parent)
        self.setObjectName("autoSwitch")
        self.setWindowTitle(tr("Automatic Switching"))
        self.engine = engine
        self.settings = settings
        self.done_message = done
        self.clip: int | None = None
        self._job: int | None = None
        # the finished analysis and the microphone assignment it listened to
        self._heard: tuple[int, list[dict[str, int]]] | None = None
        self._ready = False
        self.tracks: dict[int, QComboBox] = {}
        self.speakers: dict[str, QComboBox] = {}

        lay = QVBoxLayout(self)
        row = QHBoxLayout()
        self.source_group = QButtonGroup(self)
        self.by_microphone = QRadioButton(tr("Separate microphones"), self)
        self.by_microphone.setObjectName("autoSwitch.source.microphones")
        self.by_speaker = QRadioButton(tr("Transcript speakers (less accurate)"), self)
        self.by_speaker.setObjectName("autoSwitch.source.speakers")
        for choice in (self.by_microphone, self.by_speaker):
            self.source_group.addButton(choice)
            row.addWidget(choice)
        row.addStretch(1)
        lay.addLayout(row)

        self.track_box = QWidget(self)
        self.track_form = QFormLayout(self.track_box)
        lay.addWidget(self.track_box)
        self.speaker_box = QWidget(self)
        self.speaker_form = QFormLayout(self.speaker_box)
        lay.addWidget(self.speaker_box)

        form = QFormLayout()
        self.wide = QComboBox(self)
        self.wide.setObjectName("autoSwitch.wide")
        form.addRow(tr("Wide camera:"), self.wide)
        self.min_shot = self._seconds("autoSwitch.minShot", 2.0, 600.0)
        form.addRow(tr("Shortest shot (s):"), self.min_shot)
        self.pre_roll = self._seconds("autoSwitch.preRoll", 0.25, 10.0)
        form.addRow(tr("Cut before speech (s):"), self.pre_roll)
        lay.addLayout(form)

        self.progress = QProgressBar(self)
        self.progress.setObjectName("autoSwitch.progress")
        self.progress.setRange(0, 1000)
        self.progress.hide()
        lay.addWidget(self.progress)
        self.summary = QLabel("", self)
        self.summary.setObjectName("autoSwitch.summary")
        self.summary.setWordWrap(True)
        lay.addWidget(self.summary)
        self.cuts = QListWidget(self)
        self.cuts.setObjectName("autoSwitch.cuts")
        lay.addWidget(self.cuts)

        buttons = QHBoxLayout()
        buttons.addStretch(1)
        self.preview_button = QPushButton(tr("Preview"), self)
        self.preview_button.setObjectName("autoSwitch.preview")
        self.preview_button.clicked.connect(self.preview)
        self.apply_button = QPushButton(tr("Apply"), self)
        self.apply_button.setObjectName("autoSwitch.apply")
        self.apply_button.clicked.connect(self.apply)
        cancel = QPushButton(tr("Cancel"), self)
        cancel.setObjectName("autoSwitch.cancel")
        cancel.clicked.connect(self.reject)
        for button in (self.preview_button, self.apply_button, cancel):
            buttons.addWidget(button)
        lay.addLayout(buttons)

        self._timer = QTimer(self)
        self._timer.setInterval(200)
        self._timer.timeout.connect(self._poll)
        self.by_microphone.setChecked(True)
        self.source_group.buttonToggled.connect(lambda *_a: self._source_changed())
        self.min_shot.valueChanged.connect(lambda _v: self._changed())
        self.pre_roll.valueChanged.connect(lambda _v: self._changed())
        self.wide.currentIndexChanged.connect(lambda _i: self._changed())
        self._source_changed()
        engine.execute(COMMAND, {"preview": True}, on_reply=lambda r, _b: self._load(r), on_error=self._fail)

    def _seconds(self, name: str, value: float, maximum: float) -> QDoubleSpinBox:
        box = CalcDoubleSpinBox(self)
        box.setObjectName(name)
        box.setRange(0.0, maximum)
        box.setSingleStep(0.25)
        box.setValue(value)
        return box

    def _load(self, result: Any) -> None:
        if not isinstance(result, dict):
            return
        self.clip = _whole(result.get("clip"))
        cameras = [(int(c["camera"]), str(c.get("name") or "")) for c in result.get("cameras") or [] if _whole(c.get("camera")) is not None]

        def combo(name: str, empty: str, selected: int = 0) -> QComboBox:
            box = QComboBox(self)
            box.setObjectName(name)
            box.addItem(empty, None)
            for number, label in cameras:
                box.addItem(label or str(number), number)
            box.setCurrentIndex(selected)
            box.currentIndexChanged.connect(lambda _i: self._changed())
            return box

        for track in result.get("tracks") or []:
            index = _whole(track.get("track"))
            if index is None:
                continue
            box = combo(f"autoSwitch.track.{index}", tr("Not a microphone"))
            self.tracks[index] = box
            self.track_form.addRow(str(track.get("name") or index + 1), box)
        for n, speaker in enumerate(str(s) for s in result.get("speakers") or []):
            box = combo(f"autoSwitch.speaker.{n}", tr("No camera"), min(n + 1, len(cameras)))
            self.speakers[speaker] = box
            self.speaker_form.addRow(speaker, box)
        self.wide.blockSignals(True)
        self.wide.addItem(tr("None (keep the shot)"), None)
        for number, label in cameras:
            self.wide.addItem(label or str(number), number)
        self.wide.blockSignals(False)
        self.by_speaker.setEnabled(bool(self.speakers))
        if not self.speakers:
            self.by_speaker.setToolTip(tr("The multi-camera source has no transcript with speakers."))
        self._changed()

    def _microphones(self) -> list[dict[str, int]]:
        return [{"track": t, "camera": int(b.currentData())} for t, b in self.tracks.items() if b.currentData() is not None]

    def _speaker_map(self) -> list[dict[str, Any]]:
        return [{"speaker": s, "camera": int(b.currentData())} for s, b in self.speakers.items() if b.currentData() is not None]

    def params(self) -> dict[str, Any]:
        p: dict[str, Any] = {"minShotSeconds": self.min_shot.value(), "preRollSeconds": self.pre_roll.value()}
        if self.clip is not None:
            p["clips"] = [self.clip]
        if self.wide.currentData() is not None:
            p["wide"] = {"camera": int(self.wide.currentData())}
        if self.by_speaker.isChecked():
            p["speakers"] = self._speaker_map()
        elif self._heard is not None and self._heard[1] == self._microphones():
            p["job"] = self._heard[0]
        else:
            p["microphones"] = self._microphones()
        return p

    def _assigned(self) -> bool:
        return bool(self._speaker_map() if self.by_speaker.isChecked() else self._microphones())

    def _source_changed(self) -> None:
        self.track_box.setVisible(self.by_microphone.isChecked())
        self.speaker_box.setVisible(self.by_speaker.isChecked())
        self._changed()

    def _changed(self) -> None:
        """A choice changed: what was previewed is no longer what would be applied."""
        self._ready = False
        self.cuts.clear()
        self.summary.setStyleSheet("")
        self.summary.setText("")
        self._enable()

    def _enable(self) -> None:
        self.preview_button.setEnabled(self._job is None and self.clip is not None and self._assigned())
        self.apply_button.setEnabled(self._job is None and self._ready)

    def _fail(self, message: str) -> None:
        self._timer.stop()
        self._job = None
        self.progress.hide()
        self._enable()
        self.summary.setStyleSheet(f"color: {CP.ERROR_SALMON};")
        self.summary.setText(message)

    def preview(self) -> None:
        self._changed()
        params = self.params()
        if "microphones" not in params:
            self._request_preview(params)
            return
        mics = params["microphones"]

        def started(result: Any, _blob: bytes | None) -> None:
            job = _whole(result.get("job")) if isinstance(result, dict) else None
            if job is None:
                self._fail(tr("Analysis failed."))
                return
            self._job = job
            self._heard = (job, mics)
            self.progress.setValue(0)
            self.progress.show()
            self._enable()
            self._timer.start()

        self.preview_button.setEnabled(False)
        self.summary.setText(tr("Analyzing…"))
        self.engine.execute(COMMAND, {**params, "background": True}, on_reply=started, on_error=self._fail)

    def _request_preview(self, params: dict[str, Any]) -> None:
        def got(result: Any, _blob: bytes | None) -> None:
            if isinstance(result, dict):
                self._show(result)

        self.engine.execute(COMMAND, {**params, "preview": True}, on_reply=got, on_error=self._fail)

    def _poll(self) -> None:
        job = self._job
        if job is None:
            return

        def got(result: Any, _blob: bytes | None) -> None:
            if self._job != job or not isinstance(result, list):
                return
            mine = next((j for j in result if isinstance(j, dict) and j.get("id") == job), None)
            if mine is None:
                self._heard = None
                self._fail(tr("Analysis failed."))
                return
            fraction = mine.get("progress")
            if isinstance(fraction, (int, float)) and not isinstance(fraction, bool):
                self.progress.setValue(round(max(0.0, min(1.0, float(fraction))) * 1000))
            if not mine.get("finished"):
                return
            self._timer.stop()
            self._job = None
            self.progress.hide()
            res = mine.get("result")
            if isinstance(res, dict) and res.get("error"):
                self._heard = None
                self._fail(str(res["error"]))
                return
            self._enable()
            self._request_preview(self.params())

        self.engine.execute("jobs.list", {}, on_reply=got, on_error=lambda _m: None)

    def _show(self, result: dict[str, Any]) -> None:
        cuts = [c for c in result.get("cuts") or [] if isinstance(c, dict)]
        length = frame_ticks(self.settings)
        self.cuts.clear()
        start = result.get("start")
        if isinstance(start, dict):
            self.cuts.addItem(fmt("Starts on {camera}", camera=str(start.get("name") or "")))
        for cut in cuts:
            at = format_timecode(int(cut.get("time") or 0), length, drop_frame(self.settings))
            self.cuts.addItem(f"{at}  {cut.get('name') or ''}")
        self.summary.setStyleSheet("")
        self.summary.setText(fmt("{n} cut(s)", n=len(cuts)) if cuts else tr("No cuts: nobody speaks long enough to switch."))
        self._ready = True
        self._enable()

    def apply(self) -> None:
        def done(result: Any, _blob: bytes | None) -> None:
            cuts = result.get("cuts") if isinstance(result, dict) else None
            self.done_message(fmt("{n} cut(s)", n=len(cuts) if isinstance(cuts, list) else 0))
            self.accept()

        self.apply_button.setEnabled(False)
        self.engine.execute(COMMAND, self.params(), on_reply=done, on_error=self._fail)

    def done(self, result: int) -> None:
        self._timer.stop()
        if self._job is not None:
            self.engine.execute("jobs.cancel", {"job": self._job}, on_error=lambda _m: None)
            self._job = None
        super().done(result)
