"""The report (G2-16 section 5): sums straight from the entries (no stored total), by a closed list of groupings, with the estimate
against the fact. The same filter as the entry list, so a drill-down adds up to the figure (G2-06 rule)."""

from __future__ import annotations

from collections.abc import Mapping
from datetime import date
from typing import Any

from sqlalchemy import Engine, Select, and_, cast, func, or_, select
from sqlalchemy import Date as SaDate

from ..db import schema as t
from ..db.uow import Actor, os_actor
from ..errors import InvalidInput, PermissionDenied, TimeReportRangeTooLarge
from ..production.service import _jsonable
from . import core, filters
from .filters import E, FROM, ST, TK, TS

GROUPS = ("task", "entity", "person", "category", "production", "task_type", "week", "month")
_TASK_LEVEL = {"task", "entity", "production", "task_type"}
_MAX_GROUPS = 3
_ROW_MAX = 5000
PE = t.production_entity
TT = t.task_type
PERSON = t.person
CAT = t.time_category
PROD = t.production


def _dims(group_by: list[str]) -> list[tuple[str, list[Any]]]:
    """For each grouping: the key column first, then the label columns."""
    month = cast(func.date_trunc("month", E.c.work_date), SaDate)
    table: dict[str, list[Any]] = {
        "task": [E.c.task_id, TK.c.title],
        "entity": [TK.c.entity_id, PE.c.code],
        "person": [E.c.person_id, PERSON.c.display_name],
        "category": [E.c.category_id, func.coalesce(CAT.c.name, CAT.c.label_key)],
        "production": [E.c.production_id, PROD.c.code],
        "task_type": [TK.c.task_type_id, TT.c.code],
        "week": [TS.c.week_start],
        "month": [month],
    }
    return [(g, table[g]) for g in group_by]


def _from() -> Any:
    return (
        FROM.outerjoin(PE, PE.c.id == TK.c.entity_id).outerjoin(TT, TT.c.id == TK.c.task_type_id)
        .join(PERSON, PERSON.c.id == E.c.person_id).join(CAT, CAT.c.id == E.c.category_id).join(PROD, PROD.c.id == E.c.production_id)
    )  # fmt: skip


def _scope(conn: Any, actor: Actor, params: Mapping[str, Any], group_by: list[str]) -> list[Any]:
    """The access rule (G2-16 section 7): the actor's productions only; a per-person grouping leaves out the people the actor may not see."""
    pm = t.production_member
    mine = select(pm.c.production_id).where(and_(pm.c.actor_kind == actor.kind, pm.c.actor_ref == actor.ref))
    if params.get("production_id") is not None:
        if core.role_in(conn, params["production_id"], actor) is None:
            raise PermissionDenied("not a member of the production")
    cond: list[Any] = [E.c.production_id.in_(mine)]
    if "person" in group_by or params.get("person_id") is not None:
        approver = mine.where(pm.c.role.in_(core.APPROVER_ROLES))
        me = select(t.person.c.id).where(t.person.c.os_user_ref == actor.ref).scalar_subquery()
        cond.append(or_(E.c.production_id.in_(approver), E.c.person_id == me))
    return cond


def _check_window(params: Mapping[str, Any]) -> tuple[date, date]:
    lo, hi = filters.date_range(params)
    if lo is None or hi is None:
        raise InvalidInput("date_from and date_to are required")
    if (hi - lo).days > filters.MAX_RANGE_DAYS:
        raise TimeReportRangeTooLarge(f"at most {filters.MAX_RANGE_DAYS} days")
    return lo, hi


