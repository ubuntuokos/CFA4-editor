"""CFA4-INPUT-ADAPTER-001 G5: QTabletEvent pressure, missing capability, mouse fallback."""

from __future__ import annotations

import os
from collections.abc import Iterator
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
pytest.importorskip("PySide6.QtWidgets")

from PySide6 import QtCore, QtGui, QtWidgets
from PySide6.QtTest import QTest

from cfa4_qt import gesture_hud
from cfa4_qt import tablet_input as ti
from cfa4_qt.gesture_hud import GestureLayer, tablet_capabilities

pytestmark = pytest.mark.filterwarnings("ignore::DeprecationWarning")


@pytest.fixture(scope="module")
def app() -> Iterator[QtWidgets.QApplication]:
    instance = QtWidgets.QApplication.instance() or QtWidgets.QApplication([])
    assert isinstance(instance, QtWidgets.QApplication)
    yield instance


@pytest.fixture(autouse=True)
def _reset_tablet_flags() -> Iterator[None]:
    gesture_hud.seen_tablet = False
    gesture_hud.seen_tablet_pressure = False
    yield
    gesture_hud.seen_tablet = False
    gesture_hud.seen_tablet_pressure = False


class Engine:
    def __init__(self) -> None:
        self.samples: list[dict[str, Any]] = []

    def execute(self, command: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
        if command == "surface.gesture.sample":
            self.samples.append(dict(params))
        elif on_reply is not None:
            on_reply({"armed": False}, None)


def _pen(*, pressure: bool) -> QtGui.QPointingDevice:
    caps = QtGui.QInputDevice.Capability.Position | QtGui.QInputDevice.Capability.XTilt
    if pressure:
        caps |= QtGui.QInputDevice.Capability.Pressure
    return QtGui.QPointingDevice(
        "g5-pen",
        7,
        QtGui.QInputDevice.DeviceType.Stylus,
        QtGui.QPointingDevice.PointerType.Pen,
        caps,
        1,
        1,
    )


def _tablet_event(device: QtGui.QPointingDevice, pressure: float, kind: QtCore.QEvent.Type = QtCore.QEvent.Type.TabletPress) -> QtGui.QTabletEvent:
    at = QtCore.QPointF(12.0, 34.0)
    return QtGui.QTabletEvent(
        kind,
        device,
        at,
        at,
        pressure,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        QtCore.Qt.KeyboardModifier.NoModifier,
        QtCore.Qt.MouseButton.LeftButton,
        QtCore.Qt.MouseButton.LeftButton,
    )


def test_g5_pressure_from_qtablet_event_is_kept(app: QtWidgets.QApplication) -> None:
    device = _pen(pressure=True)  # QTabletEvent does not own the device
    sample = ti.sample_from_qt_tablet_event(_tablet_event(device, 0.42))
    assert sample is not None
    assert sample.source == "tablet"
    assert sample.pressure == pytest.approx(0.42)


def test_g5_pressure_is_clamped_to_unit_range(app: QtWidgets.QApplication) -> None:
    device = _pen(pressure=True)
    high = ti.sample_from_qt_tablet_event(_tablet_event(device, 1.7))
    low = ti.sample_from_qt_tablet_event(_tablet_event(device, -0.3))
    assert high is not None and high.pressure == 1.0
    assert low is not None and low.pressure == 0.0


def test_g5_missing_pressure_capability_stays_none(app: QtWidgets.QApplication) -> None:
    device = _pen(pressure=False)
    sample = ti.sample_from_qt_tablet_event(_tablet_event(device, 0.9))
    assert sample is not None
    assert sample.pressure is None
    assert sample.source == "tablet"


def test_g5_mouse_fallback_has_no_measured_pressure() -> None:
    sample = ti.sample_from_mouse(12.0, 34.0, 5)
    assert sample is not None
    assert sample.source == "mouse"
    assert sample.pressure is None


def test_g5_layer_collects_tablet_pressure_and_does_not_make_a_gesture(app: QtWidgets.QApplication) -> None:
    window = QtWidgets.QMainWindow()
    window.resize(400, 300)
    window.show()
    engine = Engine()
    layer = GestureLayer(window, engine)
    app.processEvents()
    engine.samples.clear()
    device = _pen(pressure=True)
    event = _tablet_event(device, 0.37)
    QtWidgets.QApplication.sendEvent(window, event)
    app.processEvents()
    sample = layer.last_tablet_sample()
    assert sample is not None and sample.pressure == pytest.approx(0.37)
    assert engine.samples == []
    assert not event.isAccepted()
    window.close()
    window.deleteLater()


def test_g5_layer_reports_missing_pressure_and_keeps_the_event(app: QtWidgets.QApplication) -> None:
    window = QtWidgets.QMainWindow()
    window.show()
    engine = Engine()
    layer = GestureLayer(window, engine)
    app.processEvents()
    device = _pen(pressure=False)
    event = _tablet_event(device, 0.88)
    QtWidgets.QApplication.sendEvent(window, event)
    sample = layer.last_tablet_sample()
    assert sample is not None and sample.pressure is None
    assert gesture_hud.seen_tablet and not gesture_hud.seen_tablet_pressure
    assert not event.isAccepted()
    window.close()
    window.deleteLater()


def test_g5_layer_mouse_fallback_has_no_pressure(app: QtWidgets.QApplication) -> None:
    window = QtWidgets.QMainWindow()
    window.resize(200, 200)
    window.show()
    engine = Engine()
    layer = GestureLayer(window, engine)
    app.processEvents()
    QTest.mousePress(window, QtCore.Qt.MouseButton.LeftButton, pos=QtCore.QPoint(20, 20))
    app.processEvents()
    sample = layer.last_mouse_sample()
    assert sample is not None
    assert sample.source == "mouse" and sample.pressure is None
    window.close()
    window.deleteLater()


def test_g5_capabilities_do_not_invent_pressure(app: QtWidgets.QApplication, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(QtGui.QInputDevice, "devices", staticmethod(lambda: []))
    assert tablet_capabilities() == (False, False)
    gesture_hud.seen_tablet = True
    gesture_hud.seen_tablet_pressure = False
    assert tablet_capabilities() == (True, False)
    gesture_hud.seen_tablet_pressure = True
    assert tablet_capabilities() == (True, True)


def test_g5_listed_pen_without_pressure_is_reported_missing(app: QtWidgets.QApplication, monkeypatch: pytest.MonkeyPatch) -> None:
    pen = _pen(pressure=False)
    monkeypatch.setattr(QtGui.QInputDevice, "devices", staticmethod(lambda: [pen]))
    present, pressure = tablet_capabilities()
    assert present and not pressure


def test_g5_listed_pen_with_pressure_is_reported(app: QtWidgets.QApplication, monkeypatch: pytest.MonkeyPatch) -> None:
    pen = _pen(pressure=True)
    monkeypatch.setattr(QtGui.QInputDevice, "devices", staticmethod(lambda: [pen]))
    assert tablet_capabilities() == (True, True)


def test_g5_pressure_touchscreen_is_not_a_tablet(app: QtWidgets.QApplication, monkeypatch: pytest.MonkeyPatch) -> None:
    caps = QtGui.QInputDevice.Capability.Position | QtGui.QInputDevice.Capability.Pressure
    screen = QtGui.QPointingDevice(
        "g5-touch",
        8,
        QtGui.QInputDevice.DeviceType.TouchScreen,
        QtGui.QPointingDevice.PointerType.Finger,
        caps,
        10,
        0,
    )
    monkeypatch.setattr(QtGui.QInputDevice, "devices", staticmethod(lambda: [screen]))
    assert tablet_capabilities() == (False, False)
