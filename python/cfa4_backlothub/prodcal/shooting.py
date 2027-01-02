"""Shooting days (G2-17 section 5): a date, a unit and a note, nothing else; the Shooting Schedule (step 23) widens this very table.

One (date, unit) per production; putting a retired day back on the same (date, unit) revives that row instead of making a second one.

SPDX-License-Identifier: GPL-3.0-or-later
"""

from __future__ import annotations

import uuid
from collections.abc import Mapping
from datetime import date, timedelta
from typing import Any

from sqlalchemy import Connection, Engine, func, insert, select, update
from sqlalchemy.exc import DBAPIError, IntegrityError

from cfa4_audit import uuid7

from ..db import schema as t
from ..db.uow import Actor, os_actor, uow
from ..errors import ConflictStaleVersion, InvalidInput, ShootingDayExists, ShootingDayInvalid
from ..production.service import _date, _guard_db, _int, _jsonable, _require_member

_RANGE_MAX_DAYS = 3660
_PAGE_MAX = 500
_YEARS = (2000, 2200)


def _uuid(name: str, value: Any) -> uuid.UUID:
    if isinstance(value, uuid.UUID):
        return value
    try:
        return uuid.UUID(str(value))
    except ValueError:
        raise InvalidInput(f"{name} must be a uuid") from None


def view(row: Mapping[Any, Any]) -> dict[str, Any]:
    out: dict[str, Any] = {"id": str(row["id"]), "production_id": str(row["production_id"])}
    for key in ("shoot_date", "unit", "label", "note", "retired_at", "created_at", "updated_at", "row_version"):
        out[key] = _jsonable(row[key])
    return out


def _day(conn: Connection, day_id: uuid.UUID, *, lock: bool = False) -> dict[str, Any]:
    q = select(t.shooting_day).where(t.shooting_day.c.id == day_id)
    if lock:
        q = q.with_for_update()
    row = conn.execute(q).mappings().first()
    if row is None:
        raise ShootingDayInvalid(f"no such shooting day: {day_id}")
    return dict(row)


def _values(params: Mapping[str, Any], base: Mapping[str, Any] | None) -> dict[str, Any]:
    out: dict[str, Any] = {"unit": "1", "label": None, "note": None} if base is None else {k: base[k] for k in ("shoot_date", "unit", "label", "note")}
    for key in ("shoot_date", "unit", "label", "note"):
        if key in params:
            out[key] = params[key]
    d = _date("shoot_date", out.get("shoot_date"))
    if not _YEARS[0] <= d.year <= _YEARS[1]:
        raise ShootingDayInvalid(f"shoot_date must be in the years {_YEARS[0]}..{_YEARS[1]}")
    out["shoot_date"] = d
    unit = out.get("unit")
    if not isinstance(unit, str) or not unit.strip() or len(unit) > 40:
        raise ShootingDayInvalid("unit must be a text of 1..40 characters")
    for key, limit in (("label", 200), ("note", 5000)):
        if out[key] is not None and (not isinstance(out[key], str) or len(out[key]) > limit):
            raise ShootingDayInvalid(f"{key} must be a text of at most {limit} characters")
    return out


