"""Time entries (G2-16 section 4.1): manual entries, the entries a stopper becomes, edits on an open timesheet, corrections."""

from __future__ import annotations

import uuid
from collections.abc import Mapping
from datetime import date, datetime, tzinfo
from typing import Any

from sqlalchemy import Connection, Engine, and_, func, insert, select, update
from sqlalchemy.exc import DBAPIError, IntegrityError

from cfa4_audit import uuid7

from ..db import schema as t
from ..db.uow import Actor, Uow, os_actor, uow
from ..errors import (
    ConflictStaleVersion,
    InvalidInput,
    PermissionDenied,
    TaskNotFound,
    TimeCategoryNotFound,
    TimeCorrectionInvalid,
    TimeEntryInvalid,
    TimeEntryNotFound,
    TimeEntryOverlap,
    TimeEntryTooShort,
    TimeTaskRetired,
)
from ..production.service import _guard_db, _int, _jsonable, _require_member, _text
from . import categories, core, filters

_NOTE_MAX = 2000
_PAGE_MAX = 500
_UPDATABLE = {"note", "category_id", "task_id", "work_date", "minutes", "started_at", "ended_at"}
_OPTIONS = {"timezone", "confirm_overlap"}


def view(row: Mapping[Any, Any], *, with_note: bool = True) -> dict[str, Any]:
    out: dict[str, Any] = {"id": str(row["id"])}
    for key in ("production_id", "timesheet_id", "person_id", "task_id", "category_id", "kind", "source", "work_date", "started_at", "ended_at",
                "minutes", "corrects_entry_id", "split_group_id", "retired_at", "created_at", "updated_at", "row_version"):  # fmt: skip
        out[key] = _jsonable(row[key])
    out["note"] = row["note"] if with_note else None
    return out


def _row(conn: Connection, entry_id: uuid.UUID, *, lock: bool = False) -> Mapping[Any, Any]:
    q = select(t.time_entry).where(t.time_entry.c.id == entry_id)
    row = conn.execute(q.with_for_update() if lock else q).mappings().first()
    if row is None:
        raise TimeEntryNotFound(str(entry_id))
    return row


def _uuid_param(p: Mapping[str, Any], name: str, *, required: bool = False) -> uuid.UUID | None:
    value = p.get(name)
    if value is None:
        if required:
            raise InvalidInput(f"{name} is required")
        return None
    if not isinstance(value, uuid.UUID):
        raise InvalidInput(f"{name} must be a uuid")
    return value


def check_target(conn: Connection, actor: Actor, production_id: uuid.UUID, task_id: uuid.UUID | None, category_id: uuid.UUID) -> None:
    """The actor is a member, the category is usable here and the task (if any) is in the production and not retired."""
    _require_member(conn, production_id, actor, None)
    category = categories.get_row(conn, category_id, production_id)
    if category["retired_at"] is not None:
        raise TimeCategoryNotFound(str(category_id))
    if task_id is None:
        if category["requires_task"]:
            raise TimeEntryInvalid(f"the category {category['code']!r} needs a task")
        return
    task = conn.execute(select(t.task.c.production_id, t.task.c.retired_at).where(t.task.c.id == task_id)).first()
    if task is None:
        raise TaskNotFound(str(task_id))
    if task[0] != production_id:
        raise TimeEntryInvalid("the task is in another production")
    if task[1] is not None:
        raise TimeTaskRetired(str(task_id))


def resolve_person(conn: Connection, actor: Actor, production_id: uuid.UUID, person_id: uuid.UUID | None) -> uuid.UUID:
    """The person the time is for: the actor's own, or another person's if the actor is the owner / producer of the production."""
    own = core.person_of(conn, actor)
    if person_id is None or person_id == own:
        return own
    if core.role_in(conn, production_id, actor) not in core.APPROVER_ROLES:
        raise PermissionDenied("only an owner or producer enters time for another person")
    found = conn.execute(select(t.person.c.id).where(and_(t.person.c.id == person_id, t.person.c.retired_at.is_(None)))).first()
    if found is None:
        from ..errors import PersonNotFound

        raise PersonNotFound(str(person_id))
    return person_id


