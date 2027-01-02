"""CFA4-FINAL-PLAN F4 (W-1): the Review Notes panel lists the engine's Tacks and asks for changes."""

from typing import Any

SEQUENCE = {"id": 7, "settings": {"frame_rate": {"num": 25, "den": 1}}}
TACK = {"id": 3, "kind": "question", "text": "too dark?", "start": 254_016_000_000, "end": 508_032_000_000, "stale": False}


class _Engine:
    """Answers ``tack.list`` with what the test put in."""

    running = True

    def __init__(self) -> None:
        self.tacks: list[dict[str, Any]] = [TACK]

    def execute(self, command: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
        assert (command, params) == ("tack.list", {"sequence": 7})
        on_reply({"sequence": 7, "tacks": self.tacks}, None)


def test_the_panel_lists_goes_to_adds_and_removes() -> None:
    from PySide6.QtWidgets import QApplication

    from cfa4_qt.panels.review_notes import ReviewNotesPanel

    app = QApplication.instance() or QApplication([])
    engine = _Engine()
    panel = ReviewNotesPanel(engine)  # type: ignore[arg-type]
    sent: list[tuple[str, dict[str, Any]]] = []
    panel.command.connect(lambda c, p: sent.append((c, p)))
    panel.show()
    panel.set_sequence(SEQUENCE)
    assert panel.list.count() == 1 and not panel.empty.isVisible()
    assert panel.list.item(0).text() == "00:00:01:00 – 00:00:02:00  Question: too dark?"
    assert not panel.add_button.isEnabled() and not panel.remove_button.isEnabled()

    panel.list.itemClicked.emit(panel.list.item(0))
    panel.text.setText("  fix the title ")
    panel.kind.setCurrentIndex(2)
    panel.add_button.click()
    panel.list.setCurrentRow(0)
    panel.remove_button.click()
    assert sent == [
        ("playhead.set", {"time": 254_016_000_000}),
        ("tack.add", {"text": "fix the title", "kind": "error"}),
        ("tack.remove", {"id": 3}),
    ]

    engine.tacks = [{**TACK, "stale": True}]
    panel.refresh()
    assert panel.list.item(0).text().endswith("(changed since the note was made)")
    panel.set_sequence(None)
    assert panel.list.count() == 0 and not panel.add_button.isEnabled()
    panel.close()
    app.processEvents()


def test_a_note_on_the_picture_is_picked_on_the_monitor_and_drawn() -> None:
    from PySide6.QtCore import QEvent, QPointF, QRectF, Qt
    from PySide6.QtGui import QKeyEvent, QMouseEvent
    from PySide6.QtWidgets import QApplication, QWidget

    from cfa4_qt.panels.program_overlay import ProgramOverlay
    from cfa4_qt.panels.review_notes import ReviewNotesPanel

    app = QApplication.instance() or QApplication([])

    class _View(QWidget):
        def picture_rect(self) -> QRectF:  # half size, offset by (10, 20)
            return QRectF(10, 20, 960, 540)

    class _Monitor:
        playing = False
        playhead = 254_016_000_000

    view = _View()
    overlay = ProgramOverlay(view, None, lambda _c, _p: None)
    overlay.monitor = _Monitor()
    overlay.data = {"frame": [1920, 1080]}
    engine = _Engine()
    panel = ReviewNotesPanel(engine)  # type: ignore[arg-type]
    panel.pick_armed.connect(overlay.arm_spot)
    panel.spots_changed.connect(overlay.set_spots)
    overlay.spot_picked.connect(panel.set_spot)
    overlay.spot_cancelled.connect(panel.clear_spot)
    overlay.spot_refused.connect(panel.show_hint)
    sent: list[tuple[str, dict[str, Any]]] = []
    panel.command.connect(lambda c, p: sent.append((c, p)))
    engine.tacks = [{**TACK, "spot": {"point": [200, 100], "clip": 1, "uid": 2}}]
    panel.show()
    panel.set_sequence(SEQUENCE)
    assert overlay.shown_spots() == [(QRectF(QPointF(110, 70), QPointF(110, 70)), False, "too dark?")]

    def mouse(kind: QEvent.Type, x: float, y: float) -> QMouseEvent:
        at = QPointF(x, y)
        return QMouseEvent(kind, at, at, Qt.MouseButton.LeftButton, Qt.MouseButton.LeftButton, Qt.KeyboardModifier.NoModifier)

    def drag(a: tuple[float, float], b: tuple[float, float]) -> None:
        assert overlay.press(mouse(QEvent.Type.MouseButtonPress, *a))
        assert overlay.move(mouse(QEvent.Type.MouseMove, *b))
        assert overlay.release(mouse(QEvent.Type.MouseButtonRelease, *b))

    # a click is a point, in frame pixels
    panel.pick_button.click()
    assert overlay.spot_message == "Click or drag on the picture. Esc cancels."
    # a press beside the picture says so and picking goes on
    assert overlay.press(mouse(QEvent.Type.MouseButtonPress, 0, 0))
    assert overlay.spot_armed and overlay.spot_drag is None
    assert panel.hint.text() == overlay.spot_message == "Click inside the picture."
    drag((490, 290), (490, 290))
    assert not overlay.spot_armed and overlay.spot_message == ""
    assert panel.hint.isVisible() and panel.hint.text() == "Spot marked. Write the note, then press Enter."
    panel.text.setText("this logo")
    panel.add_button.click()
    assert sent[-1] == ("tack.add", {"text": "this logo", "kind": "note", "point": [960.0, 540.0], "start": 254_016_000_000})
    assert not panel.pick_button.isChecked() and panel.pending is None

    assert panel.hint.isHidden()

    # a click before the monitor has its picture, or while playing, says why
    panel.pick_button.click()
    ready, overlay.data = overlay.data, None
    overlay.press(mouse(QEvent.Type.MouseButtonPress, 490, 290))
    assert panel.hint.text() == "The monitor is not ready yet. Try again."
    overlay.data = ready
    overlay.monitor.playing = True
    overlay.monitor.stop = lambda: setattr(overlay.monitor, "playing", False)
    overlay.press(mouse(QEvent.Type.MouseButtonPress, 490, 290))
    assert panel.hint.text() == "Playback stopped. Click the spot again."
    assert overlay.spot_armed and overlay.spot_drag is None
    panel.pick_button.setChecked(False)

    # a drag is a rectangle, kept inside the frame
    panel.pick_button.click()
    drag((110, 70), (2000, 2000))
    assert panel.pending == {"rect": [200.0, 100.0, 1720.0, 980.0], "start": 254_016_000_000}

    # Esc lets go of picking
    panel.pick_button.setChecked(False)
    panel.pick_button.click()
    assert overlay.spot_armed
    assert overlay.key(QKeyEvent(QEvent.Type.KeyPress, Qt.Key.Key_Escape, Qt.KeyboardModifier.NoModifier))
    assert not overlay.spot_armed and not panel.pick_button.isChecked()

    # a closed panel leaves nothing on the picture
    panel.close()
    app.processEvents()
    assert overlay.shown_spots() == []


def test_arming_takes_the_keyboard_so_that_escape_cancels() -> None:
    """The *Note on Picture* button has the focus when it arms: Esc must still reach the monitor."""
    from PySide6.QtWidgets import QApplication, QPushButton, QVBoxLayout, QWidget

    from cfa4_qt.panels.program_overlay import ProgramOverlay

    app = QApplication.instance() or QApplication([])
    window = QWidget()
    layout = QVBoxLayout(window)
    button, view = QPushButton(window), QWidget(window)
    layout.addWidget(button)
    layout.addWidget(view)
    window.show()
    window.activateWindow()
    button.setFocus()
    app.processEvents()
    assert button.hasFocus()
    overlay = ProgramOverlay(view, None, lambda _c, _p: None)
    overlay.arm_spot(True)
    assert view.hasFocus()
    overlay.arm_spot(False)
    window.close()


def test_a_note_s_text_is_drawn_beside_its_spot() -> None:
    """The picture shows what was written, not only where."""
    from PySide6.QtCore import QRectF
    from PySide6.QtGui import QColor, QImage, QPainter
    from PySide6.QtWidgets import QApplication, QWidget

    from cfa4_qt.panels.program_overlay import SPOT_LABEL_WIDTH, ProgramOverlay

    app = QApplication.instance() or QApplication([])

    class _View(QWidget):
        def picture_rect(self) -> QRectF:
            return QRectF(0, 0, 480, 270)

    class _Monitor:
        playhead = 0

    view = _View()
    view.resize(480, 270)
    overlay = ProgramOverlay(view, None, lambda _c, _p: None)
    overlay.monitor = _Monitor()
    overlay.data = {"frame": [1920, 1080]}
    overlay.set_spots([{"id": 1, "start": 0, "end": 5, "text": "too dark " * 40, "spot": {"point": [1800, 500]}}])
    image = QImage(480, 270, QImage.Format.Format_RGB32)
    image.fill(QColor("gray"))
    p = QPainter(image)
    ((mark, _selected, text),) = overlay.shown_spots()
    label = overlay.spot_label_rect(p, mark, text)
    overlay._paint_spots(p)
    p.end()
    # near the right edge the text goes to the left of the mark, inside the view
    assert label.width() <= SPOT_LABEL_WIDTH and label.left() >= 0 and label.right() < mark.left()
    assert image.pixelColor(int(label.left()) + 6, int(label.center().y())) != QColor("gray")
    app.processEvents()
