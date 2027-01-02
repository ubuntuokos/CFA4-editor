"""The conflicts of the calendar (G2-17 section 4.4): computed when asked, never stored; a conflict warns and never forbids a save.

``event_overlap``, ``participant_on_leave`` and ``participant_overload_day`` are about the participants of busy events,
``shooting_on_holiday`` about a shooting day on a public holiday of the production's calendar (a weekend does not warn).

SPDX-License-Identifier: GPL-3.0-or-later
"""

from __future__ import annotations

import uuid
from collections import defaultdict
from collections.abc import Collection
from datetime import UTC, date, datetime, time, timedelta
from typing import Any

from sqlalchemy import Connection, text

from ..db.uow import Actor
from ..errors import BacklotError
from . import timecalc as tc

CONFLICT_LIMIT = 500
_KINDS = ("event_overlap", "participant_on_leave", "shooting_on_holiday", "participant_overload_day")


def load_events(conn: Connection, production_id: uuid.UUID, event_ids: Collection[uuid.UUID] | None = None, lo_utc: datetime | None = None, hi_utc: datetime | None = None) -> list[dict[str, Any]]:
    """The live events of a production with their overrides and participants (one query each, not one per event)."""
    where = "production_id = :p AND retired_at IS NULL"
    params: dict[str, Any] = {"p": production_id}
    if event_ids is not None:
        where += " AND id = ANY(:ids)"
        params["ids"] = list(event_ids)
    if hi_utc is not None:
        where += " AND first_start_utc < :hi"
        params["hi"] = hi_utc
    if lo_utc is not None:
        where += " AND (last_end_utc IS NULL OR last_end_utc > :lo)"
        params["lo"] = lo_utc
    rows = [dict(r) for r in conn.execute(text(f"SELECT * FROM backlot.calendar_event WHERE {where} ORDER BY first_start_utc, id"), params).mappings()]
    ids = [r["id"] for r in rows]
    overrides: dict[Any, dict[datetime, dict[str, Any]]] = defaultdict(dict)
    people: dict[Any, list[uuid.UUID]] = defaultdict(list)
    if ids:
        for ov in conn.execute(text("SELECT * FROM backlot.calendar_event_override WHERE event_id = ANY(:ids)"), {"ids": ids}).mappings():
            overrides[ov["event_id"]][ov["occurrence_local"]] = dict(ov)
        for pr in conn.execute(text("SELECT event_id, person_id FROM backlot.calendar_event_participant WHERE event_id = ANY(:ids) ORDER BY person_id"), {"ids": ids}):
            people[pr[0]].append(pr[1])
    for ev in rows:
        ev["overrides"], ev["participants"] = overrides.get(ev["id"], {}), people.get(ev["id"], [])
    return rows


def expand(event: dict[str, Any], lo_utc: datetime, hi_utc: datetime) -> tuple[list[tc.Occurrence], bool]:
    return tc.occurrences(
        start_local=event["start_local"], end_local=event["end_local"], tz_name=event["tz"], rule=event["rrule"],
        overrides=event["overrides"], lo_utc=lo_utc, hi_utc=hi_utc,
    )  # fmt: skip


