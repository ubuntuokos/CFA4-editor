"""The BacklotHub command registry (G2-02 section 3, #51).

Same descriptor fields as ``crates/engine`` commands (``id``, ``label`` as translation key, ``menu_path``, ``shortcut``,
``params`` as JSON Schema, ``enabled``, ``run``), so the Qt6 shell, the CLI and MCP treat them like engine commands.
Ids live in the ``backlot.`` namespace. :func:`run_command` never raises a BacklotHub or audit error: it returns
``{"ok": false, "code": ..., "detail": ...}`` with the stable English code (the UI translates it, #16).
"""

from __future__ import annotations

import uuid
from collections.abc import Callable, Mapping
from dataclasses import dataclass
from typing import Any

from sqlalchemy import Engine

from cfa4_audit import AuditError

from .db.uow import Actor
from .errors import BacklotError, DatabaseUnavailable, InvalidInput
from .production import config as cfg
from .production import milestones as ms
from .production import organizations as orgs
from .production import service as prod
from .structure import config as scfg
from .structure import entities as ent
from .structure import operations as ops
from .dashboard import handlers as dh
from .planning import handlers as ph
from .prodcal import handlers as pch
from .timetrack import handlers as tth
from .search import handlers as sh
from .rundown import handlers as rh
from .task import handlers as th
from .workflow import generated as wf_generated
from .workflow import service as wf

Result = dict[str, Any]


@dataclass(frozen=True)
class Param:
    name: str
    kind: str  # "str" | "int" | "bool" | "uuid" | "date"
    required: bool = False
    help: str = ""


_JSON_TYPES: dict[str, dict[str, Any]] = {"str": {"type": "string"}, "int": {"type": "integer"}, "bool": {"type": "boolean"}, "uuid": {"type": "string", "format": "uuid"}, "date": {"type": "string", "format": "date"}, "json": {"type": "object"}, "array": {"type": "array", "items": {"type": "object"}}, "list": {"type": "array", "items": {"type": ["string", "integer"]}}, "uuids": {"type": "array", "items": {"type": "string", "format": "uuid"}}}


@dataclass(frozen=True)
class Command:
    id: str
    label: str  # translation key
    menu_path: tuple[str, ...]
    params: tuple[Param, ...]
    run: Callable[[Engine, Actor | None, Mapping[str, Any]], Any]
    shortcut: str | None = None
    modifies: bool = True

    def enabled(self, engine: Engine) -> bool:
        return engine is not None

    def schema(self) -> dict[str, Any]:
        """The parameters as a JSON Schema (what ``commands.list`` publishes)."""
        return {
            "type": "object",
            "properties": {p.name: {**_JSON_TYPES[p.kind], **({"description": p.help} if p.help else {})} for p in self.params},
            "required": [p.name for p in self.params if p.required],
            "additionalProperties": True,
        }

    def describe(self) -> dict[str, Any]:
        return {
            "id": self.id, "label": self.label, "menu_path": list(self.menu_path), "shortcut": self.shortcut,
            "params": self.schema(), "modifies": self.modifies,
        }  # fmt: skip


_PRODUCTION_FIELDS = (
    Param("title", "str"), Param("country", "str", help="ISO 3166-1 alpha-2"), Param("currency", "str", help="ISO 4217"),
    Param("reference_currency", "str", help="EUR or USD"), Param("fps_num", "int"), Param("fps_den", "int"),
    Param("width", "int"), Param("height", "int"), Param("pixel_aspect_num", "int"), Param("pixel_aspect_den", "int"),
    Param("start_timecode", "str", help="01:00:00:00"), Param("episode_count", "int"),
    Param("planned_start", "date"), Param("planned_end", "date"), Param("description", "str"),
)  # fmt: skip


def _create(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return prod.create_production(engine, p, actor)


def _update(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    changes = {k: v for k, v in p.items() if k not in ("id", "row_version")}
    return prod.update_production(engine, p["id"], p["row_version"], changes, actor)


def _get(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return prod.get_production(engine, p["id"], actor)


def _list(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return prod.list_productions(
        engine, type=p.get("type"), status=p.get("status"), active=p.get("active"), limit=p.get("limit", 100),
        offset=p.get("offset", 0), actor=actor,
    )  # fmt: skip


def _members(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return prod.list_members(engine, p["id"], actor)


def _ms_add(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return ms.add_milestone(engine, p["production_id"], p["name"], p["due_date"], actor)


def _ms_update(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return ms.update_milestone(engine, p["id"], p["row_version"], {k: v for k, v in p.items() if k not in ("id", "row_version")}, actor)


def _ms_remove(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return ms.remove_milestone(engine, p["id"], p.get("row_version"), actor)


def _ms_list(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return ms.list_milestones(engine, p["production_id"], actor)


def _org_create(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return orgs.create_organization(engine, p, actor)


def _org_update(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return orgs.update_organization(engine, p["id"], p["row_version"], {k: v for k, v in p.items() if k not in ("id", "row_version")}, actor)


def _org_list(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return orgs.list_organizations(
        engine, query=p.get("query"), include_retired=bool(p.get("include_retired", False)), limit=p.get("limit", 100), offset=p.get("offset", 0)
    )


def _link(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return orgs.link_organization(engine, p["production_id"], p["organization_id"], p["role"], actor)


def _unlink(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return orgs.unlink_organization(engine, p["production_id"], p["organization_id"], p["role"], actor)


def _linked(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return orgs.list_linked(engine, p["production_id"], actor)


def _type_create(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return cfg.create_type(engine, p, actor)


def _type_update(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return cfg.update_type(engine, p["code"], p["row_version"], {k: v for k, v in p.items() if k not in ("code", "row_version")}, actor)


def _type_list(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return cfg.list_types(engine, include_retired=bool(p.get("include_retired", False)))


def _sl_create(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return cfg.create_status_list(engine, p["code"], actor)


def _sl_list(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return cfg.list_status_lists(engine)


def _status_add(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return cfg.add_status(engine, p["status_list"], p, actor)


def _status_update(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return cfg.update_status(engine, p["id"], p["row_version"], {k: v for k, v in p.items() if k not in ("id", "row_version")}, actor)


_TIMING_PARAMS = (Param("frame_in", "int"), Param("frame_out", "int"), Param("handle_in", "int"), Param("handle_out", "int"))


def _st_tree(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return ent.tree_level(
        engine, p["production_id"], p.get("parent_id"), kind=p.get("kind", "structural"), type=p.get("type"),
        include_retired=bool(p.get("include_retired", False)), limit=p.get("limit", 500), offset=p.get("offset", 0), actor=actor,
    )  # fmt: skip


def _st_create(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return ent.create_entity(engine, p["production_id"], {k: v for k, v in p.items() if k != "production_id"}, actor)


def _st_update(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return ent.update_entity(engine, p["id"], p["row_version"], {k: v for k, v in p.items() if k not in ("id", "row_version")}, actor)


def _st_get(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return ent.get_entity(engine, p["id"], actor)


def _st_link_add(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return ent.add_link(engine, p["from_id"], p["to_id"], p["link_type"], p.get("metadata"), actor)


def _st_link_remove(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return ent.remove_link(engine, p["id"], actor)


def _st_link_list(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return ent.list_links(engine, p["entity_id"], link_type=p.get("link_type"), actor=actor)


def _st_move(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return ops.move_entity(engine, p["id"], p["row_version"], p.get("parent_id"), actor)


def _st_reorder(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return ops.reorder_entity(engine, p["id"], p["row_version"], p["position"], actor)


def _st_merge(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return ops.merge_entity(engine, p["source_id"], p["target_id"], actor)


def _st_retire(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return ops.retire_entity(engine, p["id"], p["row_version"], p.get("retired", True), actor)


def _st_delete(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return ops.delete_entity(engine, p["id"], p["row_version"], actor)


def _st_impact(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return ops.impact(engine, p["id"], link_type=p.get("link_type"), actor=actor)


def _et_create(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return scfg.create_entity_type(engine, p, actor)


def _et_update(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return scfg.update_entity_type(engine, p["code"], p["row_version"], {k: v for k, v in p.items() if k not in ("code", "row_version")}, actor)


def _et_list(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return scfg.list_entity_types(engine, bool(p.get("include_retired", False)))


def _tpl_list(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return scfg.list_templates(engine)


def _tpl_create(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return scfg.create_template(engine, p, actor)


def _tpl_rule_add(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return scfg.add_template_rule(engine, p["template"], {k: v for k, v in p.items() if k != "template"}, actor)


def _tpl_rule_remove(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return scfg.remove_template_rule(engine, p["template"], {k: v for k, v in p.items() if k != "template"}, actor)


def _rule_list(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return scfg.list_rules(engine, p["production_id"], actor)


def _rule_add(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return scfg.add_rule(engine, p["production_id"], {k: v for k, v in p.items() if k != "production_id"}, actor)


def _rule_remove(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return scfg.remove_rule(engine, p["production_id"], {k: v for k, v in p.items() if k != "production_id"}, actor)


_ORG_FIELDS = (
    Param("legal_name", "str"), Param("country", "str", help="ISO 3166-1 alpha-2"), Param("registration_no", "str"),
    Param("tax_no", "str"), Param("notes", "str"),
)  # fmt: skip

def _wf_create(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return wf.create_definition(engine, p, actor)


def _wf_update(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return wf.update_definition(engine, p["id"], p["row_version"], p["definition"], actor)


def _wf_validate(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return wf.validate_definition(engine, p["id"])


def _wf_activate(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return wf.activate_definition(engine, p["id"], actor)


def _wf_retire(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return wf.retire_definition(engine, p["id"], actor)


def _wf_diagram(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return wf.diagram(engine, p["id"])


def _wf_list(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return wf.list_definitions(engine, p.get("code"), p.get("state"))


def _open_ui(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    """``backlot.open``: start the BacklotHub window as its own process (never inside the caller's); the connection string is inherited
    from the environment (``CFA4_DB_CONNINFO``), so no password appears on a command line."""
    import subprocess
    import sys

    argv = [sys.executable, "-m", "cfa4_backlothub.ui.app"]
    for key in ("production_id", "task_id"):
        if p.get(key) is not None:
            argv += [f"--{key.removesuffix('_id')}", str(p[key])]
    proc = subprocess.Popen(argv, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)  # noqa: S603
    return {"started": True, "pid": proc.pid}


def _wf_available(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return wf.available(engine, p["subject_kind"], p["subject_id"], actor)  # a command call is never the GUI's own gesture path


def _wf_overdue(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return wf.overdue(engine, p.get("production_id"), actor)


def _wf_migrate(engine: Engine, actor: Actor | None, p: Mapping[str, Any]) -> Any:
    return wf.migrate_instances(engine, p["from_definition_id"], p["to_definition_id"], p.get("state_map"), p.get("subject_id"), actor)


_TASK_FIELDS = (
    Param("description", "str"), Param("task_type", "str", help="a task type code; default general"), Param("priority", "str", help="low, normal, high, urgent"),
    Param("estimate_minutes", "int"), Param("start_date", "date"), Param("due_date", "date"),
    Param("entity_id", "uuid", help="the element the task belongs to"), Param("parent_task_id", "uuid", help="makes it a subtask"),
)
# `title` is required on create and optional on update, so each command lists it itself.
_TASK_FIELDS_UPDATE = (Param("title", "str"), *_TASK_FIELDS)

_STORY_FIELDS = (
    Param("summary", "str"), Param("owner_person_id", "uuid"), Param("planned_duration_tick", "int", help="ticks, 254016000000 per second"),
    Param("script_ref", "json", help="a Script Breakdown reference"),
)
_RUNDOWN_FIELDS = (Param("air_ref", "str"), Param("planned_start", "str", help="ISO date-time with a time zone"))

COMMANDS: dict[str, Command] = {
    c.id: c
    for c in (
        Command(
            "backlot.production.create", "command.backlot.production.create", ("Production", "New"),
            (Param("code", "str", True, "2..32 of A-Z 0-9 _ -"), Param("type", "str", True, "film, series, commercial, animation, vfx"),
             Param("status", "str"), *_PRODUCTION_FIELDS),
            _create,
        ),
        Command(
            "backlot.production.update", "command.backlot.production.update", ("Production", "Edit"),
            (Param("id", "uuid", True), Param("row_version", "int", True, "the version that was read"), *_PRODUCTION_FIELDS),
            _update,
        ),
        Command("backlot.production.get", "command.backlot.production.get", ("Production", "Open"), (Param("id", "uuid", True),), _get, modifies=False),
        Command(
            "backlot.production.list", "command.backlot.production.list", ("Production", "List"),
            (Param("type", "str"), Param("status", "str"), Param("active", "bool"), Param("limit", "int"), Param("offset", "int")),
            _list, modifies=False,
        ),
        Command(
            "backlot.production.member.list", "command.backlot.production.member.list", ("Production", "Members"),
            (Param("id", "uuid", True),), _members, modifies=False,
        ),
        Command(
            "backlot.production.type.create", "command.backlot.production.type.create", ("Settings", "Production types", "New"),
            (Param("code", "str", True), Param("label", "str", True), Param("status_list", "str", True, "code of a status list")), _type_create,
        ),
        Command(
            "backlot.production.type.update", "command.backlot.production.type.update", ("Settings", "Production types", "Edit"),
            (Param("code", "str", True), Param("row_version", "int", True), Param("label", "str"), Param("status_list", "str"),
             Param("retired", "bool", help="no new productions of this type")),
            _type_update,
        ),
        Command(
            "backlot.production.type.list", "command.backlot.production.type.list", ("Settings", "Production types", "List"),
            (Param("include_retired", "bool"),), _type_list, modifies=False,
        ),
        Command(
            "backlot.status_list.create", "command.backlot.status_list.create", ("Settings", "Status lists", "New"),
            (Param("code", "str", True),), _sl_create,
        ),
        Command(
            "backlot.status_list.list", "command.backlot.status_list.list", ("Settings", "Status lists", "List"), (), _sl_list, modifies=False
        ),
        Command(
            "backlot.status.add", "command.backlot.status.add", ("Settings", "Status lists", "Add status"),
            (Param("status_list", "str", True), Param("code", "str", True), Param("label", "str", True),
             Param("category", "str", True, "planned, active, on_hold, closed, cancelled")),
            _status_add,
        ),
        Command(
            "backlot.status.update", "command.backlot.status.update", ("Settings", "Status lists", "Edit status"),
            (Param("id", "uuid", True), Param("row_version", "int", True), Param("label", "str"), Param("category", "str"), Param("ordinal", "int")),
            _status_update,
        ),
        Command(
            "backlot.production.milestone.add", "command.backlot.production.milestone.add", ("Production", "Milestones", "Add"),
            (Param("production_id", "uuid", True), Param("name", "str", True), Param("due_date", "date", True)), _ms_add,
        ),
        Command(
            "backlot.production.milestone.update", "command.backlot.production.milestone.update", ("Production", "Milestones", "Edit"),
            (Param("id", "uuid", True), Param("row_version", "int", True), Param("name", "str"), Param("due_date", "date"),
             Param("done", "bool", help="mark done or open again"), Param("ordinal", "int")),
            _ms_update,
        ),
        Command(
            "backlot.production.milestone.remove", "command.backlot.production.milestone.remove", ("Production", "Milestones", "Remove"),
            (Param("id", "uuid", True), Param("row_version", "int")), _ms_remove,
        ),
        Command(
            "backlot.production.milestone.list", "command.backlot.production.milestone.list", ("Production", "Milestones", "List"),
            (Param("production_id", "uuid", True),), _ms_list, modifies=False,
        ),
        Command(
            "backlot.organization.create", "command.backlot.organization.create", ("Organization", "New"),
            (Param("name", "str", True), *_ORG_FIELDS), _org_create,
        ),
        Command(
            "backlot.organization.update", "command.backlot.organization.update", ("Organization", "Edit"),
            (Param("id", "uuid", True), Param("row_version", "int", True), Param("name", "str"), *_ORG_FIELDS,
             Param("retired", "bool", help="retire or bring back")),
            _org_update,
        ),
        Command(
            "backlot.organization.list", "command.backlot.organization.list", ("Organization", "List"),
            (Param("query", "str"), Param("include_retired", "bool"), Param("limit", "int"), Param("offset", "int")), _org_list, modifies=False,
        ),
        Command(
            "backlot.production.organization.link", "command.backlot.production.organization.link", ("Production", "Organizations", "Link"),
            (Param("production_id", "uuid", True), Param("organization_id", "uuid", True), Param("role", "str", True, "client, producer, coproducer, subcontractor, distributor, other")),
            _link,
        ),
        Command(
            "backlot.production.organization.unlink", "command.backlot.production.organization.unlink", ("Production", "Organizations", "Unlink"),
            (Param("production_id", "uuid", True), Param("organization_id", "uuid", True), Param("role", "str", True)), _unlink,
        ),
        Command(
            "backlot.production.organization.list", "command.backlot.production.organization.list", ("Production", "Organizations", "List"),
            (Param("production_id", "uuid", True),), _linked, modifies=False,
        ),
        Command(
            "backlot.structure.tree", "command.backlot.structure.tree", ("Structure", "Tree"),
            (Param("production_id", "uuid", True), Param("parent_id", "uuid", help="none: the top level"),
             Param("kind", "str", help="structural (default) or asset"), Param("type", "str"), Param("include_retired", "bool"),
             Param("limit", "int"), Param("offset", "int")),
            _st_tree, modifies=False,
        ),
        Command(
            "backlot.structure.entity.create", "command.backlot.structure.entity.create", ("Structure", "New element"),
            (Param("production_id", "uuid", True), Param("type", "str", True, "entity type code"), Param("parent_id", "uuid"),
             Param("code", "str", True), Param("name", "str", True), Param("description", "str"), Param("metadata", "json"), *_TIMING_PARAMS),
            _st_create,
        ),
        Command(
            "backlot.structure.entity.update", "command.backlot.structure.entity.update", ("Structure", "Edit element"),
            (Param("id", "uuid", True), Param("row_version", "int", True), Param("code", "str"), Param("name", "str"),
             Param("description", "str"), Param("metadata", "json"), *_TIMING_PARAMS),
            _st_update,
        ),
        Command("backlot.structure.entity.get", "command.backlot.structure.entity.get", ("Structure", "Open element"), (Param("id", "uuid", True),), _st_get, modifies=False),
        Command(
            "backlot.structure.link.add", "command.backlot.structure.link.add", ("Structure", "Links", "Add"),
            (Param("from_id", "uuid", True), Param("to_id", "uuid", True), Param("link_type", "str", True, "casting or setting"), Param("metadata", "json")),
            _st_link_add,
        ),
        Command("backlot.structure.link.remove", "command.backlot.structure.link.remove", ("Structure", "Links", "Remove"), (Param("id", "uuid", True),), _st_link_remove),
        Command(
            "backlot.structure.link.list", "command.backlot.structure.link.list", ("Structure", "Links", "List"),
            (Param("entity_id", "uuid", True), Param("link_type", "str")), _st_link_list, modifies=False,
        ),
        Command(
            "backlot.structure.entity.move", "command.backlot.structure.entity.move", ("Structure", "Move element"),
            (Param("id", "uuid", True), Param("row_version", "int", True), Param("parent_id", "uuid", help="none: the top level")), _st_move,
        ),
        Command(
            "backlot.structure.entity.reorder", "command.backlot.structure.entity.reorder", ("Structure", "Reorder element"),
            (Param("id", "uuid", True), Param("row_version", "int", True), Param("position", "int", True, "1 = first among the siblings")),
            _st_reorder,
        ),
        Command(
            "backlot.structure.entity.merge", "command.backlot.structure.entity.merge", ("Structure", "Merge elements"),
            (Param("source_id", "uuid", True, "retired after the merge"), Param("target_id", "uuid", True)), _st_merge,
        ),
        Command(
            "backlot.structure.entity.retire", "command.backlot.structure.entity.retire", ("Structure", "Retire element"),
            (Param("id", "uuid", True), Param("row_version", "int", True), Param("retired", "bool", help="false: bring back")), _st_retire,
        ),
        Command(
            "backlot.structure.entity.delete", "command.backlot.structure.entity.delete", ("Structure", "Delete element"),
            (Param("id", "uuid", True), Param("row_version", "int", True)), _st_delete,
        ),
        Command(
            "backlot.structure.impact", "command.backlot.structure.impact", ("Structure", "Impact"),
            (Param("id", "uuid", True), Param("link_type", "str")), _st_impact, modifies=False,
        ),
        Command(
            "backlot.structure.entity_type.create", "command.backlot.structure.entity_type.create", ("Settings", "Element types", "New"),
            (Param("code", "str", True), Param("label", "str", True), Param("kind", "str", True, "structural or asset"),
             Param("has_timing", "bool", help="structural types only"), Param("icon", "str")),
            _et_create,
        ),
        Command(
            "backlot.structure.entity_type.update", "command.backlot.structure.entity_type.update", ("Settings", "Element types", "Edit"),
            (Param("code", "str", True), Param("row_version", "int", True), Param("label", "str"), Param("icon", "str"),
             Param("retired", "bool", help="no new elements of this type"), Param("has_timing", "bool", help="only while no element has the type")),
            _et_update,
        ),
        Command(
            "backlot.structure.entity_type.list", "command.backlot.structure.entity_type.list", ("Settings", "Element types", "List"),
            (Param("include_retired", "bool"),), _et_list, modifies=False,
        ),
        Command("backlot.structure.template.list", "command.backlot.structure.template.list", ("Settings", "Structure templates", "List"), (), _tpl_list, modifies=False),
        Command(
            "backlot.structure.template.create", "command.backlot.structure.template.create", ("Settings", "Structure templates", "New"),
            (Param("code", "str", True), Param("label", "str", True), Param("production_type", "str", True, "one template per production type")),
            _tpl_create,
        ),
        Command(
            "backlot.structure.template.rule.add", "command.backlot.structure.template.rule.add", ("Settings", "Structure templates", "Add rule"),
            (Param("template", "str", True), Param("parent", "str", help="structural type code; none: top level"), Param("child", "str", True)),
            _tpl_rule_add,
        ),
        Command(
            "backlot.structure.template.rule.remove", "command.backlot.structure.template.rule.remove", ("Settings", "Structure templates", "Remove rule"),
            (Param("template", "str", True), Param("parent", "str"), Param("child", "str", True)), _tpl_rule_remove,
        ),
        Command(
            "backlot.structure.rule.list", "command.backlot.structure.rule.list", ("Structure", "Rules", "List"),
            (Param("production_id", "uuid", True),), _rule_list, modifies=False,
        ),
        Command(
            "backlot.structure.rule.add", "command.backlot.structure.rule.add", ("Structure", "Rules", "Add"),
            (Param("production_id", "uuid", True), Param("parent", "str", help="structural type code; none: top level"), Param("child", "str", True)),
            _rule_add,
        ),
        Command(
            "backlot.structure.rule.remove", "command.backlot.structure.rule.remove", ("Structure", "Rules", "Remove"),
            (Param("production_id", "uuid", True), Param("parent", "str"), Param("child", "str", True)), _rule_remove,
        ),
        Command(
            "backlot.wf.definition.create", "command.backlot.wf.definition.create", ("Settings", "Workflows", "New"),
            (Param("code", "str", True), Param("definition", "json", True), Param("production_id", "uuid", help="a production's own override")),
            _wf_create,
        ),
        Command(
            "backlot.wf.definition.update", "command.backlot.wf.definition.update", ("Settings", "Workflows", "Edit"),
            (Param("id", "uuid", True), Param("row_version", "int", True), Param("definition", "json", True)), _wf_update,
        ),
        Command("backlot.wf.definition.validate", "command.backlot.wf.definition.validate", ("Settings", "Workflows", "Validate"),
                (Param("id", "uuid", True),), _wf_validate, modifies=False),
        Command("backlot.wf.definition.activate", "command.backlot.wf.definition.activate", ("Settings", "Workflows", "Activate"),
                (Param("id", "uuid", True),), _wf_activate),
        Command("backlot.wf.definition.retire", "command.backlot.wf.definition.retire", ("Settings", "Workflows", "Retire"),
                (Param("id", "uuid", True),), _wf_retire),
        Command("backlot.wf.definition.diagram", "command.backlot.wf.definition.diagram", ("Settings", "Workflows", "Diagram"),
                (Param("id", "uuid", True),), _wf_diagram, modifies=False),
        Command("backlot.wf.definition.list", "command.backlot.wf.definition.list", ("Settings", "Workflows", "List"),
                (Param("code", "str"), Param("state", "str")), _wf_list, modifies=False),
        Command("backlot.wf.available", "command.backlot.wf.available", ("Workflow", "Available transitions"),
                (Param("subject_kind", "str", True), Param("subject_id", "uuid", True)), _wf_available),
        Command("backlot.wf.overdue", "command.backlot.wf.overdue", ("Workflow", "Overdue"),
                (Param("production_id", "uuid"),), _wf_overdue, modifies=False),
        Command(
            "backlot.wf.instance.migrate", "command.backlot.wf.instance.migrate", ("Settings", "Workflows", "Migrate subjects"),
            (Param("from_definition_id", "uuid", True), Param("to_definition_id", "uuid", True), Param("state_map", "json"), Param("subject_id", "uuid")),
            _wf_migrate,
        ),
        # ---- Task Management (step 5, G2-05 section 7)
        Command("backlot.person.create", "command.backlot.person.create", ("Settings", "Persons", "New"),
                (Param("display_name", "str", True), Param("os_user_ref", "str", help="bind an operating-system user, e.g. uid:1000/istvan")), th.person_create),
        Command("backlot.person.update", "command.backlot.person.update", ("Settings", "Persons", "Edit"),
                (Param("id", "uuid", True), Param("row_version", "int", True), Param("display_name", "str"), Param("os_user_ref", "str")), th.person_update),
        Command("backlot.person.retire", "command.backlot.person.retire", ("Settings", "Persons", "Retire"),
                (Param("id", "uuid", True), Param("retired", "bool", help="false brings the person back")), th.person_retire),
        Command("backlot.person.list", "command.backlot.person.list", ("Settings", "Persons", "List"),
                (Param("query", "str"), Param("include_retired", "bool"), Param("limit", "int"), Param("offset", "int")), th.person_list, modifies=False),
        Command("backlot.task.create", "command.backlot.task.create", ("Task", "New"),
                (Param("production_id", "uuid", True), Param("title", "str", True), *_TASK_FIELDS), th.task_create),
        Command("backlot.task.bulk_create", "command.backlot.task.bulk_create", ("Task", "New for many elements"),
                (Param("production_id", "uuid", True), Param("task_type", "str", True), Param("entity_ids", "uuids"), Param("under_entity_id", "uuid"),
                 Param("entity_type", "str", help="with under_entity_id: the element type to give a task to"), Param("title", "str", help="may contain {code} and {name}"),
                 Param("description", "str"), Param("priority", "str"), Param("estimate_minutes", "int"), Param("start_date", "date"), Param("due_date", "date")),
                th.task_bulk_create),
        Command("backlot.task.update", "command.backlot.task.update", ("Task", "Edit"),
                (Param("id", "uuid", True), Param("row_version", "int", True), *_TASK_FIELDS_UPDATE), th.task_update),
        Command("backlot.task.retire", "command.backlot.task.retire", ("Task", "Retire"),
                (Param("id", "uuid", True), Param("retired", "bool", help="false brings the task back")), th.task_retire),
        Command("backlot.task.delete", "command.backlot.task.delete", ("Task", "Delete"), (Param("id", "uuid", True),), th.task_delete),
        Command("backlot.task.get", "command.backlot.task.get", ("Task", "Open"), (Param("id", "uuid", True),), th.task_get, modifies=False),
        Command("backlot.task.list", "command.backlot.task.list", ("Task", "List"),
                (Param("production_id", "uuid"), Param("entity_id", "uuid"), Param("under_entity_id", "uuid"), Param("parent_task_id", "uuid"),
                 Param("top_level", "bool"), Param("status", "str"), Param("status_category", "str"), Param("task_type", "str"),
                 Param("assignee_person_id", "uuid"), Param("mine", "bool", help="assigned to the acting user"), Param("due_before", "date"),
                 Param("due_from", "date"), Param("open", "bool", help="not finished or cancelled"), Param("overdue", "bool"), Param("include_retired", "bool"), Param("limit", "int"), Param("offset", "int")), th.task_list, modifies=False),
        Command("backlot.task.history", "command.backlot.task.history", ("Task", "History"),
                (Param("id", "uuid", True), Param("limit", "int", help="the latest entries, at most 5000")), th.task_history, modifies=False),
        Command("backlot.task.type.list", "command.backlot.task.type.list", ("Settings", "Task types", "List"),
                (Param("include_retired", "bool"),), th.task_type_list, modifies=False),
        Command("backlot.task.assign", "command.backlot.task.assign", ("Task", "Assign"),
                (Param("task_id", "uuid", True), Param("person_id", "uuid", True), Param("role", "str", help="assignee, contributor, reviewer")), th.task_assign),
        Command("backlot.task.unassign", "command.backlot.task.unassign", ("Task", "Unassign"),
                (Param("task_id", "uuid", True), Param("person_id", "uuid", True), Param("role", "str")), th.task_unassign),
        Command("backlot.task.dependency.add", "command.backlot.task.dependency.add", ("Task", "Dependencies", "Add"),
                (Param("predecessor_id", "uuid", True), Param("successor_id", "uuid", True), Param("kind", "str", help="finish_to_start, start_to_start"),
                 Param("lag_days", "int")), th.dependency_add),
        Command("backlot.task.dependency.remove", "command.backlot.task.dependency.remove", ("Task", "Dependencies", "Remove"),
                (Param("predecessor_id", "uuid", True), Param("successor_id", "uuid", True)), th.dependency_remove),
        Command("backlot.task.recurrence.create", "command.backlot.task.recurrence.create", ("Task", "Recurrence", "New"),
                (Param("production_id", "uuid", True), Param("rrule", "str", True, "RFC 5545, e.g. FREQ=WEEKLY;BYDAY=MO"), Param("dtstart", "date", True),
                 Param("until", "date"), Param("template", "json", True, "title, task_type, description, priority, estimate_minutes, entity_id, due_offset_days, assignees")),
                th.recurrence_create),
        Command("backlot.task.recurrence.update", "command.backlot.task.recurrence.update", ("Task", "Recurrence", "Edit"),
                (Param("id", "uuid", True), Param("row_version", "int", True), Param("rrule", "str"), Param("dtstart", "date"), Param("until", "date"),
                 Param("template", "json")), th.recurrence_update),
        Command("backlot.task.recurrence.stop", "command.backlot.task.recurrence.stop", ("Task", "Recurrence", "Stop"), (Param("id", "uuid", True),), th.recurrence_stop),
        Command("backlot.task.recurrence.materialize", "command.backlot.task.recurrence.materialize", ("Task", "Recurrence", "Create instances"),
                (Param("id", "uuid", True),), th.recurrence_materialize),
        Command("backlot.task.recurrence.list", "command.backlot.task.recurrence.list", ("Task", "Recurrence", "List"),
                (Param("production_id", "uuid", True),), th.recurrence_list, modifies=False),
        Command("backlot.comment.add", "command.backlot.comment.add", ("Comment", "Add"),
                (Param("subject_kind", "str", True, "task, entity, production"), Param("subject_id", "uuid", True), Param("body", "str", True),
                 Param("reply_to_id", "uuid"), Param("transition", "str", help="a transition code of the subject's workflow, run together with the comment")),
                th.comment_add),
        Command("backlot.comment.edit", "command.backlot.comment.edit", ("Comment", "Edit"),
                (Param("id", "uuid", True), Param("row_version", "int", True), Param("body", "str", True)), th.comment_edit),
        Command("backlot.comment.retire", "command.backlot.comment.retire", ("Comment", "Delete"), (Param("id", "uuid", True),), th.comment_retire),
        # ---- Production Dashboard (step 6, G2-06 section 7)
        Command("backlot.dashboard.tiles", "command.backlot.dashboard.tiles", ("Dashboard", "Tiles"), (), dh.tiles, modifies=False),
        Command("backlot.dashboard.tile", "command.backlot.dashboard.tile", ("Dashboard", "Tile"),
                (Param("tile_id", "str", True), Param("production_id", "uuid"), Param("params", "json")), dh.tile, modifies=False),
        Command("backlot.dashboard.summary", "command.backlot.dashboard.summary", ("Dashboard", "Summary"),
                (Param("production_id", "uuid", True),), dh.summary, modifies=False),
        Command("backlot.dashboard.changed", "command.backlot.dashboard.changed", ("Dashboard", "Changed"),
                (Param("since_seq", "int"),), dh.changed, modifies=False),
        Command("backlot.dashboard.layout.list", "command.backlot.dashboard.layout.list", ("Dashboard", "Views", "List"),
                (Param("production_id", "uuid"),), dh.layout_list, modifies=False),
        Command("backlot.dashboard.layout.save", "command.backlot.dashboard.layout.save", ("Dashboard", "Views", "Save"),
                (Param("name", "str", True), Param("layout", "array", True), Param("production_id", "uuid"), Param("id", "uuid"), Param("row_version", "int")), dh.layout_save),
        Command("backlot.dashboard.layout.delete", "command.backlot.dashboard.layout.delete", ("Dashboard", "Views", "Delete"),
                (Param("id", "uuid", True),), dh.layout_delete),
        Command("backlot.dashboard.layout.set_default", "command.backlot.dashboard.layout.set_default", ("Dashboard", "Views", "Default"),
                (Param("id", "uuid", True),), dh.layout_set_default),
        # ---- Search (step 7, G2-07 section 7)
        Command("backlot.search.query", "command.backlot.search.query", ("Search", "Query"),
                (Param("text", "str"), Param("types", "array"), Param("production_id", "uuid"), Param("where", "json"), Param("sort", "array"),
                 Param("limit", "int"), Param("after", "str"), Param("include_retired", "bool"), Param("facets", "bool")), sh.query, modifies=False),
        Command("backlot.search.types", "command.backlot.search.types", ("Search", "Types"), (), sh.types, modifies=False),
        Command("backlot.search.related", "command.backlot.search.related", ("Search", "Related"),
                (Param("type", "str", True), Param("id", "uuid", True)), sh.related, modifies=False),
        Command("backlot.search.saved.list", "command.backlot.search.saved.list", ("Search", "Saved", "List"),
                (Param("production_id", "uuid"),), sh.saved_list, modifies=False),
        Command("backlot.search.saved.save", "command.backlot.search.saved.save", ("Search", "Saved", "Save"),
                (Param("name", "str", True), Param("query", "json", True), Param("production_id", "uuid"), Param("shared", "bool"), Param("id", "uuid"), Param("row_version", "int")), sh.saved_save),
        Command("backlot.search.saved.delete", "command.backlot.search.saved.delete", ("Search", "Saved", "Delete"),
                (Param("id", "uuid", True),), sh.saved_delete),
        Command("backlot.search.saved.run", "command.backlot.search.saved.run", ("Search", "Saved", "Run"),
                (Param("id", "uuid", True), Param("limit", "int"), Param("after", "str"), Param("facets", "bool")), sh.saved_run, modifies=False),
        # ---- Rundown & Story (step 27, RS-G2 section 7)
        Command("backlot.story.create", "command.backlot.story.create", ("Story", "New"),
                (Param("production_id", "uuid", True), Param("code", "str", True), Param("title", "str", True), *_STORY_FIELDS), rh.story_create),
        Command("backlot.story.update", "command.backlot.story.update", ("Story", "Edit"),
                (Param("id", "uuid", True), Param("row_version", "int", True), Param("title", "str"), *_STORY_FIELDS), rh.story_update),
        Command("backlot.story.get", "command.backlot.story.get", ("Story", "Open"), (Param("id", "uuid", True),), rh.story_get, modifies=False),
        Command("backlot.story.list", "command.backlot.story.list", ("Story", "List"),
                (Param("production_id", "uuid", True), Param("status", "str"), Param("include_archived", "bool"), Param("limit", "int"), Param("offset", "int")),
                rh.story_list, modifies=False),
        Command("backlot.story.archive", "command.backlot.story.archive", ("Story", "Archive"), (Param("id", "uuid", True),), rh.story_archive),
        Command("backlot.story.unarchive", "command.backlot.story.unarchive", ("Story", "Unarchive"), (Param("id", "uuid", True),), rh.story_unarchive),
        Command("backlot.story.version.list", "command.backlot.story.version.list", ("Story", "Versions", "List"), (Param("id", "uuid", True),), rh.version_list, modifies=False),
        Command("backlot.story.version.get", "command.backlot.story.version.get", ("Story", "Versions", "Open"),
                (Param("id", "uuid", True), Param("version", "int", True)), rh.version_get, modifies=False),
        Command("backlot.story.version.restore", "command.backlot.story.version.restore", ("Story", "Versions", "Restore"),
                (Param("id", "uuid", True), Param("version", "int", True), Param("row_version", "int", True)), rh.version_restore),
        Command("backlot.story.link.add", "command.backlot.story.link.add", ("Story", "Links", "Add"),
                (Param("id", "uuid", True), Param("kind", "str", True), Param("ref_id", "str", True), Param("ref_sha256", "str", help="a QC report: 64 hexadecimal characters")), rh.link_add),
        Command("backlot.story.link.remove", "command.backlot.story.link.remove", ("Story", "Links", "Remove"),
                (Param("id", "uuid", True), Param("link_id", "uuid"), Param("kind", "str"), Param("ref_id", "str")), rh.link_remove),
        Command("backlot.story.link.list", "command.backlot.story.link.list", ("Story", "Links", "List"), (Param("id", "uuid", True),), rh.link_list, modifies=False),
        Command("backlot.story.trace", "command.backlot.story.trace", ("Story", "Trace"), (Param("id", "uuid", True),), rh.story_trace, modifies=False),
        Command("backlot.trace.by_ref", "command.backlot.trace.by_ref", ("Story", "Trace back"),
                (Param("production_id", "uuid", True), Param("kind", "str", True), Param("ref_id", "str", True)), rh.trace_by_ref, modifies=False),
        Command("backlot.rundown.create", "command.backlot.rundown.create", ("Rundown", "New"),
                (Param("production_id", "uuid", True), Param("code", "str", True), Param("title", "str", True), *_RUNDOWN_FIELDS), rh.rundown_create),
        Command("backlot.rundown.update", "command.backlot.rundown.update", ("Rundown", "Edit"),
                (Param("id", "uuid", True), Param("row_version", "int", True), Param("title", "str"), *_RUNDOWN_FIELDS), rh.rundown_update),
        Command("backlot.rundown.get", "command.backlot.rundown.get", ("Rundown", "Open"), (Param("id", "uuid", True),), rh.rundown_get, modifies=False),
        Command("backlot.rundown.list", "command.backlot.rundown.list", ("Rundown", "List"),
                (Param("production_id", "uuid", True), Param("status", "str"), Param("include_archived", "bool"), Param("limit", "int"), Param("offset", "int")),
                rh.rundown_list, modifies=False),
        Command("backlot.rundown.archive", "command.backlot.rundown.archive", ("Rundown", "Archive"), (Param("id", "uuid", True),), rh.rundown_archive),
        Command("backlot.rundown.unarchive", "command.backlot.rundown.unarchive", ("Rundown", "Unarchive"), (Param("id", "uuid", True),), rh.rundown_unarchive),
        Command("backlot.rundown.status.set", "command.backlot.rundown.status.set", ("Rundown", "Status"),
                (Param("id", "uuid", True), Param("status", "str", True), Param("row_version", "int")), rh.rundown_status_set),
        Command("backlot.rundown.timing", "command.backlot.rundown.timing", ("Rundown", "Timing"), (Param("id", "uuid", True),), rh.rundown_timing, modifies=False),
        Command("backlot.rundown.block.add", "command.backlot.rundown.block.add", ("Rundown", "Blocks", "Add"),
                (Param("rundown_id", "uuid", True), Param("title", "str", True), Param("position", "int")), rh.block_add),
        Command("backlot.rundown.block.update", "command.backlot.rundown.block.update", ("Rundown", "Blocks", "Edit"),
                (Param("id", "uuid", True), Param("row_version", "int", True), Param("title", "str", True)), rh.block_update),
        Command("backlot.rundown.block.remove", "command.backlot.rundown.block.remove", ("Rundown", "Blocks", "Remove"), (Param("id", "uuid", True),), rh.block_remove),
        Command("backlot.rundown.block.move", "command.backlot.rundown.block.move", ("Rundown", "Blocks", "Move"),
                (Param("id", "uuid", True), Param("position", "int", True)), rh.block_move),
        Command("backlot.rundown.item.add", "command.backlot.rundown.item.add", ("Rundown", "Items", "Add"),
                (Param("rundown_id", "uuid", True), Param("block_id", "uuid", True), Param("story_id", "uuid", True), Param("position", "int"),
                 Param("planned_duration_tick", "int", help="ticks (254016000000 per second); default the story's own"), Param("note", "str")), rh.item_add),
        Command("backlot.rundown.item.update", "command.backlot.rundown.item.update", ("Rundown", "Items", "Edit"),
                (Param("id", "uuid", True), Param("row_version", "int", True), Param("planned_duration_tick", "int"),
                 Param("actual_duration_tick", "int", help="ticks; null clears the fact"), Param("note", "str")), rh.item_update),
        Command("backlot.rundown.item.remove", "command.backlot.rundown.item.remove", ("Rundown", "Items", "Remove"), (Param("id", "uuid", True),), rh.item_remove),
        Command("backlot.rundown.item.move", "command.backlot.rundown.item.move", ("Rundown", "Items", "Move"),
                (Param("id", "uuid", True), Param("position", "int"), Param("block_id", "uuid", help="another block of the same rundown")), rh.item_move),
        # ---- Resource Planning, preparation (step 15, G2-15 section 6): resources, teams, calendars (no load, Gantt or forecast yet)
        Command("backlot.resource.create", "command.backlot.resource.create", ("Resources", "New"),
                (Param("person_id", "uuid", True), Param("roles", "list", help="roles, e.g. animator, compositor"), Param("note", "str")), ph.resource_create),
        Command("backlot.resource.update", "command.backlot.resource.update", ("Resources", "Edit"),
                (Param("id", "uuid", True), Param("row_version", "int", True), Param("roles", "list"), Param("note", "str")), ph.resource_update),
        Command("backlot.resource.retire", "command.backlot.resource.retire", ("Resources", "Retire"),
                (Param("id", "uuid", True), Param("retired", "bool", help="false brings the resource back")), ph.resource_retire),
        Command("backlot.resource.get", "command.backlot.resource.get", ("Resources", "Get"), (Param("id", "uuid", True),), ph.resource_get, modifies=False),
        Command("backlot.resource.list", "command.backlot.resource.list", ("Resources", "List"),
                (Param("include_retired", "bool"), Param("role", "str"), Param("limit", "int"), Param("offset", "int")), ph.resource_list, modifies=False),
        Command("backlot.resource.calendar.set", "command.backlot.resource.calendar.set", ("Resources", "Work time"),
                (Param("resource_id", "uuid", True), Param("calendar_id", "uuid", True), Param("valid_from", "date", True), Param("percent", "int", help="1..100, part time")),
                ph.resource_calendar_set),
        Command("backlot.calendar.create", "command.backlot.calendar.create", ("Resources", "Calendars", "New"),
                (Param("code", "str", True), Param("name", "str", True), Param("weekly_minutes", "list", True, "Monday..Sunday, minutes"), Param("country", "str")),
                ph.calendar_create),
        Command("backlot.calendar.get", "command.backlot.calendar.get", ("Resources", "Calendars", "Get"), (Param("id", "uuid", True),), ph.calendar_get, modifies=False),
        Command("backlot.calendar.list", "command.backlot.calendar.list", ("Resources", "Calendars", "List"), (), ph.calendar_list, modifies=False),
        Command("backlot.calendar.exception.add", "command.backlot.calendar.exception.add", ("Resources", "Calendars", "Add exception"),
                (Param("calendar_id", "uuid", help="a holiday, other_off or extra_work of a calendar"), Param("resource_id", "uuid", help="a leave, other_off or extra_work of one resource"),
                 Param("kind", "str", True, "holiday, leave, other_off, extra_work"), Param("date_from", "date", True), Param("date_to", "date"),
                 Param("minutes_override", "int", help="the day's minutes; needed by extra_work, otherwise 0 = whole day off"), Param("label", "str")),
                ph.exception_add),
        Command("backlot.calendar.exception.remove", "command.backlot.calendar.exception.remove", ("Resources", "Calendars", "Remove exception"),
                (Param("id", "uuid", True),), ph.exception_remove),
        Command("backlot.calendar.exception.list", "command.backlot.calendar.exception.list", ("Resources", "Calendars", "Exceptions"),
                (Param("calendar_id", "uuid"), Param("resource_id", "uuid"), Param("date_from", "date", True), Param("date_to", "date")), ph.exception_list, modifies=False),
        Command("backlot.team.create", "command.backlot.team.create", ("Resources", "Teams", "New"),
                (Param("code", "str", True), Param("name", "str", True), Param("kind", "str", help="department or team"), Param("production_id", "uuid"), Param("label_key", "str")),
                ph.team_create),
        Command("backlot.team.list", "command.backlot.team.list", ("Resources", "Teams", "List"),
                (Param("production_id", "uuid"), Param("include_retired", "bool"), Param("limit", "int"), Param("offset", "int")), ph.team_list, modifies=False),
        Command("backlot.team.member.add", "command.backlot.team.member.add", ("Resources", "Teams", "Add member"),
                (Param("team_id", "uuid", True), Param("resource_id", "uuid", True), Param("valid_from", "date"), Param("valid_until", "date")), ph.team_member_add),
        Command("backlot.team.member.remove", "command.backlot.team.member.remove", ("Resources", "Teams", "End membership"),
                (Param("team_id", "uuid", True), Param("resource_id", "uuid", True), Param("valid_until", "date")), ph.team_member_remove),
        Command("backlot.resource.load", "command.backlot.resource.load", ("Resources", "Load"),
                (Param("resource_id", "uuid"), Param("team_id", "uuid"), Param("production_id", "uuid"), Param("date_from", "date"), Param("date_to", "date"), Param("as_of", "date"), Param("threshold_percent", "int"), Param("scenario", "uuid", help="a schedule scenario: the plan with its differences")), ph.resource_load, modifies=False),
        Command("backlot.resource.conflicts", "command.backlot.resource.conflicts", ("Resources", "Conflicts"),
                (Param("resource_id", "uuid"), Param("team_id", "uuid"), Param("production_id", "uuid"), Param("date_from", "date"), Param("date_to", "date"), Param("as_of", "date"), Param("threshold_percent", "int"), Param("scenario", "uuid", help="a schedule scenario: the plan with its differences")), ph.resource_conflicts, modifies=False),
        Command("backlot.schedule.forecast", "command.backlot.schedule.forecast", ("Resources", "Forecast"),
                (Param("resource_id", "uuid"), Param("team_id", "uuid"), Param("production_id", "uuid"), Param("date_from", "date"), Param("date_to", "date"), Param("as_of", "date"), Param("threshold_percent", "int"), Param("scenario", "uuid", help="a schedule scenario: the plan with its differences")), ph.schedule_forecast, modifies=False),
        Command("backlot.schedule.gantt", "command.backlot.schedule.gantt", ("Resources", "Schedule", "Gantt"),
                (Param("production_id", "uuid", True), Param("date_from", "date"), Param("date_to", "date")), ph.schedule_gantt, modifies=False),
        Command("backlot.schedule.critical_path", "command.backlot.schedule.critical_path", ("Resources", "Schedule", "Critical path"),
                (Param("production_id", "uuid", True),), ph.schedule_critical_path, modifies=False),
        Command("backlot.schedule.dependencies.check", "command.backlot.schedule.dependencies.check", ("Resources", "Schedule", "Check dependencies"),
                (Param("production_id", "uuid", True),), ph.schedule_check, modifies=False),
        Command("backlot.schedule.shift", "command.backlot.schedule.shift", ("Resources", "Schedule", "Shift"),
                (Param("production_id", "uuid", True), Param("task_id", "uuid", True), Param("working_days", "int", True), Param("cascade", "bool"), Param("dry_run", "bool")),
                ph.schedule_shift),
        Command("backlot.calendar.production.set", "command.backlot.calendar.production.set", ("Resources", "Calendars", "Production calendar"),
                (Param("production_id", "uuid", True), Param("calendar_id", "uuid")), ph.production_calendar_set),
        Command("backlot.calendar.holidays.generate", "command.backlot.calendar.holidays.generate", ("Resources", "Calendars", "Generate holidays"),
                (Param("calendar_id", "uuid", True), Param("years", "list", True), Param("country", "str"), Param("subdivision", "str"), Param("dry_run", "bool")),
                ph.holidays_generate),
        Command("backlot.schedule.scenario.create", "command.backlot.schedule.scenario.create", ("Resources", "Scenarios", "New"),
                (Param("production_id", "uuid", True), Param("name", "str", True), Param("note", "str")), ph.scenario_create),
        Command("backlot.schedule.scenario.set_task", "command.backlot.schedule.scenario.set_task", ("Resources", "Scenarios", "Change task"),
                (Param("scenario_id", "uuid", True), Param("task_id", "uuid", True), Param("start_date", "date"), Param("due_date", "date"), Param("estimate_minutes", "int")), ph.scenario_set_task),
        Command("backlot.schedule.scenario.set_assignment", "command.backlot.schedule.scenario.set_assignment", ("Resources", "Scenarios", "Change assignee"),
                (Param("scenario_id", "uuid", True), Param("task_id", "uuid", True), Param("person_id", "uuid", True), Param("op", "str", True, help="add or remove")), ph.scenario_set_assignment),
        Command("backlot.schedule.scenario.compare", "command.backlot.schedule.scenario.compare", ("Resources", "Scenarios", "Compare"),
                (Param("scenario_id", "uuid", True), Param("date_from", "date"), Param("date_to", "date"), Param("as_of", "date")), ph.scenario_compare, modifies=False),
        Command("backlot.schedule.scenario.accept", "command.backlot.schedule.scenario.accept", ("Resources", "Scenarios", "Accept"),
                (Param("scenario_id", "uuid", True),), ph.scenario_accept),
        Command("backlot.schedule.scenario.discard", "command.backlot.schedule.scenario.discard", ("Resources", "Scenarios", "Discard"),
                (Param("scenario_id", "uuid", True),), ph.scenario_discard),
        Command("backlot.schedule.scenario.list", "command.backlot.schedule.scenario.list", ("Resources", "Scenarios", "List"),
                (Param("production_id", "uuid", True), Param("state", "str")), ph.scenario_list, modifies=False),
        # ---- TimeTracker (step 16, G2-16 section 6): stopper, entries, categories, timesheets (the transitions are generated), report, export
        Command("backlot.time.start", "command.backlot.time.start", ("Time", "Start timer"),
                (Param("production_id", "uuid", True), Param("category_id", "uuid", True), Param("task_id", "uuid"), Param("note", "str"),
                 Param("switch", "bool", help="stop a running timer and start this one"), Param("timezone", "str"), Param("confirm_overlap", "bool")), tth.time_start),
        Command("backlot.time.stop", "command.backlot.time.stop", ("Time", "Stop timer"),
                (Param("ended_at", "str", help="ISO 8601 with offset; required for a stale timer"), Param("timezone", "str"), Param("confirm_overlap", "bool"),
                 Param("stale_hours", "int")), tth.time_stop),
        Command("backlot.time.timer.get", "command.backlot.time.timer.get", ("Time", "Timer"), (Param("stale_hours", "int"),), tth.timer_get, modifies=False),
        Command("backlot.time.timer.discard", "command.backlot.time.timer.discard", ("Time", "Discard timer"), (), tth.timer_discard),
        Command("backlot.time.entry.add", "command.backlot.time.entry.add", ("Time", "Entries", "Add"),
                (Param("production_id", "uuid", True), Param("category_id", "uuid", True), Param("task_id", "uuid"), Param("person_id", "uuid"),
                 Param("work_date", "date"), Param("minutes", "int"), Param("started_at", "str"), Param("ended_at", "str"), Param("note", "str"),
                 Param("timezone", "str"), Param("confirm_overlap", "bool")), tth.entry_add),
        Command("backlot.time.entry.update", "command.backlot.time.entry.update", ("Time", "Entries", "Change"),
                (Param("id", "uuid", True), Param("row_version", "int", True), Param("note", "str"), Param("category_id", "uuid"), Param("task_id", "uuid"),
                 Param("work_date", "date"), Param("minutes", "int"), Param("started_at", "str"), Param("ended_at", "str"), Param("timezone", "str"),
                 Param("confirm_overlap", "bool")), tth.entry_update),
        Command("backlot.time.entry.delete", "command.backlot.time.entry.delete", ("Time", "Entries", "Delete"), (Param("id", "uuid", True),), tth.entry_delete),
        Command("backlot.time.entry.correct", "command.backlot.time.entry.correct", ("Time", "Entries", "Correct"),
                (Param("entry_id", "uuid", True), Param("minutes", "int", True, "signed, not zero"), Param("note", "str", True, "the reason"), Param("work_date", "date")),
                tth.entry_correct),
        Command("backlot.time.entry.get", "command.backlot.time.entry.get", ("Time", "Entries", "Get"), (Param("id", "uuid", True),), tth.entry_get, modifies=False),
        Command("backlot.time.entry.list", "command.backlot.time.entry.list", ("Time", "Entries", "List"),
                (Param("production_id", "uuid"), Param("task_id", "uuid"), Param("person_id", "uuid"), Param("category_id", "uuid"), Param("date_from", "date"), Param("date_to", "date"), Param("timesheet_status", "str"), Param("under_entity_id", "uuid", help="the subtree of this element"), Param("timesheet_id", "uuid"), Param("include_retired", "bool"), Param("limit", "int"), Param("offset", "int")), tth.entry_list, modifies=False),
        Command("backlot.time_category.create", "command.backlot.time_category.create", ("Time", "Categories", "New"),
                (Param("production_id", "uuid", True), Param("code", "str", True), Param("name", "str", True), Param("requires_task", "bool")), tth.category_create),
        Command("backlot.time_category.update", "command.backlot.time_category.update", ("Time", "Categories", "Change"),
                (Param("id", "uuid", True), Param("row_version", "int", True), Param("name", "str"), Param("requires_task", "bool")), tth.category_update),
        Command("backlot.time_category.retire", "command.backlot.time_category.retire", ("Time", "Categories", "Retire"),
                (Param("id", "uuid", True), Param("retired", "bool", help="false brings the category back")), tth.category_retire),
        Command("backlot.time_category.list", "command.backlot.time_category.list", ("Time", "Categories", "List"),
                (Param("production_id", "uuid"), Param("include_retired", "bool")), tth.category_list, modifies=False),
        Command("backlot.timesheet.get", "command.backlot.timesheet.get", ("Time", "Timesheets", "Get"),
                (Param("id", "uuid"), Param("production_id", "uuid"), Param("week_start", "date"), Param("person_id", "uuid")), tth.timesheet_get, modifies=False),
        Command("backlot.timesheet.list", "command.backlot.timesheet.list", ("Time", "Timesheets", "List"),
                (Param("production_id", "uuid", True), Param("person_id", "uuid"), Param("status", "str"), Param("week_from", "date"), Param("week_to", "date"),
                 Param("limit", "int"), Param("offset", "int")), tth.timesheet_list, modifies=False),
        Command("backlot.time.report", "command.backlot.time.report", ("Time", "Report"),
                (Param("production_id", "uuid"), Param("task_id", "uuid"), Param("person_id", "uuid"), Param("category_id", "uuid"), Param("date_from", "date"), Param("date_to", "date"), Param("timesheet_status", "str"), Param("under_entity_id", "uuid", help="the subtree of this element"), Param("group_by", "list", help="up to three of task, entity, person, category, production, task_type, week, month"),
                 Param("limit", "int"), Param("offset", "int")), tth.time_report, modifies=False),
        Command("backlot.time.export", "command.backlot.time.export", ("Time", "Export"),
                (Param("format", "str", True, "csv or pdf"), Param("path", "str", True, "absolute file path"), Param("production_id", "uuid"), Param("task_id", "uuid"), Param("person_id", "uuid"), Param("category_id", "uuid"), Param("date_from", "date"), Param("date_to", "date"), Param("timesheet_status", "str"), Param("under_entity_id", "uuid", help="the subtree of this element"), Param("timesheet_id", "uuid"),
                 Param("group_by", "list")), tth.time_export),
        # ---- Production Calendar (step 17, G2-17 section 6): layers, range, conflicts, events, shooting days
        Command("backlot.calendar.layers", "command.backlot.calendar.layers", ("Calendar", "Layers"), (), pch.layer_list, modifies=False),
        Command("backlot.calendar.range", "command.backlot.calendar.range", ("Calendar", "Range"),
                (Param("production_id", "uuid", True), Param("date_from", "date", True), Param("date_to", "date", True), Param("layers", "list", help="layer ids; default all")),
                pch.range_query, modifies=False),
        Command("backlot.calendar.conflicts", "command.backlot.calendar.conflicts", ("Calendar", "Conflicts"),
                (Param("production_id", "uuid", True), Param("date_from", "date", True), Param("date_to", "date", True)), pch.conflicts_query, modifies=False),
        Command("backlot.calendar.event.create", "command.backlot.calendar.event.create", ("Calendar", "Events", "New"),
                (Param("production_id", "uuid", True), Param("title", "str", True), Param("start_local", "str", True, "local time, YYYY-MM-DDTHH:MM"), Param("end_local", "str", help="local time; an all-day event may leave it out"),
                 Param("tz", "str", help="IANA zone; default the computer's"), Param("all_day", "bool"), Param("busy", "bool"), Param("rrule", "str"), Param("description", "str"),
                 Param("location_text", "str"), Param("participants", "uuids"), Param("links", "array", help="{subject_kind, subject_id}")), pch.event_create),
        Command("backlot.calendar.event.update", "command.backlot.calendar.event.update", ("Calendar", "Events", "Change"),
                (Param("id", "uuid", True), Param("row_version", "int", True), Param("update_scope", "str", help="all (default), occurrence or following"),
                 Param("occurrence_local", "str", help="the original local start of the occurrence (occurrence, following)"), Param("title", "str"), Param("start_local", "str"), Param("end_local", "str"),
                 Param("tz", "str"), Param("all_day", "bool"), Param("busy", "bool"), Param("rrule", "str"), Param("description", "str"), Param("location_text", "str"),
                 Param("preview", "bool", help="only answer with the conflicts; nothing is written")), pch.event_update),
        Command("backlot.calendar.event.cancel_occurrence", "command.backlot.calendar.event.cancel_occurrence", ("Calendar", "Events", "Cancel occurrence"),
                (Param("id", "uuid", True), Param("occurrence_local", "str", True)), pch.event_cancel_occurrence),
        Command("backlot.calendar.event.retire", "command.backlot.calendar.event.retire", ("Calendar", "Events", "Retire"),
                (Param("id", "uuid", True), Param("retired", "bool", help="false brings the event back")), pch.event_retire),
        Command("backlot.calendar.event.get", "command.backlot.calendar.event.get", ("Calendar", "Events", "Get"), (Param("id", "uuid", True),), pch.event_get, modifies=False),
        Command("backlot.calendar.event.list", "command.backlot.calendar.event.list", ("Calendar", "Events", "List"),
                (Param("production_id", "uuid", True), Param("include_retired", "bool"), Param("limit", "int"), Param("offset", "int")), pch.event_list, modifies=False),
        Command("backlot.calendar.event.participant.add", "command.backlot.calendar.event.participant.add", ("Calendar", "Events", "Add participants"),
                (Param("id", "uuid", True), Param("person_ids", "uuids", True)), pch.participant_add),
        Command("backlot.calendar.event.participant.remove", "command.backlot.calendar.event.participant.remove", ("Calendar", "Events", "Remove participants"),
                (Param("id", "uuid", True), Param("person_ids", "uuids", True)), pch.participant_remove),
        Command("backlot.calendar.event.link.add", "command.backlot.calendar.event.link.add", ("Calendar", "Events", "Add link"),
                (Param("id", "uuid", True), Param("subject_kind", "str", True), Param("subject_id", "uuid", True)), pch.link_add),
        Command("backlot.calendar.event.link.remove", "command.backlot.calendar.event.link.remove", ("Calendar", "Events", "Remove link"),
                (Param("id", "uuid", True), Param("subject_kind", "str", True), Param("subject_id", "uuid", True)), pch.link_remove),
        Command("backlot.calendar.shooting_day.create", "command.backlot.calendar.shooting_day.create", ("Calendar", "Shooting days", "New"),
                (Param("production_id", "uuid", True), Param("shoot_date", "date", True), Param("unit", "str"), Param("label", "str"), Param("note", "str")), pch.shooting_create),
        Command("backlot.calendar.shooting_day.update", "command.backlot.calendar.shooting_day.update", ("Calendar", "Shooting days", "Change"),
                (Param("id", "uuid", True), Param("row_version", "int", True), Param("shoot_date", "date"), Param("unit", "str"), Param("label", "str"), Param("note", "str")), pch.shooting_update),
        Command("backlot.calendar.shooting_day.retire", "command.backlot.calendar.shooting_day.retire", ("Calendar", "Shooting days", "Retire"),
                (Param("id", "uuid", True), Param("retired", "bool")), pch.shooting_retire),
        Command("backlot.calendar.shooting_day.list", "command.backlot.calendar.shooting_day.list", ("Calendar", "Shooting days", "List"),
                (Param("production_id", "uuid", True), Param("date_from", "date"), Param("date_to", "date"), Param("include_retired", "bool"), Param("limit", "int"), Param("offset", "int")),
                pch.shooting_list, modifies=False),
        Command("backlot.open", "command.backlot.open", ("View", "BacklotHub"),
                (Param("production_id", "uuid"), Param("task_id", "uuid")), _open_ui, modifies=False),
        Command("backlot.comment.list", "command.backlot.comment.list", ("Comment", "List"),
                (Param("subject_kind", "str", True), Param("subject_id", "uuid", True), Param("limit", "int"), Param("offset", "int")), th.comment_list, modifies=False),
    )
}


def _coerce(param: Param, raw: Any) -> Any:
    try:
        if param.kind == "int":
            if isinstance(raw, bool):
                raise ValueError("a number is expected")
            return int(raw)
        if param.kind == "bool":
            if isinstance(raw, bool):
                return raw
            if str(raw).lower() in ("true", "1"):
                return True
            if str(raw).lower() in ("false", "0"):
                return False
            raise ValueError(str(raw))
        if param.kind == "uuid":
            return raw if isinstance(raw, uuid.UUID) else uuid.UUID(str(raw))
        if param.kind == "uuids":
            if not isinstance(raw, list):
                raise ValueError("a list of uuids is expected")
            return [x if isinstance(x, uuid.UUID) else uuid.UUID(str(x)) for x in raw]
        if param.kind in ("array", "list"):
            if not isinstance(raw, list):
                raise ValueError("a list is expected")
            return raw
        if param.kind == "json":
            if not isinstance(raw, dict):
                raise ValueError("an object is expected")
            return raw
        return raw if isinstance(raw, str) else str(raw)  # date strings are checked by the service
    except (ValueError, TypeError) as exc:
        raise InvalidInput(f"parameter {param.name!r}: {exc}") from exc


def list_commands(engine: Engine | None = None) -> list[dict[str, Any]]:
    """The ``commands.list`` answer: every descriptor; with an ``engine``, also the transition commands of the active workflows."""
    out = [c.describe() for c in COMMANDS.values()]
    if engine is not None:
        out.extend(wf_generated.describe(engine))
    return out


def run_command(engine: Engine, command_id: str, params: Mapping[str, Any] | None = None, actor: Actor | None = None) -> Result:
    """Run one command by id. Never raises a BacklotHub or audit error; it returns ``{"ok": false, "code": …}``."""
    command = COMMANDS.get(command_id)
    if command is None:
        return _run_generated(engine, command_id, params, actor)
    try:
        known = {p.name: p for p in command.params}
        given = dict(params or {})
        extra = sorted(set(given) - set(known))
        if extra:
            raise InvalidInput(f"unknown parameter(s): {', '.join(extra)}")
        missing = [p.name for p in command.params if p.required and given.get(p.name) is None]
        if missing:
            raise InvalidInput(f"missing parameter(s): {', '.join(missing)}")
        coerced = {k: (None if v is None else _coerce(known[k], v)) for k, v in given.items()}
        return {"ok": True, "result": command.run(engine, actor, coerced)}
    except BacklotError as exc:
        return {"ok": False, "code": exc.code, "detail": exc.detail}
    except AuditError as exc:
        return {"ok": False, "code": exc.code, "detail": exc.detail}
    except Exception as exc:  # never crash the service on a bug; report it with a stable code (AGENTS.md R2.5)
        error = DatabaseUnavailable(str(exc).splitlines()[0] if str(exc) else type(exc).__name__)
        return {"ok": False, "code": "INTERNAL_ERROR" if not _is_db(exc) else error.code, "detail": type(exc).__name__}


def _run_generated(engine: Engine, command_id: str, params: Mapping[str, Any] | None, actor: Actor | None) -> Result:
    """The transition commands of the active workflows (G2-04 section 8); anything else is an unknown command."""
    try:
        given = dict(params or {})
        if isinstance(given.get("id"), str):
            given["id"] = _coerce(Param("id", "uuid"), given["id"])
        result = wf_generated.run(engine, command_id, given, actor)
        if result is None:
            return {"ok": False, "code": "BACKLOT_UNKNOWN_COMMAND", "detail": command_id}
        return {"ok": True, "result": result}
    except BacklotError as exc:
        return {"ok": False, "code": exc.code, "detail": exc.detail}
    except AuditError as exc:
        return {"ok": False, "code": exc.code, "detail": exc.detail}
    except Exception as exc:  # noqa: BLE001 - never crash the service (R2.5)
        return {"ok": False, "code": "INTERNAL_ERROR" if not _is_db(exc) else DatabaseUnavailable.code, "detail": type(exc).__name__}


def _is_db(exc: Exception) -> bool:
    module = type(exc).__module__
    return module.startswith(("sqlalchemy", "psycopg"))
