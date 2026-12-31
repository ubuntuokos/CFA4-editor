"""DS6h (CFA4-DESIGN-SYSTEM-001): the Timeline's track-header switches follow the interface size, so at 7 pt they stay
inside the header (before, they were 13 pt-sized and spilled over the first clips)."""

from __future__ import annotations

import os

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
pytest.importorskip("PySide6.QtWidgets")

from PySide6.QtWidgets import QApplication

from cfa4_qt.design import scale
from cfa4_qt.panels import timeline
from cfa4_qt.panels.timeline import HEADER_W, Row, TimelineCanvas


@pytest.mark.parametrize("pt", [7, 13, 24])
def test_audio_header_switches_stay_inside_the_header(pt: int) -> None:
    app = QApplication.instance() or QApplication([])
    assert app is not None
    scale.set_size(pt)
    try:
        canvas = TimelineCanvas()
        track = {"id": 20, "name": "A1", "items": []}
        row = Row(20, "A1", "audio", 0, timeline.z(timeline.AUDIO_H), track, "A1")
        cells = canvas.header_cells(row)
        assert max(c.rect.right() for c in cells) <= timeline.z(HEADER_W)
    finally:
        scale.set_size(13)
