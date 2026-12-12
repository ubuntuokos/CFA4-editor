"""Command handlers of Task Management: ``(engine, actor, params) -> result``; the registry (``commands.py``) binds them to ids."""

from __future__ import annotations

from collections.abc import Mapping
from typing import Any

from sqlalchemy import Engine

from ..db.uow import Actor
from . import comment, history, person, recurrence, tasks

Params = Mapping[str, Any]

_TASK_FIELDS = ("title", "description", "task_type", "priority", "estimate_minutes", "start_date", "due_date", "entity_id", "parent_task_id")


def _rest(p: Params, *skip: str) -> dict[str, Any]:
    return {k: v for k, v in p.items() if k not in skip}


def person_create(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return person.create(engine, p, actor)


def person_update(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return person.update_person(engine, p["id"], p["row_version"], _rest(p, "id", "row_version"), actor)


def person_retire(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return person.retire(engine, p["id"], bool(p.get("retired", True)), actor)


def person_list(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return person.list_persons(engine, p)


def task_create(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return tasks.create_task(engine, p["production_id"], _rest(p, "production_id"), actor)


def task_bulk_create(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return tasks.bulk_create(engine, p["production_id"], _rest(p, "production_id"), actor)


def task_update(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return tasks.update_task(engine, p["id"], p["row_version"], _rest(p, "id", "row_version"), actor)


def task_retire(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return tasks.retire_task(engine, p["id"], bool(p.get("retired", True)), actor)


def task_delete(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return tasks.delete_task(engine, p["id"], actor)


def task_get(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return tasks.get_task(engine, p["id"], actor)


def task_list(engine: Engine, actor: Actor | None, p: Params) -> Any:
    recurrence.materialize_due(engine, p.get("production_id"), None, actor)  # the instances that are due exist before the list is read
    return tasks.list_tasks(engine, p, actor)


def task_type_list(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return tasks.list_types(engine, bool(p.get("include_retired", False)))


def task_assign(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return tasks.assign(engine, p["task_id"], p["person_id"], p.get("role", "assignee"), actor)


def task_unassign(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return tasks.unassign(engine, p["task_id"], p["person_id"], p.get("role", "assignee"), actor)


def dependency_add(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return tasks.add_dependency(engine, p["predecessor_id"], p["successor_id"], p.get("kind", "finish_to_start"), p.get("lag_days", 0), actor)


def dependency_remove(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return tasks.remove_dependency(engine, p["predecessor_id"], p["successor_id"], actor)


def comment_add(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return comment.add(engine, p, actor)


def comment_edit(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return comment.edit(engine, p["id"], p["row_version"], p["body"], actor)


def comment_retire(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return comment.retire(engine, p["id"], actor)


def comment_list(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return comment.list_comments(engine, p["subject_kind"], p["subject_id"], p, actor)


def recurrence_create(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return recurrence.create(engine, p["production_id"], _rest(p, "production_id"), actor)


def recurrence_update(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return recurrence.update_recurrence(engine, p["id"], p["row_version"], _rest(p, "id", "row_version"), actor)


def recurrence_stop(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return recurrence.stop(engine, p["id"], actor)


def recurrence_materialize(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return recurrence.materialize(engine, p["id"], None, actor)


def recurrence_list(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return recurrence.list_recurrences(engine, p["production_id"], actor)


def task_history(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return history.history(engine, p["id"], p, actor)
