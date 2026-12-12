"""Definition management and instance migration (G2-04 sections 4, 8): ``backlot.wf.*``.

Shared definitions (``production_id`` NULL) are configuration: in M1 any OS user may change them (#42), like the production types.
A production's own override needs the owner or the producer of that production.
"""

from __future__ import annotations

import uuid
from collections.abc import Mapping
from typing import Any

from sqlalchemy import Connection, Engine, and_, func, insert, select, text, update
from sqlalchemy.exc import DBAPIError, IntegrityError

from cfa4_audit import uuid7

from ..db import schema as t
from ..db.uow import Actor, Uow, os_actor, uow
from ..errors import (
    ConflictStaleVersion,
    InvalidInput,
    StatusNotInList,
    WorkflowDefinitionImmutable,
    WorkflowDefinitionInvalid,
    WorkflowDefinitionNotFound,
    WorkflowMigrationUnmappedState,
)
from ..production.service import _guard_db, _jsonable, _require_member
from . import definition as wd
from . import generated, runner
from .subjects import ADAPTERS, TASK_STATUS_LIST, status_codes, status_id_of

_OVERRIDE_ROLES = ("owner", "producer")


def _view(row: Mapping[Any, Any]) -> dict[str, Any]:
    keys = ("code", "version", "target_kind", "state", "row_version", "created_at", "updated_at", "activated_at")
    out: dict[str, Any] = {k: _jsonable(row[k]) for k in keys}
    out.update(id=str(row["id"]), production_id=str(row["production_id"]) if row["production_id"] else None, definition=row["definition"])
    out["digest"] = row["digest"].hex() if row["digest"] is not None else None
    return out


def _row(conn: Connection, definition_id: uuid.UUID, *, lock: bool = False) -> Mapping[Any, Any]:
    q = select(t.workflow_definition).where(t.workflow_definition.c.id == definition_id)
    row = conn.execute(q.with_for_update() if lock else q).mappings().first()
    if row is None:
        raise WorkflowDefinitionNotFound(str(definition_id))
    return row


def _may_manage(conn: Connection, actor: Actor, production_id: uuid.UUID | None) -> None:
    if production_id is not None:
        _require_member(conn, production_id, actor, _OVERRIDE_ROLES)


def _entity_type_id(conn: Connection, code: str) -> uuid.UUID:
    row = conn.execute(select(t.entity_type.c.id).where(t.entity_type.c.code == code)).first()
    if row is None:
        raise WorkflowDefinitionInvalid(f"unknown element type {code!r}")
    return uuid.UUID(str(row[0]))


def _status_lists(conn: Connection, defn: wd.Definition) -> list[uuid.UUID]:
    """The status lists whose codes the definition's states must be part of."""
    if defn.target_kind == "production":
        rows = conn.execute(select(t.production_type.c.status_list_id).where(t.production_type.c.retired_at.is_(None)).distinct())
        return [uuid.UUID(str(r)) for r in rows.scalars()]
    if defn.target_kind == "entity":
        row = conn.execute(select(t.entity_type.c.status_list_id).where(t.entity_type.c.code == defn.entity_type)).first()
        if row is None or row[0] is None:
            raise StatusNotInList(f"element type {defn.entity_type!r} has no status list")
        return [uuid.UUID(str(row[0]))]
    if defn.target_kind == "task":
        row = conn.execute(select(t.status_list.c.id).where(t.status_list.c.code == TASK_STATUS_LIST)).first()
        if row is None:
            raise StatusNotInList(TASK_STATUS_LIST)
        return [uuid.UUID(str(row[0]))]
    raise WorkflowDefinitionInvalid(f"target kind {defn.target_kind!r} has no workflow yet")  # version, document, ... come with their steps


def _check(conn: Connection, raw: Any) -> wd.Definition:
    defn = wd.parse(raw)
    for list_id in _status_lists(conn, defn):
        wd.check_statuses(defn, status_codes(conn, list_id))
    return defn


