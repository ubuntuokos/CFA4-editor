"""Essential Graphics marks values changed by hand and offers the template's (OF-2)."""

from __future__ import annotations

import os
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
pytest.importorskip("PySide6.QtWidgets")

from PySide6.QtWidgets import QApplication, QLabel, QToolButton

from cfa4_qt.panels.essential_graphics import EssentialGraphicsPanel


def state(*, template: bool, manual: list[str]) -> dict[str, Any]:
    return {
        "clip": 7,
        "layer": 0,
        "uid": 3,
        "kind": "text",
        "name": "Title",
        "layers": [{"layer": 0, "kind": "text", "name": "Title", "enabled": True}],
        "manual": manual,
        "template": {"template": "t", "controls": []} if template else None,
        "params": {"text": {"value": "x"}, "position": {"value": [0.0, 0.0], "animatable": True}},
    }


@pytest.fixture(scope="module")
def app() -> QApplication:
    return QApplication.instance() or QApplication([])  # type: ignore[return-value]


def test_a_hand_made_value_is_marked_and_can_go_back(app: QApplication) -> None:
    panel = EssentialGraphicsPanel(None)
    sent: list[tuple[str, dict[str, Any]]] = []
    panel.command.connect(lambda command, params: sent.append((command, params)))
    panel.set_state(state(template=True, manual=["position"]))
    bar = panel.editor.body.findChild(QLabel, "graphics.manual")
    assert bar is not None and "1" in bar.text()
    reset = panel.editor.body.findChild(QToolButton, "graphics.prop.position.reset")
    assert reset is not None
    reset.click()
    assert sent == [("graphics.template.resetValue", {"clip": 7, "uid": 3, "params": ["position"]})]


def test_without_a_template_there_is_nothing_to_go_back_to(app: QApplication) -> None:
    panel = EssentialGraphicsPanel(None)
    panel.set_state(state(template=False, manual=["position"]))
    assert panel.editor.body.findChild(QLabel, "graphics.manual") is not None
    assert panel.editor.body.findChild(QToolButton, "graphics.manual.reset") is None
    assert panel.editor.body.findChild(QToolButton, "graphics.prop.position.reset") is None
