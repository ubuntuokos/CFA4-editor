"""Load, conflicts and forecast (G2-15 sections 4 and 5): computed on read from the tasks, the calendars and ``as_of``; nothing is stored.

A task's remaining minutes (view ``backlot.task_remaining_minutes``) are shared equally among its ``assignee`` people; a
``contributor`` or ``reviewer`` does not load. Only the productions the actor is a member of show their tasks; the others add
only to the minute totals (so an overload is still seen) and are counted in ``other_productions_minutes`` (G2-15 #42).
"""

from __future__ import annotations

import uuid
from collections import defaultdict
from collections.abc import Mapping
from datetime import date, timedelta
from typing import Any

from sqlalchemy import ARRAY, Connection, Date, Engine, bindparam, select, text
from sqlalchemy.dialects.postgresql import UUID as PG_UUID
from sqlalchemy.exc import DBAPIError

from ..db import schema as t
from ..db.uow import Actor, os_actor
from ..errors import InvalidInput, PermissionDenied, ResourceNotFound, ResourceRangeTooLarge, ScheduleScenarioNotFound, TeamNotFound
from ..production.service import _date, _guard_db, _int
from . import calc
from .calc import Share

_WINDOW_DEFAULT_DAYS = 28
_WINDOW_MAX_DAYS = 366


def _uuid(name: str, value: Any) -> uuid.UUID | None:
    if value is None:
        return None
    if not isinstance(value, uuid.UUID):
        raise InvalidInput(f"{name} must be a uuid")
    return value


class _Scope:
    def __init__(self, conn: Connection, actor: Actor, p: Mapping[str, Any]) -> None:
        self.as_of = _date("as_of", p["as_of"]) if p.get("as_of") is not None else date.today()
        self.start = _date("date_from", p["date_from"]) if p.get("date_from") is not None else self.as_of
        self.end = _date("date_to", p["date_to"]) if p.get("date_to") is not None else self.start + timedelta(days=_WINDOW_DEFAULT_DAYS - 1)
        if self.end < self.start:
            raise InvalidInput("date_to is before date_from")
        if (self.end - self.start).days + 1 > _WINDOW_MAX_DAYS:
            raise ResourceRangeTooLarge(f"a window is at most {_WINDOW_MAX_DAYS} days")
        self.threshold = _int("threshold_percent", p.get("threshold_percent", 100), low=1)
        self.production_id = _uuid("production_id", p.get("production_id"))
        self.scenario_id = _uuid("scenario", p.get("scenario"))
        if self.scenario_id is not None:
            row = conn.execute(select(t.schedule_scenario.c.production_id).where(t.schedule_scenario.c.id == self.scenario_id)).first()
            if row is None:
                raise ScheduleScenarioNotFound(str(self.scenario_id))
            if self.production_id not in (None, row[0]):
                raise InvalidInput("the scenario belongs to another production")
            self.production_id = row[0]
        resource_id = _uuid("resource_id", p.get("resource_id"))
        team_id = _uuid("team_id", p.get("team_id"))
        self.resources = self._resources(conn, resource_id, team_id)
        self.members = {
            row[0]
            for row in conn.execute(
                select(t.production_member.c.production_id).where(
                    t.production_member.c.actor_kind == actor.kind, t.production_member.c.actor_ref == actor.ref
                )
            )
        }
        if self.scenario_id is not None and self.production_id not in self.members:
            raise PermissionDenied("a scenario is visible to the members of its production")

    def _resources(self, conn: Connection, resource_id: uuid.UUID | None, team_id: uuid.UUID | None) -> dict[uuid.UUID, uuid.UUID]:
        """resource id -> person id for the resources in scope (no filter: every active resource)."""
        q = select(t.resource.c.id, t.resource.c.person_id).where(t.resource.c.retired_at.is_(None))
        if resource_id is not None:
            if conn.execute(select(t.resource.c.id).where(t.resource.c.id == resource_id)).first() is None:
                raise ResourceNotFound(str(resource_id))
            q = select(t.resource.c.id, t.resource.c.person_id).where(t.resource.c.id == resource_id)
        elif team_id is not None:
            if conn.execute(select(t.team.c.id).where(t.team.c.id == team_id)).first() is None:
                raise TeamNotFound(str(team_id))
            current = text(
                "SELECT resource_id FROM backlot.team_member WHERE team_id = :t AND valid_from <= :d AND (valid_until IS NULL OR valid_until >= :d)"
            )
            ids = [r[0] for r in conn.execute(current, {"t": team_id, "d": self.as_of})]
            q = q.where(t.resource.c.id.in_(ids))
        return {row[0]: row[1] for row in conn.execute(q.order_by(t.resource.c.id))}


