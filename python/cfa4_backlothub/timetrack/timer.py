"""The stopper (G2-16 section 4.2): one running timer per person, kept in the database so a crash loses nothing."""

from __future__ import annotations

import uuid
from collections.abc import Mapping
from datetime import timedelta
from typing import Any

from sqlalchemy import Connection, Engine, delete, insert, select
from sqlalchemy.exc import DBAPIError, IntegrityError

from ..db import schema as t
from ..db.uow import Actor, Uow, os_actor, uow
from ..errors import InvalidInput, TimeEntryInvalid, TimeTimerNotFound, TimeTimerRunning, TimeTimerStale
from ..production.service import _guard_db, _jsonable, _text
from . import core, entries

_NOTE_MAX = 2000
_STALE_MAX_HOURS = 24 * 14


def _stale_after(p: Mapping[str, Any]) -> timedelta:
    return timedelta(hours=core.bounded("stale_hours", p.get("stale_hours", core.STALE_HOURS), 1, _STALE_MAX_HOURS))


def _view(row: Mapping[Any, Any], now: Any, stale: timedelta) -> dict[str, Any]:
    age = now - row["started_at"]
    out = {k: _jsonable(row[k]) for k in ("person_id", "production_id", "task_id", "category_id", "note", "started_at")}
    out["running_seconds"] = max(int(age.total_seconds()), 0)
    out["stale"] = age > stale
    return out


def _running(conn: Connection, person_id: uuid.UUID, *, lock: bool = False) -> Mapping[Any, Any] | None:
    q = select(t.time_timer).where(t.time_timer.c.person_id == person_id)
    return conn.execute(q.with_for_update() if lock else q).mappings().first()


def get(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any] | None:
    """``backlot.time.timer.get``: the acting person's running timer (``None`` if none runs), with its age and the stale flag."""
    actor = actor or os_actor()
    stale = _stale_after(params)
    with engine.connect() as conn:
        row = _running(conn, core.person_of(conn, actor))
        return None if row is None else _view(row, core.now(conn), stale)


def start(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.time.start``: start the stopper. A running one is refused (``TIME_TIMER_RUNNING``) unless ``switch``, which stops it and
    starts the new one in one transaction."""
    actor = actor or os_actor()
    production_id, category_id, task_id = params.get("production_id"), params.get("category_id"), params.get("task_id")
    if not isinstance(production_id, uuid.UUID) or not isinstance(category_id, uuid.UUID):
        raise InvalidInput("production_id and category_id must be uuids")
    if task_id is not None and not isinstance(task_id, uuid.UUID):
        raise InvalidInput("task_id must be a uuid")
    note = None if params.get("note") is None else _text("note", params["note"], max_len=_NOTE_MAX)
    zone = core.local_zone(params.get("timezone"))
    try:
        with uow(engine, actor) as u:
            conn = u.conn
            entries.check_target(conn, actor, production_id, task_id, category_id)
            person_id = core.person_of(conn, actor)
            stopped: list[dict[str, Any]] = []
            running = _running(conn, person_id, lock=True)
            if running is not None:
                if not params.get("switch"):
                    raise TimeTimerRunning(f"a timer started {running['started_at'].isoformat()} is running")
                stopped = _stop_in(u, person_id, running, None, zone, bool(params.get("confirm_overlap")), "backlot.time.start", _stale_after(params))
            started = core.now(conn)
            conn.execute(
                insert(t.time_timer).values(
                    person_id=person_id, production_id=production_id, task_id=task_id, category_id=category_id, note=note, started_at=started,
                    created_at=started,
                )
            )  # fmt: skip
            row = _running(conn, person_id)
            assert row is not None  # noqa: S101
            return {"timer": _view(row, started, _stale_after(params)), "stopped": stopped}  # the start is no audited fact (section 4.2)
    except IntegrityError as exc:
        if "time_timer_pkey" in str(exc.orig):  # two starts at once: the second one lost the race
            raise TimeTimerRunning("another timer was started at the same moment") from exc
        raise _guard_db(exc) from exc
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


def _stop_in(
    u: Uow, person_id: uuid.UUID, row: Mapping[Any, Any], ended_at: Any, zone: Any, confirm_overlap: bool, command_id: str, stale: timedelta
) -> list[dict[str, Any]]:  # fmt: skip
    conn = u.conn
    now = core.now(conn)
    if ended_at is None:
        if now - row["started_at"] > stale:
            raise TimeTimerStale("a timer this old needs an explicit end (ended_at)")
        end = now
    else:
        end = core.aware("ended_at", ended_at)
        if end > now:
            raise TimeEntryInvalid("the end is in the future")
    if end <= row["started_at"]:  # the clock went back, or a wrong end: the timer stays (nothing is lost)
        raise TimeEntryInvalid("the end is not after the start; correct it by hand or discard the timer")
    made = entries.create_timed(
        u, person_id=person_id, production_id=row["production_id"], task_id=row["task_id"], category_id=row["category_id"], note=row["note"],
        start=row["started_at"], end=end, source="timer", zone=zone, confirm_overlap=confirm_overlap, command_id=command_id,
    )  # fmt: skip
    conn.execute(delete(t.time_timer).where(t.time_timer.c.person_id == person_id))
    return made


def stop(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.time.stop``: turn the timer into entries (cut at local midnights, rounded to the minute). An error leaves the timer
    running. A stale timer needs an explicit ``ended_at``."""
    actor = actor or os_actor()
    zone = core.local_zone(params.get("timezone"))
    try:
        with uow(engine, actor) as u:
            person_id = core.person_of(u.conn, actor)
            row = _running(u.conn, person_id, lock=True)
            if row is None:
                raise TimeTimerNotFound("no timer is running")
            made = _stop_in(u, person_id, row, params.get("ended_at"), zone, bool(params.get("confirm_overlap")), "backlot.time.stop", _stale_after(params))
            return {"entries": made}
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def discard(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.time.timer.discard``: throw the running timer away (the UI asks to confirm); audited, because time is lost."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            person_id = core.person_of(u.conn, actor)
            row = _running(u.conn, person_id, lock=True)
            if row is None:
                raise TimeTimerNotFound("no timer is running")
            u.conn.execute(delete(t.time_timer).where(t.time_timer.c.person_id == person_id))
            u.audit("time_timer.discarded", "time_timer", person_id, production_id=row["production_id"], task_id=row["task_id"],
                    change={"started_at": _jsonable(row["started_at"])}, command_id="backlot.time.timer.discard")  # fmt: skip
            return {"discarded": True}
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc
