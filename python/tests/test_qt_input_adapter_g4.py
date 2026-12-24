"""CFA4-INPUT-ADAPTER-001 G4: a disconnected pointer device ends the Timeline drag (IA-06, IA-07, IA-11)."""

from __future__ import annotations

import os
import random
from collections.abc import Iterator
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
pytest.importorskip("PySide6.QtWidgets")

from PySide6 import QtCore, QtWidgets
from test_qt_input_adapter_g1 import make_canvas

from cfa4_qt.main_window import MainWindow
from cfa4_qt.panels.timeline import Drag


@pytest.fixture(scope="module")
def app() -> Iterator[QtWidgets.QApplication]:
    instance = QtWidgets.QApplication.instance() or QtWidgets.QApplication([])
    assert isinstance(instance, QtWidgets.QApplication)
    yield instance


class _Window:
    """The two things ``MainWindow._on_event`` touches for this event."""

    def __init__(self, canvas: Any) -> None:
        self.timeline = type("T", (), {"canvas": canvas})()
        self.timecode_sync = type("S", (), {"on_event": staticmethod(lambda ev: False)})()

    def send(self, device: str) -> None:
        MainWindow._on_event(self, {"event": "surfaceDisconnected", "device": device})  # type: ignore[arg-type]


def test_ia11_random_drag_and_disconnect_cycles_leave_nothing_stuck(app: QtWidgets.QApplication) -> None:
    window, canvas, commands = make_canvas(app)
    win = _Window(canvas)
    rnd = random.Random(11)
    for _ in range(1000):
        canvas._drag = Drag(kind="scrub", clip=None, origin=QtCore.QPoint(0, 0), origin_time=canvas.playhead)
        device = rnd.choice(["evdev:mouse", "midi:nano", "hid:0b33:0030:x"])
        win.send(device)
        assert (canvas._drag is None) == device.startswith("evdev:"), device  # IA-07
        canvas.cancel_drag("escape")
        assert canvas._drag is None
    assert not commands
    window.close()
