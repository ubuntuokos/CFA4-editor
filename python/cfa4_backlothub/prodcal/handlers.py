"""Command handlers of the Production Calendar (step 17): ``(engine, actor, params) -> result``; ``commands.py`` binds them to ids."""

from __future__ import annotations

from collections.abc import Mapping
from typing import Any

from sqlalchemy import Engine

from ..db.uow import Actor
from . import events, layers, shooting

Params = Mapping[str, Any]


def _rest(p: Params, *skip: str) -> dict[str, Any]:
    return {k: v for k, v in p.items() if k not in skip}


def layer_list(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return layers.layer_list()


def range_query(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return layers.range_query(engine, p, actor)


def conflicts_query(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return layers.conflicts_query(engine, p, actor)


def event_create(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return events.create(engine, p, actor)


def event_update(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return events.update_event(engine, p["id"], p["row_version"], _rest(p, "id", "row_version"), actor)


def event_cancel_occurrence(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return events.cancel_occurrence(engine, p["id"], p.get("occurrence_local"), actor)


def event_retire(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return events.retire(engine, p["id"], bool(p.get("retired", True)), actor)


def event_get(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return events.get(engine, p["id"], actor)


def event_list(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return events.list_events(engine, p, actor)


def participant_add(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return events.participants(engine, p["id"], p.get("person_ids"), add=True, actor=actor)


def participant_remove(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return events.participants(engine, p["id"], p.get("person_ids"), add=False, actor=actor)


def link_add(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return events.links(engine, p["id"], p.get("subject_kind"), p.get("subject_id"), add=True, actor=actor)


def link_remove(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return events.links(engine, p["id"], p.get("subject_kind"), p.get("subject_id"), add=False, actor=actor)


def shooting_create(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return shooting.create(engine, p, actor)


def shooting_update(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return shooting.update_day(engine, p["id"], p["row_version"], _rest(p, "id", "row_version"), actor)


def shooting_retire(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return shooting.retire(engine, p["id"], bool(p.get("retired", True)), actor)


def shooting_list(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return shooting.list_days(engine, p, actor)
