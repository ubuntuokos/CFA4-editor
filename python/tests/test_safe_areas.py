"""ST 2046-1 safe areas (``cfa4_qt.safe_areas``): the clause 5 percentages and the rounded pixel
ranges of its Annex C table for 1920 × 1080, and the project-setting margins they correspond to."""

from cfa4_qt.safe_areas import (
    ST2046_ACTION_AREA,
    ST2046_ACTION_SAFE,
    ST2046_TITLE_AREA,
    ST2046_TITLE_SAFE,
    area_rect,
    is_st2046,
)


def test_margins_are_the_complement_of_the_areas() -> None:
    assert ST2046_ACTION_AREA == 0.93 and ST2046_TITLE_AREA == 0.90
    assert ST2046_ACTION_SAFE == (7.0, 7.0) and ST2046_TITLE_SAFE == (10.0, 10.0)
    for area, margin in ((ST2046_ACTION_AREA, ST2046_ACTION_SAFE), (ST2046_TITLE_AREA, ST2046_TITLE_SAFE)):
        assert abs((1.0 - area) * 100.0 - margin[0]) < 1e-9


def test_pixel_ranges_of_the_1920_by_1080_picture() -> None:
    # ST 2046-1 Annex C: action 67 to 1852 (1786 × 1004), title 96 to 1823 (1728 × 972); the
    # numbers round to the nearest pixel / line and the last pixel is one before the right edge
    x0, y0, x1, y1 = area_rect(1920, 1080, ST2046_ACTION_AREA)
    assert (round(x0), round(x1) - 1, round(x1) - round(x0), round(y1) - round(y0)) == (67, 1852, 1786, 1004)
    x0, y0, x1, y1 = area_rect(1920, 1080, ST2046_TITLE_AREA)
    assert (round(x0), round(x1) - 1, round(x1) - round(x0), round(y1) - round(y0)) == (96, 1823, 1728, 972)


def test_the_areas_are_concentric() -> None:
    x0, y0, x1, y1 = area_rect(1280, 720, 0.9)
    assert (x0 + x1) / 2 == 640 and (y0 + y1) / 2 == 360


def test_preset_detection() -> None:
    assert is_st2046((10.0, 10.0), (7.0, 7.0))
    assert not is_st2046((20.0, 20.0), (10.0, 10.0))  # the earlier default
    assert not is_st2046((10.0, 10.0), (7.0, 8.0))
