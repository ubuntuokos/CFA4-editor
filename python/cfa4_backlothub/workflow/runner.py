"""The WorkflowRunner: one transition, one transaction (G2-04 section 7).

Lock the subject, find the transition in the definition version the subject follows, check channel, role, comment and guards,
then write the status, the instance and the state period and the audit event together. A refusal rolls the business part
back (a savepoint) but commits an audit event with ``outcome = rejected``.
"""

from __future__ import annotations

import uuid
from collections.abc import Callable, Mapping
from dataclasses import dataclass
from typing import Any

from sqlalchemy import Connection, Engine, and_, func, insert, select, update
from sqlalchemy.exc import DBAPIError, IntegrityError

from cfa4_audit import Outcome

from ..db import schema as t
from ..db.uow import Actor, Uow, os_actor, uow
from ..errors import (
    BacklotError,
    ConflictStaleVersion,
    HumanOnlyRefused,
    InvalidInput,
    PermissionDenied,
    WorkflowCommentRequired,
    WorkflowGuardError,
    WorkflowGuardFailed,
    WorkflowNoActiveDefinition,
    WorkflowTransitionNotAllowed,
)
from ..production.service import _guard_db, _require_member
from . import definition as wd
from . import guards
from .subjects import ADAPTERS, Subject, status_codes, status_id_of

GUI_CHANNEL = "gui"
_COMMENT_MAX = 2000
# Refusals that are audited as ``rejected`` (the caller still gets the error).
_REJECTIONS = (
    WorkflowTransitionNotAllowed, WorkflowGuardFailed, WorkflowGuardError, WorkflowCommentRequired,
    PermissionDenied, HumanOnlyRefused, ConflictStaleVersion,
)  # fmt: skip


@dataclass(frozen=True)
class TransitionEvent:
    subject_kind: str
    subject_id: uuid.UUID
    production_id: uuid.UUID
    transition: str
    from_state: str
    to_state: str
    definition_code: str
    definition_version: int


# The extension point of the 12th step (Event Fabric outbox, notifications): called in the transaction after the write.
# Nothing is registered in step 4 (there is no caller yet, so nothing is built for it).
AFTER_TRANSITION: list[Callable[[Uow, TransitionEvent], None]] = []


def find_active_definition(conn: Connection, subject: Subject) -> Mapping[Any, Any]:
    """The active definition for the subject: the production's own override first, else the shared one."""
    d = t.workflow_definition
    where = [d.c.state == "active", d.c.target_kind == subject.kind]
    where.append(d.c.target_type_id == subject.target_type_id if subject.target_type_id is not None else d.c.target_type_id.is_(None))
    rows = conn.execute(select(d).where(and_(*where, d.c.production_id.in_([subject.production_id]))).limit(1)).mappings().first()
    if rows is None:
        rows = conn.execute(select(d).where(and_(*where, d.c.production_id.is_(None))).limit(1)).mappings().first()
    if rows is None:
        raise WorkflowNoActiveDefinition(subject.kind)
    return rows


def _bind(conn: Connection, subject: Subject, row: Mapping[Any, Any]) -> uuid.UUID:
    """Bind a subject to a definition at its current status (``state_entered_at`` = its last change)."""
    defn = wd.parse(row["definition"])
    if subject.status_code is None:  # a subject without a status starts in the definition's initial state
        raise WorkflowNoActiveDefinition("the subject has no status to bind from")
    if subject.status_code not in defn.states:
        raise WorkflowTransitionNotAllowed(f"status {subject.status_code!r} is not a state of {row['code']} v{row['version']}")
    conn.execute(
        insert(t.workflow_instance).values(
            subject_kind=subject.kind, subject_id=subject.id, production_id=subject.production_id, definition_id=row["id"],
            state_entered_at=subject.updated_at, row_version=1,
        )
    )
    conn.execute(
        insert(t.workflow_state_period).values(
            subject_kind=subject.kind, subject_id=subject.id, status_code=subject.status_code, entered_at=subject.updated_at
        )
    )
    return uuid.UUID(str(row["id"]))


def _definition_of(conn: Connection, subject: Subject) -> tuple[Mapping[Any, Any], wd.Definition]:
    inst = conn.execute(
        select(t.workflow_instance)
        .where(and_(t.workflow_instance.c.subject_kind == subject.kind, t.workflow_instance.c.subject_id == subject.id))
        .with_for_update()
    ).mappings().first()  # fmt: skip
    if inst is None:
        row = find_active_definition(conn, subject)
        _bind(conn, subject, row)
    else:
        row = conn.execute(select(t.workflow_definition).where(t.workflow_definition.c.id == inst["definition_id"])).mappings().one()
    return row, wd.parse(row["definition"])


def available(conn: Connection, subject: Subject, actor: Actor, channel: str = "api") -> list[dict[str, Any]]:
    """For each transition of the subject's definition: whether it can run now, and if not, why (the UI's buttons)."""
    row, defn = _definition_of(conn, subject)
    role = _role(conn, subject, actor)
    out: list[dict[str, Any]] = []
    for tr in defn.transitions:
        reason: str | None = None
        if subject.status_code not in tr.sources:
            reason = WorkflowTransitionNotAllowed.code
        elif tr.human_only and channel != GUI_CHANNEL:
            reason = HumanOnlyRefused.code
        elif not _role_ok(tr, role) or not _actor_ok(conn, subject, actor, role, tr.code):
            reason = PermissionDenied.code
        elif tr.guard is not None:
            try:
                ok, failed = guards.evaluate(tr.guard, ADAPTERS[subject.kind].guard_context(conn, subject))
                reason = None if ok else f"{WorkflowGuardFailed.code}:{failed}"
            except WorkflowGuardError:
                reason = WorkflowGuardError.code
        out.append({"transition": tr.code, "command": tr.command, "to": tr.to, "enabled": reason is None, "reason": reason,
                    "comment_required": tr.comment_required})  # fmt: skip
    return out


def _role(conn: Connection, subject: Subject, actor: Actor) -> str:
    return _require_member(conn, subject.production_id, actor, None)


def _actor_ok(conn: Connection, subject: Subject, actor: Actor, role: str, code: str) -> bool:
    """An adapter may add a rule on *who* acts (a timesheet is submitted by its person); most have none."""
    check = getattr(ADAPTERS[subject.kind], "actor_ok", None)
    return True if check is None else bool(check(conn, subject, actor, role, code))


def _role_ok(tr: wd.Transition, role: str) -> bool:
    return not tr.roles or role == "owner" or role in tr.roles  # M1 (#42): the owner may do everything


def transition(
    engine: Engine,
    kind: str,
    subject_id: uuid.UUID,
    code: str,
    *,
    comment: str | None = None,
    row_version: int | None = None,
    actor: Actor | None = None,
    channel: str = "api",
    command_id: str | None = None,
    after: Callable[[Uow, dict[str, Any]], None] | None = None,
) -> dict[str, Any]:
    """Run transition ``code`` (or the one whose command is ``command_id``) on a subject. Errors are ``BacklotError``
    subclasses; refusals are audited. ``after`` runs in the same transaction once the transition has succeeded (a comment that
    travels with it, G2-05 section 5): if it raises, the transition is rolled back too."""
    adapter = ADAPTERS.get(kind)
    if adapter is None:
        raise InvalidInput(f"unsupported subject kind {kind!r}")
    if comment is not None and (not isinstance(comment, str) or len(comment) > _COMMENT_MAX):
        raise InvalidInput(f"comment must be text of at most {_COMMENT_MAX} characters")
    refused: BacklotError | None = None
    try:
        with uow(engine, actor or os_actor()) as u:
            conn = u.conn
            subject = adapter.lock(conn, subject_id)
            context: dict[str, Any] = {"transition": code, "from": subject.status_code}
            sp = conn.begin_nested()
            try:
                result = _run(u, adapter, subject, code, comment, row_version, channel, command_id)
                if after is not None:
                    after(u, result)
                sp.commit()
                return result
            except _REJECTIONS as err:
                sp.rollback()
                u.audit(
                    "workflow.transition", kind, subject_id, production_id=subject.production_id, task_id=subject_id if kind == "task" else None,
                    change={**context, "reason": err.detail[:200]}, command_id=None, outcome=Outcome.REJECTED, reason_code=err.code,
                )  # fmt: skip
                refused = err
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc
    if refused is not None:
        raise refused
    raise InvalidInput("unreachable")  # pragma: no cover - the block either returned or set ``refused``


def _run(
    u: Uow, adapter: Any, subject: Subject, code: str, comment: str | None, row_version: int | None, channel: str, command_id: str | None = None
) -> dict[str, Any]:
    conn = u.conn
    row, defn = _definition_of(conn, subject)
    if row_version is not None and subject.row_version != row_version:
        raise ConflictStaleVersion(f"current version is {subject.row_version}")
    tr = next((x for x in defn.transitions if (x.command == command_id if command_id else x.code == code)), None)
    if tr is None or subject.status_code not in tr.sources:
        raise WorkflowTransitionNotAllowed(f"{code!r} from {subject.status_code!r}")
    if tr.human_only and channel != GUI_CHANNEL:
        raise HumanOnlyRefused(code)
    role = _role(conn, subject, u.actor)
    if not _role_ok(tr, role):
        raise PermissionDenied(f"role {role!r} may not run {code!r}")
    if not _actor_ok(conn, subject, u.actor, role, tr.code):
        raise PermissionDenied(f"{u.actor.ref} may not run {code!r} on this {subject.kind}")
    if tr.comment_required and not (comment and comment.strip()):
        raise WorkflowCommentRequired(code)
    if tr.guard is not None:
        ok, failed = guards.evaluate(tr.guard, adapter.guard_context(conn, subject))
        if not ok:
            raise WorkflowGuardFailed(failed or "guard")
    new_id = status_id_of(conn, subject.status_list_id, tr.to)  # fails with STATUS_NOT_IN_LIST if the list changed under the definition
    if not adapter.write_status(conn, subject, new_id, u.actor.ref):
        raise ConflictStaleVersion("changed by someone else")
    now = func.clock_timestamp()
    conn.execute(
        update(t.workflow_state_period)
        .where(and_(t.workflow_state_period.c.subject_kind == subject.kind, t.workflow_state_period.c.subject_id == subject.id,
                    t.workflow_state_period.c.left_at.is_(None)))
        .values(left_at=now)
    )  # fmt: skip
    conn.execute(insert(t.workflow_state_period).values(subject_kind=subject.kind, subject_id=subject.id, status_code=tr.to, entered_at=now))
    conn.execute(
        update(t.workflow_instance)
        .where(and_(t.workflow_instance.c.subject_kind == subject.kind, t.workflow_instance.c.subject_id == subject.id))
        .values(state_entered_at=now, row_version=t.workflow_instance.c.row_version + 1)
    )
    change: dict[str, Any] = {
        "status": {"old": subject.status_code, "new": tr.to}, "transition": tr.code,
        "workflow": {"code": row["code"], "version": row["version"]},
    }  # fmt: skip
    if comment:
        change["comment"] = comment
    u.audit("workflow.transition", subject.kind, subject.id, production_id=subject.production_id,
            task_id=subject.id if subject.kind == "task" else None, change=change, command_id=tr.command)  # fmt: skip
    event = TransitionEvent(subject.kind, subject.id, subject.production_id, tr.code, str(subject.status_code), tr.to, row["code"], row["version"])
    for hook in AFTER_TRANSITION:
        hook(u, event)
    return {"subject_kind": subject.kind, "subject_id": str(subject.id), "from": subject.status_code, "to": tr.to,
            "transition": tr.code, "row_version": subject.row_version + 1}  # fmt: skip


def status_list_codes(conn: Connection, subject: Subject) -> list[str]:
    return status_codes(conn, subject.status_list_id)
