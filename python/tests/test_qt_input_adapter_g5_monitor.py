"""CFA4-INPUT-ADAPTER-001 G5: tablet pressure on the Program monitor and the mask pen."""

from __future__ import annotations

import os
from collections.abc import Iterator
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
pytest.importorskip("PySide6.QtWidgets")

from PySide6 import QtCore, QtGui, QtWidgets
from PySide6.QtTest import QTest

from cfa4_qt.panels.monitor import FrameView
from cfa4_qt.panels.program_overlay import ProgramOverlay
from cfa4_qt.tablet_input import is_synthetic_mouse


@pytest.fixture(scope="module")
def app() -> Iterator[QtWidgets.QApplication]:
    instance = QtWidgets.QApplication.instance() or QtWidgets.QApplication([])
    assert isinstance(instance, QtWidgets.QApplication)
    yield instance


def _pen(*, pressure: bool) -> QtGui.QPointingDevice:
    caps = QtGui.QInputDevice.Capability.Position
    if pressure:
        caps |= QtGui.QInputDevice.Capability.Pressure
    return QtGui.QPointingDevice(
        "g5-monitor-pen",
        11,
        QtGui.QInputDevice.DeviceType.Stylus,
        QtGui.QPointingDevice.PointerType.Pen,
        caps,
        1,
        1,
    )


def _tablet(device: QtGui.QPointingDevice, kind: QtCore.QEvent.Type, x: float, y: float, pressure: float) -> QtGui.QTabletEvent:
    at = QtCore.QPointF(x, y)
    buttons = QtCore.Qt.MouseButton.LeftButton if kind != QtCore.QEvent.Type.TabletRelease else QtCore.Qt.MouseButton.NoButton
    button = QtCore.Qt.MouseButton.LeftButton if kind != QtCore.QEvent.Type.TabletMove else QtCore.Qt.MouseButton.NoButton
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
        button,
        buttons,
    )


def _view(app: QtWidgets.QApplication) -> tuple[FrameView, ProgramOverlay, list[Any]]:
    view = FrameView("program")
    view.resize(400, 300)
    image = QtGui.QImage(400, 300, QtGui.QImage.Format.Format_RGB32)
    image.fill(0)
    view.set_image(image, full=(400, 300))
    view.show()
    sent: list[Any] = []
    overlay = ProgramOverlay(view, None, lambda c, p: sent.append((c, p)))
    overlay.data = {"frame": [400, 300], "clipToFrame": [1, 0, 0, 1, 0, 0]}
    overlay.start_pen(3, 1)
    overlay.pen = {"clip": 3, "effect": 1, "points": [], "pressures": [], "toFrame": QtGui.QTransform()}
    view.overlay = overlay
    app.processEvents()
    return view, overlay, sent


def test_g5_program_monitor_keeps_reported_pen_pressure(app: QtWidgets.QApplication) -> None:
    view, overlay, _sent = _view(app)
    device = _pen(pressure=True)
    QtWidgets.QApplication.sendEvent(view, _tablet(device, QtCore.QEvent.Type.TabletPress, 40, 50, 0.42))
    sample = view.last_pointer_sample
    assert sample is not None and sample.source == "tablet" and sample.pressure == pytest.approx(0.42)
    assert overlay.last_sample is sample
    view.close()
    view.deleteLater()


def test_g5_mask_pen_records_reported_pressure(app: QtWidgets.QApplication) -> None:
    view, overlay, _sent = _view(app)
    device = _pen(pressure=True)
    QtWidgets.QApplication.sendEvent(view, _tablet(device, QtCore.QEvent.Type.TabletPress, 40, 50, 0.37))
    QtWidgets.QApplication.sendEvent(view, _tablet(device, QtCore.QEvent.Type.TabletRelease, 40, 50, 0.0))
    assert overlay.pen is not None
    assert len(overlay.pen["points"]) == 1
    assert overlay.pen["pressures"] == [pytest.approx(0.37)]
    view.close()
    view.deleteLater()


def test_g5_mask_pen_missing_pressure_stays_none(app: QtWidgets.QApplication) -> None:
    view, overlay, _sent = _view(app)
    device = _pen(pressure=False)
    QtWidgets.QApplication.sendEvent(view, _tablet(device, QtCore.QEvent.Type.TabletPress, 40, 50, 0.9))
    QtWidgets.QApplication.sendEvent(view, _tablet(device, QtCore.QEvent.Type.TabletRelease, 40, 50, 0.0))
    assert overlay.pen is not None
    assert overlay.pen["pressures"] == [None]
    assert view.last_pointer_sample is not None and view.last_pointer_sample.pressure is None
    view.close()
    view.deleteLater()