def report(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.time.report``: net minutes (corrections included), entries, and the split by the state of the timesheet; per group,
    and where the groups are tasks, the estimate and the variance (``logged - estimate`` over the tasks that have an estimate)."""
    actor = actor or os_actor()
    group_by = params.get("group_by", [])
    if not isinstance(group_by, list) or len(group_by) > _MAX_GROUPS or len(set(group_by)) != len(group_by) or any(g not in GROUPS for g in group_by):
        raise InvalidInput(f"group_by is up to {_MAX_GROUPS} different of: {', '.join(GROUPS)}")
    _check_window(params)
    limit = core.bounded("limit", params.get("limit", 500), 1, _ROW_MAX)
    offset = core.bounded("offset", params.get("offset", 0), 0, 10_000_000)
    with engine.connect() as conn:
        cond = [*filters.conditions(params), *_scope(conn, actor, params, group_by)]
        dims = _dims(group_by)
        flat = [c for _, cols in dims for c in cols]
        logged = func.coalesce(func.sum(E.c.minutes), 0).label("logged")
        measures = [
            logged,
            func.count().filter(E.c.kind == "work").label("entries"),
            func.coalesce(func.sum(E.c.minutes).filter(ST.c.code == "approved"), 0).label("approved"),
            func.coalesce(func.sum(E.c.minutes).filter(ST.c.code == "submitted"), 0).label("submitted"),
            func.coalesce(func.sum(E.c.minutes).filter(ST.c.code.in_(("open", "returned"))), 0).label("open"),
        ]
        q: Select[Any] = select(*flat, *measures).select_from(_from()).where(and_(*cond))
        if flat:
            q = q.group_by(*flat).order_by(*flat).limit(limit + 1).offset(offset)
        rows = conn.execute(q).all()
        totals = conn.execute(select(*measures).select_from(_from()).where(and_(*cond))).one()
        estimates = _estimates(conn, group_by, cond) if group_by and set(group_by) <= _TASK_LEVEL else None
    out_rows: list[dict[str, Any]] = []
    for r in rows[:limit] if flat else rows:
        pos, key, group = 0, [], {}
        for name, cols in dims:
            vals = r[pos : pos + len(cols)]
            pos += len(cols)
            group[name] = _jsonable(vals[0])
            if len(vals) > 1:
                group[f"{name}_label"] = _jsonable(vals[1])
            key.append(vals[0])
        m = r[pos:]
        row = {"group": group, "logged_minutes": int(m[0]), "entries": int(m[1]), "approved_minutes": int(m[2]), "submitted_minutes": int(m[3]),
               "open_minutes": int(m[4])}  # fmt: skip
        if estimates is not None:
            est = estimates.get(tuple(key))
            row.update(_variance(est))
        out_rows.append(row)
    return {
        "group_by": group_by,
        "rows": out_rows,
        "has_more": bool(flat) and len(rows) > limit,
        "totals": {"logged_minutes": int(totals[0]), "entries": int(totals[1]), "approved_minutes": int(totals[2]),
                   "submitted_minutes": int(totals[3]), "open_minutes": int(totals[4])},  # fmt: skip
    }


def _estimates(conn: Any, group_by: list[str], cond: list[Any]) -> dict[tuple[Any, ...], tuple[int, int, int, int]]:
    """Per group: (estimate, logged on tasks with an estimate, tasks with an estimate, tasks without). Tasks are counted once."""
    per_task = (
        select(TK.c.id.label("tid"), TK.c.estimate_minutes.label("est"), TK.c.entity_id.label("entity_id"), TK.c.task_type_id.label("task_type_id"),
               TK.c.production_id.label("production_id"), func.sum(E.c.minutes).label("logged"))
        .select_from(_from()).where(and_(*cond, E.c.task_id.is_not(None))).group_by(TK.c.id)
        .subquery()
    )  # fmt: skip
    cols = {"task": per_task.c.tid, "entity": per_task.c.entity_id, "production": per_task.c.production_id, "task_type": per_task.c.task_type_id}
    keys = [cols[g] for g in group_by]
    q = (
        select(*keys, func.coalesce(func.sum(per_task.c.est), 0), func.coalesce(func.sum(per_task.c.logged).filter(per_task.c.est.is_not(None)), 0),
               func.count().filter(per_task.c.est.is_not(None)), func.count().filter(per_task.c.est.is_(None)))
        .group_by(*keys)
    )  # fmt: skip
    n = len(keys)
    return {tuple(r[:n]): (int(r[n]), int(r[n + 1]), int(r[n + 2]), int(r[n + 3])) for r in conn.execute(q)}


def _variance(est: tuple[int, int, int, int] | None) -> dict[str, Any]:
    if est is None:  # entries without a task: nothing to compare
        return {"estimate_minutes": None, "variance_minutes": None, "variance_percent": None, "tasks_without_estimate": 0}
    estimate, logged_est, with_est, without = est
    if with_est == 0:
        return {"estimate_minutes": None, "variance_minutes": None, "variance_percent": None, "tasks_without_estimate": without}
    variance = logged_est - estimate
    percent = None if estimate == 0 else round(100.0 * variance / estimate, 1)
    return {"estimate_minutes": estimate, "variance_minutes": variance, "variance_percent": percent, "tasks_without_estimate": without}


def entry_rows(conn: Any, actor: Actor, params: Mapping[str, Any]) -> list[dict[str, Any]]:
    """The detail behind the figures, for the export: the entries the actor may see (own, or all for an owner / producer)."""
    _check_window(params)
    cond = [*filters.conditions(params), *_scope(conn, actor, params, ["person"])]
    q = (
        select(PROD.c.code.label("production"), TK.c.title.label("task"), PERSON.c.display_name.label("person"),
               func.coalesce(CAT.c.name, CAT.c.code).label("category"), E.c.work_date, E.c.minutes, E.c.kind, ST.c.code.label("status"),
               E.c.note, E.c.id)
        .select_from(_from()).where(and_(*cond)).order_by(PROD.c.code, E.c.work_date, PERSON.c.display_name, E.c.id).limit(_ROW_MAX + 1)
    )  # fmt: skip
    rows = [dict(r) for r in conn.execute(q).mappings()]
    if len(rows) > _ROW_MAX:
        raise TimeReportRangeTooLarge(f"more than {_ROW_MAX} entries: narrow the filter")
    return rows


