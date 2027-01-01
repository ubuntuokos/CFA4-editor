"""Dependencies, critical path and shifts on the work days of the production calendar (G2-15 section 5.2). Pure functions.

``lag_days`` is read as work days here (G2-15 5.2); a negative lag counts as 0 and is reported (the merged step 5 allows it, so the
column is not changed in this step).
"""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Iterable, Mapping
from dataclasses import dataclass, field
from datetime import date, timedelta

SEARCH_DAYS = 3660  # a calendar with no working day in ten years has none


class NoWorkDay(Exception):
    """The calendar has no working day near the date."""


@dataclass(frozen=True)
class WorkCalendar:
    weekly: tuple[int, ...]  # minutes Monday..Sunday
    off: frozenset[date] = frozenset()  # holidays and other_off days of the calendar
    extra: frozenset[date] = frozenset()  # extra_work days (they work whatever the week says)

    def is_workday(self, d: date) -> bool:
        if d in self.extra:
            return True
        return d not in self.off and self.weekly[d.weekday()] > 0

    def on_or_after(self, d: date) -> date:
        for i in range(SEARCH_DAYS):
            if self.is_workday(d + timedelta(days=i)):
                return d + timedelta(days=i)
        raise NoWorkDay

    def on_or_before(self, d: date) -> date:
        for i in range(SEARCH_DAYS):
            if self.is_workday(d - timedelta(days=i)):
                return d - timedelta(days=i)
        raise NoWorkDay

    def add(self, d: date, n: int) -> date:
        """``n`` work days after (or, negative, before) ``d``; ``d`` itself counts as day 0 on its nearest work day."""
        cur = self.on_or_after(d) if n >= 0 else self.on_or_before(d)
        step = 1 if n >= 0 else -1
        for _ in range(abs(n)):
            cur = self.on_or_after(cur + timedelta(days=1)) if step > 0 else self.on_or_before(cur - timedelta(days=1))
        return cur

    def count(self, first: date, last: date) -> int:
        """Work days in ``first..last`` inclusive (0 when last is before first)."""
        n, d = 0, first
        while d <= last and (d - first).days <= SEARCH_DAYS:
            n += self.is_workday(d)
            d += timedelta(days=1)
        return n


@dataclass(frozen=True)
class T:
    id: str
    start: date | None
    due: date | None
    closed: bool = False


@dataclass(frozen=True)
class Dep:
    predecessor: str
    successor: str
    kind: str  # finish_to_start | start_to_start
    lag: int = 0


def _lag(dep: Dep) -> int:
    return max(dep.lag, 0)


def earliest_start(cal: WorkCalendar, pred: T, dep: Dep) -> date | None:
    """The first day the successor may start (None when the predecessor lacks the date the rule needs)."""
    if dep.kind == "start_to_start":
        return cal.add(pred.start, _lag(dep)) if pred.start else None
    if pred.due is None:
        return None
    return cal.add(cal.on_or_after(pred.due + timedelta(days=1)), _lag(dep))


def violations(cal: WorkCalendar, tasks: Mapping[str, T], deps: Iterable[Dep]) -> list[dict[str, str]]:
    out: list[dict[str, str]] = []
    for dep in sorted(deps, key=lambda d: (d.predecessor, d.successor)):
        pred, succ = tasks.get(dep.predecessor), tasks.get(dep.successor)
        if pred is None or succ is None or succ.start is None:
            continue
        need = earliest_start(cal, pred, dep)
        if need is not None and succ.start < need:
            out.append({"predecessor_id": dep.predecessor, "successor_id": dep.successor, "kind": dep.kind, "earliest_start": need.isoformat(), "start": succ.start.isoformat()})
    return out


def _order(ids: Iterable[str], deps: list[Dep]) -> list[str]:
    """Predecessors first; deterministic (by id); a cycle (refused elsewhere) is cut instead of looping."""
    nodes = sorted(set(ids))
    pred_of: dict[str, set[str]] = defaultdict(set)
    for d in deps:
        if d.predecessor in nodes and d.successor in nodes and d.predecessor != d.successor:
            pred_of[d.successor].add(d.predecessor)
    done: list[str] = []
    seen: set[str] = set()
    for _ in range(len(nodes)):
        ready = [n for n in nodes if n not in seen and pred_of[n] <= seen]
        if not ready:
            ready = [next(n for n in nodes if n not in seen)] if len(seen) < len(nodes) else []
        if not ready:
            break
        for n in ready:
            seen.add(n)
            done.append(n)
    return done


