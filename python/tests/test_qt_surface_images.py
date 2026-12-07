"""Key images (CFA4-HW-CONTROL-SURFACES-001 §5.3): size, pixel layout and state, without a device or the engine."""

from __future__ import annotations

import os
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtGui
else:
    QtGui = pytest.importorskip("PySide6.QtGui", exc_type=ImportError)

from cfa4_qt.surface_images import MAX_SIDE, KeyStyle, render_key  # noqa: E402


@pytest.fixture(scope="module")
def app() -> Any:
    from PySide6.QtWidgets import QApplication

    return QApplication.instance() or QApplication([])


def px(k: Any, x: int, y: int) -> tuple[int, ...]:
    i = (y * k.width + x) * 4
    return tuple(k.rgba[i:i + 4])


def test_the_payload_is_width_times_height_times_four(app: Any) -> None:
    k = render_key(72, 72, "Cut")
    assert (k.width, k.height, len(k.rgba)) == (72, 72, 72 * 72 * 4)
    k = render_key(85, 53)  # an odd width: rows are not padded in the payload
    assert len(k.rgba) == 85 * 53 * 4


def test_pixels_are_straight_rgba_top_to_bottom(app: Any) -> None:
    k = render_key(32, 32, style=KeyStyle(background="#102030"))
    assert px(k, 0, 0) == (0x10, 0x20, 0x30, 255) and px(k, 31, 31) == (0x10, 0x20, 0x30, 255)


def test_an_active_key_has_a_frame_not_only_a_colour(app: Any) -> None:
    normal, active = render_key(48, 48), render_key(48, 48, state="active")
    assert px(normal, 0, 0) != px(active, 0, 0)
    assert px(active, 24, 1) == (0x4f, 0x9d, 0xff, 255)


def test_a_label_draws_something_and_a_disabled_label_is_dimmer(app: Any) -> None:
    blank, text, off = render_key(64, 64), render_key(64, 64, "Mute"), render_key(64, 64, "Mute", "disabled")
    assert text.rgba != blank.rgba
    assert off.rgba != text.rgba
    assert sum(text.rgba) > sum(off.rgba) > sum(blank.rgba)


def test_an_icon_is_drawn_and_a_null_icon_is_skipped(app: Any) -> None:
    icon = QtGui.QImage(8, 8, QtGui.QImage.Format.Format_RGBA8888)
    icon.fill(QtGui.QColor("#ff0000"))
    assert render_key(64, 64, icon=icon).rgba != render_key(64, 64).rgba
    assert render_key(64, 64, icon=QtGui.QImage()).rgba == render_key(64, 64).rgba


def test_hostile_input_is_bounded(app: Any) -> None:
    k = render_key(10**9, -5, "x" * 10_000, "nonsense")
    assert (k.width, k.height) == (MAX_SIDE, 1)
    assert len(k.rgba) == MAX_SIDE * 4
    assert render_key(0, 0).rgba[:4] == render_key(1, 1).rgba[:4]
    assert render_key(32, 32, "line\nbreak\t  here").rgba  # whitespace is collapsed
