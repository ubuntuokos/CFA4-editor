"""Command handlers of Rundown & Story: ``(engine, actor, params) -> result``; the registry (``commands.py``) binds them to ids."""

from __future__ import annotations

from collections.abc import Mapping
from typing import Any

from sqlalchemy import Engine

from ..db.uow import Actor
from . import links, service

Params = Mapping[str, Any]

STORY_FIELDS = ("title", "summary", "owner_person_id", "planned_duration_tick", "script_ref")
RUNDOWN_FIELDS = ("title", "air_ref", "planned_start")


def _pick(p: Params, names: tuple[str, ...]) -> dict[str, Any]:
    return {k: p[k] for k in names if k in p}


def story_create(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return service.create_story(engine, p["production_id"], {"code": p.get("code"), **_pick(p, STORY_FIELDS)}, actor)


def story_update(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return service.update_story(engine, p["id"], p["row_version"], _pick(p, STORY_FIELDS), actor)


def story_get(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return service.get_story(engine, p["id"], actor)


def story_list(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return service.list_stories(engine, p, actor)


def story_archive(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return service.archive_story(engine, p["id"], True, actor)


def story_unarchive(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return service.archive_story(engine, p["id"], False, actor)


def version_list(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return {"versions": service.list_versions(engine, p["id"], actor)}


def version_get(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return service.get_version(engine, p["id"], p["version"], actor)


def version_restore(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return service.restore_version(engine, p["id"], p["version"], p["row_version"], actor)


def link_add(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return links.add_link(engine, p["id"], _pick(p, ("kind", "ref_id", "ref_sha256")), actor)


def link_remove(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return links.remove_link(engine, p["id"], {"id": p.get("link_id"), "kind": p.get("kind"), "ref_id": p.get("ref_id")}, actor)


def link_list(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return {"links": links.list_links(engine, p["id"], actor)}


def story_trace(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return links.trace(engine, p["id"], actor)


def trace_by_ref(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return links.by_ref(engine, p["production_id"], _pick(p, ("kind", "ref_id")), actor)


def rundown_create(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return service.create_rundown(engine, p["production_id"], {"code": p.get("code"), **_pick(p, RUNDOWN_FIELDS)}, actor)


def rundown_update(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return service.update_rundown(engine, p["id"], p["row_version"], _pick(p, RUNDOWN_FIELDS), actor)


def rundown_get(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return service.get_rundown(engine, p["id"], actor)


def rundown_list(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return service.list_rundowns(engine, p, actor)


def rundown_archive(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return service.archive_rundown(engine, p["id"], True, actor)


def rundown_unarchive(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return service.archive_rundown(engine, p["id"], False, actor)


def rundown_status_set(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return service.set_rundown_status(engine, p["id"], p["status"], p.get("row_version"), actor)


def rundown_timing(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return service.rundown_timing(engine, p["id"], actor)


def block_add(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return service.add_block(engine, p["rundown_id"], _pick(p, ("title", "position")), actor)


def block_update(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return service.update_block(engine, p["id"], p["row_version"], _pick(p, ("title",)), actor)


def block_remove(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return service.remove_block(engine, p["id"], actor)


def block_move(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return {"blocks": service.move_block(engine, p["id"], p["position"], actor)}


def item_add(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return service.add_item(engine, p["rundown_id"], _pick(p, ("block_id", "story_id", "position", "planned_duration_tick", "note")), actor)


def item_update(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return service.update_item(engine, p["id"], p["row_version"], _pick(p, ("planned_duration_tick", "actual_duration_tick", "note")), actor)


def item_remove(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return service.remove_item(engine, p["id"], actor)


def item_move(engine: Engine, actor: Actor | None, p: Params) -> Any:
    return {"items": service.move_item(engine, p["id"], _pick(p, ("position", "block_id")), actor)}
