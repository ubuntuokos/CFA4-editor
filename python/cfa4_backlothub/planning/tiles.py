"""The two capacity tiles of the dashboard (G2-15 section 7): overloaded resources in the next 14 days and the utilization of the
next 4 weeks. The numbers are those of ``backlot.resource.conflicts`` / ``backlot.resource.load`` with the same scope, so a tile's
number equals the length of the list its drill-down opens (G2-06)."""

from __future__ import annotations

import uuid
from collections.abc import Mapping
from datetime import date, timedelta
from typing import Any

from sqlalchemy import Connection, text

from ..db.uow import Actor
from ..errors import InvalidInput
from . import calc, load

OVERLOAD_DAYS = 14
UTILIZATION_DAYS = 28


def _scope(p: Mapping[str, Any], days: int, today: date) -> dict[str, Any]:
    out: dict[str, Any] = {"date_from": today, "date_to": today + timedelta(days=days - 1), "as_of": today}
    for key in ("production_id", "team_id"):
        value = p.get(key)
        if value is not None:
            try:
                out[key] = value if isinstance(value, uuid.UUID) else uuid.UUID(str(value))
            except ValueError:
                raise InvalidInput(f"{key} must be a uuid") from None
    return out


def _today(conn: Connection) -> date:
    today: date = conn.execute(text("SELECT current_date")).scalar_one()
    return today


def overloaded_resources(conn: Connection, actor: Actor, _pid: uuid.UUID | None, p: Mapping[str, Any]) -> dict[str, Any]:
    scope = _scope(p, OVERLOAD_DAYS, _today(conn))
    ranges = load.overloaded_in(conn, actor, scope)
    names = {str(r[0]): r[1] for r in conn.execute(text("SELECT r.id, pe.display_name FROM backlot.resource r JOIN backlot.person pe ON pe.id = r.person_id"))}
    by_resource: dict[str, list[calc.Overload]] = {}
    for o in ranges:
        by_resource.setdefault(o.resource_id, []).append(o)
    items = [
        {"resource_id": rid, "display_name": names.get(rid), "first": os_[0].first.isoformat(), "last": os_[-1].last.isoformat(), "peak_minutes": max(o.peak_minutes for o in os_)}
        for rid, os_ in sorted(by_resource.items())
    ]
    drill = {"command": "backlot.resource.conflicts", "params": {k: str(v) if isinstance(v, uuid.UUID) else v.isoformat() if isinstance(v, date) else v for k, v in scope.items()}}
    return {"data": {"total": len(items), "days": OVERLOAD_DAYS, "resources": items}, "drill": drill}


def utilization(conn: Connection, actor: Actor, _pid: uuid.UUID | None, p: Mapping[str, Any]) -> dict[str, Any]:
    scope = _scope(p, UTILIZATION_DAYS, _today(conn))
    c = load.compute_in(conn, actor, scope)
    capacity = sum(c["capacity"][rid].get(d, 0) for rid in c["capacity"] for d in c["days"])
    work = sum(c["load"][rid].get(d, 0) for rid in c["capacity"] for d in c["days"])
    percent = None if capacity <= 0 else round(100.0 * work / capacity, 1)
    drill = {"command": "backlot.resource.load", "params": {k: str(v) if isinstance(v, uuid.UUID) else v.isoformat() if isinstance(v, date) else v for k, v in scope.items()}}
    return {"data": {"percent": percent, "load_minutes": work, "capacity_minutes": capacity, "resources": len(c["capacity"]), "days": UTILIZATION_DAYS}, "drill": drill}
