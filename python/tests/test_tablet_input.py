"""CFA4-DIGITAL-DRAWING-001 D3: pen samples, mouse fallback, bounded strokes (R2.4, R2.6)."""

from __future__ import annotations

import math
from enum import Enum, Flag

import pytest

from cfa4_qt import tablet_input as ti


@pytest.mark.parametrize("bad", [math.nan, math.inf, -math.inf, 1e300, None, "x", [], object()])
def test_bad_position_is_rejected(bad: object) -> None:
    assert ti.sample_from_tablet(bad, 1.0, 0.5) is None
    assert ti.sample_from_tablet(1.0, bad, 0.5) is None
    assert ti.sample_from_mouse(bad, 1.0) is None


def test_pressure_is_clamped_and_absent_when_not_reported() -> None:
    s = ti.sample_from_tablet(1, 2, 1.7, caps=("pressure",))
    assert s is not None and s.pressure == 1.0
    assert ti.sample_from_tablet(1, 2, -3, caps=("pressure",)).pressure == 0.0  # type: ignore[union-attr]
    assert ti.sample_from_tablet(1, 2, math.nan, caps=("pressure",)).pressure is None  # type: ignore[union-attr]
    assert ti.sample_from_tablet(1, 2, 0.5, caps=()).pressure is None  # type: ignore[union-attr]


def test_tilt_and_rotation_only_with_the_capability() -> None:
    none = ti.sample_from_tablet(0, 0, 0.5, 30, 40, 90, caps=("pressure",))
    assert none is not None and none.tilt_x is None and none.tilt_y is None and none.rotation is None
    full = ti.sample_from_tablet(0, 0, 0.5, 300, -300, 400, caps=("pressure", "tilt", "rotation"))
    assert full is not None and (full.tilt_x, full.tilt_y, full.rotation) == (90.0, -90.0, 360.0)


def test_mouse_sample_has_no_measured_pressure() -> None:
    s = ti.sample_from_mouse(3, 4, 7)
    assert s is not None and s.source == "mouse" and s.pressure is None and s.t_ms == 7


def test_timestamp_is_never_negative_or_garbage() -> None:
    for t in (-5, math.nan, "x", None, 2**60):
        s = ti.sample_from_tablet(0, 0, 0.1, t_ms=t)
        assert s is not None and s.t_ms == 0


def test_synthetic_mouse_detection() -> None:
    class Src(Enum):
        MouseEventNotSynthesized = 0
        MouseEventSynthesizedBySystem = 1
        MouseEventSynthesizedByQt = 2

    assert not ti.is_synthetic_mouse(Src.MouseEventNotSynthesized)
    assert ti.is_synthetic_mouse(Src.MouseEventSynthesizedBySystem)
    assert ti.is_synthetic_mouse(Src.MouseEventSynthesizedByQt)
    assert not ti.is_synthetic_mouse(None)
    assert not ti.is_synthetic_mouse(3)


def test_stroke_is_bounded_and_keeps_the_original_points() -> None:
    st = ti.Stroke(limit=3)
    pts = [ti.sample_from_tablet(i, i, 0.5) for i in range(5)]
    assert [st.add(p) for p in pts] == [True, True, True, False, False]
    assert st.truncated and [p.x for p in st.points] == [0.0, 1.0, 2.0]
    assert not st.add(None)


def test_stroke_default_limit_and_pressure_flag() -> None:
    st = ti.Stroke()
    assert st.limit == 20_000 and not st.measured_pressure
    st.add(ti.sample_from_mouse(1, 1))
    assert not st.measured_pressure
    st.add(ti.sample_from_tablet(1, 1, 0.4))
    assert st.measured_pressure


def test_zero_or_negative_limit_accepts_nothing() -> None:
    for limit in (0, -1):
        st = ti.Stroke(limit=limit)
        assert not st.add(ti.sample_from_mouse(1, 1)) and st.truncated


class _Cap(Flag):
    Pressure = 1
    XTilt = 2
    YTilt = 4
    Rotation = 8


class _Dev:
    def __init__(self, caps: _Cap) -> None:
        self._c = caps

    def capabilities(self) -> _Cap:
        return self._c


class _Pt:
    def __init__(self, x: float, y: float) -> None:
        self._x, self._y = x, y

    def x(self) -> float:
        return self._x

    def y(self) -> float:
        return self._y


