"""SMI-5 (CFA4-SPATIAL-MOTION-INTELLIGENCE-001): the Spatial Analysis panel and its layer on the
Program monitor."""

from typing import Any

import pytest

SECOND = 254_016_000_000
SEQUENCE = {"id": 7, "settings": {"frame_rate": {"num": 25, "den": 1}}}
AREA = {"id": 4, "name": "Door", "area": [[0, 0], [100, 0], [100, 100]]}
LINE = {"id": 5, "name": "Gate", "line": [[0, 0], [100, 0]]}
RESULTS: dict[str, Any] = {
    "run": 1, "list": "events", "sequence": 7, "stale": False, "total": 3, "matching": 3,
    "counts": [
        {"zone": 4, "name": "Door", "entered": 1, "left": 0, "dwell": 2 * SECOND},
        {"zone": 5, "name": "Gate", "leftToRight": 1, "rightToLeft": 0},
    ],
    "events": [
        {"id": 0, "kind": "zoneEnter", "start": SECOND, "duration": SECOND // 25, "zone": 4, "object": 9},
        {"id": 1, "kind": "zoneDwell", "start": SECOND, "duration": 2 * SECOND, "zone": 4, "object": 9},
        {"id": 2, "kind": "lineCross", "start": 2 * SECOND, "duration": SECOND // 25, "zone": 5, "object": 9, "direction": "leftToRight"},
    ],
}

MOTION = {
    **RESULTS, "list": "motion", "total": 1, "matching": 1, "cameraCompensated": False,
    "motion": [{"id": 0, "kind": "turning", "start": 0, "duration": SECOND, "object": 9}],
}
RELATIONS = {
    **RESULTS, "list": "relations", "total": 1, "matching": 1,
    "relations": [{"id": 0, "kind": "leftOf", "start": 0, "duration": SECOND, "object": 9, "otherObject": 10}],
}
JOINS = {
    **RESULTS, "list": "joins", "total": 1, "matching": 1,
    "joins": [{"id": 0, "kind": "join", "start": SECOND, "duration": SECOND, "object": 9, "otherObject": 10, "score": 0.87}],
}
NO_JOINS: dict[str, Any] = {**JOINS, "total": 0, "joins": []}


class _Engine:
    running = True

    def __init__(self) -> None:
        self.asked: list[tuple[str, dict[str, Any]]] = []
        self.answers: dict[str, Any] = {
            "objects.list": {"objects": [{"id": 9, "label": "Ball", "class": "ball"}, {"id": 10, "label": "Anna", "class": None}]},
            "spatial.zone.list": {"zones": [AREA, LINE]},
            "events": RESULTS, "motion": MOTION, "relations": RELATIONS, "joins": JOINS,
            "spatial.overlay.set": {"zones": False, "objects": True, "labels": True, "hiddenClasses": ["car"]},
        }

    def execute(self, command: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
        self.asked.append((command, params))
        on_reply(self.answers[params["list"] if command == "spatial.results" else command], None)


@pytest.fixture
def shown() -> Any:
    from PySide6.QtWidgets import QApplication

    from cfa4_qt.panels.spatial_analysis import SpatialAnalysisPanel

    app = QApplication.instance() or QApplication([])
    engine = _Engine()
    panel = SpatialAnalysisPanel(engine)  # type: ignore[arg-type]
    sent: list[tuple[str, dict[str, Any]]] = []
    panel.command.connect(lambda c, p: sent.append((c, p)))
    panel.show()
    panel.set_sequence(SEQUENCE)
    yield engine, panel, sent
    panel.close()
    app.processEvents()


def _rows(tree: Any) -> list[list[str]]:
    return [[tree.topLevelItem(i).text(c) for c in range(tree.columnCount())] for i in range(tree.topLevelItemCount())]


def test_events_are_listed_and_a_click_goes_there(shown: Any) -> None:
    _engine, panel, sent = shown
    assert _rows(panel.event_tree) == [
        ["00:00:01:00", "Ball", "Enters", "Door"],
        ["00:00:01:00 – 00:00:03:00", "Ball", "Stays", "Door"],
        ["00:00:02:00", "Ball", "Crosses →", "Gate"],
    ]
    assert _rows(panel.zone_tree) == [["Door", "Enters: 1 · Leaves: 0 · Stays: 2.0 s"], ["Gate", "Crosses: → 1 · ← 0"]]
    assert panel.status.text() == "3 of 3 results"
    panel.event_tree.itemClicked.emit(panel.event_tree.topLevelItem(2), 0)
    panel.min_dwell.setValue(0.5)
    panel.anchor.setCurrentIndex(1)
    panel.analyze_button.click()
    assert sent == [
        ("playhead.set", {"time": 2 * SECOND}),
        ("spatial.analyze", {"anchor": "center", "minDwell": SECOND // 2}),
    ]


def test_filters_ask_the_engine_and_change_nothing(shown: Any) -> None:
    engine, panel, sent = shown
    engine.asked.clear()
    panel.filter_kind.setCurrentIndex(panel.filter_kind.findData("lineCross"))
    panel.filter_zone.setCurrentIndex(panel.filter_zone.findData(5))
    assert engine.asked == [
        ("spatial.results", {"list": "events", "kinds": ["lineCross"]}),
        ("spatial.results", {"list": "events", "kinds": ["lineCross"], "zones": [5]}),
    ]
    # the filtered zone is removed: its filter goes with it
    engine.answers["spatial.zone.list"] = {"zones": [AREA]}
    panel.refresh()
    assert panel.filter_zone.currentData() is None
    assert [p for _c, p in engine.asked if p.get("list") == "events"][-1] == {"list": "events", "kinds": ["lineCross"]}
    assert sent == []


def test_missing_stale_and_empty_results_say_so(shown: Any) -> None:
    engine, panel, _sent = shown
    for answer, text in (
        ({**RESULTS, "stale": True}, "The sequence changed since this analysis. Analyze again.\n3 of 3 results"),
        ({**RESULTS, "total": 0, "events": []}, "Nothing was found."),
        ({"run": None, "events": []}, "Analyze the tracked objects to see results here."),
        ({**RESULTS, "sequence": 8}, "Analyze the tracked objects to see results here."),
    ):
        engine.answers["events"] = answer
        panel.refresh()
        assert panel.status.text() == text
    engine.answers["objects.list"] = {"objects": []}
    panel.refresh()
    assert not panel.no_objects.isHidden() and not panel.analyze_button.isEnabled()
    panel.set_sequence(None)
    assert not panel.draw_zone.isEnabled() and panel.zone_tree.topLevelItemCount() == 0


def test_motion_says_that_the_camera_is_in_it(shown: Any) -> None:
    engine, panel, sent = shown
    engine.asked.clear()
    panel.filter_zone.setCurrentIndex(1)
    panel.list_choice.setCurrentIndex(panel.list_choice.findData("motion"))
    assert engine.asked[-1] == ("spatial.results", {"list": "motion"}), "motion has no zone"
    assert _rows(panel.event_tree) == [["00:00:00:00 – 00:00:01:00", "Ball", "Turns", ""]]
    assert panel.status.text() == "1 of 1 results\nMotion on the picture: the movement of the camera is included."
    assert panel.filter_kind.findData("turning") > 0 and panel.filter_kind.findData("zoneEnter") < 0
    panel.show_trajectories.click()
    assert sent == [("spatial.overlay.set", {"trajectories": True})]


def test_chosen_rows_are_applied(shown: Any) -> None:
    engine, panel, sent = shown
    assert _rows(panel.relation_tree) == [["00:00:00:00 – 00:00:01:00", "Ball", "Left of", "Anna"]]
    assert _rows(panel.join_tree) == [["00:00:01:00 – 00:00:02:00", "Ball", "87%", "Anna"]]
    assert not panel.add_markers.isEnabled() and not panel.join_button.isEnabled()
    for row in (0, 2):
        panel.event_tree.topLevelItem(row).setSelected(True)
    panel.add_markers.click()
    panel.relation_tree.topLevelItem(0).setSelected(True)
    panel.add_relation_markers.click()
    panel.join_tree.topLevelItem(0).setSelected(True)
    panel.join_button.click()
    assert sent == [
        ("spatial.apply", {"run": 1, "list": "events", "ids": [0, 2]}),
        ("spatial.apply", {"run": 1, "list": "relations", "ids": [0]}),
        ("spatial.apply", {"run": 1, "list": "joins", "ids": [0]}),
    ]
    engine.answers["joins"] = NO_JOINS
    engine.answers["relations"] = {**RELATIONS, "total": 0, "relations": [], "tooManyToCompare": True}
    panel.refresh()
    assert panel.join_tree.isHidden() and not panel.add_relation_markers.isEnabled()
    assert panel.relation_status.text() == "Nothing was found.\nToo many objects to compare with each other. Analyze fewer at once."


def test_classes_are_shown_and_hidden(shown: Any) -> None:
    from PySide6.QtCore import Qt

    _engine, panel, sent = shown
    assert _rows(panel.object_tree) == [["No class"], ["ball"]]
    assert panel.show_boxes.isChecked() and not panel.show_zones.isChecked()
    assert sent == [], "showing the state sends nothing"
    panel.object_tree.topLevelItem(0).setCheckState(0, Qt.CheckState.Unchecked)
    panel.show_zones.click()
    assert sent == [("spatial.overlay.set", {"hiddenClasses": ["", "car"]}), ("spatial.overlay.set", {"zones": True})]


def test_zones_are_renamed_and_removed(shown: Any) -> None:
    _engine, panel, sent = shown
    assert not panel.remove_button.isEnabled()
    item = panel.zone_tree.topLevelItem(0)
    item.setText(0, " Main door ")
    item.setSelected(True)
    panel.remove_button.click()
    assert sent == [("spatial.zone.set", {"id": 4, "name": "Main door"}), ("spatial.zone.remove", {"id": 4})]


def test_a_zone_is_drawn_on_the_monitor(shown: Any) -> None:
    from PySide6.QtCore import QEvent, QPointF, QRectF, Qt
    from PySide6.QtGui import QImage, QKeyEvent, QMouseEvent, QPainter
    from PySide6.QtWidgets import QWidget

    from cfa4_qt.panels.program_overlay import ProgramOverlay

    _engine, panel, sent = shown

    class _View(QWidget):
        def picture_rect(self) -> QRectF:  # half size, offset by (10, 20)
            return QRectF(10, 20, 960, 540)

    class _Monitor:
        playing = False

        def stop(self) -> None:
            self.playing = False

    view = _View()
    overlay = ProgramOverlay(view, None, lambda _c, _p: None)
    overlay.monitor = _Monitor()
    overlay.data = {"frame": [1920, 1080]}
    panel.draw_armed.connect(overlay.arm_zone)
    overlay.zone_drawn.connect(panel.zone_drawn)
    overlay.zone_cancelled.connect(panel.stop_drawing)

    def click(x: float, y: float) -> None:
        at, left, none = QPointF(x, y), Qt.MouseButton.LeftButton, Qt.KeyboardModifier.NoModifier
        assert overlay.press(QMouseEvent(QEvent.Type.MouseButtonPress, at, at, left, left, none))

    def key(k: Qt.Key) -> None:
        e = QKeyEvent(QEvent.Type.KeyPress, k, Qt.KeyboardModifier.NoModifier)
        assert overlay.claims_key(e) and overlay.key(e)

    panel.draw_zone.click()
    for x, y in ((10, 20), (110, 20), (400, 400)):
        click(x, y)
    key(Qt.Key.Key_Backspace)
    key(Qt.Key.Key_Return)
    assert overlay.zone_tool == "area" and sent == [], "two corners are not a zone"
    click(110, 120)
    click(12, 22)  # the first corner again closes it
    assert sent == [
        ("spatial.overlay.set", {"zones": True}),
        ("spatial.zone.set", {"area": [[0.0, 0.0], [200.0, 0.0], [200.0, 200.0]]}),
    ]
    assert overlay.zone_tool == "" and not panel.draw_zone.isChecked()

    sent.clear()
    panel.overlay = {"zones": True}
    panel.draw_zone.click()
    panel.draw_line.click()
    assert overlay.zone_tool == "line" and not panel.draw_zone.isChecked()
    click(10, 20)
    click(20, 20)
    assert sent == [("spatial.zone.set", {"line": [[0.0, 0.0], [20.0, 0.0]]})]

    sent.clear()
    panel.draw_line.click()
    key(Qt.Key.Key_Escape)
    assert overlay.zone_tool == "" and not panel.draw_line.isChecked() and sent == []
    panel.draw_line.click()
    overlay.arm_spot(True)  # a review note takes the picture
    assert overlay.zone_tool == "" and not panel.draw_line.isChecked() and overlay.spot_armed
    overlay.arm_spot(False)
    panel.draw_line.click()
    overlay.start_paint(1, 2)  # so does the paint brush, and the zone takes it back
    assert overlay.zone_tool == "" and not panel.draw_line.isChecked() and overlay.brush.active
    panel.draw_line.click()
    assert overlay.zone_tool == "line" and not overlay.brush.active
    panel.draw_line.click()

    # what the engine answers is drawn where it is in the picture; boxes only while it stands
    overlay.data["spatial"] = {
        "labels": True, "zoneShapes": [AREA, LINE, {"id": 6, "area": "bad"}],
        "paths": [{"points": [[0, 0], [20, 0], [40, 0]]}, {"points": [[1, 1]]}, "bad"],
        "boxes": [{"label": "Ball", "quad": [[0, 0], [20, 0], [20, 20], [0, 20]]}],
    }
    drawn = overlay.spatial_shapes()
    assert [(k, len(p), t) for k, p, t in drawn] == [("area", 3, "Door"), ("line", 2, "Gate"), ("box", 4, "Ball"), ("path", 3, "")]
    assert drawn[2][1][2] == QPointF(20, 30)
    overlay.monitor.playing = True
    assert [k for k, _p, _t in overlay.spatial_shapes()] == ["area", "line"]
    image = QImage(1000, 600, QImage.Format.Format_ARGB32)
    image.fill(0)
    painter = QPainter(image)
    overlay.paint(painter)
    painter.end()
    assert image.pixelColor(60, 20).alpha() > 0, "the upper edge of the zone"
