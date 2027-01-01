"""Line ends on the Program monitor (CFA4-EXPLAINER-VIDEO-001 EX-1): where a dropped end goes."""

from __future__ import annotations

import os
from typing import Any

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import pytest

pytest.importorskip("PySide6")

from PySide6 import QtCore, QtGui  # noqa: E402

from cfa4_qt.panels.program_graphics import GraphicsTools, Layer  # noqa: E402

IDENTITY = QtGui.QTransform()


def layer(n: int, box: list[float], **extra: Any) -> Layer:
    d = {"clip": 7, "layer": n, "uid": n + 1, "local": box, "shape": {"shape": 0}, **extra}
    return Layer(d, IDENTITY, IDENTITY)


LINE = {"shape": 4, "line": {"ends": [[0, 0], [100, 50]], "from": None, "to": None}}


class Overlay:
    def __init__(self) -> None:
        self.sent: list[tuple[str, dict[str, Any]]] = []

    def send(self, command: str, params: dict[str, Any]) -> None:
        self.sent.append((command, params))


class Tools:
    def __init__(self, layers: list[Layer]) -> None:
        self.overlay = Overlay()
        self._layers = layers

    def layers(self) -> list[Layer]:
        return self._layers


def drop(layers: list[Layer], n: int, x: float, y: float) -> tuple[str, dict[str, Any]]:
    tools = Tools(layers)
    GraphicsTools._drop_line_end(tools, layers[0], n, QtCore.QPointF(x, y))  # type: ignore[arg-type]
    return tools.overlay.sent[0]


def test_a_line_has_two_ends_and_other_layers_none() -> None:
    assert layer(0, [0, 0, 100, 50], shape=LINE).line_ends() == [QtCore.QPointF(0, 0), QtCore.QPointF(100, 50)]
    assert layer(1, [0, 0, 100, 50]).line_ends() == []
    assert layer(1, [0, 0, 1, 1], shape={"shape": 4, "line": {"ends": [None, [1, 1]]}}).line_ends() == []


def test_an_end_dropped_on_a_layer_is_tied_and_elsewhere_stays() -> None:
    line = layer(0, [0, 0, 100, 50], shape=LINE)
    box = layer(1, [200, 0, 300, 100])
    assert drop([line, box], 1, 250, 50) == ("graphics.connect", {"clip": 7, "layer": 0, "to": 2})
    assert drop([line, box], 0, 250, 50) == ("graphics.connect", {"clip": 7, "layer": 0, "from": 2})
    assert drop([line, box], 1, 500, 500) == (
        "graphics.disconnect",
        {"clip": 7, "layer": 0, "end": "end", "point": [500.0, 500.0]},
    )
    # neither the line itself, another line nor a group takes an end
    other = layer(2, [200, 0, 300, 100], shape=LINE)
    group = layer(3, [200, 0, 300, 100], group=True)
    assert drop([line, other, group], 1, 250, 50)[0] == "graphics.disconnect"
