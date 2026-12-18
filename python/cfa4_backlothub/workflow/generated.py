"""The commands generated from the active definitions (G2-04 section 8): every transition is ``backlot.<area>.<action>``.

The descriptors are built on demand from the active definitions, so a new activation shows up at once; ``commands.changed``
listeners (the control channel, once it exists) are told after an activation or a retirement. A transition command takes
``id`` (the subject), optional ``comment`` and ``row_version``; the rules are the runner's. From the generic command layer
every call is the ``api`` channel: a ``human_only`` transition is refused here (R5.12) and runs only from the GUI's own path.
"""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from sqlalchemy import Engine, select
from sqlalchemy.exc import DBAPIError

from ..db import schema as t
from ..db.uow import Actor, Uow
from ..task import comment
from . import definition as wd
from . import runner

Listener = Callable[[], None]
_LISTENERS: list[Listener] = []


def on_commands_changed(listener: Listener) -> None:
    _LISTENERS.append(listener)


def notify_commands_changed() -> None:
    for listener in list(_LISTENERS):
        try:
            listener()
        except Exception:  # noqa: BLE001 - a broken listener never breaks an activation (R2.5)
            continue


def descriptors(engine: Engine) -> dict[str, dict[str, Any]]:
    """``command id -> {kind, definition code, transition, human_only, ...}`` for every transition of an active definition."""
    out: dict[str, dict[str, Any]] = {}
    try:
        with engine.connect() as conn:
            rows = conn.execute(
                select(t.workflow_definition.c.code, t.workflow_definition.c.target_kind, t.workflow_definition.c.definition)
                .where(t.workflow_definition.c.state == "active")
                .order_by(t.workflow_definition.c.production_id.is_(None).desc(), t.workflow_definition.c.code)
            ).all()
    except DBAPIError:
        return out
    for code, kind, raw in rows:
        try:
            defn = wd.parse(raw)
        except Exception:  # noqa: BLE001 - a stored definition that no longer parses is skipped, not fatal
            continue
        for tr in defn.transitions:
            out.setdefault(tr.command, {
                "id": tr.command, "subject_kind": kind, "definition": code, "transition": tr.code, "to": tr.to,
                "human_only": tr.human_only, "comment_required": tr.comment_required, "roles": list(tr.roles),
            })  # fmt: skip
    return out


def describe(engine: Engine) -> list[dict[str, Any]]:
    """Descriptors in the same shape as the static commands (``commands.list``)."""
    result: list[dict[str, Any]] = []
    for d in descriptors(engine).values():
        result.append({
            "id": d["id"], "label": f"command.{d['id']}", "menu_path": ["Workflow", d["definition"], d["transition"]], "shortcut": None,
            "params": {
                "type": "object",
                "properties": {"id": {"type": "string", "format": "uuid"}, "comment": {"type": "string"}, "row_version": {"type": "integer"}},
                "required": ["id"], "additionalProperties": True,
            },
            "modifies": True, "generated": True, "human_only": d["human_only"],
        })  # fmt: skip
    return result


def run(engine: Engine, command_id: str, params: dict[str, Any], actor: Actor | None) -> dict[str, Any] | None:
    """Run a generated command; ``None`` if ``command_id`` is not one (the caller then reports an unknown command)."""
    info = descriptors(engine).get(command_id)
    if info is None:
        return None
    from ..errors import InvalidInput

    known = {"id", "comment", "row_version"}
    if extra := sorted(set(params) - known):
        raise InvalidInput(f"unknown parameter(s): {', '.join(extra)}")
    if params.get("id") is None:
        raise InvalidInput("missing parameter(s): id")
    rv = params.get("row_version")
    if rv is not None and (isinstance(rv, bool) or not isinstance(rv, int)):
        raise InvalidInput("parameter 'row_version': a number is expected")
    kind, text_ = info["subject_kind"], params.get("comment")
    after = None
    if isinstance(text_, str) and text_.strip() and kind in comment.SUBJECT_KINDS:
        subject_id, code = params["id"], info["transition"]

        def after(u: Uow, _result: dict[str, Any]) -> None:  # the comment travels with the transition, in the same transaction
            comment.insert_in(u, kind, subject_id, text_, None, code)

    return runner.transition(
        engine, kind, params["id"], info["transition"], comment=text_, row_version=rv,
        actor=actor, channel="api", command_id=command_id, after=after,
    )