class _PtrType(Enum):
    Pen = 1
    Eraser = 3


class _Ev:
    def __init__(self, x: float = 10, y: float = 20, p: float = 0.5, caps: _Cap = _Cap.Pressure,
                 ptr: _PtrType = _PtrType.Pen) -> None:
        self._a = (x, y, p, caps, ptr)

    def position(self) -> _Pt:
        return _Pt(self._a[0], self._a[1])

    def pressure(self) -> float:
        return self._a[2]

    def xTilt(self) -> float:  # noqa: N802 - Qt name
        return 10.0

    def yTilt(self) -> float:  # noqa: N802
        return -10.0

    def rotation(self) -> float:
        return 45.0

    def pointerType(self) -> _PtrType:  # noqa: N802
        return self._a[4]

    def pointingDevice(self) -> _Dev:  # noqa: N802
        return _Dev(self._a[3])

    def timestamp(self) -> int:
        return 5


def test_device_caps_reads_only_reported_capabilities() -> None:
    assert ti.device_caps(_Dev(_Cap.Pressure)) == ("pressure",)
    assert ti.device_caps(_Dev(_Cap.Pressure | _Cap.XTilt | _Cap.Rotation)) == ("pressure", "tilt", "rotation")
    assert ti.device_caps(object()) == ()


def test_qt_event_sample_scales_and_respects_caps() -> None:
    s = ti.sample_from_qt_tablet_event(_Ev(caps=_Cap.Pressure), scale=(2.0, 0.5))
    assert s is not None and (s.x, s.y, s.pressure) == (20.0, 10.0, 0.5)
    assert s.tilt_x is None and s.rotation is None and s.source == "tablet" and not s.eraser
    full = ti.sample_from_qt_tablet_event(_Ev(caps=_Cap.Pressure | _Cap.XTilt | _Cap.Rotation, ptr=_PtrType.Eraser))
    assert full is not None and full.tilt_x == 10.0 and full.rotation == 45.0 and full.eraser


def test_qt_event_hostile_objects_are_dropped() -> None:
    assert ti.sample_from_qt_tablet_event(object()) is None
    assert ti.sample_from_qt_tablet_event(_Ev(x=math.nan)) is None


def _t(x: float) -> ti.TabletSample:
    s = ti.sample_from_tablet(x, x, 0.5)
    assert s is not None
    return s


def _m(x: float) -> ti.TabletSample:
    s = ti.sample_from_mouse(x, x)
    assert s is not None
    return s


def test_tracker_tablet_stroke_ignores_mouse_and_synthetic_mouse() -> None:
    tr = ti.PenTracker()
    assert tr.press(_t(1))
    assert not tr.press(_m(2))  # no second stroke while one is active
    assert not tr.move(_m(3))  # mouse during a tablet stroke is ignored
    assert tr.move(_t(4))
    st = tr.release(_t(5))
    assert st is not None and [p.x for p in st.points] == [1.0, 4.0, 5.0] and not tr.active


def test_tracker_synthesized_mouse_never_starts_a_stroke() -> None:
    tr = ti.PenTracker()
    assert not tr.press(_m(1), synthetic=True)
    assert tr.release(_m(1), synthetic=True) is None


def test_tracker_real_mouse_fallback_has_no_pressure() -> None:
    tr = ti.PenTracker()
    assert tr.press(_m(1)) and tr.move(_m(2))
    st = tr.release()
    assert st is not None and not st.measured_pressure and len(st.points) == 2


def test_tracker_stroke_point_limit_and_cancel() -> None:
    tr = ti.PenTracker(limit=2)
    tr.press(_t(1))
    tr.move(_t(2))
    assert not tr.move(_t(3))
    tr.cancel()
    assert not tr.active and tr.release() is None


def test_layer_strokes_are_bounded() -> None:
    layer = ti.LayerStrokes(limit=2)
    s = ti.Stroke()
    s.add(_t(1))
    assert not layer.finish(ti.Stroke())  # empty stroke
    assert layer.finish(s) and layer.finish(s) and not layer.finish(s)
    assert len(layer.strokes) == 2 and layer.rejected == 1
    assert ti.MAX_STROKES_PER_LAYER == 5_000