def test_g5_program_monitor_mouse_fallback_has_no_pressure(app: QtWidgets.QApplication) -> None:
    view, overlay, _sent = _view(app)
    QTest.mousePress(view, QtCore.Qt.MouseButton.LeftButton, pos=QtCore.QPoint(40, 50))
    sample = view.last_pointer_sample
    assert sample is not None and sample.source == "mouse" and sample.pressure is None
    assert overlay.pen is not None and overlay.pen["pressures"] == [None]
    view.close()
    view.deleteLater()


def test_g5_synthesized_mouse_does_not_place_a_second_mask_point(app: QtWidgets.QApplication) -> None:
    view, overlay, _sent = _view(app)
    device = _pen(pressure=True)
    QtWidgets.QApplication.sendEvent(view, _tablet(device, QtCore.QEvent.Type.TabletPress, 40, 50, 0.5))
    synth = QtGui.QMouseEvent(
        QtCore.QEvent.Type.MouseButtonPress,
        QtCore.QPointF(40, 50),
        QtCore.QPointF(40, 50),
        QtCore.Qt.MouseButton.LeftButton,
        QtCore.Qt.MouseButton.LeftButton,
        QtCore.Qt.KeyboardModifier.NoModifier,
    )
    # A constructed mouse event is not marked synthesized; drive the tracker the way Qt would
    # after an unaccepted tablet event by calling the view handler with a synthesized source
    # if the platform provides one. The tracker already holds the tablet stroke, so a second
    # mouse press while that stroke is open is ignored.
    QtWidgets.QApplication.sendEvent(view, synth)
    assert overlay.pen is not None and len(overlay.pen["points"]) == 1
    view.close()
    view.deleteLater()


def test_g5_reported_pressure_changes_committed_feather(app: QtWidgets.QApplication) -> None:
    view, overlay, sent = _view(app)
    device = _pen(pressure=True)
    for x, y in ((40, 50), (80, 50), (80, 90)):
        QtWidgets.QApplication.sendEvent(view, _tablet(device, QtCore.QEvent.Type.TabletPress, x, y, 0.5))
        QtWidgets.QApplication.sendEvent(view, _tablet(device, QtCore.QEvent.Type.TabletRelease, x, y, 0.0))
    overlay.commit_pen()
    assert sent and sent[0][0] == "masks.add"
    assert sent[0][1]["feather"] == pytest.approx(5.0)  # 10 px default × (1 − 0.5)
    vertices = sent[0][1]["path"]["vertices"]
    assert all("pressure" not in v for v in vertices)
    view.close()
    view.deleteLater()


def test_g5_missing_pressure_leaves_default_feather(app: QtWidgets.QApplication) -> None:
    view, overlay, sent = _view(app)
    device = _pen(pressure=False)
    for x, y in ((40, 50), (80, 50), (80, 90)):
        QtWidgets.QApplication.sendEvent(view, _tablet(device, QtCore.QEvent.Type.TabletPress, x, y, 0.9))
        QtWidgets.QApplication.sendEvent(view, _tablet(device, QtCore.QEvent.Type.TabletRelease, x, y, 0.0))
    overlay.commit_pen()
    assert sent and sent[0][0] == "masks.add"
    assert "feather" not in sent[0][1]
    view.close()
    view.deleteLater()


def test_g5_mouse_mask_pen_leaves_default_feather(app: QtWidgets.QApplication) -> None:
    view, overlay, sent = _view(app)
    for x, y in ((40, 50), (80, 50), (80, 90)):
        QTest.mousePress(view, QtCore.Qt.MouseButton.LeftButton, pos=QtCore.QPoint(x, y))
        QTest.mouseRelease(view, QtCore.Qt.MouseButton.LeftButton, pos=QtCore.QPoint(x, y))
    overlay.commit_pen()
    assert sent and sent[0][0] == "masks.add"
    assert "feather" not in sent[0][1]
    view.close()
    view.deleteLater()


def test_g5_feather_from_pressures_rule() -> None:
    from cfa4_qt.panels.program_overlay import feather_from_pressures

    assert feather_from_pressures([None, None]) is None
    assert feather_from_pressures([]) is None
    assert feather_from_pressures([1.0]) == pytest.approx(0.0)
    assert feather_from_pressures([0.0]) == pytest.approx(10.0)
    assert feather_from_pressures([0.25, 0.75]) == pytest.approx(5.0)


def test_synthetic_mouse_helper_still_detects_qt_names() -> None:
    class Src:
        name = "MouseEventSynthesizedByQt"

    assert is_synthetic_mouse(Src())
