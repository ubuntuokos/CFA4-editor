"""The rundown arithmetic (RS-G2 section 5): whole ticks, totals, slip, ordering. No database."""

from __future__ import annotations

from datetime import UTC, datetime

import pytest

from cfa4_backlothub.errors import RundownDurationInvalid, RundownDurationOverflow, RundownPositionInvalid
from cfa4_backlothub.rundown import timing as tm


def _item(i: int, planned: int, actual: int | None) -> tm.TimedItem:
    return tm.TimedItem(str(i), "b", i, planned, actual)


def test_ticks_are_whole_non_negative_numbers() -> None:
    assert tm.check_ticks("x", 0) == 0 and tm.check_ticks("x", tm.TICK_MAX) == tm.TICK_MAX
    assert tm.check_ticks("x", None, allow_none=True) is None
    for bad in (-1, 1.5, True, "5", None, tm.TICK_MAX + 1):
        with pytest.raises(RundownDurationInvalid):
            tm.check_ticks("x", bad)


def test_the_sum_never_wraps() -> None:
    assert tm.checked_sum([1, 2, 3]) == 6
    with pytest.raises(RundownDurationOverflow):
        tm.checked_sum([tm.TICK_MAX, 1])
    with pytest.raises(RundownDurationOverflow):
        tm.checked_sum([-tm.TICK_MAX, -1])


def test_summary_and_slip() -> None:
    s = tm.summarize([_item(0, 100, 120), _item(1, 50, None), _item(2, 30, 20)])
    assert s["planned_total_tick"] == 180 and s["actual_total_tick"] == 140
    assert s["slip_tick"] == 10 and s["slip_scope"] == 2 and s["actual_complete"] is False and s["item_count"] == 3
    done = tm.summarize([_item(0, 10, 10)])
    assert done["actual_complete"] is True and done["slip_tick"] == 0
    empty = tm.summarize([])
    assert empty["planned_total_tick"] == 0 and empty["actual_complete"] is False


def test_the_planned_end_is_exact_integer_arithmetic() -> None:
    start = datetime(2026, 12, 24, 18, 0, tzinfo=UTC)
    assert tm.planned_end(None, 5) is None
    assert tm.planned_end(start, 90 * tm.TICKS_PER_SECOND) == datetime(2026, 12, 24, 18, 1, 30, tzinfo=UTC)
    assert tm.planned_end(start, tm.TICK_MAX) is not None  # about 420 days: representable


def test_reorder() -> None:
    assert tm.reorder(["a", "b", "c"], "c", 0) == ["c", "a", "b"]
    assert tm.reorder(["a", "b", "c"], "a", 2) == ["b", "c", "a"]
    assert tm.reorder(["a", "b"], "n", 2) == ["a", "b", "n"]  # a new element
    for bad in (-1, 3, True, 1.0):
        with pytest.raises(RundownPositionInvalid):
            tm.reorder(["a", "b", "c"], "a", bad)  # type: ignore[arg-type]