@dataclass
class Critical:
    slack: dict[str, int] = field(default_factory=dict)
    critical: list[str] = field(default_factory=list)
    skipped: list[str] = field(default_factory=list)  # tasks without both dates
    project_end: date | None = None


def critical_path(cal: WorkCalendar, tasks: Mapping[str, T], deps: list[Dep]) -> Critical:
    """Backward pass on the dated tasks: the latest finish each task may have without moving a successor or the end; slack is the
    number of work days between its due date and that latest finish, and a task with slack 0 is critical (G2-15 5.2)."""
    dated = {k: v for k, v in tasks.items() if v.start is not None and v.due is not None}
    res = Critical(skipped=sorted(set(tasks) - set(dated)))
    if not dated:
        return res
    res.project_end = max(v.due for v in dated.values() if v.due is not None)
    latest: dict[str, date] = {}
    out_deps: dict[str, list[Dep]] = defaultdict(list)
    for d in deps:
        if d.predecessor in dated and d.successor in dated:
            out_deps[d.predecessor].append(d)
    for tid in reversed(_order(dated, deps)):
        end = res.project_end
        for d in sorted(out_deps[tid], key=lambda x: x.successor):
            succ = dated[d.successor]
            if succ.start is None:
                continue
            ls = latest_start(cal, dated[d.successor], latest.get(d.successor))
            if d.kind == "finish_to_start":
                bound = cal.on_or_before(cal.add(ls, -_lag(d)) - timedelta(days=1))
            else:
                start_bound = cal.add(ls, -_lag(d))
                bound = cal.add(start_bound, max(cal.count(dated[tid].start or start_bound, dated[tid].due or start_bound) - 1, 0))
            end = min(end, bound)
        latest[tid] = end
        due = dated[tid].due or end
        res.slack[tid] = cal.count(due + timedelta(days=1), end) if end > due else 0
    res.critical = sorted(k for k, v in res.slack.items() if v == 0)
    return res


def latest_start(cal: WorkCalendar, task: T, latest_finish: date | None) -> date:
    """The latest start that still lets the task (as long as it is now) finish by ``latest_finish``."""
    assert task.start is not None and task.due is not None
    if latest_finish is None:
        return task.start
    length = max(cal.count(task.start, task.due), 1)
    return cal.add(latest_finish, -(length - 1))


@dataclass
class Move:
    task_id: str
    days: int  # work days
    start: date | None
    due: date | None


@dataclass
class Shift:
    moves: list[Move] = field(default_factory=list)
    blocked: list[str] = field(default_factory=list)  # closed tasks on the way: they stay, and nothing behind them moves


def _shifted(cal: WorkCalendar, task: T, n: int) -> tuple[date | None, date | None]:
    return (cal.add(task.start, n) if task.start else None, cal.add(task.due, n) if task.due else None)


def shift(cal: WorkCalendar, tasks: Mapping[str, T], deps: list[Dep], root: str, working_days: int, cascade: bool) -> Shift:
    """Move ``root`` by ``working_days`` (negative: earlier); with ``cascade`` every successor whose dependency would then be violated
    moves by the least number of work days that repairs it (G2-15 5.2). A closed task never moves; it is reported and its successors
    wait."""
    out = Shift()
    cur = dict(tasks)
    first = tasks[root]
    if first.closed:
        out.blocked.append(root)
        return out
    s, d = _shifted(cal, first, working_days)
    cur[root] = T(root, s, d, first.closed)
    out.moves.append(Move(root, working_days, s, d))
    if not cascade:
        return out
    by_pred: dict[str, list[Dep]] = defaultdict(list)
    for dep in deps:
        by_pred[dep.predecessor].append(dep)
    queue = [root]
    guard = 0
    while queue and guard < 100_000:
        guard += 1
        pid = queue.pop(0)
        for dep in sorted(by_pred[pid], key=lambda x: x.successor):
            succ = cur.get(dep.successor)
            pred = cur[pid]
            if succ is None or succ.start is None:
                continue
            need = earliest_start(cal, pred, dep)
            if need is None or succ.start >= need:
                continue
            if succ.closed:
                if succ.id not in out.blocked:
                    out.blocked.append(succ.id)
                continue
            n = cal.count(succ.start, need) - 1 if need > succ.start else 0
            n = max(n, 1)
            moved = _shifted(cal, succ, n)
            cur[succ.id] = T(succ.id, moved[0], moved[1], succ.closed)
            total = sum(m.days for m in out.moves if m.task_id == succ.id) + n
            out.moves = [m for m in out.moves if m.task_id != succ.id]
            out.moves.append(Move(succ.id, total, moved[0], moved[1]))
            queue.append(succ.id)
    return out
