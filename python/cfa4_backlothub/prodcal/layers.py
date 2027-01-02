"""The layers of the calendar view (G2-17 section 3): one registered provider per source, a range query over all of them.

A layer copies nothing: its items point at the source row (task, milestone, exception, event, shooting day) and say which command
edits it, so a drag in the view calls that command with its own rules. What the member may not see stays out inside the provider
(a leave's words, SEC-06). A failing layer is marked failed and the others still come back; a module joins the registry when it
exists (the document expiries of step 14 are not registered: that module is not in this build).

SPDX-License-Identifier: GPL-3.0-or-later
"""

from __future__ import annotations

import uuid
from collections.abc import Callable, Mapping
from dataclasses import dataclass
from datetime import UTC, date, datetime, time, timedelta
from typing import Any

from sqlalchemy import Connection, Engine, select, text
from sqlalchemy.exc import DBAPIError

from ..db import schema as t
from ..db.uow import Actor, os_actor
from ..errors import BacklotError, CalendarLayerFailed, CalendarRangeTooLarge, InvalidInput
from ..planning import calendars as pcal
from ..production.service import _date, _guard_db, _require_member
from . import conflicts, shooting
from . import timecalc as tc

RANGE_MAX_DAYS = 366
ITEMS_MAX = 20_000

Provider = Callable[[Connection, Actor, uuid.UUID, date, date], list[dict[str, Any]]]


@dataclass(frozen=True)
class Layer:
    id: str
    label_key: str
    provider: Provider
    edit_command: str | None  # the command the view calls when an item is dragged; None = the layer is shown only


LAYERS: dict[str, Layer] = {}


def register_layer(layer: Layer) -> None:
    LAYERS[layer.id] = layer


def _iso(value: Any) -> Any:
    return value.isoformat() if isinstance(value, (date, datetime)) else value


def _deadlines(conn: Connection, _actor: Actor, pid: uuid.UUID, d_from: date, d_to: date) -> list[dict[str, Any]]:
    rows = conn.execute(
        text(
            "SELECT x.id, x.title, x.start_date, x.due_date, x.row_version, s.category FROM backlot.task x JOIN backlot.status s ON s.id = x.status_id "
            "WHERE x.production_id = :p AND x.retired_at IS NULL AND x.due_date IS NOT NULL AND x.due_date >= :a AND coalesce(x.start_date, x.due_date) <= :b ORDER BY x.due_date, x.id LIMIT :n"
        ),
        {"p": pid, "a": d_from, "b": d_to, "n": ITEMS_MAX + 1},
    ).mappings()  # fmt: skip
    return [
        {"kind": "task", "id": str(r["id"]), "row_version": r["row_version"], "title": r["title"], "start_date": _iso(r["start_date"]), "due_date": _iso(r["due_date"]), "date_from": _iso(r["start_date"] or r["due_date"]),
         "date_to": _iso(r["due_date"]), "done": r["category"] in ("closed", "cancelled"), "all_day": True,
         "edit": {"command": "backlot.task.update", "fields": ["start_date", "due_date"]}}
        for r in rows
    ]  # fmt: skip


def _milestones(conn: Connection, _actor: Actor, pid: uuid.UUID, d_from: date, d_to: date) -> list[dict[str, Any]]:
    m = t.milestone
    rows = conn.execute(select(m).where(m.c.production_id == pid, m.c.due_date.between(d_from, d_to)).order_by(m.c.due_date, m.c.ordinal).limit(ITEMS_MAX + 1)).mappings()
    return [
        {"kind": "milestone", "id": str(r["id"]), "row_version": r["row_version"], "title": r["name"], "date_from": _iso(r["due_date"]), "date_to": _iso(r["due_date"]),
         "done": r["done_at"] is not None, "all_day": True, "edit": {"command": "backlot.production.milestone.update", "fields": ["due_date"]}}
        for r in rows
    ]  # fmt: skip


