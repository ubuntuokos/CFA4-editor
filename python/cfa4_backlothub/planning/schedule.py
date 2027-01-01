"""Schedule commands (G2-15 section 5): Gantt data, dependency violations, critical path and the shift with its consequences.

Everything is computed on the work days of the production calendar (``backlot.production_calendar``); the shift writes the task
dates in one transaction, with the rules of ``backlot.task.update`` (member role, row version, ``start <= due``), and one audit
event per changed task marked ``via = schedule.shift``.
"""

from __future__ import annotations

import uuid
from collections.abc import Mapping
from datetime import date, timedelta
from typing import Any

from sqlalchemy import Connection, Engine, func, select, text, update
from sqlalchemy.exc import DBAPIError, IntegrityError

from ..db import schema as t
from ..db.uow import Actor, os_actor, uow
from ..errors import CalendarNoWorkDay, CalendarNotFound, InvalidInput, ProductionNotFound, ScheduleNoDates, ScheduleShiftBlocked, TaskNotFound
from ..production.service import _date, _guard_db, _require_member
from ..task.tasks import WRITE_ROLES
from . import schedcalc as sc

_EXCEPTION_ROWS_MAX = 20_000
_SHIFT_MAX = 3650


def _production(conn: Connection, production_id: Any) -> uuid.UUID:
    if not isinstance(production_id, uuid.UUID):
        raise InvalidInput("production_id must be a uuid")
    if conn.execute(select(t.production.c.id).where(t.production.c.id == production_id)).first() is None:
        raise ProductionNotFound(str(production_id))
    return production_id


def work_calendar(conn: Connection, production_id: uuid.UUID) -> sc.WorkCalendar:
    cid = conn.execute(text("SELECT backlot.production_calendar(:p)"), {"p": production_id}).scalar_one()
    weekly = conn.execute(select(t.work_calendar.c.weekly_minutes).where(t.work_calendar.c.id == cid)).scalar_one()
    off: set[date] = set()
    extra: set[date] = set()
    rows = conn.execute(
        text("SELECT kind, date_from, date_to FROM backlot.calendar_exception WHERE calendar_id = :c ORDER BY date_from LIMIT :n"),
        {"c": cid, "n": _EXCEPTION_ROWS_MAX},
    )
    for kind, first, last in rows:
        d = first
        while d <= last:
            (extra if kind == "extra_work" else off).add(d)
            d += timedelta(days=1)
    return sc.WorkCalendar(tuple(int(m) for m in weekly), frozenset(off), frozenset(extra))


def _tasks(conn: Connection, production_id: uuid.UUID) -> tuple[dict[str, sc.T], list[sc.Dep], dict[str, dict[str, Any]]]:
    rows = conn.execute(
        text(
            """SELECT t.id, t.title, t.start_date, t.due_date, t.priority, t.row_version, s.category
               FROM backlot.task t JOIN backlot.status s ON s.id = t.status_id
               WHERE t.production_id = :p AND t.retired_at IS NULL ORDER BY t.id"""
        ),
        {"p": production_id},
    )
    tasks: dict[str, sc.T] = {}
    info: dict[str, dict[str, Any]] = {}
    for tid, title, start, due, priority, version, category in rows:
        tasks[str(tid)] = sc.T(str(tid), start, due, category in ("closed", "cancelled"))
        info[str(tid)] = {"title": title, "priority": priority, "row_version": version, "status_category": category}
    deps = [
        sc.Dep(str(a), str(b), kind, lag)
        for a, b, kind, lag in conn.execute(
            text("SELECT d.predecessor_id, d.successor_id, d.kind, d.lag_days FROM backlot.task_dependency d JOIN backlot.task t ON t.id = d.successor_id WHERE t.production_id = :p"),
            {"p": production_id},
        )
        if str(a) in tasks and str(b) in tasks
    ]
    return tasks, deps, info


def _iso(d: date | None) -> str | None:
    return d.isoformat() if d else None


