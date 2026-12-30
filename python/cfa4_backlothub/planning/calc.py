"""The planning arithmetic of Resource Planning (G2-15 section 4): load per day, conflicts and the forecast.

Pure functions over plain values (no database, no clock: ``as_of`` is a parameter), so they are deterministic and fuzzable.
The capacity of a day comes from the caller (the SQL rule ``backlot.resource_day_capacity`` is the one place that knows it).
"""

from __future__ import annotations

from collections.abc import Iterable, Mapping
from dataclasses import dataclass
from datetime import date, timedelta

PRIORITY_ORDER = {"urgent": 0, "high": 1, "normal": 2, "low": 3}
HORIZON_DAYS = 731  # how far a window or a forecast looks ahead of ``as_of``; a longer one is cut (and reported)


@dataclass(frozen=True)
class Share:
    """One resource's share of one task's remaining work (the minutes the resource has to do)."""

    task_id: str
    production_id: str
    resource_id: str
    minutes: int
    start: date | None
    due: date | None
    priority: str = "normal"


def split_evenly(minutes: int, parts: int, index: int) -> int:
    """``minutes`` shared among ``parts`` by whole minutes; the first ``minutes % parts`` parts get one more (stable by index)."""
    if parts <= 0 or minutes < 0 or not 0 <= index < parts:
        return 0
    base, rest = divmod(minutes, parts)
    return base + (1 if index < rest else 0)


@dataclass(frozen=True)
class Placement:
    """Where a share lands: ``days`` (day -> minutes), or why it does not (``undistributed``, ``unscheduled``)."""

    days: dict[date, int]
    kind: str  # "window" | "overdue" | "unscheduled" | "no_working_day"
    clipped: bool = False


def window(share: Share, as_of: date) -> tuple[date, date] | None:
    """The days a share is worked in: ``max(start, as_of)`` .. ``due``; no due date, no window."""
    if share.due is None:
        return None
    start = max(share.start, as_of) if share.start is not None else as_of
    return start, share.due


def place(share: Share, as_of: date, capacity: Mapping[date, int]) -> Placement:
    """Spread a share over the working days of its window by the capacity of each day (the last day takes the rounding rest)."""
    win = window(share, as_of)
    if share.minutes <= 0:
        return Placement({}, "window")
    if win is None:
        return Placement({}, "unscheduled")
    start, end = win
    if share.due is not None and share.due < as_of:
        return Placement({as_of: share.minutes}, "overdue")  # the backlog is due now
    clipped = False
    horizon_end = as_of + timedelta(days=HORIZON_DAYS)
    if end > horizon_end:
        end, clipped = horizon_end, True
    days = [d for d in _days(start, end) if capacity.get(d, 0) > 0]
    total = sum(capacity[d] for d in days)
    if not days or total <= 0:
        return Placement({}, "no_working_day", clipped)
    out: dict[date, int] = {}
    given = 0
    for d in days[:-1]:
        part = share.minutes * capacity[d] // total
        out[d] = part
        given += part
    out[days[-1]] = share.minutes - given
    return Placement({d: m for d, m in out.items() if m > 0}, "window", clipped)


def _days(start: date, end: date) -> Iterable[date]:
    d = start
    while d <= end:
        yield d
        d += timedelta(days=1)


def day_range(start: date, end: date) -> list[date]:
    return list(_days(start, end))


@dataclass(frozen=True)
class Overload:
    resource_id: str
    first: date
    last: date
    peak_minutes: int  # the largest load of the range
    days: int


def overloads(resource_id: str, load: Mapping[date, int], capacity: Mapping[date, int], threshold_percent: int = 100) -> list[Overload]:
    """Consecutive days whose load is over the threshold of the capacity, folded into ranges (G2-15 4.2)."""
    out: list[Overload] = []
    run: list[date] = []

    def close() -> None:
        if run:
            out.append(Overload(resource_id, run[0], run[-1], max(load[d] for d in run), len(run)))
            run.clear()

    for d in sorted(load):
        over = load[d] * 100 > capacity.get(d, 0) * threshold_percent
        if over and (not run or d - run[-1] == timedelta(days=1)):
            run.append(d)
        elif over:
            close()
            run.append(d)
        else:
            close()
    close()
    return out


@dataclass(frozen=True)
class Projected:
    task_id: str
    resource_id: str
    minutes: int
    finish: date | None  # None: not finished inside the horizon
    due: date | None


def forecast(shares: Iterable[Share], as_of: date, capacity: Mapping[str, Mapping[date, int]]) -> list[Projected]:
    """Every resource does its tasks one after the other: by due date, then priority (urgent first), then id; the free capacity of the
    days from ``as_of`` is used up in that order (G2-15 4.3). A share with no due date is not forecast (it is "unscheduled")."""
    by_resource: dict[str, list[Share]] = {}
    for s in shares:
        if s.due is not None and s.minutes > 0:
            by_resource.setdefault(s.resource_id, []).append(s)
    out: list[Projected] = []
    end = as_of + timedelta(days=HORIZON_DAYS)
    for rid in sorted(by_resource):
        cap = capacity.get(rid, {})
        queue = sorted(by_resource[rid], key=lambda s: (s.due or date.max, PRIORITY_ORDER.get(s.priority, 2), s.task_id))
        day, left = as_of, cap.get(as_of, 0)
        for s in queue:
            need = s.minutes
            finish: date | None = None
            while need > 0 and day <= end:
                if left <= 0:
                    day += timedelta(days=1)
                    left = cap.get(day, 0)
                    continue
                used = min(left, need)
                left -= used
                need -= used
            if need == 0:
                finish = day
            out.append(Projected(s.task_id, rid, s.minutes, finish, s.due))
            if need > 0:  # the horizon is over: nothing later can finish either
                continue
    return out
