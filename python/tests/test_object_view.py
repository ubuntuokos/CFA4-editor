"""B-08: the Object View panel parses the engine's positions and keeps solo / mute."""

import math

import pytest

from cfa4_qt.panels.object_view import ObjectMix, parse_positions


def test_positions_are_checked() -> None:
    good = {"object": 2, "bed": False, "azimuth": 90.0, "elevation": 0.0, "distance": 1.0, "gain": 1.0, "audible": True}
    pts = parse_positions(
        [good, {"object": "x"}, {"object": 1, "azimuth": math.nan, "elevation": 0, "distance": 1, "gain": 1}, 7, {**good, "object": 9999}, {**good, "distance": -3}]
    )
    assert [p.index for p in pts] == [2, 2]
    assert pts[0].x == pytest.approx(-1.0)  # 90° counterclockwise is the listener's left
    assert pts[0].ahead == pytest.approx(0.0, abs=1e-9)
    assert pts[1].distance == 0.0
    assert parse_positions(None) == [] and parse_positions("x") == []
    assert len(parse_positions([good] * 1000)) == 128


def test_solo_and_mute_params() -> None:
    m = ObjectMix()
    assert m.params() is None
    m.click(3, mute=False)
    assert m.params() == {"solo": 3}
    m.click(3, mute=False)  # clicking the solo again releases it
    assert m.params() is None
    m.click(5, mute=True)
    m.click(1, mute=True)
    assert m.params() == {"mute": [1, 5]}
    m.click(5, mute=True)
    assert m.params() == {"mute": [1]}
    m.clear()
    assert m.params() is None


def test_the_panel_counts_beds_and_objects_and_reports_clicks() -> None:
    from PySide6.QtWidgets import QApplication

    from cfa4_qt.panels.object_view import ObjectViewPanel

    assert QApplication.instance() or QApplication([])
    panel = ObjectViewPanel()
    rows = [
        {"object": 0, "bed": True, "azimuth": 30, "elevation": 0, "distance": 1, "gain": 1, "audible": True},
        {"object": 10, "bed": False, "azimuth": 0, "elevation": 0, "distance": 0.5, "gain": 1, "audible": True},
    ]
    panel.set_positions(rows)
    assert "1 objects, 1 bed" in panel.info.text()
    seen: list[dict[str, object] | None] = []
    panel.mix_changed.connect(lambda: seen.append(panel.mix.params()))
    panel._picked(10, False)
    panel._picked(0, True)
    panel._picked(-1, False)
    assert seen == [{"solo": 10}, {"solo": 10, "mute": [0]}, None]
    panel.set_positions(None)
    assert panel.points == [] and "0 objects, 0 bed" in panel.info.text()
