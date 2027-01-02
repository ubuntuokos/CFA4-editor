"""Calendar events (G2-17 section 4): the event in local time and zone, its recurrence, overrides, participants and links.

An event is light data nobody else refers to, so a recurring series is expanded when a range is asked for (``timecalc``); one
occurrence changes through an override row, ``following`` splits the series in two in one transaction, and a retired event only
leaves the view (the audit keeps it). Nothing is deleted. A write answers with the conflicts the event now has (never a refusal).

SPDX-License-Identifier: GPL-3.0-or-later
"""

from __future__ import annotations

import uuid
from collections.abc import Mapping
from datetime import date, datetime, time, timedelta
from typing import Any

from sqlalchemy import Connection, Engine, delete, func, insert, select, text, update
from sqlalchemy.exc import DBAPIError, IntegrityError

from cfa4_audit import uuid7

from ..db import schema as t
from ..db.uow import Actor, os_actor, uow
from ..errors import (
    CalendarEventInvalid,
    CalendarEventNotFound,
    CalendarLinkKindUnknown,
    CalendarOccurrenceNotFound,
    ConflictStaleVersion,
    InvalidInput,
    PersonNotFound,
)
from ..production.service import _guard_db, _int, _jsonable, _require_member
from ..task import comment as task_comment
from . import conflicts
from . import timecalc as tc

_TITLE_MAX, _DESCRIPTION_MAX, _LOCATION_MAX = 300, 20_000, 500
_PEOPLE_MAX = 200
_PAGE_MAX = 500
_CONFLICT_DAYS = 120  # the window of the conflicts an event write reports
_FIELDS = ("title", "description", "location_text", "tz", "all_day", "start_local", "end_local", "busy", "rrule")
_SCOPES = ("all", "occurrence", "following")


class _Preview(Exception):  # noqa: N818 - not an error: it carries the would-be result out of the transaction, which is then rolled back
    def __init__(self, result: dict[str, Any]) -> None:
        super().__init__("preview")
        self.result = result


def _done(result: dict[str, Any], preview: bool) -> dict[str, Any]:
    """A preview stops here: the transaction is rolled back and the answer (with its conflicts) is all that remains of the change."""
    if preview:
        raise _Preview({**result, "preview": True})
    return result


def _uuid(name: str, value: Any) -> uuid.UUID:
    if isinstance(value, uuid.UUID):
        return value
    try:
        return uuid.UUID(str(value))
    except ValueError:
        raise InvalidInput(f"{name} must be a uuid") from None


def _row(conn: Connection, event_id: uuid.UUID, *, lock: bool = False) -> dict[str, Any]:
    q = select(t.calendar_event).where(t.calendar_event.c.id == event_id)
    if lock:
        q = q.with_for_update()
    row = conn.execute(q).mappings().first()
    if row is None:
        raise CalendarEventNotFound(str(event_id))
    return dict(row)


def view(conn: Connection, row: Mapping[str, Any], *, detail: bool = True) -> dict[str, Any]:
    out: dict[str, Any] = {"id": str(row["id"]), "production_id": str(row["production_id"])}
    for key in (*_FIELDS, "series_split_from_id", "external_uid", "first_start_utc", "last_end_utc", "retired_at", "created_at", "updated_at", "row_version"):
        out[key] = _jsonable(row[key])
    if detail:
        out["participants"] = [str(r[0]) for r in conn.execute(select(t.calendar_event_participant.c.person_id).where(t.calendar_event_participant.c.event_id == row["id"]).order_by(t.calendar_event_participant.c.person_id))]
        out["links"] = [{"subject_kind": r[0], "subject_id": str(r[1])} for r in conn.execute(select(t.calendar_event_link.c.subject_kind, t.calendar_event_link.c.subject_id).where(t.calendar_event_link.c.event_id == row["id"]).order_by(t.calendar_event_link.c.subject_kind, t.calendar_event_link.c.subject_id))]
        out["overrides"] = [
            {"occurrence_local": r["occurrence_local"].isoformat(), "kind": r["kind"], "title": r["title"], "location_text": r["location_text"],
             "start_local": _jsonable(r["start_local"]), "end_local": _jsonable(r["end_local"])}
            for r in conn.execute(select(t.calendar_event_override).where(t.calendar_event_override.c.event_id == row["id"]).order_by(t.calendar_event_override.c.occurrence_local)).mappings()
        ]  # fmt: skip
    return out