def _assignments(conn: Connection, _actor: Actor, pid: uuid.UUID, d_from: date, d_to: date) -> list[dict[str, Any]]:
    rows = conn.execute(
        text(
            "SELECT x.id AS task_id, x.title, x.start_date, x.due_date, x.row_version, r.id AS resource_id, pe.id AS person_id, pe.display_name "
            "FROM backlot.task x JOIN backlot.status s ON s.id = x.status_id JOIN backlot.task_assignment ta ON ta.task_id = x.id AND ta.role = 'assignee' "
            "JOIN backlot.resource r ON r.person_id = ta.person_id AND r.retired_at IS NULL JOIN backlot.person pe ON pe.id = ta.person_id "
            "WHERE x.production_id = :p AND x.retired_at IS NULL AND s.category NOT IN ('closed','cancelled') AND x.due_date IS NOT NULL AND x.due_date >= :a "
            "AND coalesce(x.start_date, x.due_date) <= :b ORDER BY pe.display_name, x.due_date, x.id LIMIT :n"
        ),
        {"p": pid, "a": d_from, "b": d_to, "n": ITEMS_MAX + 1},
    ).mappings()  # fmt: skip
    return [
        {"kind": "assignment", "id": str(r["task_id"]), "row_version": r["row_version"], "title": r["title"], "resource_id": str(r["resource_id"]),
         "person_id": str(r["person_id"]), "display_name": r["display_name"], "start_date": _iso(r["start_date"]), "due_date": _iso(r["due_date"]), "date_from": _iso(r["start_date"] or r["due_date"]), "date_to": _iso(r["due_date"]),
         "all_day": True, "edit": {"command": "backlot.task.update", "fields": ["start_date", "due_date"]}}
        for r in rows
    ]  # fmt: skip


def _unavailability(conn: Connection, actor: Actor, pid: uuid.UUID, d_from: date, d_to: date) -> list[dict[str, Any]]:
    own = pcal._own_resources(conn, actor)
    e = t.calendar_exception
    resources = [
        r[0]
        for r in conn.execute(
            text(
                "SELECT r.id FROM backlot.resource r JOIN backlot.task_assignment ta ON ta.person_id = r.person_id AND ta.role = 'assignee' JOIN backlot.task x ON x.id = ta.task_id "
                "WHERE x.production_id = :p AND x.retired_at IS NULL UNION SELECT r.id FROM backlot.resource r JOIN backlot.calendar_event_participant cp ON cp.person_id = r.person_id "
                "JOIN backlot.calendar_event ce ON ce.id = cp.event_id WHERE ce.production_id = :p AND ce.retired_at IS NULL"
            ),
            {"p": pid},
        )
    ]  # fmt: skip
    calendar_id = conn.execute(text("SELECT backlot.production_calendar(:p)"), {"p": pid}).scalar_one()
    rows = conn.execute(
        select(e).where(
            e.c.date_to >= d_from, e.c.date_from <= d_to, e.c.kind.in_(("holiday", "leave", "other_off")),
            ((e.c.calendar_id == calendar_id) & (e.c.kind == "holiday")) | (e.c.resource_id.in_(resources) if resources else text("false")),
        ).order_by(e.c.date_from, e.c.id).limit(ITEMS_MAX + 1)
    ).mappings()  # fmt: skip
    out = []
    for r in rows:
        v = pcal.exception_view(r, own)
        out.append({"kind": r["kind"], "id": v["id"], "row_version": r["row_version"], "title": v["label"], "resource_id": v["resource_id"],
                    "date_from": v["date_from"], "date_to": v["date_to"], "all_day": True, "edit": {"command": "backlot.calendar.exception.remove", "fields": []}})  # fmt: skip
    return out


def _events(conn: Connection, _actor: Actor, pid: uuid.UUID, d_from: date, d_to: date) -> list[dict[str, Any]]:
    lo = datetime.combine(d_from - timedelta(days=1), time.min, tzinfo=UTC)
    hi = datetime.combine(d_to + timedelta(days=2), time.min, tzinfo=UTC)
    out: list[dict[str, Any]] = []
    for e in conflicts.load_events(conn, pid, None, lo, hi):
        occs, cut = conflicts.expand(e, lo, hi)
        for o in occs:
            if not any(d_from <= d <= d_to for d in tc.days_of(o.start_local, o.end_local)):
                continue
            out.append(
                {"kind": "event", "id": str(e["id"]), "event_id": str(e["id"]), "row_version": e["row_version"], "title": o.title or e["title"],
                 "location_text": o.location_text if o.location_text is not None else e["location_text"], "occurrence_local": o.occurrence_local.isoformat(),
                 "start_local": o.start_local.isoformat(), "end_local": o.end_local.isoformat(), "start_utc": o.start_utc.isoformat(), "end_utc": o.end_utc.isoformat(),
                 "tz": e["tz"], "all_day": e["all_day"], "busy": e["busy"], "recurring": e["rrule"] is not None, "modified": o.modified,
                 "participants": [str(p) for p in e["participants"]], "truncated": cut,
                 "edit": {"command": "backlot.calendar.event.update", "fields": ["start_local", "end_local"]}}
            )  # fmt: skip
            if len(out) > ITEMS_MAX:
                return out
    out.sort(key=lambda i: (i["start_utc"], i["id"]))
    return out


