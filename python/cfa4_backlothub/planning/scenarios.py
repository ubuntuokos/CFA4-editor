"""Schedule scenarios (G2-15 3.2): "what if" plans kept as differences from the live plan; applied only by an explicit accept.

The load, conflicts, forecast commands take ``scenario`` and read the live plan with these differences laid over it. Accepting writes
the live plan in ONE transaction with the rules of the task commands, or nothing at all: if any task changed since the scenario took
it over (``base_row_version``), or is closed, ``SCHEDULE_SCENARIO_STALE`` lists them and no part is applied.
"""

from __future__ import annotations

import uuid
from collections.abc import Mapping
from datetime import date
from typing import Any

from sqlalchemy import Connection, Engine, delete, func, insert, select, text, update
from sqlalchemy.exc import DBAPIError, IntegrityError

from cfa4_audit import uuid7

from ..db import schema as t
from ..db.uow import Actor, os_actor, uow
from ..errors import InvalidInput, PersonNotFound, ScheduleScenarioNotFound, ScheduleScenarioNotOpen, ScheduleScenarioStale, TaskDatesInvalid, TaskNotFound
from ..production.service import _date, _guard_db, _int, _jsonable, _require_member, _text
from ..task import tasks as tk
from ..task.tasks import WRITE_ROLES
from . import load

_LIST_MAX = 200
_ITEMS_MAX = 5000  # tasks and assignments one scenario may hold


def _view(row: Mapping[Any, Any]) -> dict[str, Any]:
    return {k: _jsonable(row[k]) for k in ("id", "production_id", "name", "note", "state", "accepted_at", "created_at", "updated_at", "row_version")}


def _scenario(conn: Connection, scenario_id: Any, *, lock: bool = False) -> Mapping[Any, Any]:
    if not isinstance(scenario_id, uuid.UUID):
        raise InvalidInput("scenario_id must be a uuid")
    q = select(t.schedule_scenario).where(t.schedule_scenario.c.id == scenario_id)
    row = conn.execute(q.with_for_update() if lock else q).mappings().first()
    if row is None:
        raise ScheduleScenarioNotFound(str(scenario_id))
    return row


def _open(conn: Connection, scenario_id: Any, actor: Actor, *, lock: bool = False) -> Mapping[Any, Any]:
    row = _scenario(conn, scenario_id, lock=lock)
    _require_member(conn, row["production_id"], actor, WRITE_ROLES)
    if row["state"] != "open":
        raise ScheduleScenarioNotOpen(row["state"])
    return row


