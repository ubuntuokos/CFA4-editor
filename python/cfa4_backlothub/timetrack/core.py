"""Shared rules of the TimeTracker (G2-16 sections 3, 4, 7): rounding, local days, midnight splits, the person and the access rule."""

from __future__ import annotations

import os
import uuid
from datetime import UTC, date, datetime, time, timedelta, tzinfo
from decimal import ROUND_HALF_UP, Decimal
from pathlib import Path
from typing import Any
from zoneinfo import ZoneInfo, ZoneInfoNotFoundError

from sqlalchemy import Connection, and_, func, select, text

from ..db import schema as t
from ..db.uow import Actor
from ..errors import InvalidInput, PersonNotFound
from ..workflow.subjects import status_id_of

STATUS_LIST = "timesheet_default"
DAY_MAX_MINUTES = 1440
STALE_HOURS = 16
APPROVER_ROLES = ("owner", "producer")
_MAX_ABS_YEARS = 100


def local_zone(name: str | None = None) -> tzinfo:
    """The zone of the local day: ``name`` (IANA), else ``CFA4_TIMEZONE`` / ``TZ``, else the system zone, else UTC."""
    for candidate in (name, os.environ.get("CFA4_TIMEZONE"), os.environ.get("TZ")):
        if candidate:
            try:
                return ZoneInfo(candidate)
            except (ZoneInfoNotFoundError, ValueError, OSError):
                if candidate == name:
                    raise InvalidInput(f"unknown time zone {name!r}") from None
    try:
        link = Path("/etc/localtime").resolve()
        parts = link.parts
        if "zoneinfo" in parts:
            return ZoneInfo("/".join(parts[parts.index("zoneinfo") + 1 :]))
    except (OSError, ZoneInfoNotFoundError, ValueError):
        pass
    return UTC


def minutes_of(start: datetime, end: datetime) -> int:
    """Whole minutes between two instants, rounded half up (the database CHECK rounds the same way, on exact numerics)."""
    delta = end - start
    seconds = Decimal(delta.days * 86400 + delta.seconds) + Decimal(delta.microseconds) / Decimal(1_000_000)
    return int((seconds / Decimal(60)).quantize(Decimal(1), rounding=ROUND_HALF_UP))


def aware(name: str, value: Any) -> datetime:
    """A timestamp with an offset (ISO 8601) or a datetime; a naive one is refused (the day would be a guess)."""
    if isinstance(value, str):
        try:
            value = datetime.fromisoformat(value)
        except ValueError:
            raise InvalidInput(f"{name} must be an ISO 8601 timestamp") from None
    if not isinstance(value, datetime) or value.tzinfo is None or value.utcoffset() is None:
        raise InvalidInput(f"{name} must be a timestamp with a time zone offset")
    return value.astimezone(UTC)


def as_date(name: str, value: Any) -> date:
    if isinstance(value, datetime):
        raise InvalidInput(f"{name} must be a date")
    if isinstance(value, date):
        return value
    if isinstance(value, str):
        try:
            return date.fromisoformat(value)
        except ValueError:
            pass
    raise InvalidInput(f"{name} must be a date (YYYY-MM-DD)")


def bounded(name: str, value: Any, low: int, high: int) -> int:
    """An integer in ``low..high`` (a bool is not a number)."""
    if isinstance(value, bool) or not isinstance(value, int) or not low <= value <= high:
        raise InvalidInput(f"{name} must be an integer from {low} to {high}")
    return value


def week_start(day: date) -> date:
    return day - timedelta(days=day.weekday())


def split_at_midnight(start: datetime, end: datetime, zone: tzinfo) -> list[tuple[datetime, datetime, date]]:
    """Cut ``[start, end)`` at every local midnight: ``(start, end, local date)`` per piece (G2-16 section 4.1).

    The pieces are in UTC; the day is the local day of the piece's start, so a daylight-saving day (23 or 25 hours) cuts right.
    """
    pieces: list[tuple[datetime, datetime, date]] = []
    cursor = start
    guard = 0
    while cursor < end:
        guard += 1
        if guard > 400:  # a timer is never that old (hostile input is bounded, R2.4)
            raise InvalidInput("the interval spans too many days")
        day = cursor.astimezone(zone).date()
        midnight = datetime.combine(day + timedelta(days=1), time.min, tzinfo=zone).astimezone(UTC)
        stop = min(end, midnight)
        if stop <= cursor:  # a zone with no midnight that day: step to the next instant
            stop = min(end, cursor + timedelta(hours=1))
        pieces.append((cursor, stop, day))
        cursor = stop
    return pieces