def _shooting_days(conn: Connection, _actor: Actor, pid: uuid.UUID, d_from: date, d_to: date) -> list[dict[str, Any]]:
    return [
        {"kind": "shooting_day", "id": r["id"], "row_version": r["row_version"], "title": r["label"] or r["unit"], "unit": r["unit"], "note": r["note"],
         "date_from": r["shoot_date"], "date_to": r["shoot_date"], "all_day": True, "edit": {"command": "backlot.calendar.shooting_day.update", "fields": ["shoot_date"]}}
        for r in shooting.in_range(conn, pid, d_from, d_to)
    ]  # fmt: skip


for _layer in (
    Layer("deadlines", "calendar.layer.deadlines", _deadlines, "backlot.task.update"),
    Layer("milestones", "calendar.layer.milestones", _milestones, "backlot.production.milestone.update"),
    Layer("assignments", "calendar.layer.assignments", _assignments, "backlot.task.update"),
    Layer("unavailability", "calendar.layer.unavailability", _unavailability, "backlot.calendar.exception.remove"),
    Layer("events", "calendar.layer.events", _events, "backlot.calendar.event.update"),
    Layer("shooting_days", "calendar.layer.shooting_days", _shooting_days, "backlot.calendar.shooting_day.update"),
):
    register_layer(_layer)


def layer_list() -> list[dict[str, Any]]:
    """``backlot.calendar.layers``: the registered layers; which are shown is the user's own view setting, kept by the view."""
    return [{"id": x.id, "label_key": x.label_key, "editable_by": x.edit_command} for x in LAYERS.values()]


def range_query(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.calendar.range``: ``production_id``, ``date_from``, ``date_to`` (at most 366 days), optional ``layers`` (ids)."""
    actor = actor or os_actor()
    try:
        pid = params["production_id"] if isinstance(params.get("production_id"), uuid.UUID) else uuid.UUID(str(params.get("production_id")))
    except ValueError:
        raise InvalidInput("production_id must be a uuid") from None
    d_from, d_to = _date("date_from", params.get("date_from")), _date("date_to", params.get("date_to"))
    if d_to < d_from:
        raise InvalidInput("date_to must not be before date_from")
    if (d_to - d_from).days + 1 > RANGE_MAX_DAYS:
        raise CalendarRangeTooLarge(f"at most {RANGE_MAX_DAYS} days")
    wanted = params.get("layers")
    if wanted is None:
        chosen = list(LAYERS)
    elif isinstance(wanted, list) and all(isinstance(x, str) for x in wanted):
        unknown = [x for x in wanted if x not in LAYERS]
        if unknown:
            raise InvalidInput(f"unknown layers: {', '.join(unknown)}")
        chosen = list(dict.fromkeys(wanted))
    else:
        raise InvalidInput("layers is a list of layer ids")
    out: dict[str, Any] = {}
    total = 0
    try:
        with engine.connect() as conn:
            _require_member(conn, pid, actor, None)
            for lid in chosen:
                try:
                    with conn.begin_nested():  # a failing layer must not spoil the transaction of the others
                        items = LAYERS[lid].provider(conn, actor, pid, d_from, d_to)
                except (BacklotError, DBAPIError, ArithmeticError, KeyError, ValueError, TypeError) as exc:
                    out[lid] = {"error": CalendarLayerFailed.code, "detail": getattr(exc, "code", type(exc).__name__)}
                    continue
                total += len(items)
                if total > ITEMS_MAX:
                    raise CalendarRangeTooLarge(f"at most {ITEMS_MAX} items")
                out[lid] = {"items": items}
    except DBAPIError as exc:
        raise _guard_db(exc) from exc
    return {"production_id": str(pid), "date_from": d_from.isoformat(), "date_to": d_to.isoformat(), "layers": out}


def conflicts_query(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.calendar.conflicts``: the conflicts of a production on ``date_from`` .. ``date_to`` (at most 366 days)."""
    actor = actor or os_actor()
    try:
        pid = params["production_id"] if isinstance(params.get("production_id"), uuid.UUID) else uuid.UUID(str(params.get("production_id")))
    except ValueError:
        raise InvalidInput("production_id must be a uuid") from None
    d_from, d_to = _date("date_from", params.get("date_from")), _date("date_to", params.get("date_to"))
    if d_to < d_from:
        raise InvalidInput("date_to must not be before date_from")
    if (d_to - d_from).days + 1 > RANGE_MAX_DAYS:
        raise CalendarRangeTooLarge(f"at most {RANGE_MAX_DAYS} days")
    try:
        with engine.connect() as conn:
            _require_member(conn, pid, actor, None)
            return {"production_id": str(pid), "date_from": d_from.isoformat(), "date_to": d_to.isoformat(), **conflicts.compute(conn, actor, pid, d_from, d_to)}
    except DBAPIError as exc:
        raise _guard_db(exc) from exc