def _text_or_none(name: str, value: Any, limit: int) -> str | None:
    if value is None:
        return None
    if not isinstance(value, str) or len(value) > limit:
        raise CalendarEventInvalid(f"{name} must be a text of at most {limit} characters")
    return value


def _fields(params: Mapping[str, Any], base: Mapping[str, Any] | None) -> dict[str, Any]:
    """The normalised field values of a create (``base`` None) or the merge of a change over ``base``."""
    merged: dict[str, Any] = dict(base) if base is not None else {"description": None, "location_text": None, "busy": True, "rrule": None, "all_day": False}
    for key in _FIELDS:
        if key in params:
            merged[key] = params[key]
    if not isinstance(merged.get("title"), str) or not merged["title"].strip() or len(merged["title"]) > _TITLE_MAX:
        raise CalendarEventInvalid(f"title must be a text of 1..{_TITLE_MAX} characters")
    merged["description"] = _text_or_none("description", merged.get("description"), _DESCRIPTION_MAX)
    merged["location_text"] = _text_or_none("location_text", merged.get("location_text"), _LOCATION_MAX)
    for flag in ("all_day", "busy"):
        if not isinstance(merged.get(flag), bool):
            raise CalendarEventInvalid(f"{flag} must be true or false")
    zone = merged.get("tz")
    tc.zone(zone)
    all_day = merged["all_day"]
    start = tc.parse_local("start_local", merged.get("start_local"), all_day=all_day)
    if merged.get("end_local") is None:
        if not all_day:
            raise CalendarEventInvalid("end_local is required")
        end = start + timedelta(days=1)
    else:
        end = tc.parse_local("end_local", merged["end_local"], all_day=all_day)
    if all_day:
        start, end = datetime.combine(start.date(), time.min), datetime.combine(end.date(), time.min)
    if end <= start:
        raise CalendarEventInvalid("end_local must be after start_local")
    if (end - start) > timedelta(days=366):
        raise CalendarEventInvalid("an event is at most 366 days long")
    merged["start_local"], merged["end_local"] = start, end
    rule = merged.get("rrule")
    if rule is not None:
        tc.parse_rule(rule, start)
    merged["rrule"] = None if rule is None else str(rule).strip()
    return merged


def _window(start: datetime, rule: str | None) -> tuple[date, date]:
    first = start.date() if rule is None else max(start.date(), date.today())
    return first, first + timedelta(days=_CONFLICT_DAYS)


def _with_conflicts(conn: Connection, actor: Actor, out: dict[str, Any], row: Mapping[str, Any]) -> dict[str, Any]:
    d_from, d_to = _window(row["start_local"], row["rrule"])
    out["conflicts"] = conflicts.compute(conn, actor, row["production_id"], d_from, d_to, event_ids=[row["id"]])["conflicts"]
    return out


def _people(conn: Connection, ids: Any) -> list[uuid.UUID]:
    if ids is None:
        return []
    if not isinstance(ids, list) or len(ids) > _PEOPLE_MAX:
        raise CalendarEventInvalid(f"participants is a list of at most {_PEOPLE_MAX} person ids")
    out = sorted({_uuid("participant", i) for i in ids})
    found = {r[0] for r in conn.execute(select(t.person.c.id).where(t.person.c.id.in_(out), t.person.c.retired_at.is_(None)))} if out else set()
    for pid in out:
        if pid not in found:
            raise PersonNotFound(str(pid))
    return out