def now(conn: Connection) -> datetime:
    """The database clock (one clock for every writer; the tests move it with ``SET``-free arithmetic instead)."""
    value = conn.execute(select(func.clock_timestamp())).scalar_one()
    return value.astimezone(UTC) if isinstance(value, datetime) and value.tzinfo is not None else datetime.now(UTC)


def person_of(conn: Connection, actor: Actor) -> uuid.UUID:
    """The person bound to the acting operating-system user (M1: the local user)."""
    row = conn.execute(
        select(t.person.c.id).where(and_(t.person.c.os_user_ref == actor.ref, t.person.c.retired_at.is_(None)))
    ).first()
    if row is None:
        raise PersonNotFound(f"no person is bound to {actor.ref}")
    return uuid.UUID(str(row[0]))


def role_in(conn: Connection, production_id: uuid.UUID, actor: Actor) -> str | None:
    row = conn.execute(
        select(t.production_member.c.role).where(
            and_(
                t.production_member.c.production_id == production_id,
                t.production_member.c.actor_kind == actor.kind,
                t.production_member.c.actor_ref == actor.ref,
            )
        )
    ).first()
    return None if row is None else str(row[0])


def can_see_detail(conn: Connection, actor: Actor, production_id: uuid.UUID, person_id: uuid.UUID) -> bool:
    """Who sees the detailed entries of a person (G2-16 section 7): the person and the owner / producer of the production."""
    role = role_in(conn, production_id, actor)
    if role in APPROVER_ROLES:
        return True
    mine = conn.execute(select(t.person.c.id).where(t.person.c.os_user_ref == actor.ref)).first()
    return mine is not None and uuid.UUID(str(mine[0])) == person_id


def ensure_timesheet(conn: Connection, actor: Actor, production_id: uuid.UUID, person_id: uuid.UUID, day: date) -> uuid.UUID:
    """The timesheet of (production, person, ISO week of ``day``); created in the first state of the flow if it is missing."""
    from cfa4_audit import uuid7

    monday = week_start(day)
    found = conn.execute(
        select(t.timesheet.c.id).where(
            and_(t.timesheet.c.production_id == production_id, t.timesheet.c.person_id == person_id, t.timesheet.c.week_start == monday)
        )
    ).first()
    if found is not None:
        return uuid.UUID(str(found[0]))
    list_id = conn.execute(select(t.status_list.c.id).where(t.status_list.c.code == STATUS_LIST)).scalar_one()
    sid = uuid7()
    conn.execute(
        text(
            "INSERT INTO backlot.timesheet (id, production_id, person_id, week_start, status_id, created_by, updated_by) "
            "VALUES (:id, :p, :pe, :w, :s, :a, :a) ON CONFLICT (production_id, person_id, week_start) DO NOTHING"
        ),
        {"id": sid, "p": production_id, "pe": person_id, "w": monday, "s": status_id_of(conn, list_id, "open"), "a": actor.ref},
    )
    return uuid.UUID(
        str(
            conn.execute(
                select(t.timesheet.c.id).where(
                    and_(t.timesheet.c.production_id == production_id, t.timesheet.c.person_id == person_id, t.timesheet.c.week_start == monday)
                )
            ).scalar_one()
        )
    )


def lock_day(conn: Connection, person_id: uuid.UUID, day: date) -> None:
    """The transaction-scoped advisory lock of (person, day): two writers cannot both pass the 24-hour limit (G2-16 section 4.1)."""
    conn.execute(text("SELECT pg_advisory_xact_lock(hashtextextended(:k, 0))"), {"k": f"backlot.time:{person_id}:{day.isoformat()}"})


def day_total(conn: Connection, person_id: uuid.UUID, day: date) -> int:
    """The net minutes of a person on a day, over every production."""
    return int(
        conn.execute(
            select(func.coalesce(func.sum(t.time_entry.c.minutes), 0)).where(
                and_(t.time_entry.c.person_id == person_id, t.time_entry.c.work_date == day, t.time_entry.c.retired_at.is_(None))
            )
        ).scalar_one()
    )


def check_day_limit(conn: Connection, person_id: uuid.UUID, day: date, add: int) -> None:
    from ..errors import TimeEntryInvalid

    lock_day(conn, person_id, day)
    total = day_total(conn, person_id, day) + add
    if total > DAY_MAX_MINUTES:
        raise TimeEntryInvalid(f"{day.isoformat()}: {total} minutes would pass the {DAY_MAX_MINUTES}-minute day limit")
    if total < 0:
        raise TimeEntryInvalid(f"{day.isoformat()}: the net time of the day cannot be negative")
