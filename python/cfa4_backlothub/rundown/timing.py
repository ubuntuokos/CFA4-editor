"""The rundown arithmetic: ticks as whole numbers, never floats (RS-G2 section 5, R5.10).

Pure functions, no database: the service reads the rows and hands them over, so the rules can be tested on their own.
"""

from __future__ import annotations

from collections.abc import Iterable, Sequence
from dataclasses import dataclass
from datetime import datetime, timedelta

from ..errors import RundownDurationInvalid, RundownDurationOverflow, RundownPositionInvalid

TICKS_PER_SECOND = 254_016_000_000
TICK_MAX = 2**63 - 1  # the database column is a bigint; ~420 days
POSITION_MAX = 100_000  # most siblings in one block or rundown


def check_ticks(name: str, value: object, *, allow_none: bool = False) -> int | None:
    """A duration in ticks: a whole number from 0 to the bigint maximum (a bool and a float are refused)."""
    if value is None and allow_none:
        return None
    if isinstance(value, bool) or not isinstance(value, int) or not 0 <= value <= TICK_MAX:
        raise RundownDurationInvalid(f"{name} must be a whole number of ticks between 0 and {TICK_MAX}")
    return value


def checked_sum(values: Iterable[int]) -> int:
    """The sum of non-negative or signed tick values; beyond the bigint range it is ``RUNDOWN_DURATION_OVERFLOW``, not a wrong number."""
    total = 0
    for v in values:
        total += v
        if not -TICK_MAX <= total <= TICK_MAX:
            raise RundownDurationOverflow("the total is beyond the largest representable time")
    return total


def planned_end(start: datetime | None, planned_total: int) -> datetime | None:
    """The planned end: the start plus the planned total, in whole microseconds (integer arithmetic, no float seconds)."""
    if start is None:
        return None
    return start + timedelta(microseconds=planned_total * 1_000_000 // TICKS_PER_SECOND)


@dataclass(frozen=True)
class TimedItem:
    id: str
    block_id: str
    position: int
    planned: int
    actual: int | None


def summarize(items: Sequence[TimedItem]) -> dict[str, object]:
    """Totals and slip of the items given (the live ones, in any order).

    * ``planned_total_tick`` - every planned duration;
    * ``actual_total_tick`` - the actual durations that exist (an item without one adds nothing, it is not zero);
    * ``actual_complete`` - every item has an actual duration;
    * ``slip_tick`` - actual minus planned over the items that have an actual one (negative: faster than planned);
    * ``slip_scope`` - how many items the slip covers.
    """
    done = [i for i in items if i.actual is not None]
    return {
        "planned_total_tick": checked_sum(i.planned for i in items),
        "actual_total_tick": checked_sum(i.actual for i in done if i.actual is not None),
        "actual_complete": bool(items) and len(done) == len(items),
        "slip_tick": checked_sum((i.actual or 0) - i.planned for i in done),
        "slip_scope": len(done),
        "item_count": len(items),
    }


def reorder(ids: Sequence[str], moving: str, to: int) -> list[str]:
    """``ids`` (in position order) with ``moving`` taken out (if it is there) and put at position ``to``. A new element is added by
    passing an id that is not in ``ids``. The position must be ``0..len(rest)``: no clamping."""
    rest = [i for i in ids if i != moving]
    if isinstance(to, bool) or not isinstance(to, int) or not 0 <= to <= len(rest):
        raise RundownPositionInvalid(f"position must be between 0 and {len(rest)}")
    if len(rest) + 1 > POSITION_MAX:
        raise RundownPositionInvalid(f"at most {POSITION_MAX} elements fit")
    rest.insert(to, moving)
    return rest