def create_definition(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.wf.definition.create``: a draft; ``code`` + ``definition`` (+ ``production_id`` for an override). The version is
    one more than the highest of the code."""
    actor = actor or os_actor()
    code, raw = params.get("code"), params.get("definition")
    if not isinstance(code, str) or not wd._CODE.match(code):
        raise InvalidInput("code must match ^[a-z][a-z0-9_]{0,63}$")
    production_id = params.get("production_id")
    try:
        with uow(engine, actor) as u:
            _may_manage(u.conn, actor, production_id)
            defn = wd.parse(raw)  # a draft must at least be well formed; the status check is ``validate``
            etype = _entity_type_id(u.conn, defn.entity_type) if defn.entity_type else None
            version = int(u.conn.execute(select(func.coalesce(func.max(t.workflow_definition.c.version), 0)).where(t.workflow_definition.c.code == code)).scalar_one()) + 1
            did, now = uuid7(), func.now()
            u.conn.execute(
                insert(t.workflow_definition).values(
                    id=did, code=code, version=version, production_id=production_id, target_kind=defn.target_kind, target_type_id=etype,
                    state="draft", definition=raw, created_at=now, updated_at=now, created_by=actor.ref, updated_by=actor.ref, row_version=1,
                )
            )
            u.audit("workflow.definition.created", "workflow_definition", did, production_id=production_id,
                    change={"code": {"old": None, "new": code}, "version": {"old": None, "new": version}}, command_id="backlot.wf.definition.create")  # fmt: skip
            return _view(_row(u.conn, did))
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def update_definition(engine: Engine, definition_id: uuid.UUID, row_version: int, raw: Any, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.wf.definition.update``: replace the JSON of a **draft**; an activated one never changes (a new version does)."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            row = _row(u.conn, definition_id, lock=True)
            _may_manage(u.conn, actor, row["production_id"])
            if row["state"] != "draft":
                raise WorkflowDefinitionImmutable(f"{row['code']} v{row['version']} is {row['state']}")
            if row["row_version"] != row_version:
                raise ConflictStaleVersion(f"current version is {row['row_version']}")
            defn = wd.parse(raw)
            if defn.target_kind != row["target_kind"] or (defn.entity_type and _entity_type_id(u.conn, defn.entity_type) != row["target_type_id"]):
                raise WorkflowDefinitionInvalid("the target of a draft cannot change; create a new definition")
            u.conn.execute(
                update(t.workflow_definition).where(t.workflow_definition.c.id == definition_id)
                .values(definition=raw, updated_at=func.now(), updated_by=actor.ref, row_version=row_version + 1)
            )  # fmt: skip
            u.audit("workflow.definition.updated", "workflow_definition", definition_id, production_id=row["production_id"],
                    change={"definition": {"old": wd.digest(row["definition"]).hex(), "new": wd.digest(raw).hex()}}, command_id="backlot.wf.definition.update")  # fmt: skip
            return _view(_row(u.conn, definition_id))
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def validate_definition(engine: Engine, definition_id: uuid.UUID) -> dict[str, Any]:
    """``backlot.wf.definition.validate``: the activation rules without activating. Raises ``WF_DEFINITION_INVALID`` if broken."""
    try:
        with engine.connect() as conn:
            row = _row(conn, definition_id)
            defn = _check(conn, row["definition"])
            return {"id": str(definition_id), "valid": True, "states": len(defn.states), "transitions": len(defn.transitions)}
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def activate_definition(engine: Engine, definition_id: uuid.UUID, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.wf.definition.activate``: check, record the SHA-256, and make it the one active definition of its target (the
    previous active one is retired; subjects already bound to it keep following it)."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            row = _row(u.conn, definition_id, lock=True)
            _may_manage(u.conn, actor, row["production_id"])
            if row["state"] != "draft":
                raise WorkflowDefinitionImmutable(f"{row['code']} v{row['version']} is {row['state']}")
            _check(u.conn, row["definition"])
            d = t.workflow_definition
            same_target = and_(
                d.c.state == "active", d.c.target_kind == row["target_kind"],
                d.c.target_type_id == row["target_type_id"] if row["target_type_id"] else d.c.target_type_id.is_(None),
                d.c.production_id == row["production_id"] if row["production_id"] else d.c.production_id.is_(None),
            )  # fmt: skip
            for old in u.conn.execute(select(d.c.id, d.c.code, d.c.version).where(same_target)).all():
                u.conn.execute(update(d).where(d.c.id == old[0]).values(state="retired", updated_at=func.now(), updated_by=actor.ref, row_version=d.c.row_version + 1))
                u.audit("workflow.definition.retired", "workflow_definition", old[0], production_id=row["production_id"],
                        change={"state": {"old": "active", "new": "retired"}}, command_id="backlot.wf.definition.activate")  # fmt: skip
            digest = wd.digest(row["definition"])
            u.conn.execute(update(d).where(d.c.id == definition_id).values(state="active", digest=digest, activated_at=func.now(), updated_at=func.now(), updated_by=actor.ref, row_version=row["row_version"] + 1))  # fmt: skip
            u.audit("workflow.definition.activated", "workflow_definition", definition_id, production_id=row["production_id"],
                    change={"state": {"old": "draft", "new": "active"}, "digest": {"old": None, "new": digest.hex()}}, command_id="backlot.wf.definition.activate")  # fmt: skip
            view = _view(_row(u.conn, definition_id))
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc
    generated.notify_commands_changed()  # after the commit: the set of transition commands changed
    return view


def retire_definition(engine: Engine, definition_id: uuid.UUID, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.wf.definition.retire``: no new subject is bound to it; the ones that follow it carry on."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            row = _row(u.conn, definition_id, lock=True)
            _may_manage(u.conn, actor, row["production_id"])
            if row["state"] != "active":
                raise WorkflowDefinitionImmutable(f"only an active definition can be retired ({row['state']})")
            d = t.workflow_definition
            u.conn.execute(update(d).where(d.c.id == definition_id).values(state="retired", updated_at=func.now(), updated_by=actor.ref, row_version=row["row_version"] + 1))
            u.audit("workflow.definition.retired", "workflow_definition", definition_id, production_id=row["production_id"],
                    change={"state": {"old": "active", "new": "retired"}}, command_id="backlot.wf.definition.retire")  # fmt: skip
            view = _view(_row(u.conn, definition_id))
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc
    generated.notify_commands_changed()
    return view


def list_definitions(engine: Engine, code: str | None = None, state: str | None = None) -> list[dict[str, Any]]:
    try:
        with engine.connect() as conn:
            q = select(t.workflow_definition).order_by(t.workflow_definition.c.code, t.workflow_definition.c.version)
            if code is not None:
                q = q.where(t.workflow_definition.c.code == code)
            if state is not None:
                q = q.where(t.workflow_definition.c.state == state)
            return [_view(r) for r in conn.execute(q).mappings()]
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


def diagram(engine: Engine, definition_id: uuid.UUID) -> dict[str, Any]:
    """``backlot.wf.definition.diagram``: Graphviz DOT text (the UI renders it)."""
    try:
        with engine.connect() as conn:
            row = _row(conn, definition_id)
        return {"id": str(definition_id), "dot": wd.diagram(wd.parse(row["definition"]))}
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


def available(engine: Engine, kind: str, subject_id: uuid.UUID, actor: Actor | None = None, channel: str = "api") -> dict[str, Any]:
    """``backlot.wf.available``: the transitions of one subject with the reason each one cannot run now. Runs in a transaction
    because the first call binds the subject to the active definition."""
    adapter = ADAPTERS.get(kind)
    if adapter is None:
        raise InvalidInput(f"unsupported subject kind {kind!r}")
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            subject = adapter.lock(u.conn, subject_id)
            return {"subject_kind": kind, "subject_id": str(subject_id), "state": subject.status_code,
                    "transitions": runner.available(u.conn, subject, actor, channel)}  # fmt: skip
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def overdue(engine: Engine, production_id: uuid.UUID | None = None, actor: Actor | None = None) -> list[dict[str, Any]]:
    """``backlot.wf.overdue``: subjects past a state's deadline (computed now, nothing is stored)."""
    try:
        with engine.connect() as conn:
            if production_id is not None:
                _require_member(conn, production_id, actor or os_actor(), None)
            q = text(
                "SELECT subject_kind, subject_id, production_id, state, state_entered_at, max_days, due_at FROM backlot.workflow_overdue "
                "WHERE (CAST(:p AS uuid) IS NULL OR production_id = CAST(:p AS uuid)) ORDER BY due_at LIMIT 1000"
            )
            rows = conn.execute(q, {"p": production_id}).mappings().all()
            return [{k: _jsonable(v) for k, v in r.items()} | {"subject_id": str(r["subject_id"]), "production_id": str(r["production_id"])} for r in rows]
    except DBAPIError as exc:
        raise _guard_db(exc) from exc


def migrate_instances(
    engine: Engine, from_definition_id: uuid.UUID, to_definition_id: uuid.UUID, state_map: Mapping[str, str] | None = None,
    subject_id: uuid.UUID | None = None, actor: Actor | None = None,
) -> dict[str, Any]:  # fmt: skip
    """``backlot.wf.instance.migrate``: re-bind the subjects that follow ``from`` to ``to`` (same target). A subject whose state
    does not exist in ``to`` needs an explicit ``state_map`` entry, else nothing is changed and the unmapped states are listed."""
    actor = actor or os_actor()
    state_map = dict(state_map or {})
    if not all(isinstance(k, str) and isinstance(v, str) for k, v in state_map.items()):
        raise InvalidInput("state_map must map state codes to state codes")
    try:
        with uow(engine, actor) as u:
            old, new = _row(u.conn, from_definition_id), _row(u.conn, to_definition_id)
            if (old["target_kind"], old["target_type_id"]) != (new["target_kind"], new["target_type_id"]):
                raise WorkflowDefinitionInvalid("the two definitions have different targets")
            if new["state"] != "active":
                raise WorkflowDefinitionImmutable("migrate to an active definition")
            new_defn = wd.parse(new["definition"])
            if bad := sorted({v for v in state_map.values() if v not in new_defn.states}):
                raise WorkflowDefinitionInvalid(f"state_map targets are not states of the new definition: {bad}")
            i = t.workflow_instance
            q = select(i).where(i.c.definition_id == from_definition_id).with_for_update()
            if subject_id is not None:
                q = q.where(i.c.subject_id == subject_id)
            instances = u.conn.execute(q).mappings().all()
            plan: list[tuple[Mapping[Any, Any], Any, str]] = []
            unmapped: set[str] = set()
            for inst in instances:
                adapter = ADAPTERS[inst["subject_kind"]]
                subject = adapter.lock(u.conn, inst["subject_id"])
                _may_manage(u.conn, actor, subject.production_id)
                current = str(subject.status_code)
                target = current if current in new_defn.states and current not in state_map else state_map.get(current)
                if target is None:
                    unmapped.add(current)
                else:
                    plan.append((inst, subject, target))
            if unmapped:
                raise WorkflowMigrationUnmappedState(", ".join(sorted(unmapped)))
            for planned, subject, target in plan:
                _migrate_one(u, planned, subject, target, new)
            return {"migrated": len(plan), "from": str(from_definition_id), "to": str(to_definition_id)}
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def _migrate_one(u: Uow, inst: Mapping[Any, Any], subject: Any, target: str, new: Mapping[Any, Any]) -> None:
    conn = u.conn
    now = func.clock_timestamp()
    changed = target != subject.status_code
    if changed:  # the explicit mapping moves the subject to another state
        adapter = ADAPTERS[subject.kind]
        if not adapter.write_status(conn, subject, status_id_of(conn, subject.status_list_id, target), u.actor.ref):
            raise ConflictStaleVersion("changed by someone else")
        conn.execute(update(t.workflow_state_period).where(and_(t.workflow_state_period.c.subject_kind == subject.kind,
                     t.workflow_state_period.c.subject_id == subject.id, t.workflow_state_period.c.left_at.is_(None))).values(left_at=now))  # fmt: skip
        conn.execute(insert(t.workflow_state_period).values(subject_kind=subject.kind, subject_id=subject.id, status_code=target, entered_at=now))
    i = t.workflow_instance
    values: dict[str, Any] = {"definition_id": new["id"], "row_version": i.c.row_version + 1}
    if changed:
        values["state_entered_at"] = now
    conn.execute(update(i).where(and_(i.c.subject_kind == subject.kind, i.c.subject_id == subject.id)).values(**values))
    u.audit("workflow.instance.migrated", subject.kind, subject.id, production_id=subject.production_id,
            change={"workflow": {"old": str(inst["definition_id"]), "new": str(new["id"])}, "status": {"old": subject.status_code, "new": target}},
            command_id="backlot.wf.instance.migrate")  # fmt: skip


