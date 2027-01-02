"""Timesheets (G2-16 section 4.3): (production, person, ISO week). The transitions are generated from the ``timesheet_default`` flow
(``backlot.timesheet.submit|return|approve``); here are the reads: one timesheet with its entries and sums, and the list."""

from __future__ import annotations

from collections.abc import Mapping
from typing import Any

from sqlalchemy import Engine, and_, func, select

from ..db import schema as t
from ..db.uow import Actor, os_actor
from ..errors import InvalidInput, PermissionDenied, TimeTimesheetNotFound
from ..production.service import _jsonable
from ..workflow import runner
from ..workflow.subjects import ADAPTERS
from . import core, entries, filters

_PAGE_MAX = 500


def _sheet_view(row: Mapping[Any, Any]) -> dict[str, Any]:
    out: dict[str, Any] = {"id": str(row["id"])}
    for key in ("production_id", "person_id", "week_start", "status", "submitted_at", "decided_at", "row_version"):
        out[key] = _jsonable(row[key])
    return out


def _select() -> Any:
    return select(t.timesheet, t.status.c.code.label("status")).join(t.status, t.status.c.id == t.timesheet.c.status_id)


def get(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.timesheet.get``: by ``id``, or by ``production_id`` + ``week_start`` (+ ``person_id``, default the actor's). The entries,
    the daily and weekly net minutes and the transitions the actor may run. A timesheet of someone else shows its entries only to the
    owner / producer of the production."""
    actor = actor or os_actor()
    with engine.connect() as conn:
        if params.get("id") is not None:
            row = conn.execute(_select().where(t.timesheet.c.id == params["id"])).mappings().first()
        else:
            if params.get("production_id") is None or params.get("week_start") is None:
                raise InvalidInput("give id, or production_id and week_start")
            person = params.get("person_id") or core.person_of(conn, actor)
            monday = core.week_start(core.as_date("week_start", params["week_start"]))
            row = conn.execute(
                _select().where(and_(t.timesheet.c.production_id == params["production_id"], t.timesheet.c.person_id == person,
                                     t.timesheet.c.week_start == monday))
            ).mappings().first()  # fmt: skip
        if row is None:
            raise TimeTimesheetNotFound(str(params.get("id") or params.get("week_start")))
        if core.role_in(conn, row["production_id"], actor) is None:
            raise PermissionDenied("not a member of the production")
        out = _sheet_view(row)
        detail = core.can_see_detail(conn, actor, row["production_id"], row["person_id"])
        e = t.time_entry
        sums = conn.execute(
            select(e.c.work_date, func.sum(e.c.minutes)).where(and_(e.c.timesheet_id == row["id"], e.c.retired_at.is_(None)))
            .group_by(e.c.work_date).order_by(e.c.work_date)
        ).all()  # fmt: skip
        out["daily_minutes"] = {d.isoformat(): int(m) for d, m in sums}
        out["week_minutes"] = sum(int(m) for _, m in sums)
        if detail:
            rows = conn.execute(select(e).where(e.c.timesheet_id == row["id"]).order_by(e.c.work_date, e.c.started_at.nulls_last(), e.c.id)).mappings().all()
            out["entries"] = [entries.view(r) for r in rows]
            subject = ADAPTERS["timesheet"].lock(conn, row["id"])
            out["transitions"] = runner.available(conn, subject, actor)
            conn.rollback()  # the read took a row lock (FOR UPDATE); nothing was changed
        else:
            out["entries"], out["transitions"] = [], []
        return out


def list_timesheets(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.timesheet.list``: timesheets of a production (``production_id`` required), by ``person_id``, ``status``, ``week_from`` /
    ``week_to``; each with its week total. Timesheets of other people are listed for the owner / producer only; others see their own."""
    actor = actor or os_actor()
    if params.get("production_id") is None:
        raise InvalidInput("production_id is required")
    limit = core.bounded("limit", params.get("limit", 100), 1, _PAGE_MAX)
    offset = core.bounded("offset", params.get("offset", 0), 0, 10_000_000)
    ts, e = t.timesheet, t.time_entry
    total = select(func.coalesce(func.sum(e.c.minutes), 0)).where(and_(e.c.timesheet_id == ts.c.id, e.c.retired_at.is_(None))).scalar_subquery()
    cond = [ts.c.production_id == params["production_id"]]
    if params.get("person_id") is not None:
        cond.append(ts.c.person_id == params["person_id"])
    if params.get("status") is not None:
        if params["status"] not in filters.SHEET_STATES:
            raise InvalidInput(f"status is one of {', '.join(filters.SHEET_STATES)}")
        cond.append(t.status.c.code == params["status"])
    if params.get("week_from") is not None:
        cond.append(ts.c.week_start >= core.week_start(core.as_date("week_from", params["week_from"])))
    if params.get("week_to") is not None:
        cond.append(ts.c.week_start <= core.as_date("week_to", params["week_to"]))
    with engine.connect() as conn:
        if core.role_in(conn, params["production_id"], actor) is None:
            raise PermissionDenied("not a member of the production")
        privileged = core.role_in(conn, params["production_id"], actor) in core.APPROVER_ROLES
        if not privileged:
            cond.append(ts.c.person_id == core.person_of(conn, actor))
        rows = conn.execute(
            _select().add_columns(total.label("week_minutes")).where(and_(*cond))
            .order_by(ts.c.week_start.desc(), ts.c.person_id).limit(limit + 1).offset(offset)
        ).mappings().all()  # fmt: skip
        return {
            "timesheets": [{**_sheet_view(r), "week_minutes": int(r["week_minutes"])} for r in rows[:limit]],
            "has_more": len(rows) > limit,
        }