def _overlaps(conn: Connection, person_id: uuid.UUID, start: datetime, end: datetime, exclude: uuid.UUID | None = None) -> list[str]:
    cond = [
        t.time_entry.c.person_id == person_id, t.time_entry.c.kind == "work", t.time_entry.c.retired_at.is_(None),
        t.time_entry.c.started_at.is_not(None), t.time_entry.c.started_at < end, t.time_entry.c.ended_at > start,
    ]  # fmt: skip
    if exclude is not None:
        cond.append(t.time_entry.c.id != exclude)
    return [str(x) for x in conn.execute(select(t.time_entry.c.id).where(and_(*cond)).limit(5)).scalars()]


def create_timed(
    u: Uow, *, person_id: uuid.UUID, production_id: uuid.UUID, task_id: uuid.UUID | None, category_id: uuid.UUID, note: str | None,
    start: datetime, end: datetime, source: str, zone: tzinfo, confirm_overlap: bool, command_id: str,
) -> list[dict[str, Any]]:  # fmt: skip
    """The entries of ``[start, end)``: cut at the local midnights, rounded to minutes, at least one minute in all
    (``TIME_ENTRY_TOO_SHORT``), each day inside the 24-hour limit; an overlap with another timed entry is a warning
    (``TIME_ENTRY_OVERLAP``) unless ``confirm_overlap``."""
    if end <= start:
        raise TimeEntryInvalid("the end is not after the start")
    pieces = [(a, b, day, core.minutes_of(a, b)) for a, b, day in core.split_at_midnight(start, end, zone)]
    pieces = [p for p in pieces if p[3] >= 1]
    if not pieces:
        raise TimeEntryTooShort("less than half a minute")
    if any(p[3] > core.DAY_MAX_MINUTES for p in pieces):
        raise TimeEntryInvalid("a single entry is at most 1440 minutes")
    conn = u.conn
    if not confirm_overlap:
        clash = _overlaps(conn, person_id, start, end)
        if clash:
            raise TimeEntryOverlap(f"overlaps {', '.join(clash)}")
    group = uuid7() if len(pieces) > 1 else None
    made: list[dict[str, Any]] = []
    for a, b, day, minutes in pieces:
        core.check_day_limit(conn, person_id, day, minutes)
        sheet = core.ensure_timesheet(conn, u.actor, production_id, person_id, day)
        made.append(_insert(u, sheet, person_id, production_id, task_id, category_id, "work", source, day, a, b, minutes, note, None, group, command_id))
    return made


def _insert(
    u: Uow, sheet: uuid.UUID, person_id: uuid.UUID, production_id: uuid.UUID, task_id: uuid.UUID | None, category_id: uuid.UUID, kind: str,
    source: str, day: date, start: datetime | None, end: datetime | None, minutes: int, note: str | None, corrects: uuid.UUID | None,
    group: uuid.UUID | None, command_id: str,
) -> dict[str, Any]:  # fmt: skip
    eid, stamp = uuid7(), func.now()
    u.conn.execute(
        insert(t.time_entry).values(
            id=eid, production_id=production_id, timesheet_id=sheet, person_id=person_id, task_id=task_id, category_id=category_id, kind=kind,
            source=source, work_date=day, started_at=start, ended_at=end, minutes=minutes, note=note, corrects_entry_id=corrects,
            split_group_id=group, created_at=stamp, updated_at=stamp, created_by=u.actor.ref, updated_by=u.actor.ref, row_version=1,
        )
    )  # fmt: skip
    change: dict[str, Any] = {
        "kind": kind, "source": source, "minutes": minutes, "work_date": day.isoformat(), "task_id": None if task_id is None else str(task_id),
        "category_id": str(category_id), "person_id": str(person_id),
    }  # fmt: skip
    if note is not None:
        change["note"] = {"redacted": True}  # a free text may name a person (G2-16 section 7)
    u.audit("time_entry.created" if kind == "work" else "time_entry.corrected", "time_entry", eid, production_id=production_id, task_id=task_id,
            change=change, command_id=command_id)  # fmt: skip
    return view(_row(u.conn, eid))


