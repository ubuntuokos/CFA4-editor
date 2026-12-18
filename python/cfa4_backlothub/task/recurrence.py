"""Recurring tasks (G2-05 section 6): an RFC 5545 rule with a date, and idempotent materialisation.

The rule is date-precise (a ``DTSTART`` date, no time zone). Instances are created at start-up and whenever a production's task
list is asked for, from ``materialized_until`` for the next 30 days; the unique ``(recurrence_id, occurrence_date)`` makes that
safe to repeat. Changing a rule only affects instances that are not created yet. M1 has no background service: event-driven
creation comes with the 12th step.

``python-dateutil`` evaluates the rules (Apache-2.0 / BSD-3-Clause). Only a safe subset is accepted: the dateutil loop does not
stop on a rule that can never match, so impossible day/month combinations are refused up front.
"""

from __future__ import annotations

import calendar
import uuid
from collections.abc import Mapping
from datetime import date, datetime, time, timedelta
from typing import Any

from dateutil.rrule import rrulestr
from sqlalchemy import Connection, Engine, func, insert, select, update
from sqlalchemy.exc import DBAPIError, IntegrityError

from cfa4_audit import uuid7

from ..db import schema as t
from ..db.uow import Actor, Uow, os_actor, uow
from ..errors import BacklotError, ConflictStaleVersion, InvalidInput, RecurrenceNotFound, RecurrenceRuleInvalid
from ..production.service import _date, _guard_db, _int, _jsonable, _require_member
from . import tasks as tk

HORIZON_DAYS = 30
MAX_OCCURRENCES = 400  # per call: a rule that would create more is refused, not silently cut
_ALLOWED_KEYS = frozenset({"FREQ", "INTERVAL", "COUNT", "BYDAY", "BYMONTHDAY", "BYMONTH", "BYSETPOS", "WKST"})
_FREQS = frozenset({"DAILY", "WEEKLY", "MONTHLY", "YEARLY"})
_YEAR_RANGE = (2000, 2200)
_TEMPLATE_KEYS = ("title", "task_type", "description", "priority", "estimate_minutes", "entity_id", "due_offset_days", "assignees")


def parse_rule(rule: Any, dtstart: date) -> Any:
    """The dateutil rule for ``rule`` starting on ``dtstart``; ``RECURRENCE_RULE_INVALID`` for anything else."""
    if not isinstance(rule, str) or not rule.strip() or len(rule) > 500 or "\n" in rule or "\r" in rule:
        raise RecurrenceRuleInvalid("the rule is empty or too long")
    if not _YEAR_RANGE[0] <= dtstart.year <= _YEAR_RANGE[1]:
        raise RecurrenceRuleInvalid(f"dtstart must be in {_YEAR_RANGE[0]}..{_YEAR_RANGE[1]}")
    parts: dict[str, str] = {}
    for item in rule.strip().split(";"):
        key, sep, value = item.partition("=")
        key = key.strip().upper()
        if not sep or not value.strip() or key not in _ALLOWED_KEYS or key in parts:
            raise RecurrenceRuleInvalid(f"unsupported or repeated part {key or item!r}; allowed: {', '.join(sorted(_ALLOWED_KEYS))}")
        parts[key] = value.strip().upper()
    if parts.get("FREQ") not in _FREQS:
        raise RecurrenceRuleInvalid("FREQ must be DAILY, WEEKLY, MONTHLY or YEARLY")
    for key, high in (("INTERVAL", 1000), ("COUNT", 10_000)):
        if key in parts and not (parts[key].isdigit() and 1 <= int(parts[key]) <= high):
            raise RecurrenceRuleInvalid(f"{key} must be 1..{high}")
    _check_possible(parts)
    try:
        rule_obj = rrulestr(";".join(f"{k}={v}" for k, v in parts.items()), dtstart=datetime.combine(dtstart, time.min), cache=False)
        # A rule that is feasible has an occurrence within a few years of its start.
        if rule_obj.after(datetime.combine(dtstart, time.min) - timedelta(days=1), inc=False) is None:
            raise RecurrenceRuleInvalid("the rule never produces an occurrence")
    except RecurrenceRuleInvalid:
        raise
    except (ValueError, TypeError, KeyError, AttributeError, OverflowError) as exc:
        raise RecurrenceRuleInvalid(str(exc)[:200] or type(exc).__name__) from exc
    return rule_obj


def _check_possible(parts: Mapping[str, str]) -> None:
    """Refuse day/month combinations that can never match (dateutil would loop for seconds on them)."""
    days = parts.get("BYMONTHDAY")
    if days is None:
        return
    months = [int(m) for m in parts["BYMONTH"].split(",") if m.lstrip("-").isdigit()] if "BYMONTH" in parts else list(range(1, 13))
    if any(not 1 <= m <= 12 for m in months):
        raise RecurrenceRuleInvalid("BYMONTH must be 1..12")
    longest = max(calendar.monthrange(2000, m)[1] for m in months)  # 2000 is a leap year: 29 February counts
    for raw in days.split(","):
        if not raw.lstrip("-").isdigit() or raw in ("0", "-0"):
            raise RecurrenceRuleInvalid("BYMONTHDAY must be integers other than 0")
        if abs(int(raw)) > longest:
            raise RecurrenceRuleInvalid(f"day {raw} never occurs in the chosen months")


def _template(value: Any) -> dict[str, Any]:
    if not isinstance(value, dict) or set(value) - set(_TEMPLATE_KEYS):
        raise InvalidInput(f"template is an object with: {', '.join(_TEMPLATE_KEYS)}")
    if "title" not in value:
        raise InvalidInput("template.title is required")
    out = dict(value)
    if "due_offset_days" in out:
        _int("due_offset_days", out["due_offset_days"], low=0)
    if "assignees" in out:
        ids = out["assignees"]
        if not isinstance(ids, list) or len(ids) > 20 or not all(isinstance(i, str) for i in ids):
            raise InvalidInput("template.assignees is a list of at most 20 person ids")
        for i in ids:
            try:
                uuid.UUID(i)
            except ValueError as exc:
                raise InvalidInput("template.assignees holds a bad person id") from exc
    if "entity_id" in out and out["entity_id"] is not None:
        out["entity_id"] = str(out["entity_id"])
    return out


def _view(row: Mapping[Any, Any]) -> dict[str, Any]:
    keys = ("rrule", "dtstart", "until", "materialized_until", "active", "template", "created_at", "updated_at", "row_version")
    out: dict[str, Any] = {"id": str(row["id"]), "production_id": str(row["production_id"])}
    out.update({k: _jsonable(row[k]) for k in keys})
    return out


def _row(conn: Connection, recurrence_id: uuid.UUID, *, lock: bool = False) -> Mapping[Any, Any]:
    q = select(t.task_recurrence).where(t.task_recurrence.c.id == recurrence_id)
    row = conn.execute(q.with_for_update() if lock else q).mappings().first()
    if row is None:
        raise RecurrenceNotFound(str(recurrence_id))
    return row


