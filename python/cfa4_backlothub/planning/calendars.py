"""Work calendars, calendar exceptions and the resource's calendar periods (G2-15 3.1).

The day capacity itself is one SQL function (``backlot.resource_day_capacity``, migration 0010); this module keeps the data.
A leave's label can be personal data (SEC-06): the audit redacts it, and only the resource's own person gets it back.
"""

from __future__ import annotations

import uuid
from collections.abc import Mapping
from datetime import date, timedelta
from typing import Any

from sqlalchemy import Connection, Engine, and_, delete, func, insert, or_, select, text, update
from sqlalchemy.exc import DBAPIError, IntegrityError

from cfa4_audit import uuid7

from ..db import schema as t
from ..db.uow import Actor, os_actor, uow
from ..errors import (
    CalendarExceptionInvalid,
    CalendarNotFound,
    InvalidInput,
    ResourceCalendarInvalid,
    ResourceNotFound,
    ResourceRangeTooLarge,
)
from ..production.service import _date, _guard_db, _int, _jsonable, _text

_RANGE_MAX_DAYS = 366  # a query window (G2-15 section 9)
_KINDS = ("holiday", "leave", "other_off", "extra_work")


def calendar_view(row: Mapping[Any, Any]) -> dict[str, Any]:
    out: dict[str, Any] = {"id": str(row["id"])}
    for key in ("code", "name", "country", "weekly_minutes", "created_at", "updated_at", "row_version"):
        out[key] = _jsonable(row[key])
    return out


def _calendar(conn: Connection, calendar_id: uuid.UUID) -> Mapping[Any, Any]:
    row = conn.execute(select(t.work_calendar).where(t.work_calendar.c.id == calendar_id)).mappings().first()
    if row is None:
        raise CalendarNotFound(str(calendar_id))
    return row


def _weekly(value: Any) -> list[int]:
    ok = isinstance(value, list) and len(value) == 7 and all(isinstance(m, int) and not isinstance(m, bool) and 0 <= m <= 1440 for m in value)
    if not ok:
        raise InvalidInput("weekly_minutes must be 7 whole numbers of minutes (Monday to Sunday), each 0..1440")
    return list(value)


