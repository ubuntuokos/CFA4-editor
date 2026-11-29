"""The Export window's hardware quality rows (plan CFA4-NVENC-131-002): shown only where the engine's
``export.hardwareCaps`` offers them, sending nothing until touched."""

from __future__ import annotations

import os
from collections.abc import Iterator
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")

from cfa4_qt.panels.export_hw import HardwareTuningRows


@pytest.fixture(scope="module")
def app() -> Iterator[Any]:
    yield QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def make(app: Any) -> tuple[Any, HardwareTuningRows]:
    host = QtWidgets.QWidget()
    form = QtWidgets.QFormLayout(host)
    return host, HardwareTuningRows(host, form)


def shown(rows: HardwareTuningRows) -> tuple[bool, bool, bool]:
    f = rows.form
    return (f.isRowVisible(rows.quality), f.isRowVisible(rows.lookahead), f.isRowVisible(rows.uni_b))


def test_rows_are_hidden_without_caps_or_when_not_hevc_hardware(app: Any) -> None:
    _host, rows = make(app)
    rows.sync(True)
    assert shown(rows) == (False, False, False)
    rows.set_caps({"ultraHighQuality": True, "maxLookaheadLevel": 3, "uniDirectionalB": True})
    rows.sync(False)
    assert shown(rows) == (False, False, False)
    rows.sync(True)
    assert shown(rows) == (True, True, True)


def test_only_the_offered_rows_show_and_lookahead_stops_at_the_maximum(app: Any) -> None:
    _host, rows = make(app)
    rows.set_caps({"ultraHighQuality": False, "maxLookaheadLevel": 2, "uniDirectionalB": False})
    rows.sync(True)
    assert shown(rows) == (False, True, False)
    assert [rows.lookahead.itemData(i) for i in range(rows.lookahead.count())] == ["default", "off", "1", "2", "auto"]
    rows.set_caps("not a dict")  # a reply that is not a map offers nothing
    rows.sync(True)
    assert shown(rows) == (False, False, False)


def test_untouched_rows_send_nothing_and_touched_ones_send_their_choice(app: Any) -> None:
    _host, rows = make(app)
    rows.set_caps({"ultraHighQuality": True, "maxLookaheadLevel": 3, "uniDirectionalB": True})
    rows.sync(True)
    assert rows.params(set()) == {}
    rows.quality.setChecked(True)
    rows.lookahead.setCurrentIndex(rows.lookahead.findData("3"))
    rows.uni_b.setChecked(True)
    assert rows.params({"hwTuning", "hwLookahead", "hwUniDirectionalB"}) == {"hwTuning": "ultraHighQuality", "hwLookahead": "3", "hwUniDirectionalB": True}
    assert rows.params({"hwTuning"}) == {"hwTuning": "ultraHighQuality"}
    rows.sync(False)  # not H.265 with hardware on: nothing is sent, whatever was touched
    assert rows.params({"hwTuning", "hwLookahead", "hwUniDirectionalB"}) == {}


def test_changes_are_reported_by_key(app: Any) -> None:
    _host, rows = make(app)
    rows.set_caps({"ultraHighQuality": True, "maxLookaheadLevel": 1, "uniDirectionalB": True})
    seen: list[str] = []
    rows.changed.connect(seen.append)
    rows.quality.setChecked(True)
    rows.uni_b.setChecked(True)
    rows.lookahead.setCurrentIndex(1)
    assert seen == ["hwTuning", "hwUniDirectionalB", "hwLookahead"]


def test_resolved_tuning_is_shown_in_untouched_rows_only(app: Any) -> None:
    _host, rows = make(app)
    rows.set_caps({"ultraHighQuality": True, "maxLookaheadLevel": 3, "uniDirectionalB": True})
    rows.sync(True)
    rows.show({"quality": "ultraHighQuality", "lookahead": "2", "uniDirectionalB": True}, set())
    assert (rows.quality.isChecked(), rows.lookahead.currentData(), rows.uni_b.isChecked()) == (True, "2", True)
    # a preset without them clears the rows the user left alone, and keeps the one they changed
    rows.show({}, {"hwLookahead"})
    rows.show({"quality": "highQuality", "lookahead": "default", "uniDirectionalB": False}, {"hwLookahead"})
    assert (rows.quality.isChecked(), rows.lookahead.currentData(), rows.uni_b.isChecked()) == (False, "2", False)


def test_the_b_pyramid_row_needs_seven_b_frames_and_hierarchical_references(app: Any) -> None:
    _host, rows = make(app)
    rows.set_caps({"bFrameRefs": True, "maxBFrames": 4, "temporalFilter": True})
    rows.sync(True)
    assert not rows.form.isRowVisible(rows.pyramid)
    rows.set_caps({"bFrameRefs": True, "maxBFrames": 7, "temporalFilter": True})
    rows.sync(True)
    assert rows.form.isRowVisible(rows.pyramid)
    assert rows.params(set()) == {}
    rows.pyramid.setCurrentIndex(1)
    assert rows.params({"hwBPyramid"}) == {"hwBFrames": 7, "hwBFrameRefs": True, "hwTemporalFilter": True}
    rows.set_caps({"bFrameRefs": True, "maxBFrames": 7, "temporalFilter": False})
    rows.sync(True)
    assert rows.params({"hwBPyramid"})["hwTemporalFilter"] is False
    rows.pyramid.setCurrentIndex(0)
    assert rows.params({"hwBPyramid"}) == {"hwBFrames": 0, "hwBFrameRefs": False, "hwTemporalFilter": False}
    rows.show({"bFrames": 7, "bFrameRefs": True}, set())
    assert rows.pyramid.currentData() == "pyramid"
    rows.show({"bFrames": 0, "bFrameRefs": False}, set())
    assert rows.pyramid.currentData() == "default"
