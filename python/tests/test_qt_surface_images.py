"""Key image renderer (CFA4-HW-CONTROL-SURFACES-001, Qt side): size, pixel format, states, and
hostile input. Runs when PySide6 is installed (offscreen)."""

from __future__ import annotations

import os
from typing import TYPE_CHECKING

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtGui
else:
    QtGui = pytest.importorskip("PySide6.QtGui", exc_type=ImportError)

from cfa4_qt.surface_images import (  # noqa: E402
    MAX_SIDE,
    KeySpec,
    KeyState,
    clamp_side,
    render_key_image,
    render_key_rgba,
)


@pytest.fixture(scope="module")
def _app() -> object:
    app = QtGui.QGuiApplication.instance() or QtGui.QGuiApplication([])
    return app


def test_size_and_length(_app: object) -> None:
    data = render_key_rgba(KeySpec(label="Play"), 85, 85)
    assert len(data) == 85 * 85 * 4


def test_odd_width_has_no_row_padding(_app: object) -> None:
    data = render_key_rgba(KeySpec(label="A"), 13, 7)
    assert len(data) == 13 * 7 * 4


def test_format_is_straight_rgba8(_app: object) -> None:
    image = render_key_image(KeySpec(), 8, 8)
    assert image.format() == QtGui.QImage.Format.Format_RGBA8888


def test_background_follows_state(_app: object) -> None:
    normal = render_key_rgba(KeySpec(), 4, 4)[:4]
    active = render_key_rgba(KeySpec(state=KeyState.ACTIVE), 4, 4)[:4]
    assert normal == bytes([32, 34, 38, 255])
    assert active == bytes([0, 120, 215, 255])


def test_label_changes_pixels(_app: object) -> None:
    assert render_key_rgba(KeySpec(label="REC"), 64, 64) != render_key_rgba(KeySpec(), 64, 64)


def test_icon_is_drawn(_app: object) -> None:
    icon = QtGui.QImage(8, 8, QtGui.QImage.Format.Format_ARGB32)
    icon.fill(QtGui.QColor(255, 0, 0))
    with_icon = render_key_rgba(KeySpec(label="x", icon=icon), 64, 64)
    assert with_icon != render_key_rgba(KeySpec(label="x"), 64, 64)


def test_hostile_sizes_are_clamped(_app: object) -> None:
    assert clamp_side(0) == 1
    assert clamp_side(-5) == 1
    assert clamp_side(10**9) == MAX_SIDE
    assert clamp_side("9") == 1
    assert clamp_side(True) == 1
    assert len(render_key_rgba(KeySpec(), 0, -1)) == 4


def test_long_and_odd_labels_do_not_crash(_app: object) -> None:
    for label in ("x" * 100_000, "\u0000퟿‮", "日本語のラベル", "a\nb\nc"):
        assert len(render_key_rgba(KeySpec(label=label), 40, 40)) == 40 * 40 * 4


def test_null_icon_is_ignored(_app: object) -> None:
    spec = KeySpec(label="x", icon=QtGui.QImage())
    assert len(render_key_rgba(spec, 16, 16)) == 16 * 16 * 4
