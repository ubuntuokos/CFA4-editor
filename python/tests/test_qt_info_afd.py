"""DECKLINK-001 F3.4.5: the Info panel's read-only ``AFD:`` row, without an engine."""

from __future__ import annotations

import os
from collections.abc import Iterator
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")

from cfa4_qt.panels.info import InfoPanel


def _item(extra: list[dict[str, Any]]) -> dict[str, Any]:
    fields = [
        {"name": "Media Type", "value": "Movie", "editable": False},
        {"name": "Frame Rate", "value": "25.00 fps", "editable": False},
        {"name": "Video Info", "value": "1920 x 1080 (1.0000)", "editable": False},
        {"name": "Video Codec", "value": "ProRes 422", "editable": False},
        {"name": "Media Duration", "value": "00:00:40:00", "editable": False},
        *extra,
    ]
    return {"name": "take1.mov", "fields": fields}


@pytest.fixture(scope="module")
def app() -> Iterator[Any]:
    yield QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def test_afd_row_follows_the_codec_row_and_is_plain_text(app: Any) -> None:
    panel = InfoPanel()
    panel.update_info(_item([{"name": "AFD", "value": "10/8 · 16:9", "editable": False}]), None, 0)
    text = panel.item_lines.text()
    assert "AFD:" in text and "10/8 · 16:9" in text
    assert text.index("Codec:") < text.index("AFD:") < text.index("Duration:")


def test_no_afd_field_no_row(app: Any) -> None:
    panel = InfoPanel()
    panel.update_info(_item([]), None, 0)
    assert "AFD" not in panel.item_lines.text()


def test_afd_value_is_escaped(app: Any) -> None:
    panel = InfoPanel()
    panel.update_info(_item([{"name": "AFD", "value": "<b>10</b>", "editable": False}]), None, 0)
    assert "<b>10</b>" not in panel.item_lines.text().replace("&lt;b&gt;", "")
