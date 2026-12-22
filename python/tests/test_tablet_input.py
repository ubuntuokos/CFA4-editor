"""CFA4-DIGITAL-DRAWING-001 D3: pen samples, mouse fallback, bounded strokes (R2.4, R2.6)."""

from __future__ import annotations

import math
from enum import Enum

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
