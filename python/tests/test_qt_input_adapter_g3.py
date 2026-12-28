"""CFA4-INPUT-ADAPTER-001 G3: native touchpad and touch screen gestures (IA-08, IA-10)."""

from __future__ import annotations

from typing import Any

import pytest

pytest.importorskip("PySide6.QtWidgets")

from PySide6 import QtCore, QtGui, QtWidgets
from PySide6.QtTest import QTest

from cfa4_qt.gesture_hud import GestureLayer, TouchFingers, gesture_capabilities
from test_qt_input_adapter_g1 import app

__all__ = ["app"]


class Engine:
    def __init__(self, armed: bool = True) -> None:
        self.armed = armed
        self.samples: list[dict[str, Any]] = []

    def execute(self, command: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
        if command == "surface.gesture.sample":
            self.samples.append(dict(params))
        elif on_reply is not None:
            on_reply({"armed": self.armed}, None)


@pytest.fixture
def layer(app: QtWidgets.QApplication) -> Any:
    window = QtWidgets.QMainWindow()
    window.resize(400, 300)
    window.show()
    engine = Engine()
    gestures = GestureLayer(window, engine)
    app.processEvents()
    engine.samples.clear()
    yield window, engine, gestures
    window.close()
    window.deleteLater()


def natives(engine: Engine) -> list[dict[str, Any]]:
    return [s for s in engine.samples if s["op"] == "native"]


def native(window: QtWidgets.QWidget, kind: QtCore.Qt.NativeGestureType, value: float = 0.0, delta: tuple[float, float] = (0, 0)) -> None:
    handle = window.windowHandle()
    at = QtCore.QPointF(50, 50)
    event = QtGui.QNativeGestureEvent(
        kind, QtGui.QPointingDevice.primaryPointingDevice(), 2, at, at, at, value, QtCore.QPointF(*delta)
    )
    QtWidgets.QApplication.sendEvent(handle, event)


def test_ia08_a_touchpad_gesture_goes_to_the_engine_once(layer: Any) -> None:
    window, engine, _gestures = layer
    kinds = QtCore.Qt.NativeGestureType
    native(window, kinds.BeginNativeGesture)
    native(window, kinds.ZoomNativeGesture, 0.2)
    native(window, kinds.ZoomNativeGesture, 0.1)
    native(window, kinds.RotateNativeGesture, 4.0)
    native(window, kinds.PanNativeGesture, delta=(30, -5))
    assert natives(engine) == []
    native(window, kinds.EndNativeGesture)
    (sent,) = natives(engine)
    assert (sent["fingers"], sent["zoom"], sent["rotate"], sent["panX"], sent["panY"], sent["from"]) == (2, 300, 4000, 30, -5, "window")


def test_ia08_unarmed_sends_nothing(app: QtWidgets.QApplication) -> None:
    window = QtWidgets.QMainWindow()
    window.show()
    engine = Engine(armed=False)
    gestures = GestureLayer(window, engine)
    app.processEvents()
    for kind in (QtCore.Qt.NativeGestureType.BeginNativeGesture, QtCore.Qt.NativeGestureType.EndNativeGesture):
        native(window, kind)
    assert natives(engine) == [] and gestures is not None
    window.close()
    window.deleteLater()


def test_ia08_two_fingers_on_a_touch_screen(layer: Any) -> None:
    window, engine, _gestures = layer
    screen = QTest.createTouchDevice(QtGui.QInputDevice.DeviceType.TouchScreen)
    touch = QTest.touchEvent(window, screen, False)
    touch.press(0, QtCore.QPoint(100, 150), window)
    touch.commit()
    touch.stationary(0)
    touch.press(1, QtCore.QPoint(200, 150), window)
    touch.commit()
    touch.move(0, QtCore.QPoint(75, 150), window)
    touch.move(1, QtCore.QPoint(225, 150), window)
    touch.commit()
    touch.release(0, QtCore.QPoint(75, 150), window)
    touch.release(1, QtCore.QPoint(225, 150), window)
    touch.commit()
    QtWidgets.QApplication.processEvents()
    (sent,) = natives(engine)
    assert sent["fingers"] == 2 and sent["zoom"] == 500 and sent["rotate"] == 0 and sent["panX"] == 0


def test_ia08_rotation_is_clockwise_positive() -> None:
    fingers = TouchFingers()
    assert fingers.add({0: QtCore.QPointF(0, 0), 1: QtCore.QPointF(100, 0)})
    fingers.add({0: QtCore.QPointF(0, 0), 1: QtCore.QPointF(0, 100)})  # y grows downwards
    assert fingers.total.rotate == pytest.approx(90)


def test_ia10_capabilities_are_reported_as_qt_has_them(app: QtWidgets.QApplication) -> None:
    screen, touchpad = gesture_capabilities()
    kinds = {device.type() for device in QtGui.QInputDevice.devices()}
    assert screen == (QtGui.QInputDevice.DeviceType.TouchScreen in kinds)
    assert isinstance(touchpad, bool)