def _shares(conn: Connection, scope: _Scope) -> tuple[list[Share], dict[str, int], int]:
    """The shares of the resources in scope, the unresourced minutes per production, and the tasks without an estimate."""
    by_person = {person: rid for rid, person in scope.resources.items()}
    rows = conn.execute(
        text(
            """
            SELECT t.id, t.production_id, t.priority, t.start_date, t.due_date, r.remaining_minutes, r.no_estimate,
                   array(SELECT a.person_id FROM backlot.task_assignment a WHERE a.task_id = t.id AND a.role = 'assignee' ORDER BY a.person_id),
                   (t.retired_at IS NULL AND s.category NOT IN ('closed','cancelled'))
            FROM backlot.task t JOIN backlot.task_remaining_minutes r ON r.task_id = t.id JOIN backlot.status s ON s.id = t.status_id
            WHERE (t.retired_at IS NULL AND s.category NOT IN ('closed','cancelled')) AND (CAST(:prod AS uuid) IS NULL OR t.production_id = :prod)
            ORDER BY t.id"""
        ),
        {"prod": scope.production_id},
    ).all()
    over, plus, minus = _overlay(conn, scope.scenario_id)
    shares: list[Share] = []
    unresourced: dict[str, int] = defaultdict(int)
    no_estimate = 0
    for tid, prod, priority, start, due, minutes, no_est, people, _open in rows:
        people = [p for p in people if p not in minus.get(tid, set())] + sorted(plus.get(tid, set()) - set(people))
        if tid in over:
            ostart, odue, oest = over[tid]
            start, due = ostart or start, odue or due
            if oest is not None:
                minutes, no_est = oest, False
        if no_est:
            if any(p in by_person for p in people):
                no_estimate += 1
            continue
        if minutes <= 0:
            continue
        for index, person in enumerate(people):
            part = calc.split_evenly(int(minutes), len(people), index)
            if person in by_person:
                shares.append(Share(str(tid), str(prod), str(by_person[person]), part, start, due, priority))
            else:
                unresourced[str(prod)] += part
    return shares, dict(unresourced), no_estimate


def _overlay(conn: Connection, scenario_id: uuid.UUID | None) -> tuple[dict[Any, tuple[date | None, date | None, int | None]], dict[Any, set[Any]], dict[Any, set[Any]]]:
    """The differences of a scenario from the live plan: task fields, and the assignees added and removed."""
    if scenario_id is None:
        return {}, {}, {}
    over = {
        r[0]: (r[1], r[2], r[3])
        for r in conn.execute(text("SELECT task_id, start_date, due_date, estimate_minutes FROM backlot.schedule_scenario_task WHERE scenario_id = :s"), {"s": scenario_id})
    }
    plus: dict[Any, set[Any]] = defaultdict(set)
    minus: dict[Any, set[Any]] = defaultdict(set)
    for tid, person, op in conn.execute(text("SELECT task_id, person_id, op FROM backlot.schedule_scenario_assignment WHERE scenario_id = :s"), {"s": scenario_id}):
        (plus if op == "add" else minus)[tid].add(person)
    return over, plus, minus


