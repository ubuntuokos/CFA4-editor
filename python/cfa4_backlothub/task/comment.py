"""Comments (G2-05 section 4): on a task, an element or a production; optionally together with a workflow transition.

A comment edit or retirement never rewrites history: the old text stays in the audit trail (``comment.edited``), and a retired
comment is shown as "deleted". With a transition, the comment and the transition are one transaction (Kitsu's "comment and
status in one step"): if the transition is refused, no comment is created.
"""

from __future__ import annotations

import uuid
from collections.abc import Mapping
from typing import Any

from sqlalchemy import Connection, Engine, and_, func, insert, select, update
from sqlalchemy.exc import DBAPIError, IntegrityError

from cfa4_audit import uuid7

from ..db import schema as t
from ..db.uow import Actor, Uow, os_actor, uow
from ..errors import (
    CommentNotFound,
    CommentTooLong,
    ConflictStaleVersion,
    EntityNotFound,
    InvalidInput,
    PermissionDenied,
    ProductionNotFound,
    TaskNotFound,
)
from ..production.service import _guard_db, _int, _jsonable, _require_member
from ..workflow import runner
from . import person as persons

BODY_MAX = 20_000
WITH_TRANSITION_MAX = 2_000  # the workflow keeps the transition comment in its audit event, which is shorter
SUBJECT_KINDS = ("task", "entity", "production")  # the later steps add version, document, ... with their own subjects
_PAGE_MAX = 500


def _body(value: Any) -> str:
    if not isinstance(value, str) or not value.strip():
        raise InvalidInput("body must be a non-empty text")
    if len(value) > BODY_MAX:
        raise CommentTooLong(f"at most {BODY_MAX} characters")
    return value


def subject_scope(conn: Connection, kind: str, subject_id: uuid.UUID) -> tuple[uuid.UUID, str | None, uuid.UUID | None]:
    """``(production_id, entity_path, task_id)`` of a comment subject; the not-found error of the subject's own kind."""
    if kind == "task":
        row = conn.execute(select(t.task.c.production_id).where(t.task.c.id == subject_id)).first()
        if row is None:
            raise TaskNotFound(str(subject_id))
        return uuid.UUID(str(row[0])), None, subject_id
    if kind == "entity":
        erow = conn.execute(select(t.production_entity.c.production_id, t.production_entity.c.path).where(t.production_entity.c.id == subject_id)).first()
        if erow is None:
            raise EntityNotFound(str(subject_id))
        return uuid.UUID(str(erow[0])), str(erow[1]), None
    if kind == "production":
        if conn.execute(select(t.production.c.id).where(t.production.c.id == subject_id)).first() is None:
            raise ProductionNotFound(str(subject_id))
        return subject_id, None, None
    raise InvalidInput(f"comments on {kind!r} are not available (known: {', '.join(SUBJECT_KINDS)})")


def _view(row: Mapping[Any, Any]) -> dict[str, Any]:
    gone = row["retired_at"] is not None
    return {
        "id": str(row["id"]), "production_id": str(row["production_id"]), "subject_kind": row["subject_kind"],
        "subject_id": str(row["subject_id"]), "author": {"person_id": str(row["author_person_id"]), "display_name": row["author_name"]},
        "body": None if gone else row["body"], "deleted": gone, "reply_to_id": str(row["reply_to_id"]) if row["reply_to_id"] else None,
        "transition_code": row["transition_code"], "edited_at": _jsonable(row["edited_at"]), "created_at": _jsonable(row["created_at"]),
        "row_version": row["row_version"],
    }  # fmt: skip


def _load(conn: Connection, comment_id: uuid.UUID, *, lock: bool = False) -> Mapping[Any, Any]:
    q = (
        select(t.comment, t.person.c.display_name.label("author_name"))
        .join(t.person, t.person.c.id == t.comment.c.author_person_id)
        .where(t.comment.c.id == comment_id)
    )
    row = conn.execute(q.with_for_update(of=t.comment) if lock else q).mappings().first()
    if row is None:
        raise CommentNotFound(str(comment_id))
    return row


def insert_in(u: Uow, kind: str, subject_id: uuid.UUID, body: str, reply_to: uuid.UUID | None, transition: str | None) -> dict[str, Any]:
    production_id, path, task_id = subject_scope(u.conn, kind, subject_id)
    _require_member(u.conn, production_id, u.actor, None)
    if reply_to is not None:
        parent = u.conn.execute(select(t.comment.c.subject_kind, t.comment.c.subject_id).where(t.comment.c.id == reply_to)).first()
        if parent is None:
            raise CommentNotFound(str(reply_to))
        if (parent[0], uuid.UUID(str(parent[1]))) != (kind, subject_id):
            raise InvalidInput("a reply belongs to the same subject as the comment it answers")
    cid, now = uuid7(), func.now()
    u.conn.execute(
        insert(t.comment).values(
            id=cid, production_id=production_id, subject_kind=kind, subject_id=subject_id, author_person_id=persons.for_actor(u), body=body,
            reply_to_id=reply_to, transition_code=transition, created_at=now, updated_at=now, created_by=u.actor.ref, updated_by=u.actor.ref, row_version=1,
        )
    )
    u.audit("comment.added", "comment", cid, production_id=production_id, entity_path=path, task_id=task_id,
            change={"subject_kind": {"old": None, "new": kind}, "subject_id": {"old": None, "new": str(subject_id)}, "body": {"old": None, "new": body}},
            command_id="backlot.comment.add")  # fmt: skip
    return _view(_load(u.conn, cid))


def add(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.comment.add``: ``subject_kind``, ``subject_id``, ``body`` (+ ``reply_to_id``, ``transition``). With a
    ``transition`` the subject's workflow runs that transition in the same transaction; a refusal leaves no comment."""
    actor = actor or os_actor()
    kind, subject_id = params.get("subject_kind"), params.get("subject_id")
    if kind not in SUBJECT_KINDS:
        raise InvalidInput(f"subject_kind must be one of: {', '.join(SUBJECT_KINDS)}")
    if not isinstance(subject_id, uuid.UUID):
        raise InvalidInput("subject_id must be a uuid")
    body = _body(params.get("body"))
    reply_to = params.get("reply_to_id")
    transition = params.get("transition")
    try:
        if transition is None:
            with uow(engine, actor) as u:
                return insert_in(u, str(kind), subject_id, body, reply_to, None)
        if not isinstance(transition, str) or not transition:
            raise InvalidInput("transition must be a transition code")
        if len(body) > WITH_TRANSITION_MAX:
            raise CommentTooLong(f"with a transition at most {WITH_TRANSITION_MAX} characters")
        made: dict[str, Any] = {}

        def after(u: Uow, _result: dict[str, Any]) -> None:
            made.update(insert_in(u, str(kind), subject_id, body, reply_to, transition))

        result = runner.transition(engine, str(kind), subject_id, transition, comment=body, actor=actor, after=after)
        return {**made, "transition": result}
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def edit(engine: Engine, comment_id: uuid.UUID, row_version: int, body: Any, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.comment.edit``: only the author may; the previous text stays in the audit trail."""
    actor = actor or os_actor()
    _int("row_version", row_version, low=1)
    text_ = _body(body)
    try:
        with uow(engine, actor) as u:
            row = _load(u.conn, comment_id, lock=True)
            _require_member(u.conn, row["production_id"], actor, None)
            _must_be_author(u.conn, row, actor)
            if row["retired_at"] is not None:
                raise CommentNotFound("the comment was deleted")
            if row["row_version"] != row_version:
                raise ConflictStaleVersion(f"current version is {row['row_version']}")
            if text_ != row["body"]:
                u.conn.execute(
                    update(t.comment).where(t.comment.c.id == comment_id)
                    .values(body=text_, edited_at=func.now(), updated_at=func.now(), updated_by=actor.ref, row_version=row_version + 1)
                )  # fmt: skip
                u.audit("comment.edited", "comment", comment_id, production_id=row["production_id"], task_id=_task_of(row),
                        change={"body": {"old": row["body"], "new": text_}}, command_id="backlot.comment.edit")  # fmt: skip
            return _view(_load(u.conn, comment_id))
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def retire(engine: Engine, comment_id: uuid.UUID, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.comment.retire``: the author, or an owner or producer of the production; shown as "deleted", the text stays in the
    audit trail."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            row = _load(u.conn, comment_id, lock=True)
            role = _require_member(u.conn, row["production_id"], actor, None)
            if role not in ("owner", "producer"):
                _must_be_author(u.conn, row, actor)
            if row["retired_at"] is None:
                u.conn.execute(
                    update(t.comment).where(t.comment.c.id == comment_id)
                    .values(retired_at=func.now(), updated_at=func.now(), updated_by=actor.ref, row_version=row["row_version"] + 1)
                )  # fmt: skip
                u.audit("comment.retired", "comment", comment_id, production_id=row["production_id"], task_id=_task_of(row),
                        change={"body": {"old": row["body"], "new": None}}, command_id="backlot.comment.retire")  # fmt: skip
            return _view(_load(u.conn, comment_id))
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def _task_of(row: Mapping[Any, Any]) -> uuid.UUID | None:
    return uuid.UUID(str(row["subject_id"])) if row["subject_kind"] == "task" else None


def _must_be_author(conn: Connection, row: Mapping[Any, Any], actor: Actor) -> None:
    mine = conn.execute(select(t.person.c.id).where(t.person.c.os_user_ref == actor.ref)).first()
    if mine is None or uuid.UUID(str(mine[0])) != uuid.UUID(str(row["author_person_id"])):
        raise PermissionDenied("only the author may do this")


def list_comments(engine: Engine, kind: str, subject_id: uuid.UUID, params: Mapping[str, Any] | None = None, actor: Actor | None = None) -> list[dict[str, Any]]:
    """``backlot.comment.list``: oldest first; a deleted comment keeps its place with ``deleted: true`` and no text."""
    actor = actor or os_actor()
    p = dict(params or {})
    limit = _int("limit", p.get("limit", 200), low=1)
    offset = _int("offset", p.get("offset", 0), low=0)
    if limit > _PAGE_MAX:
        raise InvalidInput(f"limit is at most {_PAGE_MAX}")
    try:
        with engine.connect() as conn:
            production_id, _path, _task = subject_scope(conn, kind, subject_id)
            _require_member(conn, production_id, actor, None)
            rows = conn.execute(
                select(t.comment, t.person.c.display_name.label("author_name"))
                .join(t.person, t.person.c.id == t.comment.c.author_person_id)
                .where(and_(t.comment.c.subject_kind == kind, t.comment.c.subject_id == subject_id))
                .order_by(t.comment.c.created_at, t.comment.c.id).limit(limit).offset(offset)
            ).mappings()  # fmt: skip
            return [_view(r) for r in rows]
    except DBAPIError as exc:
        raise _guard_db(exc) from exc
