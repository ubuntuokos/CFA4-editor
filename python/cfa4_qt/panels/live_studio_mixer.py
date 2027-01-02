"""The mixer of the Live Studio workspace (CFA4-LIVE-STUDIO-001 S3): one strip per sound source of
the current scene, with a level meter, a fader, mute and the sync offset.

The mixer owns no state: the values are the engine's (``mix`` in ``live.studio.scenes``), every
change goes back as ``live.studio.source.set``, and the meters show the host's peak level.
"""

from __future__ import annotations

import math
from collections.abc import Callable
from typing import Any

from PySide6.QtCore import QSignalBlocker, Qt
from PySide6.QtWidgets import (
    QGroupBox,
    QHBoxLayout,
    QLabel,
    QProgressBar,
    QPushButton,
    QScrollArea,
    QSlider,
    QVBoxLayout,
    QWidget,
)

from ..i18n import tr
from ..interaction.spin import CalcDoubleSpinBox, CalcSpinBox

# the engine's limits (`cfa4_project::studio`, MIN/MAX_VOLUME_DB and MIN/MAX_SYNC_MS)
VOLUME_DB = (-100.0, 20.0)
SYNC_MS = (-950, 20_000)
FADER_STEPS_PER_DB = 10  # the fader is an integer slider: tenths of a dB

SetSource = Callable[[int, dict[str, Any], str | None], None]


def mix_of(src: dict[str, Any]) -> tuple[float, bool, int]:
    """``(volume dB, muted, sync offset ms)`` of a sound source; a missing or bad value is the
    engine's default (0 dB, not muted, 0 ms)."""
    mix = src.get("mix")
    mix = mix if isinstance(mix, dict) else {}
    db = mix.get("volumeDb")
    if isinstance(db, bool) or not isinstance(db, (int, float)) or not math.isfinite(db):
        db = 0.0
    sync = mix.get("syncOffsetMs")
    if isinstance(sync, bool) or not isinstance(sync, int):
        sync = 0
    return (
        min(VOLUME_DB[1], max(VOLUME_DB[0], float(db))),
        mix.get("muted") is True,
        min(SYNC_MS[1], max(SYNC_MS[0], sync)),
    )


class MixerStrip(QWidget):
    """One sound source: name, meter, fader, value in dB, mute and sync offset."""

    def __init__(self, source_id: int, set_source: SetSource, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.source_id = source_id
        self._set_source = set_source
        name = f"live_studio.mixer.{source_id}"
        self.setObjectName(name)

        self.title = QLabel(self)
        self.title.setObjectName(f"{name}.name")
        self.meter = QProgressBar(self)
        self.meter.setObjectName(f"{name}.level")
        self.meter.setRange(0, 100)
        self.meter.setTextVisible(False)
        self.meter.setToolTip(tr("Level"))
        self.fader = QSlider(Qt.Orientation.Horizontal, self)
        self.fader.setObjectName(f"{name}.fader")
        self.fader.setRange(int(VOLUME_DB[0] * FADER_STEPS_PER_DB), int(VOLUME_DB[1] * FADER_STEPS_PER_DB))
        self.fader.setPageStep(FADER_STEPS_PER_DB)
        self.fader.setToolTip(tr("Volume"))
        self.db = CalcDoubleSpinBox(self)
        self.db.setObjectName(f"{name}.db")
        self.db.setRange(*VOLUME_DB)
        self.db.setDecimals(1)
        self.db.setSuffix(" dB")
        self.db.setToolTip(tr("Volume"))
        self.mute = QPushButton(tr("Mute"), self)
        self.mute.setObjectName(f"{name}.mute")
        self.mute.setCheckable(True)
        self.sync = CalcSpinBox(self)
        self.sync.setObjectName(f"{name}.sync")
        self.sync.setRange(*SYNC_MS)
        self.sync.setSuffix(" ms")
        self.sync.setToolTip(tr("Sync offset (ms)"))

        layout = QVBoxLayout(self)
        layout.setContentsMargins(0, 0, 0, 0)
        head = QHBoxLayout()
        head.addWidget(self.title, 1)
        head.addWidget(self.mute)
        head.addWidget(self.sync)
        layout.addLayout(head)
        layout.addWidget(self.meter)
        row = QHBoxLayout()
        row.addWidget(self.fader, 1)
        row.addWidget(self.db)
        layout.addLayout(row)

        self.fader.valueChanged.connect(lambda v: self._volume(v / FADER_STEPS_PER_DB))
        self.db.valueChanged.connect(self._volume)
        self.mute.toggled.connect(lambda on: self._set_source(self.source_id, {"muted": bool(on)}, None))
        self.sync.valueChanged.connect(
            lambda v: self._set_source(self.source_id, {"syncOffsetMs": int(v)}, "syncOffsetMs")
        )

    def _volume(self, db: float) -> None:
        """The fader or the box moved: keep the two together and send one value (a drag is one undo
        step)."""
        with QSignalBlocker(self.fader), QSignalBlocker(self.db):
            self.fader.setValue(round(db * FADER_STEPS_PER_DB))
            self.db.setValue(db)
        self._set_source(self.source_id, {"volumeDb": round(float(db), 1)}, "volumeDb")

    def load(self, src: dict[str, Any]) -> None:
        """Show the project's values; a control the user is holding is left alone."""
        db, muted, sync = mix_of(src)
        self.title.setText(str(src.get("name", "")))
        with QSignalBlocker(self.fader), QSignalBlocker(self.db), QSignalBlocker(self.mute), QSignalBlocker(self.sync):
            if not self.fader.isSliderDown():
                self.fader.setValue(round(db * FADER_STEPS_PER_DB))
            if not self.db.hasFocus():
                self.db.setValue(db)
            self.mute.setChecked(muted)
            if not self.sync.hasFocus():
                self.sync.setValue(sync)


class StudioMixer(QGroupBox):
    """The strips of the current scene's sound sources."""

    def __init__(self, set_source: SetSource, parent: QWidget | None = None) -> None:
        super().__init__(tr("Mixer"), parent)
        self.setObjectName("live_studio.mixer")
        self._set_source = set_source
        self.strips: dict[int, MixerStrip] = {}
        self.empty = QLabel(tr("This scene has no audio input or output source."), self)
        self.empty.setObjectName("live_studio.mixer.empty")
        self.empty.setWordWrap(True)
        body = QWidget(self)
        self._rows = QVBoxLayout(body)
        self._rows.addWidget(self.empty)
        self._rows.addStretch(1)
        scroll = QScrollArea(self)
        scroll.setObjectName("live_studio.mixer.scroll")
        scroll.setWidgetResizable(True)
        scroll.setWidget(body)
        layout = QVBoxLayout(self)
        layout.addWidget(scroll)

    def show_sources(self, sources: list[dict[str, Any]]) -> None:
        """One strip per source, in the order given. Strips are kept while their source stays, so a
        drag is not interrupted by the refresh that follows each change."""
        ids = [s["id"] for s in sources]
        for source_id in [i for i in self.strips if i not in ids]:
            strip = self.strips.pop(source_id)
            self._rows.removeWidget(strip)
            strip.hide()
            strip.deleteLater()
        for row, src in enumerate(sources):
            current = self.strips.get(src["id"])
            if current is None:
                current = self.strips[src["id"]] = MixerStrip(src["id"], self._set_source, self)
            if self._rows.indexOf(current) != row:
                self._rows.insertWidget(row, current)
            current.load(src)
        self.empty.setVisible(not sources)

    def set_level(self, source_id: int, percent: int) -> None:
        strip = self.strips.get(source_id)
        if strip is not None:
            strip.meter.setValue(percent)