def create(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.schedule.scenario.create``: ``production_id``, ``name`` (unique in the production), optional ``note``."""
    actor = actor or os_actor()
    pid = params.get("production_id")
    if not isinstance(pid, uuid.UUID):
        raise InvalidInput("production_id must be a uuid")
    name = _text("name", params.get("name"), max_len=200)
    note = None if params.get("note") is None else _text("note", params["note"], max_len=2000)
    try:
        with uow(engine, actor) as u:
            from .schedule import _production

            _production(u.conn, pid)
            _require_member(u.conn, pid, actor, WRITE_ROLES)
            sid, now = uuid7(), func.now()
            u.conn.execute(
                insert(t.schedule_scenario).values(
                    id=sid, production_id=pid, name=name, note=note, state="open", created_at=now, updated_at=now,
                    created_by=actor.ref, updated_by=actor.ref, row_version=1,
                )
            )  # fmt: skip
            u.audit("schedule_scenario.created", "schedule_scenario", sid, production_id=pid, change={"name": name}, command_id="backlot.schedule.scenario.create")
            return _view(_scenario(u.conn, sid))
    except IntegrityError as exc:
        if "schedule_scenario_production_id_name_key" in str(exc.orig):
            raise InvalidInput("a scenario with that name exists in the production") from exc
        raise _guard_db(exc) from exc
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


def _items(conn: Connection, scenario_id: uuid.UUID) -> int:
    return int(conn.execute(text("SELECT (SELECT count(*) FROM backlot.schedule_scenario_task WHERE scenario_id = :s) + (SELECT count(*) FROM backlot.schedule_scenario_assignment WHERE scenario_id = :s)"), {"s": scenario_id}).scalar_one())


def set_task(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.schedule.scenario.set_task``: ``scenario_id``, ``task_id`` and any of ``start_date``, ``due_date``,
    ``estimate_minutes`` (a field not given stays as the live plan has it). The task's version is noted on the first change."""
    actor = actor or os_actor()
    task_id = params.get("task_id")
    if not isinstance(task_id, uuid.UUID):
        raise InvalidInput("task_id must be a uuid")
    fields: dict[str, Any] = {}
    if params.get("start_date") is not None:
        fields["start_date"] = _date("start_date", params["start_date"])
    if params.get("due_date") is not None:
        fields["due_date"] = _date("due_date", params["due_date"])
    if params.get("estimate_minutes") is not None:
        fields["estimate_minutes"] = _int("estimate_minutes", params["estimate_minutes"], low=0)
    if not fields:
        raise InvalidInput("give start_date, due_date or estimate_minutes")
    try:
        with uow(engine, actor) as u:
            sc = _open(u.conn, params.get("scenario_id"), actor, lock=True)
            row = tk.load_row(u.conn, task_id)
            if row["production_id"] != sc["production_id"]:
                raise TaskNotFound(str(task_id))
            have = u.conn.execute(select(t.schedule_scenario_task).where(t.schedule_scenario_task.c.scenario_id == sc["id"], t.schedule_scenario_task.c.task_id == task_id)).mappings().first()
            if have is None and _items(u.conn, sc["id"]) >= _ITEMS_MAX:
                raise InvalidInput(f"a scenario holds at most {_ITEMS_MAX} changes")
            start = fields.get("start_date", have["start_date"] if have else None) or row["start_date"]
            due = fields.get("due_date", have["due_date"] if have else None) or row["due_date"]
            if start is not None and due is not None and due < start:
                raise TaskDatesInvalid("due_date is before start_date")
            if have is None:
                u.conn.execute(insert(t.schedule_scenario_task).values(scenario_id=sc["id"], task_id=task_id, base_row_version=row["row_version"], **fields))
            else:
                u.conn.execute(update(t.schedule_scenario_task).where(t.schedule_scenario_task.c.scenario_id == sc["id"], t.schedule_scenario_task.c.task_id == task_id).values(**fields))
            u.conn.execute(update(t.schedule_scenario).where(t.schedule_scenario.c.id == sc["id"]).values(updated_at=func.now(), updated_by=actor.ref, row_version=sc["row_version"] + 1))
            u.audit("schedule_scenario.task_set", "schedule_scenario", sc["id"], production_id=sc["production_id"], task_id=task_id,
                    change={k: _jsonable(v) for k, v in fields.items()}, command_id="backlot.schedule.scenario.set_task")  # fmt: skip
            return {"scenario_id": str(sc["id"]), "task_id": str(task_id), "base_row_version": (have or {"base_row_version": row["row_version"]})["base_row_version"], **{k: _jsonable(v) for k, v in fields.items()}}
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def set_assignment(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.schedule.scenario.set_assignment``: ``scenario_id``, ``task_id``, ``person_id``, ``op`` (add | remove): who does the
    task in the scenario (the assignee role)."""
    actor = actor or os_actor()
    task_id, person_id, op = params.get("task_id"), params.get("person_id"), params.get("op")
    if not isinstance(task_id, uuid.UUID) or not isinstance(person_id, uuid.UUID):
        raise InvalidInput("task_id and person_id must be uuids")
    if op not in ("add", "remove"):
        raise InvalidInput("op must be add or remove")
    try:
        with uow(engine, actor) as u:
            sc = _open(u.conn, params.get("scenario_id"), actor, lock=True)
            row = tk.load_row(u.conn, task_id)
            if row["production_id"] != sc["production_id"]:
                raise TaskNotFound(str(task_id))
            if u.conn.execute(select(t.person.c.id).where(t.person.c.id == person_id)).first() is None:
                raise PersonNotFound(str(person_id))
            a = t.schedule_scenario_assignment
            if u.conn.execute(select(a.c.op).where(a.c.scenario_id == sc["id"], a.c.task_id == task_id, a.c.person_id == person_id)).first() is None:
                if _items(u.conn, sc["id"]) >= _ITEMS_MAX:
                    raise InvalidInput(f"a scenario holds at most {_ITEMS_MAX} changes")
                u.conn.execute(insert(a).values(scenario_id=sc["id"], task_id=task_id, person_id=person_id, op=op))
            else:
                u.conn.execute(update(a).where(a.c.scenario_id == sc["id"], a.c.task_id == task_id, a.c.person_id == person_id).values(op=op))
            u.audit("schedule_scenario.assignment_set", "schedule_scenario", sc["id"], production_id=sc["production_id"], task_id=task_id,
                    change={"op": op, "person_id": str(person_id)}, command_id="backlot.schedule.scenario.set_assignment")  # fmt: skip
            return {"scenario_id": str(sc["id"]), "task_id": str(task_id), "person_id": str(person_id), "op": op}
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def list_scenarios(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> list[dict[str, Any]]:
    """``backlot.schedule.scenario.list``: the scenarios of a production (``production_id``; optional ``state``), for its members."""
    actor = actor or os_actor()
    pid, state = params.get("production_id"), params.get("state")
    if not isinstance(pid, uuid.UUID):
        raise InvalidInput("production_id must be a uuid")
    if state is not None and state not in ("open", "accepted", "discarded"):
        raise InvalidInput("state must be open, accepted or discarded")
    try:
        with engine.connect() as conn:
            _require_member(conn, pid, actor, None)
            q = select(t.schedule_scenario).where(t.schedule_scenario.c.production_id == pid).order_by(t.schedule_scenario.c.created_at, t.schedule_scenario.c.id).limit(_LIST_MAX)
            if state is not None:
                q = q.where(t.schedule_scenario.c.state == state)
            return [_view(r) for r in conn.execute(q).mappings()]
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


def discard(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.schedule.scenario.discard``: an open scenario is set aside (it stays in the list as ``discarded``)."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            sc = _open(u.conn, params.get("scenario_id"), actor, lock=True)
            u.conn.execute(update(t.schedule_scenario).where(t.schedule_scenario.c.id == sc["id"]).values(state="discarded", updated_at=func.now(), updated_by=actor.ref, row_version=sc["row_version"] + 1))
            u.audit("schedule_scenario.discarded", "schedule_scenario", sc["id"], production_id=sc["production_id"], command_id="backlot.schedule.scenario.discard")
            return _view(_scenario(u.conn, sc["id"]))
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def compare(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.schedule.scenario.compare``: the live plan and the scenario side by side: the changed tasks, the resources that become
    overloaded or free of overload, and the projected finish of each resource (same ``date_from``, ``date_to``, ``as_of`` as the load)."""
    scenario_id = params.get("scenario_id")
    base = {k: v for k, v in params.items() if k not in ("scenario_id", "scenario")}
    try:
        with engine.connect() as conn:
            sc = _scenario(conn, scenario_id)
            changes = [dict(r) for r in conn.execute(text("""SELECT s.task_id, t.title, t.start_date AS old_start, s.start_date AS new_start, t.due_date AS old_due, s.due_date AS new_due,
                       t.estimate_minutes AS old_estimate, s.estimate_minutes AS new_estimate, (s.base_row_version <> t.row_version) AS stale
                       FROM backlot.schedule_scenario_task s JOIN backlot.task t ON t.id = s.task_id WHERE s.scenario_id = :s ORDER BY s.task_id"""), {"s": scenario_id}).mappings()]
    except DBAPIError as exc:
        raise _guard_db(exc) from exc
    base["production_id"] = sc["production_id"]
    live_c = load.conflicts(engine, base, actor)["conflicts"]
    scen_c = load.conflicts(engine, {**base, "scenario": scenario_id}, actor)["conflicts"]

    def key(c: Mapping[str, Any]) -> tuple[Any, ...]:
        return (c["kind"], c.get("resource_id"), c.get("date_from"), c.get("task_id"))

    live_keys, scen_keys = {key(c) for c in live_c}, {key(c) for c in scen_c}
    live_f = {r["resource_id"]: r["projected_finish"] for r in load.forecast(engine, base, actor)["resources"]}
    scen_f = {r["resource_id"]: r["projected_finish"] for r in load.forecast(engine, {**base, "scenario": scenario_id}, actor)["resources"]}
    return {
        "scenario": _view(sc),
        "tasks": [{k: _jsonable(v) if not isinstance(v, (bool, int, type(None))) else v for k, v in c.items() if k != "task_id"} | {"task_id": str(c["task_id"])} for c in changes],
        "new_conflicts": [c for c in scen_c if key(c) not in live_keys],
        "resolved_conflicts": [c for c in live_c if key(c) not in scen_keys],
        "forecast": [{"resource_id": r, "live": live_f.get(r), "scenario": scen_f.get(r)} for r in sorted(set(live_f) | set(scen_f)) if live_f.get(r) != scen_f.get(r)],
    }  # fmt: skip


def accept(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.schedule.scenario.accept``: write the scenario into the live plan, all or nothing. A task that changed since the
    scenario took it over (or is closed) stops the whole accept with ``SCHEDULE_SCENARIO_STALE`` and the list of those tasks."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            sc = _open(u.conn, params.get("scenario_id"), actor, lock=True)
            changes = u.conn.execute(select(t.schedule_scenario_task).where(t.schedule_scenario_task.c.scenario_id == sc["id"]).order_by(t.schedule_scenario_task.c.task_id)).mappings().all()
            stale: list[str] = []
            rows: dict[Any, Mapping[Any, Any]] = {}
            for c in changes:
                u.conn.execute(select(t.task.c.id).where(t.task.c.id == c["task_id"]).with_for_update())
                row = tk.load_row(u.conn, c["task_id"])
                rows[c["task_id"]] = row
                if row["row_version"] != c["base_row_version"] or row["status_category"] in ("closed", "cancelled") or row["retired_at"] is not None:
                    stale.append(str(c["task_id"]))
            if stale:
                raise ScheduleScenarioStale(", ".join(stale))
            for c in changes:
                row = rows[c["task_id"]]
                start, due = c["start_date"] or row["start_date"], c["due_date"] or row["due_date"]
                if start is not None and due is not None and due < start:
                    raise TaskDatesInvalid(f"due_date is before start_date on task {c['task_id']}")
                new: dict[str, Any] = {"start_date": start, "due_date": due, "estimate_minutes": c["estimate_minutes"] if c["estimate_minutes"] is not None else row["estimate_minutes"]}
                diff = {k: {"old": _jsonable(row[k]), "new": _jsonable(v)} for k, v in new.items() if row[k] != v}
                if diff:
                    u.conn.execute(update(t.task).where(t.task.c.id == c["task_id"]).values(**new, updated_at=func.now(), updated_by=actor.ref, row_version=row["row_version"] + 1))
                    u.audit("task.updated", "task", c["task_id"], production_id=sc["production_id"], entity_path=row["entity_path"], task_id=c["task_id"],
                            change={**diff, "via": "scenario", "scenario_id": str(sc["id"])}, command_id="backlot.schedule.scenario.accept")  # fmt: skip
            for a in u.conn.execute(select(t.schedule_scenario_assignment).where(t.schedule_scenario_assignment.c.scenario_id == sc["id"]).order_by(t.schedule_scenario_assignment.c.task_id, t.schedule_scenario_assignment.c.person_id)).mappings():
                ta = t.task_assignment
                if a["op"] == "add":
                    if u.conn.execute(select(ta.c.task_id).where(ta.c.task_id == a["task_id"], ta.c.person_id == a["person_id"], ta.c.role == "assignee")).first() is None:
                        u.conn.execute(insert(ta).values(task_id=a["task_id"], person_id=a["person_id"], role="assignee", created_at=func.now(), created_by=actor.ref))
                        u.audit("task.assigned", "task", a["task_id"], production_id=sc["production_id"], task_id=a["task_id"],
                                change={"assignment": {"old": None, "new": {"person_id": str(a["person_id"]), "role": "assignee"}}, "via": "scenario", "scenario_id": str(sc["id"])},
                                command_id="backlot.schedule.scenario.accept")  # fmt: skip
                else:
                    gone = u.conn.execute(delete(ta).where(ta.c.task_id == a["task_id"], ta.c.person_id == a["person_id"], ta.c.role == "assignee"))
                    if gone.rowcount:
                        u.audit("task.unassigned", "task", a["task_id"], production_id=sc["production_id"], task_id=a["task_id"],
                                change={"assignment": {"old": {"person_id": str(a["person_id"]), "role": "assignee"}, "new": None}, "via": "scenario", "scenario_id": str(sc["id"])},
                                command_id="backlot.schedule.scenario.accept")  # fmt: skip
            u.conn.execute(update(t.schedule_scenario).where(t.schedule_scenario.c.id == sc["id"]).values(state="accepted", accepted_at=func.now(), updated_at=func.now(), updated_by=actor.ref, row_version=sc["row_version"] + 1))
            u.audit("schedule_scenario.accepted", "schedule_scenario", sc["id"], production_id=sc["production_id"], change={"tasks": len(changes)}, command_id="backlot.schedule.scenario.accept")
            return _view(_scenario(u.conn, sc["id"])) | {"applied_tasks": len(changes)}
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


_ = date  # the date type is used in annotations of the callers
