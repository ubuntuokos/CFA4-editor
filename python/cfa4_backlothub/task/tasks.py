"""Tasks (G2-05): create, update, retire, delete, bulk create, list, assign, dependencies.

The rules that must never be broken (same production, element type, subtask depth, dependency cycles) are the database's
(migration 0006); this layer checks first where a readable message helps and maps the database's codes. The status changes only
through the workflow (``backlot.task.start`` and the other generated transition commands), never through ``update``.
"""

from __future__ import annotations

import uuid
from collections.abc import Mapping, Sequence
from datetime import date, timedelta
from typing import Any

from sqlalchemy import Connection, Engine, and_, delete, exists, func, insert, or_, select, text, update
from sqlalchemy.exc import DBAPIError, IntegrityError

from cfa4_audit import uuid7

from ..db import schema as t
from ..db.uow import Actor, Uow, os_actor, uow
from ..errors import (
    ConflictStaleVersion,
    EntityNotFound,
    InvalidInput,
    PersonNotFound,
    TaskDatesInvalid,
    TaskInUse,
    TaskNotFound,
    TaskTypeNotFound,
)
from ..production.service import _date, _guard_db, _int, _jsonable, _require_member, _text
from ..workflow import runner
from ..workflow.subjects import ADAPTERS, TASK_STATUS_LIST

WRITE_ROLES = ("owner", "producer", "coordinator")
PRIORITIES = ("low", "normal", "high", "urgent")
ASSIGNMENT_ROLES = ("assignee", "contributor", "reviewer")
DEPENDENCY_KINDS = ("finish_to_start", "start_to_start")
BULK_MAX = 1000
PAGE_MAX = 500
DELETE_WINDOW = timedelta(hours=24)  # a task can be deleted (not just retired) only while it is this young and untouched
_UPDATABLE = ("title", "description", "task_type", "priority", "estimate_minutes", "start_date", "due_date", "entity_id", "parent_task_id")
_TITLE_MAX = 500
_DESCRIPTION_MAX = 20_000
_MINUTES_MAX = 10_000_000


# ---------------------------------------------------------------- reading


def _select() -> Any:
    ts, en = t.status, t.production_entity
    return (
        select(
            t.task, t.task_type.c.code.label("type_code"), ts.c.code.label("status_code"), ts.c.category.label("status_category"),
            en.c.code.label("entity_code"), en.c.name.label("entity_name"), en.c.path.label("entity_path"),
        )
        .join(t.task_type, t.task_type.c.id == t.task.c.task_type_id)
        .join(ts, ts.c.id == t.task.c.status_id)
        .outerjoin(en, en.c.id == t.task.c.entity_id)
    )  # fmt: skip


_KEYS = ("title", "description", "priority", "estimate_minutes", "start_date", "due_date", "actual_start_at", "actual_end_at",
         "occurrence_date", "retired_at", "created_at", "updated_at", "created_by", "updated_by", "row_version")  # fmt: skip


def view(row: Mapping[Any, Any]) -> dict[str, Any]:
    out: dict[str, Any] = {"id": str(row["id"]), "production_id": str(row["production_id"])}
    out.update({k: _jsonable(row[k]) for k in _KEYS})
    out.update(
        task_type=row["type_code"], status=row["status_code"], status_category=row["status_category"],
        entity_id=str(row["entity_id"]) if row["entity_id"] else None,
        entity=None if row["entity_id"] is None else {"code": row["entity_code"], "name": row["entity_name"], "path": row["entity_path"]},
        parent_task_id=str(row["parent_task_id"]) if row["parent_task_id"] else None,
        recurrence_id=str(row["recurrence_id"]) if row["recurrence_id"] else None,
    )  # fmt: skip
    return out


def load_row(conn: Connection, task_id: uuid.UUID) -> Mapping[Any, Any]:
    row = conn.execute(_select().where(t.task.c.id == task_id)).mappings().first()
    if row is None:
        raise TaskNotFound(str(task_id))
    return row