def create(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.calendar.shooting_day.create``: ``production_id``, ``shoot_date``, ``unit`` (default "1"), ``label``, ``note``."""
    actor = actor or os_actor()
    production_id = _uuid("production_id", params.get("production_id"))
    values = _values(params, None)
    try:
        with uow(engine, actor) as u:
            _require_member(u.conn, production_id, actor, None)
            d = t.shooting_day
            found = u.conn.execute(select(d).where(d.c.production_id == production_id, d.c.shoot_date == values["shoot_date"], d.c.unit == values["unit"]).with_for_update()).mappings().first()
            if found is not None and found["retired_at"] is None:
                raise ShootingDayExists(f"{values['shoot_date']} unit {values['unit']}")
            if found is not None:  # the retired day of that (date, unit) is put back
                u.conn.execute(update(d).where(d.c.id == found["id"]).values(label=values["label"], note=values["note"], retired_at=None, updated_at=func.now(), updated_by=actor.ref, row_version=found["row_version"] + 1))
                sid, action = found["id"], "shooting_day.restored"
            else:
                sid, now, action = uuid7(), func.now(), "shooting_day.created"
                u.conn.execute(insert(d).values(id=sid, production_id=production_id, **values, created_at=now, updated_at=now, created_by=actor.ref, updated_by=actor.ref, row_version=1))
            u.audit(action, "shooting_day", sid, production_id=production_id, command_id="backlot.calendar.shooting_day.create",
                    change={"shoot_date": values["shoot_date"].isoformat(), "unit": values["unit"]})  # fmt: skip
            return view(_day(u.conn, sid))
    except IntegrityError as exc:
        if "shooting_day_key" in str(exc.orig):
            raise ShootingDayExists("that date and unit exist") from exc
        raise _guard_db(exc) from exc
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


def update_day(engine: Engine, day_id: uuid.UUID, row_version: int, changes: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.calendar.shooting_day.update``: ``shoot_date``, ``unit``, ``label``, ``note``."""
    actor = actor or os_actor()
    _int("row_version", row_version, low=1)
    bad = sorted(set(changes) - {"shoot_date", "unit", "label", "note"})
    if bad or not changes:
        raise InvalidInput(f"cannot change: {', '.join(bad)}" if bad else "nothing to change")
    try:
        with uow(engine, actor) as u:
            row = _day(u.conn, day_id, lock=True)
            _require_member(u.conn, row["production_id"], actor, None)
            if row["row_version"] != row_version:
                raise ConflictStaleVersion(f"current version is {row['row_version']}")
            if row["retired_at"] is not None:
                raise ShootingDayInvalid("the shooting day is retired")
            values = _values(changes, row)
            u.conn.execute(update(t.shooting_day).where(t.shooting_day.c.id == day_id).values(**values, updated_at=func.now(), updated_by=actor.ref, row_version=row_version + 1))
            diff = {k: {"old": _jsonable(row[k]), "new": _jsonable(values[k])} for k in values if values[k] != row[k]}
            if diff:
                u.audit("shooting_day.updated", "shooting_day", day_id, production_id=row["production_id"], change=diff, command_id="backlot.calendar.shooting_day.update")
            return view(_day(u.conn, day_id))
    except IntegrityError as exc:
        if "shooting_day_key" in str(exc.orig):
            raise ShootingDayExists("that date and unit exist") from exc
        raise _guard_db(exc) from exc
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


def retire(engine: Engine, day_id: uuid.UUID, retired: bool = True, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.calendar.shooting_day.retire``: the day leaves the calendar (or comes back, if its (date, unit) is free)."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            row = _day(u.conn, day_id, lock=True)
            _require_member(u.conn, row["production_id"], actor, None)
            if (row["retired_at"] is not None) != retired:
                u.conn.execute(update(t.shooting_day).where(t.shooting_day.c.id == day_id).values(retired_at=func.now() if retired else None, updated_at=func.now(), updated_by=actor.ref, row_version=row["row_version"] + 1))
                u.audit("shooting_day.retired" if retired else "shooting_day.restored", "shooting_day", day_id, production_id=row["production_id"], command_id="backlot.calendar.shooting_day.retire")
            return view(_day(u.conn, day_id))
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def list_days(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> list[dict[str, Any]]:
    """``backlot.calendar.shooting_day.list``: ``production_id``, ``date_from``, ``date_to`` (optional), ``include_retired``, ``limit``, ``offset``."""
    actor = actor or os_actor()
    production_id = _uuid("production_id", params.get("production_id"))
    limit = _int("limit", params.get("limit", 200), low=1)
    offset = _int("offset", params.get("offset", 0), low=0)
    if limit > _PAGE_MAX:
        raise InvalidInput(f"limit is at most {_PAGE_MAX}")
    d = t.shooting_day
    q = select(d).where(d.c.production_id == production_id).order_by(d.c.shoot_date, d.c.unit).limit(limit).offset(offset)
    if params.get("date_from") is not None:
        d_from = _date("date_from", params["date_from"])
        q = q.where(d.c.shoot_date >= d_from)
        if params.get("date_to") is not None:
            d_to = _date("date_to", params["date_to"])
            if d_to < d_from or (d_to - d_from) > timedelta(days=_RANGE_MAX_DAYS):
                raise InvalidInput(f"date_to must not be before date_from, and the range is at most {_RANGE_MAX_DAYS} days")
            q = q.where(d.c.shoot_date <= d_to)
    elif params.get("date_to") is not None:
        q = q.where(d.c.shoot_date <= _date("date_to", params["date_to"]))
    if not params.get("include_retired"):
        q = q.where(d.c.retired_at.is_(None))
    try:
        with engine.connect() as conn:
            _require_member(conn, production_id, actor, None)
            return [view(r) for r in conn.execute(q).mappings()]
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


def in_range(conn: Connection, production_id: uuid.UUID, d_from: date, d_to: date) -> list[dict[str, Any]]:
    d = t.shooting_day
    rows = conn.execute(select(d).where(d.c.production_id == production_id, d.c.retired_at.is_(None), d.c.shoot_date.between(d_from, d_to)).order_by(d.c.shoot_date, d.c.unit)).mappings()
    return [view(r) for r in rows]
