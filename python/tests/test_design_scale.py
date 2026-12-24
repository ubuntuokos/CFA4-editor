"""DS6 (CFA4-DESIGN-SYSTEM-001): the interface size, ``appearance.uiFontSize`` (7–24 pt, default 13).

The multiplier reaches every scale of the design package; out-of-range and wrong-type values fall back or clamp; at
13 pt the style sheet is unchanged. No Qt import except in the last test (skipped without PySide6).
"""

from __future__ import annotations

import pytest

from cfa4_qt.design import primitives as P
from cfa4_qt.design import scale
from cfa4_qt.design.qss import style_sheet
from cfa4_qt.design.tokens import DARKEST

SIZES = (7, 10, 13, 18, 24)


def test_range_and_default_match_the_engine() -> None:
    assert (scale.MIN_PT, scale.MAX_PT, scale.BASE_PT) == (7, 24, 13)
    assert scale.factor(13) == 1.0
    assert scale.factor(7) == pytest.approx(7 / 13)
    assert scale.factor(24) == pytest.approx(24 / 13)


@pytest.mark.parametrize(("value", "want"), [(None, 13), ("big", 13), (True, 13), (12.5, 13), (6, 7), (7, 7), (24, 24), (99, 24), (-3, 7), (18.0, 18)])
def test_clamp(value: object, want: int) -> None:
    assert scale.clamp(value) == want


def test_set_size_is_the_size_in_effect() -> None:
    try:
        assert scale.set_size(18) == 18 and scale.size() == 18 and scale.px(10) == 14
    finally:
        scale.set_size(None)
    assert scale.size() == 13 and scale.px(10) == 10


def test_every_scale_follows_the_multiplier() -> None:
    for n in (*P.SPACE_SCALE, *P.RADIUS_SCALE[1:], P.CONTROL_HEIGHT):
        assert scale.px(n, 0, 13) == n
        assert scale.px(n, 0, 24) > n >= scale.px(n, 0, 7) > 0 or n <= 2
        assert scale.px(n, 0, 24) >= scale.px(n, 0, 18) >= scale.px(n, 0, 13) >= scale.px(n, 0, 7)
    for n in P.TYPE_SCALE:
        assert scale.font_px(n, 13) == max(n, scale.MIN_LABEL_PX)
        assert scale.font_px(n, 24) > scale.font_px(n, 7)


def test_no_label_is_below_7_and_small_labels_start_at_10() -> None:
    for pt in range(7, 25):
        for n in (7, 8, 9, 10, 11, 13, 20):
            assert scale.font_px(n, pt) >= scale.MIN_PT
    assert [scale.font_px(n, 13) for n in (7, 8, 9, 10)] == [10, 10, 10, 10]


def test_style_sheet_scales_and_default_is_unchanged() -> None:
    base = style_sheet(DARKEST, 13)
    assert style_sheet(DARKEST) == base
    assert f"padding: {P.SPACE_SM}px {P.SPACE_MD}px" in base and "width: 10px; margin: 0" in base
    big, small = style_sheet(DARKEST, 24), style_sheet(DARKEST, 7)
    assert big != base != small
    assert f"padding: {scale.px(P.SPACE_SM, 0, 24)}px {scale.px(P.SPACE_MD, 0, 24)}px" in big
    assert f"width: {scale.px(10, 0, 24)}px; margin: 0" in big
    assert f"min-height: {scale.px(P.CONTROL_HEIGHT, 0, 24)}px" in big
    assert f"min-height: {scale.px(P.CONTROL_HEIGHT, 0, 7)}px" in small


def test_prefs_and_application_font() -> None:
    pytest.importorskip("PySide6")
    import os

    os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
    from PySide6.QtWidgets import QApplication

    from cfa4_qt import theme

    app = QApplication.instance() or QApplication([])
    assert isinstance(app, QApplication)
    try:
        theme.apply(theme.tokens_from_prefs({}))
        base = app.font().pointSizeF()
        assert scale.size() == 13
        theme.apply(theme.tokens_from_prefs({"uiFontSize": 24}))
        assert scale.size() == 24 and app.font().pointSizeF() == pytest.approx(base * 24 / 13)
        assert str(scale.px(P.CONTROL_HEIGHT, 0)) in app.styleSheet()
        theme.apply(theme.tokens_from_prefs({"uiFontSize": 7}))
        assert app.font().pointSizeF() == pytest.approx(base * 7 / 13)
        theme.apply(theme.tokens_from_prefs({"uiFontSize": 99}))
        assert scale.size() == 24
        theme.apply(theme.tokens_from_prefs({}))  # a settings file without the key: back to 13, the font as it was
        assert scale.size() == 13 and app.font().pointSizeF() == pytest.approx(base)
    finally:
        theme.apply(theme.tokens_from_prefs({}))