def add(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> list[dict[str, Any]]:
    """``backlot.time.entry.add``: a manual entry: ``started_at`` + ``ended_at`` (the minutes come from them) or ``work_date`` + ``minutes``."""
    actor = actor or os_actor()
    production_id = _uuid_param(params, "production_id", required=True)
    category_id = _uuid_param(params, "category_id", required=True)
    task_id, person_param = _uuid_param(params, "task_id"), _uuid_param(params, "person_id")
    assert production_id is not None and category_id is not None  # noqa: S101 - narrowed above for the type checker
    note = None if params.get("note") is None else _text("note", params["note"], max_len=_NOTE_MAX)
    timed = params.get("started_at") is not None or params.get("ended_at") is not None
    if timed and (params.get("started_at") is None or params.get("ended_at") is None):
        raise InvalidInput("started_at and ended_at come together")
    if timed and (params.get("minutes") is not None or params.get("work_date") is not None):
        raise InvalidInput("give started_at and ended_at, or work_date and minutes, not both")
    zone = core.local_zone(params.get("timezone"))
    try:
        with uow(engine, actor) as u:
            conn = u.conn
            check_target(conn, actor, production_id, task_id, category_id)
            person_id = resolve_person(conn, actor, production_id, person_param)
            if timed:
                return create_timed(
                    u, person_id=person_id, production_id=production_id, task_id=task_id, category_id=category_id, note=note,
                    start=core.aware("started_at", params["started_at"]), end=core.aware("ended_at", params["ended_at"]), source="manual",
                    zone=zone, confirm_overlap=bool(params.get("confirm_overlap")), command_id="backlot.time.entry.add",
                )  # fmt: skip
            day = core.as_date("work_date", params.get("work_date"))
            minutes = core.bounded("minutes", params.get("minutes"), 1, core.DAY_MAX_MINUTES)
            core.check_day_limit(conn, person_id, day, minutes)
            sheet = core.ensure_timesheet(conn, actor, production_id, person_id, day)
            return [_insert(u, sheet, person_id, production_id, task_id, category_id, "work", "manual", day, None, None, minutes, note, None, None, "backlot.time.entry.add")]
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def _may_edit(conn: Connection, actor: Actor, row: Mapping[Any, Any]) -> None:
    if not core.can_see_detail(conn, actor, row["production_id"], row["person_id"]):
        raise PermissionDenied("not your time entry")


def update_entry(engine: Engine, entry_id: uuid.UUID, row_version: int, changes: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.time.entry.update``: edit a work entry of an open (or returned) timesheet; the timesheet follows a moved ``work_date``."""
    actor = actor or os_actor()
    _int("row_version", row_version, low=1)
    bad = sorted(set(changes) - _UPDATABLE - _OPTIONS)
    if bad or not set(changes) & _UPDATABLE:
        raise InvalidInput(f"cannot change: {', '.join(bad)}" if bad else "nothing to change")
    zone = core.local_zone(changes.get("timezone"))
    try:
        with uow(engine, actor) as u:
            conn = u.conn
            row = _row(conn, entry_id, lock=True)
            if row["kind"] != "work":
                raise TimeCorrectionInvalid("a correction never changes")
            if row["retired_at"] is not None:
                raise TimeEntryNotFound(str(entry_id))
            _may_edit(conn, actor, row)
            if row["row_version"] != row_version:
                raise ConflictStaleVersion(f"current version is {row['row_version']}")
            new: dict[str, Any] = {}
            if "note" in changes:
                new["note"] = None if changes["note"] is None else _text("note", changes["note"], max_len=_NOTE_MAX)
            category_id = _uuid_param(changes, "category_id") or row["category_id"]
            task_id = _uuid_param(changes, "task_id") if "task_id" in changes else row["task_id"]
            if "category_id" in changes or "task_id" in changes:
                check_target(conn, actor, row["production_id"], task_id, category_id)
                new["category_id"], new["task_id"] = category_id, task_id
            day = row["work_date"]
            timed = row["started_at"] is not None
            if timed and "minutes" in changes:
                raise InvalidInput("a timed entry takes started_at and ended_at, not minutes")
            if not timed and ("started_at" in changes or "ended_at" in changes):
                raise InvalidInput("an entry without start and end takes minutes")
            start, end = row["started_at"], row["ended_at"]
            if "started_at" in changes or "ended_at" in changes:
                start = core.aware("started_at", changes.get("started_at", start))
                end = core.aware("ended_at", changes.get("ended_at", end))
                if end <= start:
                    raise TimeEntryInvalid("the end is not after the start")
                if len(core.split_at_midnight(start, end, zone)) > 1:
                    raise TimeEntryInvalid("an entry cannot pass a local midnight: add two entries")
                new["started_at"], new["ended_at"] = start, end
                new["minutes"] = core.minutes_of(start, end)
                day = start.astimezone(zone).date()
                if not confirm_free(conn, row, start, end, changes):
                    raise TimeEntryOverlap("overlaps another entry")
            if "work_date" in changes:
                if timed:
                    raise InvalidInput("a timed entry's day follows its start")
                day = core.as_date("work_date", changes["work_date"])
            if "minutes" in changes:
                new["minutes"] = core.bounded("minutes", changes["minutes"], 1, core.DAY_MAX_MINUTES)
            minutes = new.get("minutes", row["minutes"])
            if day != row["work_date"] or minutes != row["minutes"]:
                for d in sorted({row["work_date"], day}):
                    core.lock_day(conn, row["person_id"], d)
                base = core.day_total(conn, row["person_id"], day) - (row["minutes"] if day == row["work_date"] else 0)
                if base + minutes > core.DAY_MAX_MINUTES:
                    raise TimeEntryInvalid(f"{day.isoformat()}: pass the {core.DAY_MAX_MINUTES}-minute day limit")
            if day != row["work_date"]:
                new["work_date"] = day
                new["timesheet_id"] = core.ensure_timesheet(conn, actor, row["production_id"], row["person_id"], day)
            if not new:
                raise InvalidInput("nothing to change")
            conn.execute(
                update(t.time_entry).where(t.time_entry.c.id == entry_id)
                .values(**new, updated_at=func.now(), updated_by=actor.ref, row_version=row_version + 1)
            )  # fmt: skip
            change = {k: ({"redacted": True} if k == "note" else {"old": _jsonable(row[k]), "new": _jsonable(v)}) for k, v in new.items() if v != row[k]}
            if change:
                u.audit("time_entry.updated", "time_entry", entry_id, production_id=row["production_id"], task_id=row["task_id"], change=change,
                        command_id="backlot.time.entry.update")  # fmt: skip
            return view(_row(conn, entry_id))
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def confirm_free(conn: Connection, row: Mapping[Any, Any], start: datetime, end: datetime, changes: Mapping[str, Any]) -> bool:
    """True if the new span clashes with nothing, or the caller confirmed the overlap."""
    return bool(changes.get("confirm_overlap")) or not _overlaps(conn, row["person_id"], start, end, row["id"])


def delete_entry(engine: Engine, entry_id: uuid.UUID, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.time.entry.delete``: retire a work entry of an open (or returned) timesheet; it drops out of every sum."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            row = _row(u.conn, entry_id, lock=True)
            if row["kind"] != "work":
                raise TimeCorrectionInvalid("a correction is never deleted")
            _may_edit(u.conn, actor, row)
            if row["retired_at"] is None:
                u.conn.execute(
                    update(t.time_entry).where(t.time_entry.c.id == entry_id)
                    .values(retired_at=func.now(), updated_at=func.now(), updated_by=actor.ref, row_version=row["row_version"] + 1)
                )  # fmt: skip
                u.audit("time_entry.deleted", "time_entry", entry_id, production_id=row["production_id"], task_id=row["task_id"],
                        change={"minutes": row["minutes"], "work_date": _jsonable(row["work_date"])}, command_id="backlot.time.entry.delete")  # fmt: skip
            return view(_row(u.conn, entry_id))
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def correct(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.time.entry.correct``: a signed correction of a work entry of an approved timesheet; a reason (``note``) is required."""
    actor = actor or os_actor()
    entry_id = _uuid_param(params, "entry_id", required=True)
    assert entry_id is not None  # noqa: S101
    minutes = core.bounded("minutes", params.get("minutes"), -core.DAY_MAX_MINUTES, core.DAY_MAX_MINUTES)
    if minutes == 0:
        raise TimeCorrectionInvalid("a correction is not zero")
    reason = _text("note", params.get("note"), max_len=_NOTE_MAX).strip()
    if not reason:
        raise TimeCorrectionInvalid("a correction needs a reason")
    try:
        with uow(engine, actor) as u:
            conn = u.conn
            orig = _row(conn, entry_id, lock=True)
            if orig["kind"] != "work" or orig["retired_at"] is not None:
                raise TimeCorrectionInvalid("only a work entry is corrected")
            _may_edit(conn, actor, orig)
            status = conn.execute(
                select(t.status.c.code).join(t.timesheet, t.timesheet.c.status_id == t.status.c.id).where(t.timesheet.c.id == orig["timesheet_id"])
            ).scalar_one()
            if status != "approved":
                raise TimeCorrectionInvalid("only an approved timesheet is corrected; edit the entry instead")
            day = orig["work_date"] if params.get("work_date") is None else core.as_date("work_date", params["work_date"])
            net = int(
                conn.execute(
                    select(func.coalesce(func.sum(t.time_entry.c.minutes), 0)).where(
                        and_(t.time_entry.c.corrects_entry_id == entry_id, t.time_entry.c.retired_at.is_(None))
                    )
                ).scalar_one()
            )
            if orig["minutes"] + net + minutes < 0:
                raise TimeCorrectionInvalid("the net time of the entry cannot go below zero")
            core.check_day_limit(conn, orig["person_id"], day, minutes)
            return _insert(u, orig["timesheet_id"], orig["person_id"], orig["production_id"], orig["task_id"], orig["category_id"], "correction",
                           "manual", day, None, None, minutes, reason, entry_id, None, "backlot.time.entry.correct")  # fmt: skip
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def get(engine: Engine, entry_id: uuid.UUID, actor: Actor | None = None) -> dict[str, Any]:
    actor = actor or os_actor()
    with engine.connect() as conn:
        row = _row(conn, entry_id)
        if not core.can_see_detail(conn, actor, row["production_id"], row["person_id"]):
            raise PermissionDenied("the detail of this entry is for its person and the approvers")
        return view(row)


def list_entries(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.time.entry.list``: the entries the actor may see in detail (their own, and every one for an owner / producer)."""
    actor = actor or os_actor()
    limit = core.bounded("limit", params.get("limit", 100), 1, _PAGE_MAX)
    offset = _int("offset", params.get("offset", 0), low=0)
    cond = filters.conditions(params, include_retired=bool(params.get("include_retired")))
    with engine.connect() as conn:
        rows = conn.execute(
            select(t.time_entry).select_from(filters.FROM).where(and_(*cond) if cond else and_(True))
            .order_by(t.time_entry.c.work_date, t.time_entry.c.started_at.nulls_last(), t.time_entry.c.id).limit(limit + 1).offset(offset)
        ).mappings().all()  # fmt: skip
        seen: dict[tuple[uuid.UUID, uuid.UUID], bool] = {}
        out: list[dict[str, Any]] = []
        for r in rows[:limit]:
            key = (r["production_id"], r["person_id"])
            if key not in seen:
                seen[key] = core.can_see_detail(conn, actor, *key)
            if seen[key]:
                out.append(view(r))
    return {"entries": out, "has_more": len(rows) > limit}
