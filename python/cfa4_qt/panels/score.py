"""Music Score: the score of the active sequence (CFA4-AUDIO-LAYER-MASTER-PLAN-001, M4). The
engine holds it (``score.*``), every change is one undo step; this panel shows one track as a
Piano Roll or as sheet music and imports or exports MIDI and MusicXML files."""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import Qt, QTimer, Signal
from PySide6.QtGui import QShowEvent
from PySide6.QtWidgets import (
    QComboBox,
    QDoubleSpinBox,
    QFileDialog,
    QHBoxLayout,
    QLabel,
    QPushButton,
    QScrollArea,
    QTabWidget,
    QVBoxLayout,
    QWidget,
)

from ..design import scale
from ..engine import EngineClient
from ..i18n import tr
from .score_time import DEFAULT_US, tempo_segments, ticks
from .score_views import PianoRoll, StaffView

GRIDS = (4, 8, 16, 32)  # note values


class ScorePanel(QWidget):
    command = Signal(str, dict)  # an engine command to run

    def __init__(self, engine: EngineClient, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("panel.MusicScore")
        self.engine = engine
        self.sequence: dict[str, Any] | None = None
        self.score: dict[str, Any] | None = None

        self.empty = QLabel(tr("This sequence has no score."), self)
        self.empty.setObjectName("score.empty")
        self.empty.setTextFormat(Qt.TextFormat.PlainText)
        self.new_button = self._button("score.new", tr("New Score"), lambda: self.command.emit("score.new", {}))
        self.import_button = self._button("score.import", tr("Import…"), self._import)
        self.export_button = self._button("score.export", tr("Export…"), self._export)
        self.tracks = QComboBox(self)
        self.tracks.setObjectName("score.track")
        self.tracks.currentIndexChanged.connect(lambda _i: self._show_track())
        self.add_track_button = self._button("score.track.add", tr("Add Track"), self._add_track)
        self.remove_track_button = self._button(
            "score.track.remove", tr("Remove Track"), lambda: self.command.emit("score.track.remove", {"track": self.track()})
        )
        self.tempo = QDoubleSpinBox(self)
        self.tempo.setObjectName("score.tempo")
        self.tempo.setRange(10, 1000)
        self.tempo.setDecimals(1)
        self.tempo.setSuffix(" BPM")
        self.tempo.setKeyboardTracking(False)
        self.tempo.valueChanged.connect(lambda v: self.command.emit("score.setTempo", {"bpm": v}))
        self.grid = QComboBox(self)
        self.grid.setObjectName("score.grid")
        for value in GRIDS:
            self.grid.addItem(f"1/{value}", value)
        self.grid.currentIndexChanged.connect(lambda _i: self._set_grid())
        self.quantize_button = self._button("score.quantize", tr("Quantize"), self._quantize)
        self.up_button = self._button("score.transposeUp", tr("Transpose Up"), lambda: self._transpose(1))
        self.down_button = self._button("score.transposeDown", tr("Transpose Down"), lambda: self._transpose(-1))

        self.roll = PianoRoll()
        self.roll.add_note.connect(
            lambda pitch, start, duration: self.command.emit(
                "score.note.add", {"track": self.track(), "pitch": pitch, "start": start, "duration": duration}
            )
        )
        self.roll.edit_note.connect(
            lambda index, pitch, start, duration: self.command.emit(
                "score.note.edit",
                {"track": self.track(), "index": index, "pitch": pitch, "start": start, "duration": duration},
            )
        )
        self.roll.delete_note.connect(
            lambda index: self.command.emit("score.note.delete", {"track": self.track(), "index": index})
        )
        self.staff = StaffView()
        self.roll_scroll = QScrollArea(self)
        self.roll_scroll.setWidget(self.roll)
        self.roll_scroll.setWidgetResizable(True)
        staff_scroll = QScrollArea(self)
        staff_scroll.setWidget(self.staff)
        staff_scroll.setWidgetResizable(True)
        self.views = QTabWidget(self)
        self.views.setObjectName("score.views")
        self.views.addTab(self.roll_scroll, tr("Piano Roll"))
        self.views.addTab(staff_scroll, tr("Sheet Music"))
        self._scrolled = False

        files = QHBoxLayout()
        files.addWidget(self.new_button)
        files.addWidget(self.import_button)
        files.addWidget(self.export_button)
        files.addStretch(1)
        track_row = QHBoxLayout()
        track_row.addWidget(self.tracks, 1)
        track_row.addWidget(self.add_track_button)
        track_row.addWidget(self.remove_track_button)
        edit_row = QHBoxLayout()
        edit_row.addWidget(self.tempo)
        edit_row.addWidget(self.grid)
        edit_row.addWidget(self.quantize_button)
        edit_row.addWidget(self.up_button)
        edit_row.addWidget(self.down_button)
        edit_row.addStretch(1)
        layout = QVBoxLayout(self)
        layout.setContentsMargins(scale.px(6), scale.px(6), scale.px(6), scale.px(6))
        layout.addLayout(files)
        layout.addWidget(self.empty)
        layout.addLayout(track_row)
        layout.addLayout(edit_row)
        layout.addWidget(self.views, 1)
        self.set_score(None)

    def _button(self, name: str, text: str, run: Any) -> QPushButton:
        button = QPushButton(text, self)
        button.setObjectName(name)
        button.clicked.connect(lambda _checked: run())
        return button

    def set_sequence(self, sequence: dict[str, Any] | None) -> None:
        """The active sequence, after every project change."""
        self.sequence = sequence
        if sequence is None:
            self.set_score(None)
        elif self.isVisible():
            self.refresh()

    def showEvent(self, e: QShowEvent) -> None:
        super().showEvent(e)
        self.refresh()
        if not self._scrolled:  # middle C in view, once the size is known
            self._scrolled = True
            QTimer.singleShot(0, self, self._center_roll)

    def _center_roll(self) -> None:
        bar = self.roll_scroll.verticalScrollBar()
        bar.setValue((127 - 60) * self.roll.row_height() - self.roll_scroll.viewport().height() // 2)

    def refresh(self) -> None:
        # without a sequence the engine refuses the query
        if self.sequence is None or not self.engine.running:
            return

        def got(result: Any, _b: bytes | None) -> None:
            data = result if isinstance(result, dict) else {}
            if self.sequence is not None and data.get("sequence") == self.sequence.get("id"):
                score = data.get("score")
                self.set_score(score if isinstance(score, dict) else None)

        self.engine.execute("score.get", {}, on_reply=got)

    def set_score(self, score: dict[str, Any] | None) -> None:
        self.score = score
        tracks = (score or {}).get("tracks") or []
        current = max(self.tracks.currentIndex(), 0)
        self.tracks.blockSignals(True)
        self.tracks.clear()
        for number, track in enumerate(tracks, 1):
            self.tracks.addItem(f"{number}. {track.get('name') or ''}")
        self.tracks.setCurrentIndex(min(current, len(tracks) - 1))
        self.tracks.blockSignals(False)
        segments = tempo_segments(score or {})
        self.tempo.blockSignals(True)
        self.tempo.setValue(60_000_000 / (segments[0][2] / 254_016 if score else DEFAULT_US))
        self.tempo.blockSignals(False)
        self.empty.setVisible(score is None)
        self._show_track()
        have = score is not None
        self.new_button.setEnabled(self.sequence is not None and not have)
        self.import_button.setEnabled(self.sequence is not None)
        for widget in (self.export_button, self.add_track_button, self.tempo, self.quantize_button):
            widget.setEnabled(have)
        for button in (self.remove_track_button, self.up_button, self.down_button):
            button.setEnabled(bool(tracks))

    def track(self) -> int:
        return self.tracks.currentIndex()

    def _show_track(self) -> None:
        self.roll.set_score(self.score, self.track())
        self.staff.set_score(self.score, self.track())

    def _set_grid(self) -> None:
        self.roll.grid = self.grid.currentData()
        self.roll.update()

    def _add_track(self) -> None:
        number = self.tracks.count()  # the engine names it
        # channel 10 (index 9) is the drums' channel in General MIDI
        channel = [c for c in range(16) if c != 9][number % 15]
        self.command.emit("score.track.add", {"channel": channel})

    def _quantize(self) -> None:
        segments = tempo_segments(self.score or {})
        self.command.emit("score.quantize", {"grid": ticks(segments, 4 / self.grid.currentData())})

    def _transpose(self, semitones: int) -> None:
        self.command.emit("score.transpose", {"semitones": semitones})

    def _filter(self) -> str:
        return f"{tr('MIDI and MusicXML files')} (*.mid *.midi *.smf *.musicxml *.xml)"

    def _import(self) -> None:
        path, _ = QFileDialog.getOpenFileName(self, tr("Music Score"), "", self._filter())
        if path:
            self.command.emit("score.import", {"path": path})

    def _export(self) -> None:
        path, _ = QFileDialog.getSaveFileName(self, tr("Music Score"), "score.musicxml", self._filter())
        if path:
            self.command.emit("score.export", {"path": path})