def create(engine: Engine, production_id: uuid.UUID, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.task.recurrence.create``: ``rrule`` (e.g. ``FREQ=WEEKLY;BYDAY=MO``), ``dtstart``, optional ``until`` and a
    ``template`` (the task's fields; ``{date}`` in the title becomes the occurrence date, ``due_offset_days``, ``assignees``)."""
    actor = actor or os_actor()
    start = _date("dtstart", params.get("dtstart"))
    until = None if params.get("until") is None else _date("until", params["until"])
    if until is not None and until < start:
        raise InvalidInput("until is before dtstart")
    parse_rule(params.get("rrule"), start)
    template = _template(params.get("template"))
    try:
        with uow(engine, actor) as u:
            _require_member(u.conn, production_id, actor, tk.WRITE_ROLES)
            rid, now = uuid7(), func.now()
            u.conn.execute(
                insert(t.task_recurrence).values(
                    id=rid, production_id=production_id, template=template, rrule=str(params["rrule"]).strip(), dtstart=start, until=until,
                    active=True, created_at=now, updated_at=now, created_by=actor.ref, updated_by=actor.ref, row_version=1,
                )
            )
            u.audit("task.recurrence.created", "task_recurrence", rid, production_id=production_id,
                    change={"rrule": {"old": None, "new": str(params["rrule"]).strip()}, "dtstart": {"old": None, "new": start.isoformat()}},
                    command_id="backlot.task.recurrence.create")  # fmt: skip
            return _view(_row(u.conn, rid))
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def update_recurrence(engine: Engine, recurrence_id: uuid.UUID, row_version: int, changes: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.task.recurrence.update``: the rule, ``until`` and the template; only instances not created yet are affected.
    ``dtstart`` can change only before the first instance exists."""
    actor = actor or os_actor()
    _int("row_version", row_version, low=1)
    bad = sorted(set(changes) - {"rrule", "dtstart", "until", "template"})
    if bad or not changes:
        raise InvalidInput(f"cannot change: {', '.join(bad)}" if bad else "nothing to change")
    try:
        with uow(engine, actor) as u:
            row = _row(u.conn, recurrence_id, lock=True)
            _require_member(u.conn, row["production_id"], actor, tk.WRITE_ROLES)
            if row["row_version"] != row_version:
                raise ConflictStaleVersion(f"current version is {row['row_version']}")
            values: dict[str, Any] = {}
            if "dtstart" in changes:
                if row["materialized_until"] is not None:
                    raise InvalidInput("dtstart cannot change once instances exist; stop this rule and make a new one")
                values["dtstart"] = _date("dtstart", changes["dtstart"])
            if "until" in changes:
                values["until"] = None if changes["until"] is None else _date("until", changes["until"])
            if "template" in changes:
                values["template"] = _template(changes["template"])
            start = values.get("dtstart", row["dtstart"])
            if "rrule" in changes or "dtstart" in values:
                rule = changes.get("rrule", row["rrule"])
                parse_rule(rule, start)
                values["rrule"] = str(rule).strip()
            if values.get("until", row["until"]) is not None and values.get("until", row["until"]) < start:
                raise InvalidInput("until is before dtstart")
            diff = {k: {"old": _jsonable(row[k]), "new": _jsonable(v)} for k, v in values.items() if k != "template" and row[k] != v}
            if "template" in values and values["template"] != row["template"]:
                diff["template"] = {"old": "changed", "new": "changed"}
            if values:
                u.conn.execute(
                    update(t.task_recurrence).where(t.task_recurrence.c.id == recurrence_id)
                    .values(**values, updated_at=func.now(), updated_by=actor.ref, row_version=row_version + 1)
                )  # fmt: skip
            if diff:
                u.audit("task.recurrence.updated", "task_recurrence", recurrence_id, production_id=row["production_id"], change=diff, command_id="backlot.task.recurrence.update")
            return _view(_row(u.conn, recurrence_id))
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def stop(engine: Engine, recurrence_id: uuid.UUID, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.task.recurrence.stop``: no more instances; the ones created stay."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            row = _row(u.conn, recurrence_id, lock=True)
            _require_member(u.conn, row["production_id"], actor, tk.WRITE_ROLES)
            if row["active"]:
                u.conn.execute(
                    update(t.task_recurrence).where(t.task_recurrence.c.id == recurrence_id)
                    .values(active=False, updated_at=func.now(), updated_by=actor.ref, row_version=row["row_version"] + 1)
                )  # fmt: skip
                u.audit("task.recurrence.stopped", "task_recurrence", recurrence_id, production_id=row["production_id"], command_id="backlot.task.recurrence.stop")
            return _view(_row(u.conn, recurrence_id))
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def list_recurrences(engine: Engine, production_id: uuid.UUID, actor: Actor | None = None) -> list[dict[str, Any]]:
    """``backlot.task.recurrence.list``: the rules of a production (members only)."""
    actor = actor or os_actor()
    try:
        with engine.connect() as conn:
            _require_member(conn, production_id, actor, None)
            rows = conn.execute(select(t.task_recurrence).where(t.task_recurrence.c.production_id == production_id).order_by(t.task_recurrence.c.created_at)).mappings()
            return [_view(r) for r in rows]
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


def occurrences(rule: str, dtstart: date, first: date, last: date, until: date | None = None) -> list[date]:
    """The dates of the rule in ``first..last`` (inclusive), never later than ``until``."""
    if last < first:
        return []
    end = min(last, until) if until is not None else last
    if end < first:
        return []
    rule_obj = parse_rule(rule, dtstart)
    found = rule_obj.between(datetime.combine(first, time.min), datetime.combine(end, time.max), inc=True)
    return [d.date() for d in found]


def materialize(engine: Engine, recurrence_id: uuid.UUID, today: date | None = None, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.task.recurrence.materialize``: create the instances from ``materialized_until`` for the next 30 days. Safe to
    repeat: an existing ``(recurrence, date)`` is never created twice. Returns the recurrence and the new tasks."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            return _materialize(u, recurrence_id, today)
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def _materialize(u: Uow, recurrence_id: uuid.UUID, today: date | None) -> dict[str, Any]:
    row = _row(u.conn, recurrence_id, lock=True)  # one materialiser at a time per rule
    _require_member(u.conn, row["production_id"], u.actor, tk.WRITE_ROLES)
    if not row["active"]:
        return {"recurrence": _view(row), "tasks": []}
    day = today or u.conn.execute(select(func.current_date())).scalar_one()
    horizon = day + timedelta(days=HORIZON_DAYS)
    first = row["dtstart"] if row["materialized_until"] is None else max(row["dtstart"], row["materialized_until"] + timedelta(days=1))
    dates = occurrences(row["rrule"], row["dtstart"], first, horizon, row["until"])
    if len(dates) > MAX_OCCURRENCES:
        raise RecurrenceRuleInvalid(f"{len(dates)} instances at once; start the rule later or shorten it")
    have = {r for r in u.conn.execute(select(t.task.c.occurrence_date).where(t.task.c.recurrence_id == recurrence_id)).scalars()}
    template: dict[str, Any] = row["template"]
    made: list[dict[str, Any]] = []
    for d in dates:
        if d in have:
            continue
        fields = {k: v for k, v in template.items() if k in ("title", "task_type", "description", "priority", "estimate_minutes", "entity_id")}
        fields["title"] = str(template["title"]).replace("{date}", d.isoformat())[:500]
        fields["start_date"] = d
        fields["due_date"] = d + timedelta(days=int(template.get("due_offset_days", 0)))
        if fields.get("entity_id") is not None:
            fields["entity_id"] = uuid.UUID(str(fields["entity_id"]))
        task = tk._create(u, row["production_id"], fields, recurrence=(recurrence_id, d))  # noqa: SLF001 - same package
        for person_id in template.get("assignees", []):
            tk._assign_in(u, uuid.UUID(task["id"]), uuid.UUID(person_id), "assignee")  # noqa: SLF001
        made.append(tk._detail(u.conn, uuid.UUID(task["id"])))  # noqa: SLF001 - with the assignments
    new_until = horizon if row["until"] is None else min(horizon, row["until"])
    if row["materialized_until"] is None or new_until > row["materialized_until"]:
        u.conn.execute(
            update(t.task_recurrence).where(t.task_recurrence.c.id == recurrence_id)
            .values(materialized_until=new_until, updated_at=func.now(), updated_by=u.actor.ref, row_version=row["row_version"] + 1)
        )  # fmt: skip
    if made:
        u.audit("task.recurrence.materialized", "task_recurrence", recurrence_id, production_id=row["production_id"],
                change={"created": {"old": 0, "new": len(made)}}, command_id="backlot.task.recurrence.materialize")  # fmt: skip
    return {"recurrence": _view(_row(u.conn, recurrence_id)), "tasks": made}


def materialize_due(engine: Engine, production_id: uuid.UUID | None = None, today: date | None = None, actor: Actor | None = None) -> int:
    """Materialise every active rule that is behind (start-up, and before a task list). A rule that fails is skipped and the
    others go on: a broken rule must never stop the list from showing. Returns the number of tasks created."""
    actor = actor or os_actor()
    try:
        with engine.connect() as conn:
            day = today or conn.execute(select(func.current_date())).scalar_one()
            q = select(t.task_recurrence.c.id).where(t.task_recurrence.c.active.is_(True))
            q = q.where(t.task_recurrence.c.production_id == production_id) if production_id is not None else q.where(
                t.task_recurrence.c.production_id.in_(
                    select(t.production_member.c.production_id).where(
                        (t.production_member.c.actor_kind == actor.kind) & (t.production_member.c.actor_ref == actor.ref)
                    )
                )
            )
            q = q.where((t.task_recurrence.c.materialized_until.is_(None)) | (t.task_recurrence.c.materialized_until < day + timedelta(days=HORIZON_DAYS)))
            ids = [uuid.UUID(str(r)) for r in conn.execute(q).scalars()]
    except DBAPIError:
        return 0
    created = 0
    for rid in ids:
        try:
            created += len(materialize(engine, rid, day, actor)["tasks"])
        except (BacklotError, DBAPIError):
            continue  # one rule's problem is not the list's
    return created