def _detail(conn: Connection, task_id: uuid.UUID) -> dict[str, Any]:
    out = view(load_row(conn, task_id))
    out["assignments"] = [
        {"person_id": str(r["person_id"]), "display_name": r["display_name"], "role": r["role"]}
        for r in conn.execute(
            select(t.task_assignment.c.person_id, t.task_assignment.c.role, t.person.c.display_name)
            .join(t.person, t.person.c.id == t.task_assignment.c.person_id)
            .where(t.task_assignment.c.task_id == task_id)
            .order_by(t.task_assignment.c.role, t.person.c.display_name)
        ).mappings()
    ]  # fmt: skip
    deps = t.task_dependency
    out["predecessors"] = [
        {"task_id": str(r["predecessor_id"]), "kind": r["kind"], "lag_days": r["lag_days"]}
        for r in conn.execute(select(deps).where(deps.c.successor_id == task_id).order_by(deps.c.predecessor_id)).mappings()
    ]  # fmt: skip
    out["successors"] = [
        {"task_id": str(r["successor_id"]), "kind": r["kind"], "lag_days": r["lag_days"]}
        for r in conn.execute(select(deps).where(deps.c.predecessor_id == task_id).order_by(deps.c.successor_id)).mappings()
    ]  # fmt: skip
    out["subtask_count"] = int(
        conn.execute(select(func.count()).select_from(t.task).where(and_(t.task.c.parent_task_id == task_id, t.task.c.retired_at.is_(None)))).scalar_one()
    )
    return out