def _capacity(conn: Connection, resources: list[uuid.UUID], first: date, last: date) -> dict[str, dict[date, int]]:
    out: dict[str, dict[date, int]] = {str(r): {} for r in resources}
    if not resources:
        return out
    q = text(
        "SELECT r, d::date, backlot.resource_day_capacity(r, d::date) FROM unnest(:rs) AS r, generate_series(CAST(:a AS date), CAST(:b AS date), interval '1 day') AS d"
    ).bindparams(bindparam("rs", type_=ARRAY(PG_UUID(as_uuid=True))), bindparam("a", type_=Date), bindparam("b", type_=Date))
    for rid, day, minutes in conn.execute(q, {"rs": resources, "a": first, "b": last}):
        out[str(rid)][day] = int(minutes)
    return out


def _compute(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> dict[str, Any]:
    try:
        with engine.connect() as conn:
            return compute_in(conn, actor or os_actor(), p)
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


def compute_in(conn: Connection, actor: Actor, p: Mapping[str, Any]) -> dict[str, Any]:
    """The whole computation on one connection (the dashboard tiles use it with the connection they already have)."""
    scope = _Scope(conn, actor, p)
    shares, unresourced, no_estimate = _shares(conn, scope)
    last_due = max([s.due for s in shares if s.due is not None] + [scope.end])
    last = min(max(scope.end, last_due), scope.as_of + timedelta(days=calc.HORIZON_DAYS))
    first = min(scope.as_of, scope.start)
    capacity = _capacity(conn, list(scope.resources), first, last)
    window_days = calc.day_range(scope.start, scope.end)
    load: dict[str, dict[date, int]] = {rid: defaultdict(int) for rid in capacity}
    detail: dict[str, list[dict[str, Any]]] = {rid: [] for rid in capacity}
    unscheduled: dict[str, int] = defaultdict(int)
    other: dict[str, int] = defaultdict(int)
    undistributed: dict[str, int] = defaultdict(int)
    for s in shares:
        placed = calc.place(s, scope.as_of, capacity[s.resource_id])
        visible = uuid.UUID(s.production_id) in scope.members
        if placed.kind == "unscheduled":
            unscheduled[s.resource_id] += s.minutes
        elif placed.kind == "no_working_day":
            undistributed[s.resource_id] += s.minutes
        for day, minutes in placed.days.items():
            load[s.resource_id][day] += minutes
        if not visible:
            other[s.resource_id] += s.minutes
        else:
            detail[s.resource_id].append(
                {"task_id": s.task_id, "production_id": s.production_id, "minutes": s.minutes, "placement": placed.kind,
                 "start": placed.days and min(placed.days).isoformat(), "end": placed.days and max(placed.days).isoformat()}
            )  # fmt: skip
    return {
        "scope": scope, "shares": shares, "capacity": capacity, "load": load, "detail": detail, "unscheduled": unscheduled,
        "other": other, "undistributed": undistributed, "unresourced": unresourced, "no_estimate": no_estimate, "days": window_days,
    }  # fmt: skip


def load(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.resource.load``: per resource and day the load, the capacity and the overload (scope: ``resource_id``, ``team_id``,
    ``production_id``; window ``date_from``..``date_to`` (at most 366 days); ``as_of``; ``threshold_percent``)."""
    c = _compute(engine, actor, params)
    scope: _Scope = c["scope"]
    resources = []
    for rid in sorted(c["capacity"]):
        cap, ld = c["capacity"][rid], c["load"][rid]
        days = [
            {"date": d.isoformat(), "capacity_minutes": cap.get(d, 0), "load_minutes": ld.get(d, 0), "overloaded": ld.get(d, 0) * 100 > cap.get(d, 0) * scope.threshold}
            for d in c["days"]
        ]  # fmt: skip
        resources.append(
            {"resource_id": rid, "days": days, "tasks": c["detail"][rid], "unscheduled_minutes": c["unscheduled"].get(rid, 0),
             "undistributed_minutes": c["undistributed"].get(rid, 0), "other_productions_minutes": c["other"].get(rid, 0)}
        )  # fmt: skip
    return {"as_of": scope.as_of.isoformat(), "date_from": scope.start.isoformat(), "date_to": scope.end.isoformat(),
            "threshold_percent": scope.threshold, "resources": resources, "unresourced_minutes": c["unresourced"]}  # fmt: skip


def conflicts(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.resource.conflicts``: ``overload`` ranges, ``on_leave`` / ``no_capacity`` (work in a window with no working day), and
    ``no_estimate`` (open tasks of the resources with no estimate; they are not in the load)."""
    c = _compute(engine, actor, params)
    scope: _Scope = c["scope"]
    out: list[dict[str, Any]] = []
    for rid in sorted(c["capacity"]):
        cap = c["capacity"][rid]
        window = {d: cap.get(d, 0) for d in c["days"]}
        window_load = {d: m for d, m in c["load"][rid].items() if d in window}
        for o in calc.overloads(rid, window_load, window, scope.threshold):
            out.append({"kind": "overload", "resource_id": rid, "date_from": o.first.isoformat(), "date_to": o.last.isoformat(), "days": o.days, "peak_minutes": o.peak_minutes})
        for tk in c["detail"][rid]:
            if tk["placement"] == "no_working_day":
                kind = "on_leave" if _has_leave(engine, rid, scope) else "no_capacity"
                out.append({"kind": kind, "resource_id": rid, "task_id": tk["task_id"], "minutes": tk["minutes"]})
    if c["no_estimate"]:
        out.append({"kind": "no_estimate", "tasks": c["no_estimate"]})
    return {"as_of": scope.as_of.isoformat(), "conflicts": out, "overloaded_resources": len({c["resource_id"] for c in out if c["kind"] == "overload"})}


def overloaded_in(conn: Connection, actor: Actor, p: Mapping[str, Any]) -> list[calc.Overload]:
    """The overload ranges of the scope (``compute_in`` + ``calc.overloads``): the numbers of the capacity tiles."""
    c = compute_in(conn, actor, p)
    scope: _Scope = c["scope"]
    out: list[calc.Overload] = []
    for rid in sorted(c["capacity"]):
        cap = c["capacity"][rid]
        window = {d: cap.get(d, 0) for d in c["days"]}
        out.extend(calc.overloads(rid, {d: m for d, m in c["load"][rid].items() if d in window}, window, scope.threshold))
    return out


def _has_leave(engine: Engine, resource_id: str, scope: _Scope) -> bool:
    try:
        with engine.connect() as conn:
            return (
                conn.execute(
                    text("SELECT 1 FROM backlot.calendar_exception WHERE resource_id = :r AND kind IN ('leave','other_off') AND date_to >= :a LIMIT 1"),
                    {"r": uuid.UUID(resource_id), "a": scope.as_of},
                ).first()
                is not None
            )
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


def forecast(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.schedule.forecast``: when every resource's tasks (due order, urgent first) finish if it works as capacity allows."""
    c = _compute(engine, actor, params)
    scope: _Scope = c["scope"]
    projected = calc.forecast(c["shares"], scope.as_of, c["capacity"])
    tasks = []
    per_resource: dict[str, date | None] = {}
    for pr in projected:
        late = pr.finish is None or (pr.due is not None and pr.finish > pr.due)
        tasks.append({"task_id": pr.task_id, "resource_id": pr.resource_id, "minutes": pr.minutes, "projected_finish": pr.finish and pr.finish.isoformat(),
                      "due_date": pr.due and pr.due.isoformat(), "projected_late": late})  # fmt: skip
        prev = per_resource.get(pr.resource_id)
        per_resource[pr.resource_id] = None if pr.finish is None or (pr.resource_id in per_resource and prev is None) else max(pr.finish, prev or pr.finish)
    return {
        "as_of": scope.as_of.isoformat(), "tasks": tasks,
        "resources": [{"resource_id": r, "projected_finish": f and f.isoformat()} for r, f in sorted(per_resource.items())],
        "unscheduled_minutes": sum(c["unscheduled"].values()), "unresourced_minutes": c["unresourced"],
    }  # fmt: skip
