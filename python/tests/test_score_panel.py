"""CFA4-AUDIO-LAYER M4: the Music Score panel shows the engine's score and asks for changes."""

from typing import Any

QUARTER = 254_016 * 500_000  # ticks per quarter note at 120 BPM
SEQUENCE = {"id": 7}
NOTE = {"pitch": 61, "velocity": 96, "start": QUARTER, "duration": QUARTER, "channel": 0}
SCORE = {
    "title": "Score",
    "tempo_map": {"tempos": [{"at": 0, "microseconds_per_quarter": 500_000}], "time_signatures": []},
    "tracks": [{"name": "Strings", "channel": 0, "notes": [NOTE]}],
}


class _Engine:
    running = True

    def __init__(self) -> None:
        self.score: dict[str, Any] | None = SCORE

    def execute(self, command: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
        assert (command, params) == ("score.get", {})
        on_reply({"sequence": 7, "score": self.score}, None)


def test_time_follows_the_tempo_map() -> None:
    from cfa4_qt.panels.score_time import bar_quarters, quarters, tempo_segments, ticks

    slower = {"tempo_map": {"tempos": [{"at": 0, "microseconds_per_quarter": 500_000}, {"at": 4 * QUARTER, "microseconds_per_quarter": 1_000_000}]}}
    segments = tempo_segments(slower)
    assert quarters(segments, 6 * QUARTER) == 5.0
    assert ticks(segments, 5.0) == 6 * QUARTER
    assert bar_quarters(slower, 8) == [0.0, 4.0, 8.0]
    waltz = {"tempo_map": {"time_signatures": [{"at": 0, "signature": {"numerator": 3, "denominator": 4}}]}}
    assert bar_quarters(waltz, 6) == [0.0, 3.0, 6.0]


def test_the_panel_shows_a_score_and_edits_it_with_the_mouse() -> None:
    from PySide6.QtCore import QEvent, QPointF, Qt
    from PySide6.QtGui import QKeyEvent, QMouseEvent
    from PySide6.QtWidgets import QApplication

    from cfa4_qt.panels.score import ScorePanel

    app = QApplication.instance() or QApplication([])
    engine = _Engine()
    panel = ScorePanel(engine)  # type: ignore[arg-type]
    sent: list[tuple[str, dict[str, Any]]] = []
    panel.command.connect(lambda c, p: sent.append((c, p)))
    panel.show()
    panel.set_sequence(SEQUENCE)
    assert panel.tracks.currentText() == "1. Strings"
    assert panel.tempo.value() == 120.0 and not panel.empty.isVisible()
    assert not panel.new_button.isEnabled() and panel.export_button.isEnabled()

    roll = panel.roll

    def mouse(kind: QEvent.Type, pos: QPointF) -> None:
        button = Qt.MouseButton.LeftButton
        event = QMouseEvent(kind, pos, pos, button, button, Qt.KeyboardModifier.NoModifier)
        QApplication.sendEvent(roll, event)

    rect = roll.rect_of(61, QUARTER, QUARTER)
    start = QPointF(rect.left() + 2, rect.center().y())
    # drag one quarter later and one key up
    mouse(QEvent.Type.MouseButtonPress, start)
    end = start + QPointF(roll.quarter_width, -roll.row_height())
    mouse(QEvent.Type.MouseMove, end)
    mouse(QEvent.Type.MouseButtonRelease, end)
    # an empty cell: a quarter note is added there
    empty = QPointF(roll.x_of(4) + 2, roll.rect_of(60, 0, QUARTER).center().y())
    mouse(QEvent.Type.MouseButtonPress, empty)
    mouse(QEvent.Type.MouseButtonRelease, empty)
    # select and delete
    mouse(QEvent.Type.MouseButtonPress, start)
    mouse(QEvent.Type.MouseButtonRelease, start)
    QApplication.sendEvent(roll, QKeyEvent(QEvent.Type.KeyPress, Qt.Key.Key_Delete, Qt.KeyboardModifier.NoModifier))
    panel.quantize_button.click()
    assert sent == [
        ("score.note.edit", {"track": 0, "index": 0, "pitch": 62, "start": 2 * QUARTER, "duration": QUARTER}),
        ("score.note.add", {"track": 0, "pitch": 60, "start": 4 * QUARTER, "duration": QUARTER}),
        ("score.note.delete", {"track": 0, "index": 0}),
        ("score.quantize", {"grid": QUARTER}),
    ]

    panel.views.setCurrentIndex(1)
    assert not panel.staff.grab().isNull()
    engine.score = None
    panel.refresh()
    assert panel.empty.isVisible() and panel.new_button.isEnabled() and panel.tracks.count() == 0
    panel.set_sequence(None)
    assert not panel.new_button.isEnabled()
    panel.close()
    app.processEvents()


def test_rendering_imports_the_file_only_when_it_worked() -> None:
    from PySide6.QtWidgets import QApplication

    from cfa4_qt.panels.score import ScorePanel

    app = QApplication.instance() or QApplication([])

    class _Renderer(_Engine):
        fail = False
        asked: dict[str, Any] = {}

        def execute(self, command: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
            if command != "score.render":
                return super().execute(command, params, on_reply, on_error)
            self.asked = params
            if self.fail:
                on_error("no preset 0:5")
            else:
                on_reply({}, None)

    engine = _Renderer()
    panel = ScorePanel(engine)  # type: ignore[arg-type]
    sent: list[tuple[str, dict[str, Any]]] = []
    panel.command.connect(lambda c, p: sent.append((c, p)))
    panel.set_sequence(SEQUENCE)
    panel.render_to("/tmp/a.wav")
    assert engine.asked == {"path": "/tmp/a.wav"} and sent == [("file.import", {"paths": ["/tmp/a.wav"]})]
    engine.fail, panel.instrument = True, "/tmp/x.sf2"
    panel.render_to("/tmp/b.wav")
    assert engine.asked == {"path": "/tmp/b.wav", "instrument": "/tmp/x.sf2", "program": 0}
    assert len(sent) == 1 and panel.status.text() == "no preset 0:5"
    app.processEvents()


def test_the_score_is_written_as_a_pdf(tmp_path: Any) -> None:
    from PySide6.QtWidgets import QApplication

    from cfa4_qt.panels.score_pdf import write_pdf

    QApplication.instance() or QApplication([])
    many = [{**NOTE, "start": i * QUARTER} for i in range(400)]
    path = tmp_path / "score.pdf"
    assert write_pdf(str(path), {**SCORE, "tracks": [{"name": "Strings", "notes": many}]})
    data = path.read_bytes()
    assert data.startswith(b"%PDF") and data.count(b"/Type /Page\n") > 1
    assert not write_pdf(str(tmp_path / "missing" / "score.pdf"), SCORE)
    assert [p.name for p in tmp_path.iterdir()] == ["score.pdf"]


def test_hit_points_are_set_at_the_playhead() -> None:
    from PySide6.QtWidgets import QApplication

    from cfa4_qt.panels.score import ScorePanel

    app = QApplication.instance() or QApplication([])
    engine = _Engine()
    hit = {"id": "hit-1", "video": 4 * QUARTER, "bar": 2, "beat": 1}
    engine.score = {**SCORE, "tempo_map": {**SCORE["tempo_map"], "hit_points": [hit]}}  # type: ignore[dict-item]
    panel = ScorePanel(engine)  # type: ignore[arg-type]
    sent: list[tuple[str, dict[str, Any]]] = []
    panel.command.connect(lambda c, p: sent.append((c, p)))
    panel.playhead = lambda: 8 * QUARTER
    panel.show()
    panel.set_sequence(SEQUENCE)
    assert panel.hits.currentText() == "Bar 2, beat 1: 2.000 s" and not panel.hit_align.isEnabled()
    panel.bar.setValue(3)
    panel.hit_add.click()
    panel.hit_move.click()
    panel.hit_remove.click()
    assert sent == [
        ("score.hitPoint.add", {"id": "hit-2", "video": 8 * QUARTER, "bar": 3, "beat": 1}),
        ("score.hitPoint.move", {"id": "hit-1", "video": 8 * QUARTER}),
        ("score.hitPoint.remove", {"id": "hit-1"}),
    ]
    panel.close()
    app.processEvents()


def test_recording_is_started_and_stopped_at_the_playhead() -> None:
    from PySide6.QtWidgets import QApplication

    from cfa4_qt.panels.score import ScorePanel

    app = QApplication.instance() or QApplication([])

    class _Host(_Engine):
        fail = False
        calls: list[tuple[str, dict[str, Any]]] = []

        def call(self, method: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
            self.calls.append((method, params))
            if self.fail:
                on_error("no MIDI input device is connected")
            elif on_reply:
                on_reply({}, None)

    engine = _Host()
    panel = ScorePanel(engine)  # type: ignore[arg-type]
    panel.playhead = lambda: QUARTER
    panel.show()
    panel.set_sequence(SEQUENCE)
    panel.record_button.click()
    assert panel.record_button.isChecked() and panel.record_button.text() == "Stop Recording"
    panel.record_button.click()
    assert not panel.record_button.isChecked()
    assert engine.calls == [("score.record.start", {"track": 0, "at": QUARTER}), ("score.record.stop", {})]
    engine.fail = True
    panel.record_button.click()
    assert not panel.record_button.isChecked() and panel.status.text() == "no MIDI input device is connected"
    panel.close()
    app.processEvents()


def _cell(table: Any, row: int, column: int) -> Any:
    item = table.item(row, column)
    assert item is not None
    return item


def test_events_are_listed_edited_and_drawn_in_the_lane() -> None:
    from PySide6.QtCore import QEvent, QPointF, Qt
    from PySide6.QtGui import QMouseEvent
    from PySide6.QtWidgets import QApplication

    from cfa4_qt.panels.score import ScorePanel

    app = QApplication.instance() or QApplication([])
    engine = _Engine()
    track = {**SCORE["tracks"][0], "controls": [{"at": 0, "channel": 0, "controller": 64, "value": 127}]}  # type: ignore[index]
    engine.score = {**SCORE, "tracks": [track]}
    panel = ScorePanel(engine)  # type: ignore[arg-type]
    sent: list[tuple[str, dict[str, Any]]] = []
    panel.command.connect(lambda c, p: sent.append((c, p)))
    panel.playhead = lambda: 2 * QUARTER
    panel.show()
    panel.set_sequence(SEQUENCE)
    table = panel.events.table
    assert [_cell(table, r, 1).text() for r in range(table.rowCount())] == ["Controller", "Musical Note"]
    _cell(table, 0, 3).setText("0")
    _cell(table, 1, 3).setText("200")
    _cell(table, 1, 0).setText("x")
    table.selectRow(0)
    panel.events.delete.click()
    panel.events.kind.setCurrentIndex(1)
    panel.events.value.setValue(-100)
    panel.events.add.click()
    panel.lane_kind.setCurrentIndex(1)
    assert panel.lane.points() == [(0, 127)]
    pos = QPointF(1, 0)
    button = Qt.MouseButton.LeftButton
    QApplication.sendEvent(panel.lane, QMouseEvent(QEvent.Type.MouseButtonPress, pos, pos, button, button, Qt.KeyboardModifier.NoModifier))
    panel.humanize_button.click()
    assert sent == [
        ("score.event.edit", {"track": 0, "kind": "cc", "index": 0, "at": 0, "value": 0}),
        ("score.note.edit", {"track": 0, "index": 0, "velocity": 127}),
        ("score.event.delete", {"track": 0, "kind": "cc", "index": 0}),
        ("score.event.add", {"track": 0, "kind": "bend", "at": 2 * QUARTER, "value": -100}),
        ("score.event.add", {"track": 0, "kind": "cc", "at": 0, "value": 127, "controller": 64}),
        ("score.humanize", {"track": 0, "seed": 1}),
    ]
    panel.close()
    app.processEvents()


def test_a_listed_plugin_and_its_preset_go_into_the_render() -> None:
    from PySide6.QtWidgets import QApplication

    from cfa4_qt.panels.score import ScorePanel

    app = QApplication.instance() or QApplication([])
    found = [{"format": "lv2", "path": "/usr/lib/lv2/mda.lv2", "id": "urn:piano", "name": "Piano"}]

    class Plugins(_Engine):
        asked: dict[str, Any] = {}

        def execute(self, command: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
            if command == "score.plugins":
                on_reply({"plugins": found, "failed": []}, None)
            elif command == "score.render":
                self.asked = params
            else:
                super().execute(command, params, on_reply, on_error)

    engine = Plugins()
    panel = ScorePanel(engine)  # type: ignore[arg-type]
    panel.show()
    panel.set_sequence(SEQUENCE)
    assert not panel.plugins.isVisible() and not panel.preset_button.isEnabled()
    panel.plugins_button.click()
    assert panel.plugins.isVisible() and panel.plugins.count() == 2 and panel.plugins_button.isEnabled()
    panel.plugins.setCurrentIndex(1)
    panel.plugins.activated.emit(1)
    assert panel.preset_button.isEnabled() and not panel.program.isEnabled()
    panel.preset = "/tmp/bright.ttl"
    panel.render_to("/tmp/a.wav")
    assert engine.asked == {"path": "/tmp/a.wav", "instrument": "/usr/lib/lv2/mda.lv2", "plugin": "urn:piano", "preset": "/tmp/bright.ttl"}
    panel.plugins.activated.emit(panel.plugins.currentIndex())  # choosing again drops the preset
    panel.plugins.setCurrentIndex(0)
    panel.plugins.activated.emit(0)
    panel.render_to("/tmp/b.wav")
    assert engine.asked == {"path": "/tmp/b.wav"}
    panel.close()
    app.processEvents()