def get_task(engine: Engine, task_id: uuid.UUID, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.task.get``: the task with its assignments, dependencies and subtask count (members only)."""
    actor = actor or os_actor()
    try:
        with engine.connect() as conn:
            row = load_row(conn, task_id)
            _require_member(conn, row["production_id"], actor, None)
            return _detail(conn, task_id)
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


def list_types(engine: Engine, include_retired: bool = False) -> list[dict[str, Any]]:
    """``backlot.task.type.list``: the configurable task types."""
    q = select(t.task_type).order_by(t.task_type.c.ordinal, t.task_type.c.code)
    if not include_retired:
        q = q.where(t.task_type.c.retired_at.is_(None))
    try:
        with engine.connect() as conn:
            return [
                {"code": r["code"], "label_key": r["label_key"], "color": r["color"], "ordinal": r["ordinal"],
                 "default_workflow_code": r["default_workflow_code"], "applies_to_entity_type_id": str(r["applies_to_entity_type_id"]) if r["applies_to_entity_type_id"] else None}
                for r in conn.execute(q).mappings()
            ]  # fmt: skip
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


# ---------------------------------------------------------------- validation


def _type_id(conn: Connection, code: Any) -> uuid.UUID:
    if not isinstance(code, str):
        raise InvalidInput("task_type must be a task type code")
    row = conn.execute(select(t.task_type.c.id, t.task_type.c.retired_at).where(t.task_type.c.code == code)).first()
    if row is None:
        raise TaskTypeNotFound(code)
    if row[1] is not None:
        raise InvalidInput(f"task type {code!r} is retired")
    return uuid.UUID(str(row[0]))


def _opt_uuid(name: str, value: Any) -> uuid.UUID | None:
    if value is None:
        return None
    if isinstance(value, uuid.UUID):
        return value
    raise InvalidInput(f"{name} must be a uuid")


def _fields(conn: Connection, values: Mapping[str, Any]) -> dict[str, Any]:
    """Validate the writable fields that are present; returns column values."""
    out: dict[str, Any] = {}
    if "title" in values:
        out["title"] = _text("title", values["title"], max_len=_TITLE_MAX)
    if "description" in values:
        out["description"] = None if values["description"] is None else _text("description", values["description"], max_len=_DESCRIPTION_MAX, allow_empty=True)
    if "task_type" in values:
        out["task_type_id"] = _type_id(conn, values["task_type"])
    if "priority" in values:
        if values["priority"] not in PRIORITIES:
            raise InvalidInput(f"priority must be one of: {', '.join(PRIORITIES)}")
        out["priority"] = values["priority"]
    if "estimate_minutes" in values:
        out["estimate_minutes"] = None if values["estimate_minutes"] is None else _int("estimate_minutes", values["estimate_minutes"], low=0)
        if out["estimate_minutes"] is not None and out["estimate_minutes"] > _MINUTES_MAX:
            raise InvalidInput("estimate_minutes is too large")
    for name in ("start_date", "due_date"):
        if name in values:
            out[name] = None if values[name] is None else _date(name, values[name])
    if "entity_id" in values:
        out["entity_id"] = _opt_uuid("entity_id", values["entity_id"])
    if "parent_task_id" in values:
        out["parent_task_id"] = _opt_uuid("parent_task_id", values["parent_task_id"])
    return out


def _check_dates(start: date | None, due: date | None) -> None:
    if start is not None and due is not None and due < start:
        raise TaskDatesInvalid("due_date is before start_date")


def _audit_value(value: Any) -> Any:
    return _jsonable(value)


def _first_status(conn: Connection) -> uuid.UUID:
    row = conn.execute(
        select(t.status.c.id).join(t.status_list, t.status_list.c.id == t.status.c.status_list_id)
        .where(t.status_list.c.code == TASK_STATUS_LIST).order_by(t.status.c.ordinal).limit(1)
    ).first()  # fmt: skip
    if row is None:
        raise InvalidInput("the task status list is missing")
    return uuid.UUID(str(row[0]))


# ---------------------------------------------------------------- commands


def create_task(engine: Engine, production_id: uuid.UUID, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.task.create``: ``title`` (+ ``task_type`` default ``general``, ``entity_id``, ``parent_task_id``, ``description``,
    ``priority``, ``estimate_minutes``, ``start_date``, ``due_date``). It starts in the first status of the task flow."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            _require_member(u.conn, production_id, actor, WRITE_ROLES)
            return _create(u, production_id, params)
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def _create(u: Uow, production_id: uuid.UUID, params: Mapping[str, Any], *, recurrence: tuple[uuid.UUID, date] | None = None) -> dict[str, Any]:
    values = {"task_type": "general", **{k: v for k, v in params.items() if k in _UPDATABLE}}
    cols = _fields(u.conn, values)
    if "title" not in cols:
        raise InvalidInput("title is required")
    _check_dates(cols.get("start_date"), cols.get("due_date"))
    tid, now = uuid7(), func.now()
    extra: dict[str, Any] = {}
    if recurrence is not None:
        extra = {"recurrence_id": recurrence[0], "occurrence_date": recurrence[1]}
    u.conn.execute(
        insert(t.task).values(
            id=tid, production_id=production_id, status_id=_first_status(u.conn), created_at=now, updated_at=now, created_by=u.actor.ref,
            updated_by=u.actor.ref, row_version=1, **cols, **extra,
        )
    )
    # Bind to the flow now, so "time in this status" starts at creation and not at the first edit (G2-04 section 4).
    adapter = ADAPTERS["task"]
    subject = adapter.lock(u.conn, tid)
    runner._bind(u.conn, subject, runner.find_active_definition(u.conn, subject))  # noqa: SLF001 - the engine's own helper
    row = load_row(u.conn, tid)
    change = {k: {"old": None, "new": _audit_value(v)} for k, v in view(row).items()
              if k in ("title", "task_type", "priority", "estimate_minutes", "start_date", "due_date", "entity_id", "parent_task_id") and v is not None}  # fmt: skip
    u.audit("task.created", "task", tid, production_id=production_id, entity_path=row["entity_path"], task_id=tid, change=change, command_id="backlot.task.create")
    return _detail(u.conn, tid)


def bulk_create(engine: Engine, production_id: uuid.UUID, params: Mapping[str, Any], actor: Actor | None = None) -> list[dict[str, Any]]:
    """``backlot.task.bulk_create``: one task type on many elements, in one transaction (one audit event per task).

    Elements: ``entity_ids`` (a list), or ``under_entity_id`` + ``entity_type`` (every element of that type below it, e.g. all the
    shots of SQ010). ``title`` may contain ``{code}`` and ``{name}``; the default is ``<task type> <code>``."""
    actor = actor or os_actor()
    ids = params.get("entity_ids")
    under = params.get("under_entity_id")
    if (ids is None) == (under is None):
        raise InvalidInput("give entity_ids, or under_entity_id with entity_type")
    task_type = params.get("task_type")
    if not isinstance(task_type, str):
        raise InvalidInput("task_type is required")
    template = params.get("title")
    if template is not None and (not isinstance(template, str) or len(template) > 200):
        raise InvalidInput("title must be a text of at most 200 characters")
    shared = {k: v for k, v in params.items() if k in ("description", "priority", "estimate_minutes", "start_date", "due_date")}
    try:
        with uow(engine, actor) as u:
            _require_member(u.conn, production_id, actor, WRITE_ROLES)
            entities = _bulk_elements(u.conn, production_id, ids, under, params.get("entity_type"))
            made: list[dict[str, Any]] = []
            for eid, code, name in entities:
                title = (template or f"{task_type} {{code}}").replace("{code}", code).replace("{name}", name)[:_TITLE_MAX]
                made.append(_create(u, production_id, {**shared, "task_type": task_type, "title": title, "entity_id": eid}))
            return made
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def _bulk_elements(conn: Connection, production_id: uuid.UUID, ids: Any, under: Any, type_code: Any) -> list[tuple[uuid.UUID, str, str]]:
    en = t.production_entity
    if ids is not None:
        if not isinstance(ids, Sequence) or isinstance(ids, str) or not ids or len(ids) > BULK_MAX or not all(isinstance(i, uuid.UUID) for i in ids):
            raise InvalidInput(f"entity_ids must be a list of 1..{BULK_MAX} uuids")
        rows = conn.execute(select(en.c.id, en.c.code, en.c.name).where(and_(en.c.id.in_(list(ids)), en.c.production_id == production_id, en.c.retired_at.is_(None)))).all()
        if len(rows) != len(set(ids)):
            raise EntityNotFound("an element is missing, retired or in another production")
        by_id = {uuid.UUID(str(r[0])): (str(r[1]), str(r[2])) for r in rows}
        return [(i, *by_id[i]) for i in dict.fromkeys(ids)]
    if not isinstance(under, uuid.UUID) or not isinstance(type_code, str):
        raise InvalidInput("under_entity_id (uuid) and entity_type (code) are given together")
    top = conn.execute(select(en.c.path).where(and_(en.c.id == under, en.c.production_id == production_id))).first()
    if top is None:
        raise EntityNotFound(str(under))
    rows = conn.execute(
        select(en.c.id, en.c.code, en.c.name).join(t.entity_type, t.entity_type.c.id == en.c.entity_type_id)
        .where(and_(en.c.production_id == production_id, en.c.retired_at.is_(None), t.entity_type.c.code == type_code,
                    text("backlot.production_entity.path <@ text2ltree(:top) AND backlot.production_entity.id <> :under").bindparams(top=str(top[0]), under=under)))
        .order_by(en.c.path).limit(BULK_MAX + 1)
    ).all()  # fmt: skip
    if len(rows) > BULK_MAX:
        raise InvalidInput(f"more than {BULK_MAX} elements; narrow the selection")
    if not rows:
        raise EntityNotFound(f"no {type_code} element below {under}")
    return [(uuid.UUID(str(r[0])), str(r[1]), str(r[2])) for r in rows]


def update_task(engine: Engine, task_id: uuid.UUID, row_version: int, changes: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.task.update``: the fields of a task; each changed field is audited with its old and new value. The status is not
    one of them: it changes only through the workflow."""
    actor = actor or os_actor()
    _int("row_version", row_version, low=1)
    bad = sorted(set(changes) - set(_UPDATABLE))
    if bad or not changes:
        raise InvalidInput(f"cannot change: {', '.join(bad)}" if bad else "nothing to change")
    try:
        with uow(engine, actor) as u:
            row = load_row(u.conn, task_id)
            _require_member(u.conn, row["production_id"], actor, WRITE_ROLES)
            u.conn.execute(select(t.task.c.id).where(t.task.c.id == task_id).with_for_update())
            row = load_row(u.conn, task_id)
            if row["row_version"] != row_version:
                raise ConflictStaleVersion(f"current version is {row['row_version']}")
            cols = _fields(u.conn, changes)
            _check_dates(cols.get("start_date", row["start_date"]), cols.get("due_date", row["due_date"]))
            before = view(row)
            changed = {k: v for k, v in cols.items() if row[k] != v}
            if changed:
                u.conn.execute(
                    update(t.task).where(t.task.c.id == task_id)
                    .values(**changed, updated_at=func.now(), updated_by=actor.ref, row_version=row_version + 1)
                )  # fmt: skip
            after_row = load_row(u.conn, task_id)
            after = view(after_row)
            diff = {k: {"old": before[k], "new": after[k]} for k in ("title", "description", "task_type", "priority", "estimate_minutes", "start_date", "due_date", "entity_id", "parent_task_id") if before[k] != after[k]}  # fmt: skip
            if diff:
                u.audit("task.updated", "task", task_id, production_id=row["production_id"], entity_path=after_row["entity_path"], task_id=task_id, change=diff, command_id="backlot.task.update")
            return _detail(u.conn, task_id)
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def retire_task(engine: Engine, task_id: uuid.UUID, retired: bool = True, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.task.retire``: take a task out of the lists (or bring it back). Its subtasks must be retired first."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            row = load_row(u.conn, task_id)
            _require_member(u.conn, row["production_id"], actor, WRITE_ROLES)
            u.conn.execute(select(t.task.c.id).where(t.task.c.id == task_id).with_for_update())
            row = load_row(u.conn, task_id)
            if retired and row["retired_at"] is None:
                open_children = u.conn.execute(
                    select(func.count()).select_from(t.task).where(and_(t.task.c.parent_task_id == task_id, t.task.c.retired_at.is_(None)))
                ).scalar_one()
                if open_children:
                    raise TaskInUse(f"{open_children} subtask(s) are not retired")
            if retired != (row["retired_at"] is not None):
                u.conn.execute(
                    update(t.task).where(t.task.c.id == task_id)
                    .values(retired_at=func.now() if retired else None, updated_at=func.now(), updated_by=actor.ref, row_version=row["row_version"] + 1)
                )  # fmt: skip
                u.audit("task.retired" if retired else "task.restored", "task", task_id, production_id=row["production_id"], entity_path=row["entity_path"], task_id=task_id, command_id="backlot.task.retire")
            return _detail(u.conn, task_id)
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def delete_task(engine: Engine, task_id: uuid.UUID, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.task.delete``: remove a task that is empty (no subtasks, comments, assignments or dependencies), still in a
    planned status and younger than 24 hours; anything else is retired. The audit trail keeps the record."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            row = load_row(u.conn, task_id)
            _require_member(u.conn, row["production_id"], actor, WRITE_ROLES)
            u.conn.execute(select(t.task.c.id).where(t.task.c.id == task_id).with_for_update())
            row = load_row(u.conn, task_id)
            fresh = bool(u.conn.execute(select(t.task.c.created_at > func.now() - DELETE_WINDOW).where(t.task.c.id == task_id)).scalar_one())
            busy = u.conn.execute(
                select(
                    exists().where(t.task.c.parent_task_id == task_id), exists().where(and_(t.comment.c.subject_kind == "task", t.comment.c.subject_id == task_id)),
                    exists().where(t.task_assignment.c.task_id == task_id),
                    exists().where(or_(t.task_dependency.c.predecessor_id == task_id, t.task_dependency.c.successor_id == task_id)),
                )
            ).one()
            if row["status_category"] != "planned" or not fresh or any(busy):
                raise TaskInUse("only an empty, planned task younger than 24 hours can be deleted; retire it instead")
            u.conn.execute(delete(t.workflow_state_period).where(and_(t.workflow_state_period.c.subject_kind == "task", t.workflow_state_period.c.subject_id == task_id)))
            u.conn.execute(delete(t.workflow_instance).where(and_(t.workflow_instance.c.subject_kind == "task", t.workflow_instance.c.subject_id == task_id)))
            u.conn.execute(delete(t.task).where(t.task.c.id == task_id))
            u.audit("task.deleted", "task", task_id, production_id=row["production_id"], entity_path=row["entity_path"], task_id=task_id,
                    change={"title": {"old": row["title"], "new": None}}, command_id="backlot.task.delete")  # fmt: skip
            return {"id": str(task_id), "deleted": True}
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


# ---------------------------------------------------------------- assignments


def _person(conn: Connection, person_id: Any) -> uuid.UUID:
    if not isinstance(person_id, uuid.UUID):
        raise InvalidInput("person_id must be a uuid")
    row = conn.execute(select(t.person.c.retired_at).where(t.person.c.id == person_id)).first()
    if row is None:
        raise PersonNotFound(str(person_id))
    if row[0] is not None:
        raise InvalidInput("the person is retired")
    return person_id


def _assign_in(u: Uow, task_id: uuid.UUID, person_id: uuid.UUID, role: str) -> None:
    row = load_row(u.conn, task_id)
    _person(u.conn, person_id)
    a = t.task_assignment
    if u.conn.execute(select(a.c.task_id).where(and_(a.c.task_id == task_id, a.c.person_id == person_id, a.c.role == role))).first() is None:
        u.conn.execute(insert(a).values(task_id=task_id, person_id=person_id, role=role, created_at=func.now(), created_by=u.actor.ref))
        u.audit("task.assigned", "task", task_id, production_id=row["production_id"], entity_path=row["entity_path"], task_id=task_id,
                change={"assignment": {"old": None, "new": {"person_id": str(person_id), "role": role}}}, command_id="backlot.task.assign")  # fmt: skip


def assign(engine: Engine, task_id: uuid.UUID, person_id: uuid.UUID, role: str = "assignee", actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.task.assign``: give a task to a person with a role (assignee, contributor, reviewer)."""
    actor = actor or os_actor()
    if role not in ASSIGNMENT_ROLES:
        raise InvalidInput(f"role must be one of: {', '.join(ASSIGNMENT_ROLES)}")
    try:
        with uow(engine, actor) as u:
            row = load_row(u.conn, task_id)
            _require_member(u.conn, row["production_id"], actor, WRITE_ROLES)
            _assign_in(u, task_id, person_id, role)
            return _detail(u.conn, task_id)
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def unassign(engine: Engine, task_id: uuid.UUID, person_id: uuid.UUID, role: str = "assignee", actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.task.unassign``: take the role away from the person."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            row = load_row(u.conn, task_id)
            _require_member(u.conn, row["production_id"], actor, WRITE_ROLES)
            a = t.task_assignment
            done = u.conn.execute(delete(a).where(and_(a.c.task_id == task_id, a.c.person_id == person_id, a.c.role == role)))
            if done.rowcount:
                u.audit("task.unassigned", "task", task_id, production_id=row["production_id"], entity_path=row["entity_path"], task_id=task_id,
                        change={"assignment": {"old": {"person_id": str(person_id), "role": role}, "new": None}}, command_id="backlot.task.unassign")  # fmt: skip
            return _detail(u.conn, task_id)
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


# ---------------------------------------------------------------- dependencies


def add_dependency(engine: Engine, predecessor_id: uuid.UUID, successor_id: uuid.UUID, kind: str = "finish_to_start", lag_days: int = 0, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.task.dependency.add``: the successor may start after the predecessor finished (or started, ``start_to_start``),
    plus ``lag_days``. A dependency that would close a cycle is refused (``TASK_DEPENDENCY_CYCLE``)."""
    actor = actor or os_actor()
    if kind not in DEPENDENCY_KINDS:
        raise InvalidInput(f"kind must be one of: {', '.join(DEPENDENCY_KINDS)}")
    if isinstance(lag_days, bool) or not isinstance(lag_days, int) or not -3650 <= lag_days <= 3650:
        raise InvalidInput("lag_days must be an integer of -3650..3650")
    try:
        with uow(engine, actor) as u:
            succ = load_row(u.conn, successor_id)
            load_row(u.conn, predecessor_id)
            _require_member(u.conn, succ["production_id"], actor, WRITE_ROLES)
            d = t.task_dependency
            if u.conn.execute(select(d.c.kind).where(and_(d.c.predecessor_id == predecessor_id, d.c.successor_id == successor_id))).first() is not None:
                raise InvalidInput("the dependency exists already")
            u.conn.execute(insert(d).values(predecessor_id=predecessor_id, successor_id=successor_id, kind=kind, lag_days=lag_days, created_at=func.now(), created_by=actor.ref))
            u.audit("task.dependency.added", "task", successor_id, production_id=succ["production_id"], entity_path=succ["entity_path"], task_id=successor_id,
                    change={"dependency": {"old": None, "new": {"predecessor_id": str(predecessor_id), "kind": kind, "lag_days": lag_days}}}, command_id="backlot.task.dependency.add")  # fmt: skip
            return _detail(u.conn, successor_id)
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def remove_dependency(engine: Engine, predecessor_id: uuid.UUID, successor_id: uuid.UUID, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.task.dependency.remove``."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            succ = load_row(u.conn, successor_id)
            _require_member(u.conn, succ["production_id"], actor, WRITE_ROLES)
            d = t.task_dependency
            old = u.conn.execute(select(d).where(and_(d.c.predecessor_id == predecessor_id, d.c.successor_id == successor_id))).mappings().first()
            if old is not None:
                u.conn.execute(delete(d).where(and_(d.c.predecessor_id == predecessor_id, d.c.successor_id == successor_id)))
                u.audit("task.dependency.removed", "task", successor_id, production_id=succ["production_id"], entity_path=succ["entity_path"], task_id=successor_id,
                        change={"dependency": {"old": {"predecessor_id": str(predecessor_id), "kind": old["kind"], "lag_days": old["lag_days"]}, "new": None}}, command_id="backlot.task.dependency.remove")  # fmt: skip
            return _detail(u.conn, successor_id)
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


# ---------------------------------------------------------------- listing


def list_tasks(engine: Engine, params: Mapping[str, Any] | None = None, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.task.list``: tasks of the productions the actor is a member of.

    Filters: ``production_id``, ``entity_id``, ``under_entity_id`` (that element and everything below it), ``status`` (code),
    ``status_category``, ``assignee_person_id``, ``mine`` (assigned to me), ``task_type``, ``parent_task_id``, ``top_level``,
    ``due_before``, ``due_from``, ``open`` (not finished or cancelled), ``overdue``, ``include_retired``, ``limit``, ``offset``. Returns ``{"tasks": [...], "total": n}``."""
    actor = actor or os_actor()
    p = dict(params or {})
    limit = _int("limit", p.get("limit", 100), low=1)
    offset = _int("offset", p.get("offset", 0), low=0)
    if limit > PAGE_MAX:
        raise InvalidInput(f"limit is at most {PAGE_MAX}")
    tk, st = t.task, t.status
    where: list[Any] = [
        exists().where(and_(t.production_member.c.production_id == tk.c.production_id, t.production_member.c.actor_kind == actor.kind, t.production_member.c.actor_ref == actor.ref))
    ]
    if not p.get("include_retired"):
        where.append(tk.c.retired_at.is_(None))
    for key, col in (("production_id", tk.c.production_id), ("entity_id", tk.c.entity_id), ("parent_task_id", tk.c.parent_task_id)):
        if p.get(key) is not None:
            where.append(col == _opt_uuid(key, p[key]))
    if p.get("top_level"):
        where.append(tk.c.parent_task_id.is_(None))
    if p.get("status"):
        where.append(st.c.code == str(p["status"]))
    if p.get("status_category"):
        where.append(st.c.category == str(p["status_category"]))
    if p.get("task_type"):
        where.append(t.task_type.c.code == str(p["task_type"]))
    if p.get("due_before"):
        where.append(tk.c.due_date < _date("due_before", p["due_before"]))
    if p.get("due_from"):
        where.append(tk.c.due_date >= _date("due_from", p["due_from"]))
    if p.get("open"):
        where.append(st.c.category.notin_(("closed", "cancelled")))
    if p.get("overdue"):
        where.append(and_(tk.c.due_date < func.current_date(), st.c.category.notin_(("closed", "cancelled"))))
    if p.get("under_entity_id") is not None:
        top = _opt_uuid("under_entity_id", p["under_entity_id"])
        sub, root = t.production_entity.alias("sub"), t.production_entity.alias("root")
        under = select(sub.c.id).where(sub.c.path.op("<@")(select(root.c.path).where(root.c.id == top).scalar_subquery()))
        where.append(tk.c.entity_id.in_(under))
    person_id = _opt_uuid("assignee_person_id", p.get("assignee_person_id"))
    try:
        with engine.connect() as conn:
            if p.get("mine"):
                mine = conn.execute(select(t.person.c.id).where(t.person.c.os_user_ref == actor.ref)).first()
                person_id = uuid.UUID(str(mine[0])) if mine else uuid.UUID(int=0)  # no person yet: nothing is "mine"
            if person_id is not None:
                where.append(exists().where(and_(t.task_assignment.c.task_id == tk.c.id, t.task_assignment.c.person_id == person_id)))
            total = conn.execute(
                select(func.count()).select_from(tk.join(st, st.c.id == tk.c.status_id).join(t.task_type, t.task_type.c.id == tk.c.task_type_id)).where(and_(*where))
            ).scalar_one()
            rows = conn.execute(
                _select().where(and_(*where)).order_by(tk.c.due_date.asc().nulls_last(), tk.c.created_at, tk.c.id).limit(limit).offset(offset)
            ).mappings().all()  # fmt: skip
            return {"tasks": [view(r) for r in rows], "total": int(total)}
    except DBAPIError as exc:
        raise _guard_db(exc) from exc