def create_calendar(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.calendar.create``: ``code``, ``name``, ``weekly_minutes`` (Monday..Sunday), optional ``country`` (ISO 3166-1 alpha-2)."""
    actor = actor or os_actor()
    code = _text("code", params.get("code"), max_len=64)
    name = _text("name", params.get("name"), max_len=200)
    weekly = _weekly(params.get("weekly_minutes"))
    country = params.get("country")
    try:
        with uow(engine, actor) as u:
            if country is not None:
                country = _text("country", country, max_len=2)
                if u.conn.execute(select(t.country.c.code).where(t.country.c.code == country)).first() is None:
                    raise InvalidInput("country must be a known ISO 3166-1 alpha-2 code")
            cid, now = uuid7(), func.now()
            u.conn.execute(
                insert(t.work_calendar).values(
                    id=cid, code=code, name=name, country=country, weekly_minutes=weekly, created_at=now, updated_at=now,
                    created_by=actor.ref, updated_by=actor.ref, row_version=1,
                )
            )  # fmt: skip
            u.audit("calendar.created", "work_calendar", cid, change={"code": code, "weekly_minutes": weekly}, command_id="backlot.calendar.create")
            return calendar_view(_calendar(u.conn, cid))
    except IntegrityError as exc:
        if "work_calendar_code_key" in str(exc.orig):
            raise InvalidInput("that calendar code is already used") from exc
        raise _guard_db(exc) from exc
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


def get_calendar(engine: Engine, calendar_id: uuid.UUID) -> dict[str, Any]:
    """``backlot.calendar.get``."""
    try:
        with engine.connect() as conn:
            return calendar_view(_calendar(conn, calendar_id))
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


def list_calendars(engine: Engine) -> list[dict[str, Any]]:
    """``backlot.calendar.list``."""
    try:
        with engine.connect() as conn:
            return [calendar_view(r) for r in conn.execute(select(t.work_calendar).order_by(t.work_calendar.c.code)).mappings()]
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


# ---- exceptions: holiday, leave, other_off, extra_work

def _own_resources(conn: Connection, actor: Actor) -> set[uuid.UUID]:
    """The resources of the acting user's own person (the only ones whose leave label is shown, SEC-06)."""
    rows = conn.execute(
        select(t.resource.c.id).join(t.person, t.person.c.id == t.resource.c.person_id).where(t.person.c.os_user_ref == actor.ref)
    )
    return {uuid.UUID(str(r[0])) for r in rows}


def exception_view(row: Mapping[Any, Any], own: set[uuid.UUID]) -> dict[str, Any]:
    out: dict[str, Any] = {"id": str(row["id"])}
    for key in ("calendar_id", "resource_id", "date_from", "date_to", "kind", "minutes_override", "source", "row_version"):
        out[key] = _jsonable(row[key])
    personal = row["resource_id"] is not None and uuid.UUID(str(row["resource_id"])) not in own
    out["label"] = None if personal else row["label"]  # another actor sees "not available", without the words
    return out


def add_exception(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.calendar.exception.add``: one of ``calendar_id`` / ``resource_id``; ``kind`` (holiday, leave, other_off, extra_work);
    ``date_from`` (``date_to`` defaults to it); ``minutes_override`` (the day's minutes: needed by ``extra_work``, else 0 = the whole day off)."""
    actor = actor or os_actor()
    calendar_id, resource_id = params.get("calendar_id"), params.get("resource_id")
    if (calendar_id is None) == (resource_id is None):
        raise CalendarExceptionInvalid("give exactly one of calendar_id and resource_id")
    kind = params.get("kind")
    if kind not in _KINDS:
        raise CalendarExceptionInvalid(f"kind must be one of {', '.join(_KINDS)}")
    if kind == "holiday" and calendar_id is None:
        raise CalendarExceptionInvalid("a holiday belongs to a calendar")
    if kind == "leave" and resource_id is None:
        raise CalendarExceptionInvalid("a leave belongs to a resource")
    d_from = _date("date_from", params.get("date_from"))
    d_to = _date("date_to", params.get("date_to", d_from))
    if d_to < d_from or (d_to - d_from).days > 3660:
        raise CalendarExceptionInvalid("date_to must not be before date_from, and the period is at most 3660 days")
    minutes = params.get("minutes_override")
    if minutes is not None and (isinstance(minutes, bool) or not isinstance(minutes, int) or not 0 <= minutes <= 1440):
        raise CalendarExceptionInvalid("minutes_override must be 0..1440")
    if kind == "extra_work" and minutes is None:
        raise CalendarExceptionInvalid("extra_work needs minutes_override (the capacity of that day)")
    label = None if params.get("label") is None else _text("label", params["label"], max_len=200)
    try:
        with uow(engine, actor) as u:
            if calendar_id is not None:
                _calendar(u.conn, calendar_id)
            elif u.conn.execute(select(t.resource.c.id).where(t.resource.c.id == resource_id)).first() is None:
                raise ResourceNotFound(str(resource_id))
            eid, now = uuid7(), func.now()
            u.conn.execute(
                insert(t.calendar_exception).values(
                    id=eid, calendar_id=calendar_id, resource_id=resource_id, date_from=d_from, date_to=d_to, kind=kind,
                    minutes_override=minutes, label=label, source="manual", created_at=now, updated_at=now,
                    created_by=actor.ref, updated_by=actor.ref, row_version=1,
                )
            )  # fmt: skip
            change: dict[str, Any] = {"kind": kind, "date_from": d_from.isoformat(), "date_to": d_to.isoformat(), "minutes_override": minutes}
            change["target"] = {"calendar_id": str(calendar_id)} if calendar_id is not None else {"resource_id": str(resource_id)}
            if label is not None:
                change["label"] = {"redacted": True}  # SEC-06
            u.audit("calendar.exception_added", "calendar_exception", eid, change=change, command_id="backlot.calendar.exception.add")
            row = u.conn.execute(select(t.calendar_exception).where(t.calendar_exception.c.id == eid)).mappings().one()
            return exception_view(row, _own_resources(u.conn, actor))
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def remove_exception(engine: Engine, exception_id: uuid.UUID, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.calendar.exception.remove``: delete one exception (an exception is a plan input, not a record: the audit keeps the event)."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            row = u.conn.execute(select(t.calendar_exception).where(t.calendar_exception.c.id == exception_id).with_for_update()).mappings().first()
            if row is None:
                raise CalendarExceptionInvalid(f"no such exception: {exception_id}")
            u.conn.execute(delete(t.calendar_exception).where(t.calendar_exception.c.id == exception_id))
            u.audit(
                "calendar.exception_removed", "calendar_exception", exception_id,
                change={"kind": row["kind"], "date_from": row["date_from"].isoformat(), "date_to": row["date_to"].isoformat()},
                command_id="backlot.calendar.exception.remove",
            )  # fmt: skip
            return {"id": str(exception_id), "removed": True}
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def list_exceptions(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> list[dict[str, Any]]:
    """``backlot.calendar.exception.list``: one of ``calendar_id`` / ``resource_id`` (a resource also sees its calendar's exceptions
    when ``with_calendar`` is set), ``date_from`` .. ``date_to`` (at most 366 days)."""
    actor = actor or os_actor()
    calendar_id, resource_id = params.get("calendar_id"), params.get("resource_id")
    if (calendar_id is None) == (resource_id is None):
        raise CalendarExceptionInvalid("give exactly one of calendar_id and resource_id")
    d_from = _date("date_from", params.get("date_from"))
    d_to = _date("date_to", params.get("date_to", d_from + timedelta(days=_RANGE_MAX_DAYS - 1)))
    if d_to < d_from:
        raise InvalidInput("date_to must not be before date_from")
    if (d_to - d_from).days >= _RANGE_MAX_DAYS:
        raise ResourceRangeTooLarge(f"at most {_RANGE_MAX_DAYS} days")
    e = t.calendar_exception
    where = [e.c.date_to >= d_from, e.c.date_from <= d_to]
    if calendar_id is not None:
        where.append(e.c.calendar_id == calendar_id)
    else:
        where.append(e.c.resource_id == resource_id)
    try:
        with engine.connect() as conn:
            own = _own_resources(conn, actor)
            rows = conn.execute(select(e).where(and_(*where)).order_by(e.c.date_from, e.c.id)).mappings()
            return [exception_view(r, own) for r in rows]
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


# ---- the resource's calendar periods (part time, shifts)

def set_period(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.resource.calendar.set``: from ``valid_from`` the resource works by ``calendar_id`` at ``percent`` (default 100).
    The open period before it ends the day before; a period that starts on or after ``valid_from`` makes it invalid (the
    periods form one chain, never overlapping)."""
    actor = actor or os_actor()
    resource_id, calendar_id = params.get("resource_id"), params.get("calendar_id")
    if not isinstance(resource_id, uuid.UUID) or not isinstance(calendar_id, uuid.UUID):
        raise InvalidInput("resource_id and calendar_id must be uuids")
    percent = _int("percent", params.get("percent", 100), low=1)
    if percent > 100:
        raise ResourceCalendarInvalid("percent must be 1..100")
    valid_from = _date("valid_from", params.get("valid_from"))
    p = t.resource_calendar_period
    try:
        with uow(engine, actor) as u:
            if u.conn.execute(select(t.resource.c.id).where(t.resource.c.id == resource_id).with_for_update()).first() is None:
                raise ResourceNotFound(str(resource_id))
            _calendar(u.conn, calendar_id)
            if u.conn.execute(select(p.c.valid_from).where(and_(p.c.resource_id == resource_id, p.c.valid_from >= valid_from))).first() is not None:
                raise ResourceCalendarInvalid("a period already starts on or after that day")
            u.conn.execute(
                update(p).where(and_(p.c.resource_id == resource_id, or_(p.c.valid_until.is_(None), p.c.valid_until >= valid_from)))
                .values(valid_until=valid_from - timedelta(days=1))
            )  # fmt: skip
            u.conn.execute(
                insert(p).values(
                    resource_id=resource_id, valid_from=valid_from, valid_until=None, calendar_id=calendar_id, percent=percent,
                    created_at=func.now(), created_by=actor.ref,
                )
            )  # fmt: skip
            u.audit(
                "resource.calendar_set", "resource", resource_id,
                change={"valid_from": valid_from.isoformat(), "calendar_id": str(calendar_id), "percent": percent},
                command_id="backlot.resource.calendar.set",
            )  # fmt: skip
            return {"resource_id": str(resource_id), "periods": _periods(u.conn, resource_id)}
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def _periods(conn: Connection, resource_id: uuid.UUID) -> list[dict[str, Any]]:
    p = t.resource_calendar_period
    rows = conn.execute(select(p).where(p.c.resource_id == resource_id).order_by(p.c.valid_from)).mappings()
    return [
        {"valid_from": r["valid_from"].isoformat(), "valid_until": _jsonable(r["valid_until"]), "calendar_id": str(r["calendar_id"]), "percent": r["percent"]}
        for r in rows
    ]


def day_capacity(engine: Engine, resource_id: uuid.UUID, day: date) -> int:
    """The minutes the resource can work on ``day`` (the SQL rule, for tests and callers in Python)."""
    try:
        with engine.connect() as conn:
            return int(conn.execute(text("SELECT backlot.resource_day_capacity(:r, :d)"), {"r": resource_id, "d": day}).scalar_one())
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


_YEARS_MAX = 11


def generate_holidays(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.calendar.holidays.generate``: public holidays of a country (``holidays`` package, MIT) as ``holiday`` exceptions of a
    calendar. ``calendar_id``, ``years`` (at most 11), ``country`` (default: the calendar's), ``subdivision`` (optional),
    ``dry_run`` (default true: only the preview). Days the calendar already has as a holiday are left alone (so it can be re-run)."""
    from ..errors import CalendarCountryUnknown, CalendarHolidaysUnavailable

    actor = actor or os_actor()
    calendar_id = params.get("calendar_id")
    if not isinstance(calendar_id, uuid.UUID):
        raise InvalidInput("calendar_id must be a uuid")
    years = params.get("years")
    if not isinstance(years, list) or not 1 <= len(years) <= _YEARS_MAX or not all(isinstance(y, int) and not isinstance(y, bool) and 1900 <= y <= 2100 for y in years):
        raise InvalidInput(f"years must be 1..{_YEARS_MAX} years between 1900 and 2100")
    dry = params.get("dry_run", True)
    if not isinstance(dry, bool):
        raise InvalidInput("dry_run must be true or false")
    subdiv = None if params.get("subdivision") is None else _text("subdivision", params["subdivision"], max_len=16)
    try:
        import holidays as _holidays
    except ImportError as exc:  # the optional package is not installed
        raise CalendarHolidaysUnavailable("the holidays package is not installed") from exc
    try:
        with uow(engine, actor) as u:
            cal = _calendar(u.conn, calendar_id)
            country = params.get("country", cal["country"])
            if not isinstance(country, str) or country.upper() not in _holidays.list_supported_countries():
                raise CalendarCountryUnknown(str(country))
            try:
                found = _holidays.country_holidays(country.upper(), subdiv=subdiv, years=sorted(set(years)))
            except (NotImplementedError, KeyError, ValueError) as exc:
                raise CalendarCountryUnknown(f"{country} {subdiv or ''}".strip()) from exc
            have = {r[0] for r in u.conn.execute(text("SELECT date_from FROM backlot.calendar_exception WHERE calendar_id = :c AND kind = 'holiday' AND date_from = date_to"), {"c": calendar_id})}
            new = [(d, str(n)[:200]) for d, n in sorted(found.items()) if d not in have]
            if not dry:
                now = func.now()
                for d, name in new:
                    u.conn.execute(
                        insert(t.calendar_exception).values(
                            id=uuid7(), calendar_id=calendar_id, resource_id=None, date_from=d, date_to=d, kind="holiday", minutes_override=None,
                            label=name, source="generated", created_at=now, updated_at=now, created_by=actor.ref, updated_by=actor.ref, row_version=1,
                        )
                    )  # fmt: skip
                if new:
                    u.audit("calendar.holidays_generated", "work_calendar", calendar_id, change={"country": country.upper(), "years": sorted(set(years)), "added": len(new)}, command_id="backlot.calendar.holidays.generate")
            return {"dry_run": dry, "country": country.upper(), "added": [{"date": d.isoformat(), "label": n} for d, n in new], "already_present": len(found) - len(new)}
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc
