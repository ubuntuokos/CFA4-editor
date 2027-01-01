"""The shared filter of the entry list, the report and the export (G2-16 section 5: one truth, the list adds up to the report)."""

from __future__ import annotations

import uuid
from collections.abc import Mapping
from datetime import date
from typing import Any

from sqlalchemy import ColumnElement, and_, select

from ..db import schema as t
from ..errors import InvalidInput
from . import core

E = t.time_entry
TS = t.timesheet
ST = t.status.alias("ts_st")
TK = t.task.alias("tk")
PE = t.production_entity.alias("pe")
FROM = E.join(TS, TS.c.id == E.c.timesheet_id).join(ST, ST.c.id == TS.c.status_id).outerjoin(TK, TK.c.id == E.c.task_id)
SHEET_STATES = ("open", "submitted", "returned", "approved")
MAX_RANGE_DAYS = 800


def _uuid(name: str, value: Any) -> uuid.UUID:
    if isinstance(value, uuid.UUID):
        return value
    try:
        return uuid.UUID(str(value))
    except (ValueError, TypeError, AttributeError):
        raise InvalidInput(f"{name} must be a uuid") from None


def date_range(p: Mapping[str, Any]) -> tuple[date | None, date | None]:
    lo = None if p.get("date_from") is None else core.as_date("date_from", p["date_from"])
    hi = None if p.get("date_to") is None else core.as_date("date_to", p["date_to"])
    if lo is not None and hi is not None and hi < lo:
        raise InvalidInput("date_to is before date_from")
    return lo, hi


def conditions(p: Mapping[str, Any], *, include_retired: bool = False) -> list[ColumnElement[bool]]:
    cond: list[ColumnElement[bool]] = []
    if not include_retired:
        cond.append(E.c.retired_at.is_(None))
    for key, column in (("production_id", E.c.production_id), ("task_id", E.c.task_id), ("person_id", E.c.person_id),
                        ("category_id", E.c.category_id), ("timesheet_id", E.c.timesheet_id)):  # fmt: skip
        if p.get(key) is not None:
            cond.append(column == _uuid(key, p[key]))
    lo, hi = date_range(p)
    if lo is not None:
        cond.append(E.c.work_date >= lo)
    if hi is not None:
        cond.append(E.c.work_date <= hi)
    if p.get("timesheet_status") is not None:
        states = p["timesheet_status"] if isinstance(p["timesheet_status"], list) else [p["timesheet_status"]]
        if not states or any(s not in SHEET_STATES for s in states):
            raise InvalidInput(f"timesheet_status is one of {', '.join(SHEET_STATES)}")
        cond.append(ST.c.code.in_(states))
    if p.get("under_entity_id") is not None:
        root = t.production_entity.alias("root")
        subtree = select(PE.c.id).where(PE.c.path.op("<@")(select(root.c.path).where(root.c.id == _uuid("under_entity_id", p["under_entity_id"])).scalar_subquery()))
        cond.append(TK.c.entity_id.in_(subtree))
    return cond


def where(p: Mapping[str, Any], *, include_retired: bool = False) -> ColumnElement[bool]:
    return and_(*conditions(p, include_retired=include_retired)) if conditions(p, include_retired=include_retired) else and_(True)