def compute(
    conn: Connection,
    actor: Actor,
    production_id: uuid.UUID,
    d_from: date,
    d_to: date,
    *,
    event_ids: Collection[uuid.UUID] | None = None,
) -> dict[str, Any]:
    """The conflicts of ``production_id`` on the local days ``d_from``..``d_to`` (with ``event_ids``: only those that touch these events)."""
    lo = datetime.combine(d_from - timedelta(days=1), time.min, tzinfo=UTC)
    hi = datetime.combine(d_to + timedelta(days=2), time.min, tzinfo=UTC)
    events = load_events(conn, production_id, None, lo, hi)
    focus = None if event_ids is None else set(event_ids)
    slots: list[tuple[Any, tc.Occurrence]] = []
    truncated = False
    for e in events:
        occs, cut = expand(e, lo, hi)
        truncated = truncated or cut
        slots.extend((e, o) for o in occs if any(d_from <= d <= d_to for d in tc.days_of(o.start_local, o.end_local)))
    out: list[dict[str, Any]] = []

    def add(item: dict[str, Any]) -> None:
        if len(out) < CONFLICT_LIMIT:
            out.append(item)

    def wanted(*ids: Any) -> bool:
        return focus is None or any(i in focus for i in ids)

    # --- event_overlap: one participant in two busy events at once (an all-day event fills its whole day)
    busy: dict[uuid.UUID, list[tuple[datetime, datetime, Any, tc.Occurrence]]] = defaultdict(list)
    for e, o in slots:
        if e["busy"]:
            for person in e["participants"]:
                busy[person].append((o.start_utc, o.end_utc, e["id"], o))
    for person, items in sorted(busy.items()):
        items.sort(key=lambda x: (x[0], x[1], str(x[2])))
        for i, (_s1, e1, id1, o1) in enumerate(items):
            for s2, _e2, id2, o2 in items[i + 1 :]:
                if s2 >= e1:
                    break
                if id1 == id2 and o1.occurrence_local == o2.occurrence_local:
                    continue
                if wanted(id1, id2):
                    add({"kind": "event_overlap", "severity": "warning", "person_id": str(person), "event_id": str(id1), "other_event_id": str(id2),
                         "occurrence_local": o1.occurrence_local.isoformat(), "other_occurrence_local": o2.occurrence_local.isoformat(), "date": o1.start_local.date().isoformat()})  # fmt: skip
    # --- participant_on_leave
    persons = sorted({p for e, _ in slots for p in e["participants"]})
    resources: dict[uuid.UUID, uuid.UUID] = {}
    if persons:
        resources = {r[1]: r[0] for r in conn.execute(text("SELECT id, person_id FROM backlot.resource WHERE person_id = ANY(:p)"), {"p": persons})}
    leaves: dict[uuid.UUID, list[tuple[date, date]]] = defaultdict(list)
    if resources:
        for r in conn.execute(
            text("SELECT resource_id, date_from, date_to FROM backlot.calendar_exception WHERE resource_id = ANY(:r) AND kind IN ('leave','other_off') AND date_to >= :a AND date_from <= :b"),
            {"r": list(resources.values()), "a": d_from, "b": d_to},
        ):  # fmt: skip
            leaves[r[0]].append((r[1], r[2]))
    overload: dict[uuid.UUID, list[tuple[date, date]]] = defaultdict(list)
    if resources:
        from ..planning import load as pload  # the numbers of the capacity tiles (G2-15): an overloaded day of a resource

        try:
            for ov in pload.overloaded_in(conn, actor, {"date_from": d_from, "date_to": d_to}):
                overload[uuid.UUID(str(ov.resource_id))].append((ov.first, ov.last))
        except BacklotError:
            overload.clear()  # the load is information only: a planning error must not hide the calendar
    for e, o in slots:
        days = tc.days_of(o.start_local, o.end_local)
        for person in e["participants"]:
            res = resources.get(person)
            if res is None:
                continue
            for d in days:
                if not wanted(e["id"]):
                    break
                if any(a <= d <= b for a, b in leaves.get(res, ())):
                    add({"kind": "participant_on_leave", "severity": "warning", "person_id": str(person), "event_id": str(e["id"]),
                         "occurrence_local": o.occurrence_local.isoformat(), "date": d.isoformat()})  # fmt: skip
                if any(a <= d <= b for a, b in overload.get(res, ())):
                    add({"kind": "participant_overload_day", "severity": "info", "person_id": str(person), "event_id": str(e["id"]),
                         "occurrence_local": o.occurrence_local.isoformat(), "date": d.isoformat()})  # fmt: skip
    # --- shooting_on_holiday
    if focus is None:
        holidays = conn.execute(
            text("SELECT date_from, date_to FROM backlot.calendar_exception WHERE calendar_id = backlot.production_calendar(:p) AND kind = 'holiday' AND date_to >= :a AND date_from <= :b"),
            {"p": production_id, "a": d_from, "b": d_to},
        ).all()  # fmt: skip
        for r in conn.execute(
            text("SELECT id, shoot_date, unit FROM backlot.shooting_day WHERE production_id = :p AND retired_at IS NULL AND shoot_date BETWEEN :a AND :b ORDER BY shoot_date, unit"),
            {"p": production_id, "a": d_from, "b": d_to},
        ):  # fmt: skip
            if any(a <= r[1] <= b for a, b in holidays):
                add({"kind": "shooting_on_holiday", "severity": "warning", "shooting_day_id": str(r[0]), "date": r[1].isoformat(), "unit": r[2]})
    out.sort(key=lambda c: (c["date"], c["kind"], c.get("event_id", ""), c.get("person_id", "")))
    return {"conflicts": out, "truncated": truncated or len(out) >= CONFLICT_LIMIT, "kinds": list(_KINDS)}