def _check_link(conn: Connection, production_id: uuid.UUID, kind: Any, subject_id: Any) -> tuple[str, uuid.UUID]:
    if not isinstance(kind, str) or kind not in task_comment.SUBJECT_KINDS:
        raise CalendarLinkKindUnknown(f"subject_kind must be one of: {', '.join(task_comment.SUBJECT_KINDS)}")
    sid = _uuid("subject_id", subject_id)
    owner, _path, _task = task_comment.subject_scope(conn, kind, sid)
    if owner != production_id:
        raise CalendarEventInvalid("the linked object belongs to another production")
    return kind, sid


def _bounds(fields: Mapping[str, Any]) -> dict[str, Any]:
    first, last = tc.utc_bounds(fields["start_local"], fields["end_local"], fields["tz"], fields["rrule"])
    return {"first_start_utc": first, "last_end_utc": last}


def _change(fields: Mapping[str, Any]) -> dict[str, Any]:
    out = {k: _jsonable(fields[k]) for k in _FIELDS if k != "description"}
    if fields.get("description") is not None:
        out["description"] = {"redacted": True}
    return out


def create(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.calendar.event.create``: ``production_id``, ``title``, ``start_local``, ``end_local`` (an all-day event needs only
    dates), ``tz`` (IANA; default: the system's), ``all_day``, ``busy``, ``rrule``, ``description``, ``location_text``,
    ``participants`` (person ids), ``links`` (``subject_kind`` + ``subject_id``)."""
    actor = actor or os_actor()
    production_id = _uuid("production_id", params.get("production_id"))
    given = dict(params)
    given.setdefault("tz", system_zone())
    fields = _fields(given, None)
    raw_links = params.get("links") or []
    if not isinstance(raw_links, list) or len(raw_links) > _PEOPLE_MAX or not all(isinstance(x, dict) for x in raw_links):
        raise CalendarEventInvalid("links is a list of {subject_kind, subject_id}")
    try:
        with uow(engine, actor) as u:
            _require_member(u.conn, production_id, actor, None)
            people = _people(u.conn, params.get("participants"))
            links = sorted({_check_link(u.conn, production_id, x.get("subject_kind"), x.get("subject_id")) for x in raw_links})
            eid, now = uuid7(), func.now()
            u.conn.execute(
                insert(t.calendar_event).values(
                    id=eid, production_id=production_id, **{k: fields[k] for k in _FIELDS}, **_bounds(fields),
                    created_at=now, updated_at=now, created_by=actor.ref, updated_by=actor.ref, row_version=1,
                )
            )  # fmt: skip
            for pid in people:
                u.conn.execute(insert(t.calendar_event_participant).values(event_id=eid, person_id=pid))
            for kind, sid in links:
                u.conn.execute(insert(t.calendar_event_link).values(event_id=eid, production_id=production_id, subject_kind=kind, subject_id=sid))
            u.audit("calendar.event_created", "calendar_event", eid, production_id=production_id, command_id="backlot.calendar.event.create",
                    change={**_change(fields), "participants": [str(p) for p in people], "links": [[k, str(s)] for k, s in links]})  # fmt: skip
            row = _row(u.conn, eid)
            return _with_conflicts(u.conn, actor, view(u.conn, row), row)
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def system_zone() -> str:
    """The zone of this computer (an IANA name), kept explicitly in the event so a later change of the machine's zone moves nothing."""
    import os

    name = os.environ.get("TZ")
    if name:
        try:
            tc.zone(name)
            return name
        except InvalidInput:
            pass
        except Exception:  # noqa: BLE001 - an unknown TZ falls through to the next guess
            pass
    try:
        link = os.path.realpath("/etc/localtime")
        if "zoneinfo/" in link:
            guess = link.split("zoneinfo/", 1)[1]
            tc.zone(guess)
            return guess
    except Exception:  # noqa: BLE001
        pass
    return "UTC"


def _occurrence(conn: Connection, row: Mapping[str, Any], occurrence_local: Any) -> datetime:
    when = tc.parse_local("occurrence_local", occurrence_local, all_day=False)
    if not tc.is_occurrence(row["start_local"], row["rrule"], when):
        raise CalendarOccurrenceNotFound(str(occurrence_local))
    return when


def _put_override(conn: Connection, event_id: uuid.UUID, original: datetime, values: Mapping[str, Any]) -> None:
    o = t.calendar_event_override
    conn.execute(delete(o).where(o.c.event_id == event_id, o.c.occurrence_local == original))
    conn.execute(insert(o).values(event_id=event_id, occurrence_local=original, **values))


def _prune_overrides(conn: Connection, row: Mapping[str, Any], fields: Mapping[str, Any]) -> None:
    """Drop the overrides that are no longer an occurrence of the changed series."""
    o = t.calendar_event_override
    for (when,) in list(conn.execute(select(o.c.occurrence_local).where(o.c.event_id == row["id"]))):
        if not tc.is_occurrence(fields["start_local"], fields["rrule"], when):
            conn.execute(delete(o).where(o.c.event_id == row["id"], o.c.occurrence_local == when))


def _remaining_rule(rule: str, start: datetime, split: datetime) -> str:
    """The rule of the series that starts at ``split``: a ``COUNT`` is reduced by the occurrences before it, ``UNTIL`` stays."""
    parts = [p for p in rule.strip().split(";") if p]
    for i, p in enumerate(parts):
        if p.split("=", 1)[0].strip().upper() == "COUNT":
            before = 0
            for original in tc.parse_rule(rule, start):
                if original >= split:
                    break
                before += 1
            parts[i] = f"COUNT={max(int(p.split('=', 1)[1]) - before, 1)}"
    return ";".join(parts)


def update_event(engine: Engine, event_id: uuid.UUID, row_version: int, changes: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.calendar.event.update``: ``update_scope`` ``all`` (default), ``occurrence`` or ``following`` (the last two need
    ``occurrence_local``, the original local start of the occurrence). ``preview`` answers with the conflicts the change would
    cause and writes nothing (the drag in the view asks this before it asks the person to confirm)."""
    actor = actor or os_actor()
    _int("row_version", row_version, low=1)
    scope = changes.get("update_scope", "all")
    if scope not in _SCOPES:
        raise CalendarEventInvalid(f"update_scope must be one of: {', '.join(_SCOPES)}")
    preview = changes.get("preview", False)
    if not isinstance(preview, bool):
        raise InvalidInput("preview must be true or false")
    data = {k: v for k, v in changes.items() if k not in ("update_scope", "occurrence_local", "preview")}
    bad = sorted(set(data) - set(_FIELDS))
    if bad or not data:
        raise InvalidInput(f"cannot change: {', '.join(bad)}" if bad else "nothing to change")
    try:
        with uow(engine, actor) as u:
            row = _row(u.conn, event_id, lock=True)
            _require_member(u.conn, row["production_id"], actor, None)
            if row["row_version"] != row_version:
                raise ConflictStaleVersion(f"current version is {row['row_version']}")
            if row["retired_at"] is not None:
                raise CalendarEventInvalid("the event is retired")
            if scope != "all" and row["rrule"] is None:
                raise CalendarEventInvalid("only a recurring event has occurrences: use update_scope 'all'")
            if scope == "occurrence":
                original = _occurrence(u.conn, row, changes.get("occurrence_local"))
                allowed = {"title", "location_text", "start_local", "end_local"}
                if set(data) - allowed:
                    raise CalendarEventInvalid(f"one occurrence changes only: {', '.join(sorted(allowed))}")
                if "title" in data and (not isinstance(data["title"], str) or not data["title"].strip() or len(data["title"]) > _TITLE_MAX):
                    raise CalendarEventInvalid(f"title must be a text of 1..{_TITLE_MAX} characters")
                loc = _text_or_none("location_text", data.get("location_text"), _LOCATION_MAX)
                s = tc.parse_local("start_local", data["start_local"], all_day=row["all_day"]) if data.get("start_local") is not None else None
                e = tc.parse_local("end_local", data["end_local"], all_day=row["all_day"]) if data.get("end_local") is not None else None
                if s is not None:
                    tc.check_move(original, s)
                new_start = s if s is not None else original
                new_end = e if e is not None else new_start + (row["end_local"] - row["start_local"])
                if new_end <= new_start:
                    raise CalendarEventInvalid("end_local must be after start_local")
                _put_override(u.conn, event_id, original, {"kind": "modified", "title": data.get("title"), "location_text": loc, "start_local": s, "end_local": e})
                u.conn.execute(update(t.calendar_event).where(t.calendar_event.c.id == event_id).values(updated_at=func.now(), updated_by=actor.ref, row_version=row_version + 1))
                u.audit("calendar.event_occurrence_changed", "calendar_event", event_id, production_id=row["production_id"], command_id="backlot.calendar.event.update",
                        change={"occurrence_local": original.isoformat(), **{k: _jsonable(v) for k, v in data.items()}})  # fmt: skip
                row = _row(u.conn, event_id)
                return _done(_with_conflicts(u.conn, actor, view(u.conn, row), row), preview)
            if scope == "following":
                split = _occurrence(u.conn, row, changes.get("occurrence_local"))
                if split > row["start_local"]:
                    return _done(_split(u, row, split, data, actor), preview)
            fields = _fields(data, row)
            u.conn.execute(
                update(t.calendar_event).where(t.calendar_event.c.id == event_id)
                .values(**{k: fields[k] for k in _FIELDS}, **_bounds(fields), updated_at=func.now(), updated_by=actor.ref, row_version=row_version + 1)
            )  # fmt: skip
            _prune_overrides(u.conn, row, fields)
            diff = {k: {"old": _jsonable(row[k]), "new": _jsonable(fields[k])} for k in _FIELDS if fields[k] != row[k] and k != "description"}
            if fields["description"] != row["description"]:
                diff["description"] = {"redacted": True}
            u.audit("calendar.event_updated", "calendar_event", event_id, production_id=row["production_id"], change=diff, command_id="backlot.calendar.event.update")
            row = _row(u.conn, event_id)
            return _done(_with_conflicts(u.conn, actor, view(u.conn, row), row), preview)
    except _Preview as shown:
        return shown.result
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def _split(u: Any, row: dict[str, Any], split: datetime, data: Mapping[str, Any], actor: Actor) -> dict[str, Any]:
    """``following``: the old series ends before ``split``; a new event starts there with the changes (one transaction)."""
    length = row["end_local"] - row["start_local"]
    base = dict(row)
    base.update(start_local=split, end_local=split + length, rrule=_remaining_rule(row["rrule"], row["start_local"], split))
    fields = _fields(data, base)
    old_rule = tc.with_until(row["rrule"], split)
    old = dict(row)
    old["rrule"] = old_rule
    conn: Connection = u.conn
    conn.execute(
        update(t.calendar_event).where(t.calendar_event.c.id == row["id"])
        .values(rrule=old_rule, **_bounds(old), updated_at=func.now(), updated_by=actor.ref, row_version=row["row_version"] + 1)
    )  # fmt: skip
    new_id, now = uuid7(), func.now()
    conn.execute(
        insert(t.calendar_event).values(
            id=new_id, production_id=row["production_id"], **{k: fields[k] for k in _FIELDS}, **_bounds(fields), series_split_from_id=row["id"],
            created_at=now, updated_at=now, created_by=actor.ref, updated_by=actor.ref, row_version=1,
        )
    )  # fmt: skip
    conn.execute(text("INSERT INTO backlot.calendar_event_participant SELECT :n, person_id FROM backlot.calendar_event_participant WHERE event_id = :o"), {"n": new_id, "o": row["id"]})
    conn.execute(text("INSERT INTO backlot.calendar_event_link SELECT :n, production_id, subject_kind, subject_id FROM backlot.calendar_event_link WHERE event_id = :o"), {"n": new_id, "o": row["id"]})
    o = t.calendar_event_override
    shift = fields["start_local"] - split  # a new hour moves the keys of the overrides with it: a cancelled day stays cancelled
    for r in conn.execute(select(o).where(o.c.event_id == row["id"], o.c.occurrence_local >= split)).mappings().all():
        conn.execute(delete(o).where(o.c.event_id == row["id"], o.c.occurrence_local == r["occurrence_local"]))
        key = r["occurrence_local"] + shift
        if tc.is_occurrence(fields["start_local"], fields["rrule"], key):
            conn.execute(insert(o).values(**{**dict(r), "event_id": new_id, "occurrence_local": key}))
    u.audit("calendar.event_split", "calendar_event", row["id"], production_id=row["production_id"], command_id="backlot.calendar.event.update",
            change={"split_at": split.isoformat(), "new_event_id": str(new_id), "old_rrule": {"old": row["rrule"], "new": old_rule}})  # fmt: skip
    u.audit("calendar.event_created", "calendar_event", new_id, production_id=row["production_id"], command_id="backlot.calendar.event.update",
            change={**_change(fields), "series_split_from_id": str(row["id"])})  # fmt: skip
    new_row = _row(conn, new_id)
    out = view(conn, new_row)
    out["previous_event_id"] = str(row["id"])
    return _with_conflicts(conn, actor, out, new_row)


def cancel_occurrence(engine: Engine, event_id: uuid.UUID, occurrence_local: Any, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.calendar.event.cancel_occurrence``: one occurrence of a recurring event does not take place."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            row = _row(u.conn, event_id, lock=True)
            _require_member(u.conn, row["production_id"], actor, None)
            if row["rrule"] is None:
                raise CalendarEventInvalid("only a recurring event has occurrences: retire the event instead")
            original = _occurrence(u.conn, row, occurrence_local)
            _put_override(u.conn, event_id, original, {"kind": "cancelled"})
            u.conn.execute(update(t.calendar_event).where(t.calendar_event.c.id == event_id).values(updated_at=func.now(), updated_by=actor.ref, row_version=row["row_version"] + 1))
            u.audit("calendar.event_occurrence_cancelled", "calendar_event", event_id, production_id=row["production_id"], command_id="backlot.calendar.event.cancel_occurrence",
                    change={"occurrence_local": original.isoformat()})  # fmt: skip
            return view(u.conn, _row(u.conn, event_id))
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def retire(engine: Engine, event_id: uuid.UUID, retired: bool = True, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.calendar.event.retire``: the event leaves the view (or comes back); nothing is deleted."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            row = _row(u.conn, event_id, lock=True)
            _require_member(u.conn, row["production_id"], actor, None)
            if (row["retired_at"] is not None) != retired:
                u.conn.execute(
                    update(t.calendar_event).where(t.calendar_event.c.id == event_id)
                    .values(retired_at=func.now() if retired else None, updated_at=func.now(), updated_by=actor.ref, row_version=row["row_version"] + 1)
                )  # fmt: skip
                u.audit("calendar.event_retired" if retired else "calendar.event_restored", "calendar_event", event_id, production_id=row["production_id"], command_id="backlot.calendar.event.retire")
            return view(u.conn, _row(u.conn, event_id))
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def get(engine: Engine, event_id: uuid.UUID, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.calendar.event.get``."""
    actor = actor or os_actor()
    try:
        with engine.connect() as conn:
            row = _row(conn, event_id)
            _require_member(conn, row["production_id"], actor, None)
            return view(conn, row)
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


def list_events(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> list[dict[str, Any]]:
    """``backlot.calendar.event.list``: ``production_id``; ``include_retired``, ``limit``, ``offset``; by the first start."""
    actor = actor or os_actor()
    production_id = _uuid("production_id", params.get("production_id"))
    limit = _int("limit", params.get("limit", 100), low=1)
    offset = _int("offset", params.get("offset", 0), low=0)
    if limit > _PAGE_MAX:
        raise InvalidInput(f"limit is at most {_PAGE_MAX}")
    q = select(t.calendar_event).where(t.calendar_event.c.production_id == production_id).order_by(t.calendar_event.c.first_start_utc, t.calendar_event.c.id).limit(limit).offset(offset)
    if not params.get("include_retired"):
        q = q.where(t.calendar_event.c.retired_at.is_(None))
    try:
        with engine.connect() as conn:
            _require_member(conn, production_id, actor, None)
            return [view(conn, dict(r), detail=False) for r in conn.execute(q).mappings()]
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


def participants(engine: Engine, event_id: uuid.UUID, person_ids: Any, *, add: bool, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.calendar.event.participant.add`` / ``.remove``."""
    actor = actor or os_actor()
    command = "backlot.calendar.event.participant." + ("add" if add else "remove")
    try:
        with uow(engine, actor) as u:
            row = _row(u.conn, event_id, lock=True)
            _require_member(u.conn, row["production_id"], actor, None)
            people = _people(u.conn, person_ids) if add else sorted({_uuid("participant", i) for i in (person_ids or [])})
            if not people:
                raise InvalidInput("give at least one person id")
            p = t.calendar_event_participant
            for pid in people:
                if add:
                    if u.conn.execute(select(p.c.person_id).where(p.c.event_id == event_id, p.c.person_id == pid)).first() is None:
                        u.conn.execute(insert(p).values(event_id=event_id, person_id=pid))
                else:
                    u.conn.execute(delete(p).where(p.c.event_id == event_id, p.c.person_id == pid))
            if (u.conn.execute(select(func.count()).select_from(p).where(p.c.event_id == event_id)).scalar_one() or 0) > _PEOPLE_MAX:
                raise CalendarEventInvalid(f"an event has at most {_PEOPLE_MAX} participants")
            u.conn.execute(update(t.calendar_event).where(t.calendar_event.c.id == event_id).values(updated_at=func.now(), updated_by=actor.ref, row_version=row["row_version"] + 1))
            u.audit("calendar.event_participants_changed", "calendar_event", event_id, production_id=row["production_id"], command_id=command,
                    change={"added" if add else "removed": [str(x) for x in people]})  # fmt: skip
            row = _row(u.conn, event_id)
            return _with_conflicts(u.conn, actor, view(u.conn, row), row)
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def links(engine: Engine, event_id: uuid.UUID, subject_kind: Any, subject_id: Any, *, add: bool, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.calendar.event.link.add`` / ``.remove``: a linked scene, task or other object of the shared subject registry."""
    actor = actor or os_actor()
    command = "backlot.calendar.event.link." + ("add" if add else "remove")
    try:
        with uow(engine, actor) as u:
            row = _row(u.conn, event_id, lock=True)
            _require_member(u.conn, row["production_id"], actor, None)
            if add:
                kind, sid = _check_link(u.conn, row["production_id"], subject_kind, subject_id)
                lk = t.calendar_event_link
                if u.conn.execute(select(lk.c.event_id).where(lk.c.event_id == event_id, lk.c.subject_kind == kind, lk.c.subject_id == sid)).first() is None:
                    u.conn.execute(insert(lk).values(event_id=event_id, production_id=row["production_id"], subject_kind=kind, subject_id=sid))
            else:
                kind, sid = str(subject_kind), _uuid("subject_id", subject_id)
                lk = t.calendar_event_link
                u.conn.execute(delete(lk).where(lk.c.event_id == event_id, lk.c.subject_kind == kind, lk.c.subject_id == sid))
            u.conn.execute(update(t.calendar_event).where(t.calendar_event.c.id == event_id).values(updated_at=func.now(), updated_by=actor.ref, row_version=row["row_version"] + 1))
            u.audit("calendar.event_link_added" if add else "calendar.event_link_removed", "calendar_event", event_id, production_id=row["production_id"], command_id=command,
                    change={"subject_kind": kind, "subject_id": str(sid)})  # fmt: skip
            return view(u.conn, _row(u.conn, event_id))
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc
