"""The tiles of the dashboard (G2-06 section 4). Every tile is a read-only query; ``drill`` is the command and parameters that list
exactly the records the number counts (the tests keep the two equal)."""

from __future__ import annotations

import json
import uuid
from collections.abc import Callable, Mapping
from dataclasses import dataclass
from datetime import timedelta
from typing import Any

from sqlalchemy import Connection, text

from ..db.uow import Actor
from ..errors import InvalidInput
from ..planning import tiles as cap_tiles
from ..production.service import _require_member

CATEGORIES = ("planned", "active", "on_hold", "closed", "cancelled")

OVERVIEW_MAX = 200
LIST_MAX = 100
AUDIT_WINDOW = 200_000  # "recent changes" look at the latest this-many audit events only (bounded; the audit table is large)


@dataclass(frozen=True)
class Tile:
    id: str
    label: str  # translation key
    scope: str  # "global" (all the person's productions) or "production" (production_id required)
    params: tuple[tuple[str, str], ...]  # (name, kind) of the optional parameters
    run: Callable[[Connection, Actor, uuid.UUID | None, Mapping[str, Any]], dict[str, Any]]

    def describe(self) -> dict[str, Any]:
        return {"tile_id": self.id, "label": self.label, "scope": self.scope, "params": [{"name": n, "kind": k} for n, k in self.params]}


def _limit(p: Mapping[str, Any], default: int) -> int:
    value = p.get("limit", default)
    if isinstance(value, bool) or not isinstance(value, int) or not 1 <= value <= LIST_MAX:
        raise InvalidInput(f"limit must be 1..{LIST_MAX}")
    return value


def _opt_uuid(name: str, value: Any) -> uuid.UUID | None:
    if value is None:
        return None
    try:
        return value if isinstance(value, uuid.UUID) else uuid.UUID(str(value))
    except ValueError:
        raise InvalidInput(f"{name} must be a uuid") from None


def _days(p: Mapping[str, Any]) -> int:
    value = p.get("days", 7)
    if isinstance(value, bool) or not isinstance(value, int) or not 1 <= value <= 366:
        raise InvalidInput("days must be 1..366")
    return value


def _rows(conn: Connection, sql: str, **params: Any) -> list[dict[str, Any]]:
    return [dict(r) for r in conn.execute(text(sql), params).mappings()]


def _iso(value: Any) -> Any:
    return value.isoformat() if hasattr(value, "isoformat") else value


def _member_productions(conn: Connection, actor: Actor) -> str:
    return (
        "EXISTS (SELECT 1 FROM backlot.production_member m WHERE m.production_id = p.id AND m.actor_kind = :ak AND m.actor_ref = :ar)"
    )


def _need(production_id: uuid.UUID | None) -> uuid.UUID:
    if production_id is None:
        raise InvalidInput("production_id is required")
    return production_id


# ---------------------------------------------------------------- tiles


def production_overview(conn: Connection, actor: Actor, _pid: uuid.UUID | None, p: Mapping[str, Any]) -> dict[str, Any]:
    rows = _rows(
        conn,
        f"""
        SELECT p.id, p.code, p.title, s.code AS status, s.category,
               (SELECT min(ms.due_date) FROM backlot.milestone ms WHERE ms.production_id = p.id AND ms.done_at IS NULL AND ms.due_date >= current_date) AS next_milestone,
               (SELECT count(*) FROM backlot.milestone ms WHERE ms.production_id = p.id AND ms.done_at IS NULL AND ms.due_date < current_date) AS late_milestones,
               (SELECT count(*) FROM backlot.task_overdue o WHERE o.production_id = p.id) AS overdue_tasks,
               (SELECT count(*) FROM backlot.task tk JOIN backlot.status ts ON ts.id = tk.status_id
                 WHERE tk.production_id = p.id AND tk.retired_at IS NULL AND ts.category NOT IN ('closed', 'cancelled')) AS open_tasks
        FROM backlot.production p JOIN backlot.status s ON s.id = p.status_id
        WHERE s.category NOT IN ('closed', 'cancelled') AND {_member_productions(conn, actor)}
        ORDER BY p.created_at DESC, p.id DESC LIMIT :lim""",
        ak=actor.kind, ar=actor.ref, lim=OVERVIEW_MAX,
    )  # fmt: skip
    items = [
        {"production_id": str(r["id"]), "code": r["code"], "title": r["title"], "status": r["status"], "status_category": r["category"],
         "next_milestone": _iso(r["next_milestone"]), "late_milestones": int(r["late_milestones"]), "overdue_tasks": int(r["overdue_tasks"]),
         "open_tasks": int(r["open_tasks"])}
        for r in rows
    ]  # fmt: skip
    return {"data": {"productions": items}, "drill": {"command": "backlot.production.list", "params": {"active": True}}}


def production_status(conn: Connection, actor: Actor, pid: uuid.UUID | None, p: Mapping[str, Any]) -> dict[str, Any]:
    pid = _need(pid)
    _require_member(conn, pid, actor, None)
    row = _rows(
        conn,
        "SELECT p.code, p.title, p.planned_start, p.planned_end, s.code AS status, s.category FROM backlot.production p "
        "JOIN backlot.status s ON s.id = p.status_id WHERE p.id = :p",
        p=pid,
    )[0]
    milestones = _rows(conn, "SELECT id, name, due_date, done_at FROM backlot.milestone WHERE production_id = :p ORDER BY ordinal, due_date", p=pid)
    return {
        "data": {
            "code": row["code"], "title": row["title"], "status": row["status"], "status_category": row["category"],
            "planned_start": _iso(row["planned_start"]), "planned_end": _iso(row["planned_end"]),
            "milestones": [{"id": str(m["id"]), "name": m["name"], "due_date": _iso(m["due_date"]), "done": m["done_at"] is not None} for m in milestones],
        },
        "drill": {"command": "backlot.production.get", "params": {"id": str(pid)}},
    }  # fmt: skip


def milestones_upcoming(conn: Connection, actor: Actor, pid: uuid.UUID | None, p: Mapping[str, Any]) -> dict[str, Any]:
    pid = _need(pid)
    _require_member(conn, pid, actor, None)
    rows = _rows(
        conn,
        "SELECT id, name, due_date, (due_date < current_date) AS late FROM backlot.milestone "
        "WHERE production_id = :p AND done_at IS NULL ORDER BY due_date, ordinal LIMIT :lim",
        p=pid, lim=_limit(p, 10),
    )  # fmt: skip
    return {
        "data": {"milestones": [{"id": str(r["id"]), "name": r["name"], "due_date": _iso(r["due_date"]), "late": bool(r["late"])} for r in rows]},
        "drill": {"command": "backlot.production.milestone.list", "params": {"production_id": str(pid)}},
    }


def tasks_matrix(conn: Connection, actor: Actor, pid: uuid.UUID | None, p: Mapping[str, Any]) -> dict[str, Any]:
    """Status category x task type, optionally per element of one level (``entity_type``, e.g. ``sequence``)."""
    pid = _need(pid)
    _require_member(conn, pid, actor, None)
    level = p.get("entity_type")
    if level is None:
        rows = _rows(
            conn,
            """SELECT NULL::uuid AS eid, NULL AS ecode, NULL AS ename, tt.code AS task_type, s.category, count(*) AS n
               FROM backlot.task tk JOIN backlot.status s ON s.id = tk.status_id JOIN backlot.task_type tt ON tt.id = tk.task_type_id
               WHERE tk.production_id = :p AND tk.retired_at IS NULL GROUP BY tt.code, s.category""",
            p=pid,
        )  # fmt: skip
    else:
        rows = _rows(
            conn,
            """SELECT a.id AS eid, a.code AS ecode, a.name AS ename, tt.code AS task_type, s.category, count(*) AS n
               FROM backlot.production_entity a
               JOIN backlot.entity_type et ON et.id = a.entity_type_id AND et.code = :et
               JOIN backlot.production_entity e ON e.path <@ a.path
               JOIN backlot.task tk ON tk.entity_id = e.id
               JOIN backlot.status s ON s.id = tk.status_id JOIN backlot.task_type tt ON tt.id = tk.task_type_id
               WHERE a.production_id = :p AND a.retired_at IS NULL AND tk.retired_at IS NULL
               GROUP BY a.id, a.code, a.name, tt.code, s.category""",
            p=pid, et=str(level),
        )  # fmt: skip
    groups: dict[Any, dict[str, Any]] = {}
    for r in rows:
        key = r["eid"]
        g = groups.setdefault(key, {"entity": None if key is None else {"id": str(key), "code": r["ecode"], "name": r["ename"]}, "cells": {}})
        g["cells"].setdefault(r["task_type"], dict.fromkeys(CATEGORIES, 0))[r["category"]] = int(r["n"])
    ordered = sorted(groups.values(), key=lambda g: (g["entity"] or {}).get("code") or "")
    return {"data": {"categories": list(CATEGORIES), "rows": ordered}, "drill": {"command": "backlot.task.list", "params": {"production_id": str(pid)}}}


def _task_rows(conn: Connection, where: str, pid: uuid.UUID, lim: int, **extra: Any) -> list[dict[str, Any]]:
    return _rows(
        conn,
        f"""SELECT tk.id, tk.title, tk.due_date, s.code AS status, s.category, tt.code AS task_type
            FROM backlot.task tk JOIN backlot.status s ON s.id = tk.status_id JOIN backlot.task_type tt ON tt.id = tk.task_type_id
            WHERE tk.production_id = :p AND tk.retired_at IS NULL AND {where}
            ORDER BY tk.due_date NULLS LAST, tk.created_at, tk.id LIMIT :lim""",
        p=pid, lim=lim, **extra,
    )  # fmt: skip


def _task_item(r: Mapping[str, Any]) -> dict[str, Any]:
    return {"id": str(r["id"]), "title": r["title"], "due_date": _iso(r["due_date"]), "status": r["status"], "task_type": r["task_type"]}


def tasks_overdue(conn: Connection, actor: Actor, pid: uuid.UUID | None, p: Mapping[str, Any]) -> dict[str, Any]:
    pid = _need(pid)
    _require_member(conn, pid, actor, None)
    total = conn.execute(text("SELECT count(*) FROM backlot.task_overdue WHERE production_id = :p"), {"p": pid}).scalar_one()
    rows = _rows(
        conn,
        """SELECT o.id, o.title, o.due_date, o.status_code AS status, o.status_category AS category, tt.code AS task_type
           FROM backlot.task_overdue o JOIN backlot.task_type tt ON tt.id = o.task_type_id
           WHERE o.production_id = :p ORDER BY o.due_date, o.id LIMIT :lim""",
        p=pid, lim=_limit(p, 20),
    )  # fmt: skip
    return {"data": {"total": int(total), "tasks": [_task_item(r) for r in rows]},
            "drill": {"command": "backlot.task.list", "params": {"production_id": str(pid), "overdue": True}}}  # fmt: skip


def tasks_due_soon(conn: Connection, actor: Actor, pid: uuid.UUID | None, p: Mapping[str, Any]) -> dict[str, Any]:
    pid = _need(pid)
    _require_member(conn, pid, actor, None)
    days = _days(p)
    today = conn.execute(text("SELECT current_date")).scalar_one()
    end = today + timedelta(days=days)
    cond = "tk.due_date >= :d0 AND tk.due_date < :d1 AND s.category NOT IN ('closed', 'cancelled')"
    total = conn.execute(
        text(f"SELECT count(*) FROM backlot.task tk JOIN backlot.status s ON s.id = tk.status_id WHERE tk.production_id = :p AND tk.retired_at IS NULL AND {cond}"),
        {"p": pid, "d0": today, "d1": end},
    ).scalar_one()
    rows = _task_rows(conn, cond, pid, _limit(p, 20), d0=today, d1=end)
    return {"data": {"total": int(total), "days": days, "tasks": [_task_item(r) for r in rows]},
            "drill": {"command": "backlot.task.list", "params": {"production_id": str(pid), "due_from": _iso(today), "due_before": _iso(end), "open": True}}}  # fmt: skip


def tasks_mine(conn: Connection, actor: Actor, pid: uuid.UUID | None, p: Mapping[str, Any]) -> dict[str, Any]:
    pid = _need(pid)
    _require_member(conn, pid, actor, None)
    cond = (
        "s.category NOT IN ('closed', 'cancelled') AND EXISTS (SELECT 1 FROM backlot.task_assignment a JOIN backlot.person pe ON pe.id = a.person_id "
        "WHERE a.task_id = tk.id AND pe.os_user_ref = :ref)"
    )
    total = conn.execute(
        text(f"SELECT count(*) FROM backlot.task tk JOIN backlot.status s ON s.id = tk.status_id WHERE tk.production_id = :p AND tk.retired_at IS NULL AND {cond}"),
        {"p": pid, "ref": actor.ref},
    ).scalar_one()
    rows = _task_rows(conn, cond, pid, _limit(p, 20), ref=actor.ref)
    return {"data": {"total": int(total), "tasks": [_task_item(r) for r in rows]},
            "drill": {"command": "backlot.task.list", "params": {"production_id": str(pid), "mine": True, "open": True}}}  # fmt: skip


def entities_progress(conn: Connection, actor: Actor, pid: uuid.UUID | None, p: Mapping[str, Any]) -> dict[str, Any]:
    """For each child of ``entity_id`` (the top level when absent): finished / (all - cancelled) tasks of its whole subtree."""
    pid = _need(pid)
    _require_member(conn, pid, actor, None)
    parent = _opt_uuid("entity_id", p.get("entity_id"))
    if parent is not None and conn.execute(text("SELECT 1 FROM backlot.production_entity WHERE id = :e AND production_id = :p"), {"e": parent, "p": pid}).first() is None:
        raise InvalidInput("entity_id is not an element of this production")
    rows = _rows(
        conn,
        """SELECT c.id, c.code, c.name,
                  count(tk.id) AS total,
                  count(tk.id) FILTER (WHERE s.category = 'closed') AS closed,
                  count(tk.id) FILTER (WHERE s.category = 'cancelled') AS cancelled
           FROM backlot.production_entity c
           LEFT JOIN backlot.production_entity e ON e.path <@ c.path
           LEFT JOIN backlot.task tk ON tk.entity_id = e.id AND tk.retired_at IS NULL
           LEFT JOIN backlot.status s ON s.id = tk.status_id
           WHERE c.production_id = :p AND c.retired_at IS NULL AND c.parent_id IS NOT DISTINCT FROM :par
           GROUP BY c.id, c.code, c.name, c.ordinal ORDER BY c.ordinal, c.code LIMIT :lim""",
        p=pid, par=parent, lim=OVERVIEW_MAX,
    )  # fmt: skip
    items = []
    for r in rows:
        total, closed, cancelled = int(r["total"]), int(r["closed"]), int(r["cancelled"])
        counted = total - cancelled
        items.append({"entity": {"id": str(r["id"]), "code": r["code"], "name": r["name"]}, "total": total, "closed": closed, "cancelled": cancelled,
                      "percent": None if counted <= 0 else round(100.0 * closed / counted, 1),
                      "drill": {"command": "backlot.task.list", "params": {"production_id": str(pid), "under_entity_id": str(r["id"])}}})  # fmt: skip
    return {"data": {"entities": items}, "drill": {"command": "backlot.task.list", "params": {"production_id": str(pid)}}}


def changes_recent(conn: Connection, actor: Actor, pid: uuid.UUID | None, p: Mapping[str, Any]) -> dict[str, Any]:
    pid = _need(pid)
    _require_member(conn, pid, actor, None)
    rows = _rows(
        conn,
        """SELECT seq, occurred_at, action, actor_ref, subject_type, subject_id FROM cfa4_audit.event
           WHERE seq > (SELECT coalesce(max(seq), 0) - :w FROM cfa4_audit.event) AND scope @> CAST(:sc AS jsonb) AND outcome = 'success'
           ORDER BY seq DESC LIMIT :lim""",
        w=AUDIT_WINDOW, sc=json.dumps({"production_id": str(pid)}), lim=_limit(p, 20),
    )  # fmt: skip
    names = {r["os_user_ref"]: r["display_name"] for r in _rows(conn, "SELECT os_user_ref, display_name FROM backlot.person WHERE os_user_ref IS NOT NULL")}
    return {
        "data": {"changes": [
            {"seq": int(r["seq"]), "at": _iso(r["occurred_at"]), "action": r["action"], "actor": {"ref": r["actor_ref"], "display_name": names.get(r["actor_ref"])},
             "subject_type": r["subject_type"], "subject_id": str(r["subject_id"]) if r["subject_id"] else None}
            for r in rows]},
        "drill": None,
    }  # fmt: skip


TILES: dict[str, Tile] = {
    t.id: t
    for t in (
        Tile("production.overview", "tile.production.overview", "global", (), production_overview),
        Tile("production.status", "tile.production.status", "production", (), production_status),
        Tile("milestones.upcoming", "tile.milestones.upcoming", "production", (("limit", "int"),), milestones_upcoming),
        Tile("tasks.matrix", "tile.tasks.matrix", "production", (("entity_type", "str"),), tasks_matrix),
        Tile("tasks.overdue", "tile.tasks.overdue", "production", (("limit", "int"),), tasks_overdue),
        Tile("tasks.due_soon", "tile.tasks.due_soon", "production", (("days", "int"), ("limit", "int")), tasks_due_soon),
        Tile("tasks.mine", "tile.tasks.mine", "production", (("limit", "int"),), tasks_mine),
        Tile("entities.progress", "tile.entities.progress", "production", (("entity_id", "uuid"),), entities_progress),
        Tile("changes.recent", "tile.changes.recent", "production", (("limit", "int"),), changes_recent),
        Tile("capacity.overloaded_resources", "tile.capacity.overloaded_resources", "global", (("production_id", "uuid"), ("team_id", "uuid")), cap_tiles.overloaded_resources),
        Tile("capacity.utilization", "tile.capacity.utilization", "global", (("production_id", "uuid"), ("team_id", "uuid")), cap_tiles.utilization),
    )
}
SUMMARY_TILES = tuple(i for i, t in TILES.items() if t.scope == "production")
