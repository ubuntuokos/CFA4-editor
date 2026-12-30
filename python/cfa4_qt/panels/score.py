"""Music Score: the score of the active sequence (CFA4-AUDIO-LAYER-MASTER-PLAN-001, M4). The
engine holds it (``score.*``), every change is one undo step; this panel shows one track as a
Piano Roll or as sheet music and imports or exports MIDI and MusicXML files."""

from __future__ import annotations

from collections.abc import Callable
from pathlib import Path
from typing import Any

from PySide6.QtCore import Qt, QTimer, Signal
from PySide6.QtGui import QShowEvent
from PySide6.QtWidgets import (
    QComboBox,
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
from ..i18n import fmt, tr
from .score_events import KINDS, EventList, LaneView
from .score_pdf import write_pdf
from .score_time import DEFAULT_US, TICKS_PER_SECOND, tempo_segments, ticks
from .score_views import PianoRoll, StaffView
from ..interaction.spin import CalcDoubleSpinBox, CalcSpinBox

GRIDS = (4, 8, 16, 32)  # note values


class ScorePanel(QWidget):
    command = Signal(str, dict)  # an engine command to run

    def __init__(self, engine: EngineClient, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("panel.MusicScore")
        self.engine = engine
        self.sequence: dict[str, Any] | None = None
        self.score: dict[str, Any] | None = None
        self.playhead: Callable[[], int] = lambda: 0  # the sequence playhead, in ticks

        self.empty = QLabel(tr("This sequence has no score."), self)
        self.empty.setObjectName("score.empty")
        self.empty.setTextFormat(Qt.TextFormat.PlainText)
        self.new_button = self._button("score.new", tr("New Score"), lambda: self.command.emit("score.new", {}))
        self.import_button = self._button("score.import", tr("Import…"), self._import)
        self.export_button = self._button("score.export", tr("Export…"), self._export)
        self.instrument = ""  # an SF2 or SFZ file; empty: the built-in synthesizer
        self.instrument_button = self._button("score.instrument", tr("Choose Instrument…"), self._choose_instrument)
        self.instrument_label = QLabel(tr("Built-in synthesizer"), self)
        self.instrument_label.setObjectName("score.instrumentName")
        self.instrument_label.setTextFormat(Qt.TextFormat.PlainText)
        self.program = CalcSpinBox(self)
        self.program.setObjectName("score.program")
        self.program.setRange(0, 127)
        self.program.setToolTip(tr("Preset number"))
        self.plugin = ""  # the CLAP id or LV2 URI when the instrument is a plugin
        self.preset = ""  # a preset file for that plugin
        self.plugins_button = self._button("score.pluginList", tr("Find Plugins"), self._find_plugins)
        self.plugins = QComboBox(self)
        self.plugins.setObjectName("score.plugins")
        self.plugins.activated.connect(lambda _i: self._choose_plugin())
        self.plugins.setVisible(False)
        self.preset_button = self._button("score.preset", tr("Load Preset…"), self._choose_preset)
        self.preset_button.setEnabled(False)
        self.render_button = self._button("score.render", tr("Render Audio…"), self._render)
        self.pdf_button = self._button("score.pdf", tr("Export PDF…"), self._export_pdf)
        self.status = QLabel(self)
        self.status.setObjectName("score.status")
        self.status.setTextFormat(Qt.TextFormat.PlainText)
        self.status.setWordWrap(True)
        self.tracks = QComboBox(self)
        self.tracks.setObjectName("score.track")
        self.tracks.currentIndexChanged.connect(lambda _i: self._show_track())
        self.add_track_button = self._button("score.track.add", tr("Add Track"), self._add_track)
        self.remove_track_button = self._button(
            "score.track.remove", tr("Remove Track"), lambda: self.command.emit("score.track.remove", {"track": self.track()})
        )
        self.tempo = CalcDoubleSpinBox(self)
        self.tempo.setObjectName("score.tempo")
        self.tempo.setRange(10, 1000)
        self.tempo.setDecimals(1)
        self.tempo.setSuffix(" BPM")
        self.tempo.setKeyboardTracking(False)
        self.tempo.valueChanged.connect(lambda v: self.command.emit("score.setTempo", {"bpm": v}))
        self.humanize_button = self._button("score.humanize", tr("Humanize"), self._humanize)
        self._takes = 0  # each use of Humanize gets another seed
        self.record_button = self._button("score.record", tr("Record MIDI"), self._record)
        self.record_button.setCheckable(True)
        self.grid = QComboBox(self)
        self.grid.setObjectName("score.grid")
        for value in GRIDS:
            self.grid.addItem(f"1/{value}", value)
        self.grid.currentIndexChanged.connect(lambda _i: self._set_grid())
        self.quantize_button = self._button("score.quantize", tr("Quantize"), self._quantize)
        self.up_button = self._button("score.transposeUp", tr("Transpose Up"), lambda: self._transpose(1))
        self.down_button = self._button("score.transposeDown", tr("Transpose Down"), lambda: self._transpose(-1))

        self.hits = QComboBox(self)
        self.hits.setObjectName("score.hitPoints")
        self.bar = CalcSpinBox(self)
        self.bar.setObjectName("score.hitPoint.bar")
        self.bar.setRange(1, 9999)
        self.bar.setToolTip(tr("Bar number"))
        self.beat = CalcSpinBox(self)
        self.beat.setObjectName("score.hitPoint.beat")
        self.beat.setRange(1, 32)
        self.beat.setToolTip(tr("Beat number"))
        self.hit_add = self._button("score.hitPoint.add", tr("Add at Playhead"), self._add_hit)
        self.hit_move = self._button("score.hitPoint.move", tr("Move to Playhead"), self._move_hit)
        self.hit_remove = self._button("score.hitPoint.remove", tr("Remove Hit Point"), self._remove_hit)
        self.hit_align = self._button(
            "score.hitPoint.align", tr("Align Tempo"), lambda: self.command.emit("score.hitPoint.align", {})
        )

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
        self.events = EventList(self)
        self.events.playhead = lambda: self.playhead()
        self.events.command.connect(self.command)
        self.lane = LaneView()
        self.lane.command.connect(self.command)
        self.lane_kind = QComboBox(self)
        self.lane_kind.setObjectName("score.lane.kind")
        for kind, (label, _low, _high) in KINDS.items():
            self.lane_kind.addItem(tr(label), kind)
        self.lane_kind.currentIndexChanged.connect(lambda _i: self._set_lane())
        self.lane_controller = CalcSpinBox(self)
        self.lane_controller.setObjectName("score.lane.controller")
        self.lane_controller.setRange(0, 127)
        self.lane_controller.setValue(self.lane.controller)
        self.lane_controller.setToolTip(tr("Controller number"))
        self.lane_controller.setEnabled(False)
        self.lane_controller.valueChanged.connect(lambda _v: self._set_lane())
        self.roll_scroll = QScrollArea(self)
        self.roll_scroll.setWidget(self.roll)
        self.roll_scroll.setWidgetResizable(True)
        staff_scroll = QScrollArea(self)
        staff_scroll.setWidget(self.staff)
        staff_scroll.setWidgetResizable(True)
        self.views = QTabWidget(self)
        self.views.setObjectName("score.views")
        lane_scroll = QScrollArea(self)
        lane_scroll.setWidget(self.lane)
        lane_scroll.setWidgetResizable(True)
        lane_scroll.setFixedHeight(self.lane.height() + 4)
        lane_scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        lane_scroll.setVerticalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        self.roll_scroll.horizontalScrollBar().valueChanged.connect(lane_scroll.horizontalScrollBar().setValue)
        lane_row = QHBoxLayout()
        lane_row.addWidget(self.lane_kind)
        lane_row.addWidget(self.lane_controller)
        lane_row.addStretch(1)
        roll_page = QWidget(self)
        roll_layout = QVBoxLayout(roll_page)
        roll_layout.setContentsMargins(0, 0, 0, 0)
        roll_layout.addWidget(self.roll_scroll, 1)
        roll_layout.addLayout(lane_row)
        roll_layout.addWidget(lane_scroll)
        self.views.addTab(roll_page, tr("Piano Roll"))
        self.views.addTab(staff_scroll, tr("Sheet Music"))
        self.views.addTab(self.events, tr("Event List"))
        self._scrolled = False

        files = QHBoxLayout()
        files.addWidget(self.new_button)
        files.addWidget(self.import_button)
        files.addWidget(self.export_button)
        files.addStretch(1)
        output_row = QHBoxLayout()
        output_row.addWidget(self.instrument_button)
        output_row.addWidget(self.instrument_label, 1)
        output_row.addWidget(self.program)
        output_row.addWidget(self.render_button)
        output_row.addWidget(self.pdf_button)
        plugin_row = QHBoxLayout()
        plugin_row.addWidget(self.plugins_button)
        plugin_row.addWidget(self.plugins, 1)
        plugin_row.addWidget(self.preset_button)
        plugin_row.addStretch(0)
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
        edit_row.addWidget(self.humanize_button)
        edit_row.addWidget(self.record_button)
        edit_row.addStretch(1)
        hit_row = QHBoxLayout()
        hit_row.addWidget(self.hits, 1)
        hit_row.addWidget(self.hit_move)
        hit_row.addWidget(self.hit_remove)
        hit_row.addWidget(self.hit_align)
        new_hit_row = QHBoxLayout()
        new_hit_row.addWidget(self.bar)
        new_hit_row.addWidget(self.beat)
        new_hit_row.addWidget(self.hit_add)
        new_hit_row.addStretch(1)
        layout = QVBoxLayout(self)
        layout.setContentsMargins(scale.px(6), scale.px(6), scale.px(6), scale.px(6))
        layout.addLayout(files)
        layout.addWidget(self.empty)
        layout.addLayout(track_row)
        layout.addLayout(edit_row)
        layout.addWidget(self.views, 1)
        layout.addLayout(hit_row)
        layout.addLayout(new_hit_row)
        layout.addLayout(output_row)
        layout.addLayout(plugin_row)
        layout.addWidget(self.status)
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
        self._show_hits()
        self._show_track()
        have = score is not None
        self.new_button.setEnabled(self.sequence is not None and not have)
        self.import_button.setEnabled(self.sequence is not None)
        for widget in (self.export_button, self.add_track_button, self.tempo, self.quantize_button, self.render_button, self.pdf_button):
            widget.setEnabled(have)
        for button in (self.remove_track_button, self.up_button, self.down_button, self.humanize_button):
            button.setEnabled(bool(tracks))
        # a running take can always be stopped
        self.record_button.setEnabled(bool(tracks) or self.record_button.isChecked())

    def _hit_points(self) -> list[dict[str, Any]]:
        points = ((self.score or {}).get("tempo_map") or {}).get("hit_points") or []
        return sorted(points, key=lambda h: int(h.get("video") or 0))

    def _show_hits(self) -> None:
        current = self.hits.currentData()
        points = self._hit_points()
        self.hits.clear()
        for hit in points:
            seconds = f"{int(hit.get('video') or 0) / TICKS_PER_SECOND:.3f}"
            label = fmt("Bar {bar}, beat {beat}: {seconds} s", bar=hit.get("bar"), beat=hit.get("beat"), seconds=seconds)
            self.hits.addItem(label, hit.get("id"))
        self.hits.setCurrentIndex(max(self.hits.findData(current), 0 if points else -1))
        for widget in (self.bar, self.beat, self.hit_add):
            widget.setEnabled(self.score is not None)
        self.hit_move.setEnabled(bool(points))
        self.hit_remove.setEnabled(bool(points))
        self.hit_align.setEnabled(len(points) > 1)

    def _add_hit(self) -> None:
        used = {h.get("id") for h in self._hit_points()}
        number = next(n for n in range(1, len(used) + 2) if f"hit-{n}" not in used)
        params = {"id": f"hit-{number}", "video": self.playhead(), "bar": self.bar.value(), "beat": self.beat.value()}
        self.command.emit("score.hitPoint.add", params)

    def _move_hit(self) -> None:
        self.command.emit("score.hitPoint.move", {"id": self.hits.currentData(), "video": self.playhead()})

    def _remove_hit(self) -> None:
        self.command.emit("score.hitPoint.remove", {"id": self.hits.currentData()})

    def track(self) -> int:
        return self.tracks.currentIndex()

    def _show_track(self) -> None:
        self.roll.set_score(self.score, self.track())
        self.staff.set_score(self.score, self.track())
        self.events.set_score(self.score, self.track())
        self.lane.set_score(self.score, self.track())

    def _set_grid(self) -> None:
        self.roll.grid = self.lane.grid = self.grid.currentData()
        self.roll.update()

    def _add_track(self) -> None:
        number = self.tracks.count()  # the engine names it
        # channel 10 (index 9) is the drums' channel in General MIDI
        channel = [c for c in range(16) if c != 9][number % 15]
        self.command.emit("score.track.add", {"channel": channel})

    def _record(self) -> None:
        """Record the MIDI keyboard onto the shown track, from the playhead."""
        self.status.setText("")

        def failed(message: str) -> None:
            self._recording(False)
            self.status.setText(message)

        if self.record_button.isChecked():
            self._recording(True)
            params = {"track": self.track(), "at": self.playhead()}
            self.engine.call("score.record.start", params, on_error=failed)
        else:
            self.engine.call("score.record.stop", {}, on_reply=lambda _r, _b: self._recording(False), on_error=failed)

    def _recording(self, on: bool) -> None:
        self.record_button.setChecked(on)
        self.record_button.setText(tr("Stop Recording") if on else tr("Record MIDI"))

    def _set_lane(self) -> None:
        self.lane.kind, self.lane.controller = self.lane_kind.currentData(), self.lane_controller.value()
        self.lane_controller.setEnabled(self.lane.kind == "cc")
        self.lane.update()

    def _humanize(self) -> None:
        self._takes += 1
        self.command.emit("score.humanize", {"track": self.track(), "seed": self._takes})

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

    def _choose_instrument(self) -> None:
        pattern = f"{tr('Instrument files')} (*.sf2 *.sfz *.clap)"
        path, _ = QFileDialog.getOpenFileName(self, tr("Choose Instrument…"), "", pattern)
        if path:
            self._use(path, "", Path(path).name)
            self.plugins.setCurrentIndex(0)

    def _use(self, instrument: str, plugin: str, name: str) -> None:
        self.instrument, self.plugin, self.preset = instrument, plugin, ""
        self.instrument_label.setText(name or tr("Built-in synthesizer"))
        self.program.setEnabled(not plugin)
        self.preset_button.setEnabled(bool(plugin) or instrument.lower().endswith(".clap"))

    def _find_plugins(self) -> None:
        """Ask the engine for the installed instrument plugins (each is opened in its own process)."""
        self.plugins_button.setEnabled(False)
        self.status.setText(tr("Looking for plugins…"))

        def done(message: str) -> None:
            self.plugins_button.setEnabled(True)
            self.status.setText(message)

        def got(result: Any, _b: bytes | None) -> None:
            found = (result or {}).get("plugins") or [] if isinstance(result, dict) else []
            self.set_plugins(found)
            done("" if found else tr("No instrument plugin found."))

        self.engine.execute("score.plugins", {}, on_reply=got, on_error=done)

    def set_plugins(self, found: list[dict[str, Any]]) -> None:
        self.plugins.clear()
        self.plugins.addItem(tr("Choose a plugin…"), None)
        for plugin in found:
            label = f"{plugin.get('name') or plugin.get('id')} ({str(plugin.get('format')).upper()})"
            self.plugins.addItem(label, (plugin.get("path"), plugin.get("id"), label))
        self.plugins.setVisible(bool(found))

    def _choose_plugin(self) -> None:
        data = self.plugins.currentData()
        if data:
            self._use(*data)
        else:
            self._use("", "", "")

    def _choose_preset(self) -> None:
        path, _ = QFileDialog.getOpenFileName(self, tr("Load Preset…"), "", f"{tr('Preset files')} (*)")
        if path:
            self.preset = path
            name = self.plugins.currentText() if self.plugin else Path(self.instrument).name
            self.instrument_label.setText(f"{name} – {Path(path).name}")

    def _render(self) -> None:
        path, _ = QFileDialog.getSaveFileName(self, tr("Render Audio…"), "score.wav", "WAV (*.wav)")
        if path:
            self.render_to(path)

    def render_to(self, path: str) -> None:
        """Render the score and, when that succeeded, import the file into the project."""
        params: dict[str, Any] = {"path": path}
        if self.plugin:
            params |= {"instrument": self.instrument, "plugin": self.plugin}
        elif self.instrument:
            params |= {"instrument": self.instrument, "program": self.program.value()}
        if self.preset:
            params["preset"] = self.preset
        self.status.setText("")
        self.engine.execute(
            "score.render",
            params,
            on_reply=lambda _r, _b: self.command.emit("file.import", {"paths": [path]}),
            on_error=self.status.setText,
        )

    def _export_pdf(self) -> None:
        path, _ = QFileDialog.getSaveFileName(self, tr("Export PDF…"), "score.pdf", "PDF (*.pdf)")
        if path and self.score is not None:
            saved = write_pdf(path, self.score)
            self.status.setText(fmt("PDF saved: {path}", path=path) if saved else tr("Could not write the PDF file."))