def _view(engine: Engine, actor: Actor | None, params: Mapping[str, Any], roles: tuple[str, ...] | None = None) -> tuple[uuid.UUID, sc.WorkCalendar, dict[str, sc.T], list[sc.Dep], dict[str, dict[str, Any]]]:
    actor = actor or os_actor()
    try:
        with engine.connect() as conn:
            pid = _production(conn, params.get("production_id"))
            _require_member(conn, pid, actor, roles)
            cal = work_calendar(conn, pid)
            tasks, deps, info = _tasks(conn, pid)
            return pid, cal, tasks, deps, info
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


def critical_path(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.schedule.critical_path``: slack in work days per dated task and the critical (slack 0) ones."""
    _, cal, tasks, deps, _ = _view(engine, actor, params)
    try:
        res = sc.critical_path(cal, tasks, deps)
    except sc.NoWorkDay as exc:
        raise CalendarNoWorkDay("the production calendar has no working day") from exc
    return {"project_end": _iso(res.project_end), "critical": res.critical, "slack": res.slack, "skipped_no_dates": res.skipped}


def gantt(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.schedule.gantt``: the data of the Gantt chart: the dated tasks with slack, the dependencies, the violations and the
    non-working days of the window (``date_from``..``date_to``, at most 731 days; default the span of the tasks)."""
    _, cal, tasks, deps, info = _view(engine, actor, params)
    dated = [x for x in tasks.values() if x.start and x.due]
    if not dated:
        return {"tasks": [], "dependencies": [], "violations": [], "non_working_days": [], "skipped_no_dates": sorted(tasks)}
    first = _date("date_from", params["date_from"]) if params.get("date_from") is not None else min(x.start for x in dated if x.start)
    last = _date("date_to", params["date_to"]) if params.get("date_to") is not None else max(x.due for x in dated if x.due)
    if last < first or (last - first).days > 730:
        raise InvalidInput("the window must be 1..731 days")
    try:
        crit = sc.critical_path(cal, tasks, deps)
        bad = sc.violations(cal, tasks, deps)
    except sc.NoWorkDay as exc:
        raise CalendarNoWorkDay("the production calendar has no working day") from exc
    off = [(first + timedelta(days=i)).isoformat() for i in range((last - first).days + 1) if not cal.is_workday(first + timedelta(days=i))]
    return {
        "date_from": first.isoformat(), "date_to": last.isoformat(), "project_end": _iso(crit.project_end),
        "tasks": [
            {"task_id": x.id, "title": info[x.id]["title"], "start": _iso(x.start), "due": _iso(x.due), "priority": info[x.id]["priority"],
             "status_category": info[x.id]["status_category"], "slack_days": crit.slack.get(x.id), "critical": x.id in crit.critical}
            for x in sorted(dated, key=lambda v: (v.start or first, v.id))
        ],
        "dependencies": [{"predecessor_id": d.predecessor, "successor_id": d.successor, "kind": d.kind, "lag_days": d.lag} for d in sorted(deps, key=lambda d: (d.predecessor, d.successor))],
        "violations": bad, "non_working_days": off, "skipped_no_dates": crit.skipped,
    }  # fmt: skip


def dependency_check(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """The violated dependencies of a production (used by the shift preview and the Gantt); tasks without dates are listed apart."""
    _, cal, tasks, deps, _ = _view(engine, actor, params)
    try:
        bad = sc.violations(cal, tasks, deps)
    except sc.NoWorkDay as exc:
        raise CalendarNoWorkDay("the production calendar has no working day") from exc
    return {"violations": bad, "skipped_no_dates": sorted(k for k, v in tasks.items() if v.start is None or v.due is None)}


def shift(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.schedule.shift``: ``production_id``, ``task_id``, ``working_days`` (negative: earlier), ``cascade`` (default true),
    ``dry_run`` (default true: nothing is written until it is false). A closed task never moves; it blocks the way."""
    actor = actor or os_actor()
    task_id = params.get("task_id")
    if not isinstance(task_id, uuid.UUID):
        raise InvalidInput("task_id must be a uuid")
    n = params.get("working_days")
    if isinstance(n, bool) or not isinstance(n, int) or not -_SHIFT_MAX <= n <= _SHIFT_MAX or n == 0:
        raise InvalidInput(f"working_days must be a non-zero integer of -{_SHIFT_MAX}..{_SHIFT_MAX}")
    cascade = params.get("cascade", True)
    dry = params.get("dry_run", True)
    if not isinstance(cascade, bool) or not isinstance(dry, bool):
        raise InvalidInput("cascade and dry_run must be true or false")
    try:
        with uow(engine, actor) as u:
            pid = _production(u.conn, params.get("production_id"))
            _require_member(u.conn, pid, actor, WRITE_ROLES if not dry else None)
            cal = work_calendar(u.conn, pid)
            tasks, deps, info = _tasks(u.conn, pid)
            root = str(task_id)
            if root not in tasks:
                raise TaskNotFound(root)
            if tasks[root].start is None and tasks[root].due is None:
                raise ScheduleNoDates(root)
            try:
                res = sc.shift(cal, tasks, deps, root, n, cascade)
            except sc.NoWorkDay as exc:
                raise CalendarNoWorkDay("the production calendar has no working day") from exc
            if root in res.blocked:
                raise ScheduleShiftBlocked("the task is closed; a closed task's dates do not change")
            moves = [{"task_id": m.task_id, "title": info[m.task_id]["title"], "working_days": m.days, "start": _iso(m.start), "due": _iso(m.due),
                      "old_start": _iso(tasks[m.task_id].start), "old_due": _iso(tasks[m.task_id].due)} for m in res.moves]  # fmt: skip
            after = {k: (sc.T(k, next(m.start for m in res.moves if m.task_id == k), next(m.due for m in res.moves if m.task_id == k), v.closed) if any(m.task_id == k for m in res.moves) else v) for k, v in tasks.items()}  # fmt: skip
            result: dict[str, Any] = {"dry_run": dry, "moves": moves, "blocked": res.blocked, "violations_after": sc.violations(cal, after, deps)}
            if dry:
                return result
            for m in res.moves:
                row = u.conn.execute(select(t.task.c.row_version, t.task.c.entity_id).where(t.task.c.id == uuid.UUID(m.task_id)).with_for_update()).one()
                if m.start and m.due and m.due < m.start:
                    raise InvalidInput("a shifted task would end before it starts")
                u.conn.execute(
                    update(t.task).where(t.task.c.id == uuid.UUID(m.task_id))
                    .values(start_date=m.start, due_date=m.due, updated_at=func.now(), updated_by=actor.ref, row_version=row[0] + 1)
                )  # fmt: skip
                old = tasks[m.task_id]
                u.audit("task.updated", "task", uuid.UUID(m.task_id), production_id=pid, task_id=uuid.UUID(m.task_id),
                        change={"start_date": {"old": _iso(old.start), "new": _iso(m.start)}, "due_date": {"old": _iso(old.due), "new": _iso(m.due)},
                                "via": "schedule.shift", "root_task_id": root}, command_id="backlot.schedule.shift")  # fmt: skip
            return result
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def set_production_calendar(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.calendar.production.set``: the work calendar of a production (``calendar_id``; none = back to the country/default rule)."""
    actor = actor or os_actor()
    cid = params.get("calendar_id")
    if cid is not None and not isinstance(cid, uuid.UUID):
        raise InvalidInput("calendar_id must be a uuid")
    try:
        with uow(engine, actor) as u:
            pid = _production(u.conn, params.get("production_id"))
            _require_member(u.conn, pid, actor, WRITE_ROLES)
            if cid is not None and u.conn.execute(select(t.work_calendar.c.id).where(t.work_calendar.c.id == cid)).first() is None:
                raise CalendarNotFound(str(cid))
            u.conn.execute(text("DELETE FROM backlot.production_work_calendar WHERE production_id = :p"), {"p": pid})
            if cid is not None:
                u.conn.execute(text("INSERT INTO backlot.production_work_calendar (production_id, calendar_id, updated_by) VALUES (:p, :c, :u)"), {"p": pid, "c": cid, "u": actor.ref})
            u.audit("production.calendar_set", "production", pid, production_id=pid, change={"calendar_id": {"old": None, "new": str(cid) if cid else None}}, command_id="backlot.calendar.production.set")
            return {"production_id": str(pid), "calendar_id": str(cid) if cid else None}
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc
