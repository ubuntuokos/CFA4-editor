"""A task's history (G2-05 section 4): the audit trail filtered to the task, merged with its comments.

There is no separate history table. Every change of a task, its assignments, dependencies, its workflow transitions and its
comments is an audit event with ``scope.task_id``; this view reads them back and lays the comments next to them. The text of
a comment is the comment's current one: an edited comment shows its latest text, a deleted one shows only "deleted" (the old
text stays in the audit trail, which this view does not repeat).
"""

from __future__ import annotations

import uuid
from collections.abc import Mapping
from typing import Any

from sqlalchemy import Engine, select
from sqlalchemy.exc import DBAPIError

from cfa4_audit import Filters, list_events

from ..db import schema as t
from ..db.uow import Actor, os_actor
from ..errors import InvalidInput
from ..production.service import _guard_db, _int, _require_member
from . import comment as cm
from . import tasks as tk

_PAGE = 500
MAX_ENTRIES = 5_000
_COMMENT_ACTIONS = ("comment.added", "comment.edited", "comment.retired")


def history(engine: Engine, task_id: uuid.UUID, params: Mapping[str, Any] | None = None, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.task.history``: ``{"entries": [...], "truncated": bool}``, oldest first. ``limit`` (default 500, at most 5000)
    keeps the **latest** entries when the history is longer."""
    actor = actor or os_actor()
    p = dict(params or {})
    limit = _int("limit", p.get("limit", 500), low=1)
    if limit > MAX_ENTRIES:
        raise InvalidInput(f"limit is at most {MAX_ENTRIES}")
    try:
        with engine.connect() as conn:
            row = tk.load_row(conn, task_id)
            _require_member(conn, row["production_id"], actor, None)
            raw = conn.connection.driver_connection
            events: list[Any] = []
            after = 0
            while True:
                page = list_events(raw, Filters(scope_contains={"task_id": str(task_id)}), after_seq=after, limit=_PAGE)  # type: ignore[arg-type]
                events.extend(page)
                if len(page) < _PAGE or len(events) >= MAX_ENTRIES * 4:
                    break
                after = page[-1].seq
            comments: dict[str, Any] = {}
            while True:  # every comment of the task, page by page
                chunk = cm.list_comments(engine, "task", task_id, {"limit": cm.PAGE_MAX, "offset": len(comments)}, actor)
                comments.update({c["id"]: c for c in chunk})
                if len(chunk) < cm.PAGE_MAX:
                    break
            names = {
                r["os_user_ref"]: r["display_name"]
                for r in conn.execute(select(t.person.c.os_user_ref, t.person.c.display_name).where(t.person.c.os_user_ref.is_not(None))).mappings()
            }
    except DBAPIError as exc:
        raise _guard_db(exc) from exc
    entries = [_entry(e.seq, e.hashable, comments, names) for e in events]
    truncated = len(entries) > limit
    return {"entries": entries[-limit:], "truncated": truncated}


def _entry(seq: int, h: Mapping[str, Any], comments: Mapping[str, Any], names: Mapping[str, str]) -> dict[str, Any]:
    action = str(h["action"])
    change = dict(h.get("change") or {})
    entry: dict[str, Any] = {
        "seq": seq, "at": h["occurred_at"], "action": action, "outcome": h["outcome"], "reason_code": h.get("reason_code"),
        "actor": {"ref": h["actor_ref"], "display_name": names.get(h["actor_ref"])}, "command_id": h.get("command_id"), "change": change,
    }  # fmt: skip
    if action in _COMMENT_ACTIONS:
        entry["change"] = {}  # the text is shown from the comment itself (and never again once it is deleted)
        entry["comment"] = comments.get(str(h["subject_id"]))
    return entry
