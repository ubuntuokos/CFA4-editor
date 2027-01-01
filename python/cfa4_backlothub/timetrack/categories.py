"""Time categories (G2-16 section 4.1): the global base categories (migration) and a production's own."""

from __future__ import annotations

import uuid
from collections.abc import Mapping
from typing import Any

from sqlalchemy import Connection, Engine, and_, func, insert, or_, select, update
from sqlalchemy.exc import DBAPIError, IntegrityError

from cfa4_audit import uuid7

from ..db import schema as t
from ..db.uow import Actor, os_actor, uow
from ..errors import ConflictStaleVersion, InvalidInput, TimeCategoryNotFound
from ..production.service import _guard_db, _int, _jsonable, _require_member, _text
from . import core

_NAME_MAX = 200


def view(row: Mapping[Any, Any]) -> dict[str, Any]:
    out: dict[str, Any] = {"id": str(row["id"])}
    for key in ("production_id", "code", "label_key", "name", "requires_task", "ordinal", "retired_at", "row_version"):
        out[key] = _jsonable(row[key])
    return out


def get_row(conn: Connection, category_id: uuid.UUID, production_id: uuid.UUID | None = None, *, lock: bool = False) -> Mapping[Any, Any]:
    """A category usable in ``production_id`` (a global one or the production's own); ``TIME_CATEGORY_NOT_FOUND`` otherwise."""
    cond = [t.time_category.c.id == category_id]
    if production_id is not None:
        cond.append(or_(t.time_category.c.production_id.is_(None), t.time_category.c.production_id == production_id))
    q = select(t.time_category).where(and_(*cond))
    row = conn.execute(q.with_for_update() if lock else q).mappings().first()
    if row is None:
        raise TimeCategoryNotFound(str(category_id))
    return row


def create(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.time_category.create``: a category of a production (owner / producer); ``requires_task`` makes a task mandatory."""
    actor = actor or os_actor()
    production_id = params.get("production_id")
    if not isinstance(production_id, uuid.UUID):
        raise InvalidInput("production_id must be a uuid")
    code = _text("code", params.get("code"), max_len=64).strip().lower()
    name = _text("name", params.get("name"), max_len=_NAME_MAX).strip()
    requires = bool(params.get("requires_task", False))
    try:
        with uow(engine, actor) as u:
            _require_member(u.conn, production_id, actor, core.APPROVER_ROLES)
            ordinal = int(u.conn.execute(select(func.coalesce(func.max(t.time_category.c.ordinal), 0) + 1)).scalar_one())
            cid, stamp = uuid7(), func.now()
            u.conn.execute(
                insert(t.time_category).values(
                    id=cid, production_id=production_id, code=code, label_key=f"time.category.custom.{code}", name=name,
                    requires_task=requires, ordinal=min(ordinal, 32000), created_at=stamp, updated_at=stamp,
                    created_by=actor.ref, updated_by=actor.ref, row_version=1,
                )
            )  # fmt: skip
            u.audit("time_category.created", "time_category", cid, production_id=production_id, change={"code": code}, command_id="backlot.time_category.create")
            return view(get_row(u.conn, cid))
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def update_category(engine: Engine, category_id: uuid.UUID, row_version: int, changes: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.time_category.update``: rename (``name``) or toggle ``requires_task`` of a production's own category."""
    actor = actor or os_actor()
    _int("row_version", row_version, low=1)
    bad = sorted(set(changes) - {"name", "requires_task"})
    if bad or not changes:
        raise InvalidInput(f"cannot change: {', '.join(bad)}" if bad else "nothing to change")
    values: dict[str, Any] = {}
    if "name" in changes:
        values["name"] = _text("name", changes["name"], max_len=_NAME_MAX).strip()
    if "requires_task" in changes:
        values["requires_task"] = bool(changes["requires_task"])
    try:
        with uow(engine, actor) as u:
            row = get_row(u.conn, category_id, lock=True)
            if row["production_id"] is None:
                raise InvalidInput("a base category is not changed (its label is a translation key)")
            _require_member(u.conn, row["production_id"], actor, core.APPROVER_ROLES)
            if row["row_version"] != row_version:
                raise ConflictStaleVersion(f"current version is {row['row_version']}")
            u.conn.execute(
                update(t.time_category).where(t.time_category.c.id == category_id)
                .values(**values, updated_at=func.now(), updated_by=actor.ref, row_version=row_version + 1)
            )  # fmt: skip
            u.audit("time_category.updated", "time_category", category_id, production_id=row["production_id"],
                    change={k: v for k, v in values.items() if v != row[k]}, command_id="backlot.time_category.update")  # fmt: skip
            return view(get_row(u.conn, category_id))
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def retire(engine: Engine, category_id: uuid.UUID, retired: bool = True, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.time_category.retire``: hide a production's own category from new entries (or bring it back); entries keep it."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            row = get_row(u.conn, category_id, lock=True)
            if row["production_id"] is None:
                raise InvalidInput("a base category is not retired")
            _require_member(u.conn, row["production_id"], actor, core.APPROVER_ROLES)
            u.conn.execute(
                update(t.time_category).where(t.time_category.c.id == category_id)
                .values(retired_at=func.now() if retired else None, updated_at=func.now(), updated_by=actor.ref, row_version=row["row_version"] + 1)
            )  # fmt: skip
            u.audit("time_category.retired" if retired else "time_category.restored", "time_category", category_id,
                    production_id=row["production_id"], command_id="backlot.time_category.retire")  # fmt: skip
            return view(get_row(u.conn, category_id))
    except (IntegrityError, DBAPIError) as exc:
        raise _guard_db(exc) from exc


def list_categories(engine: Engine, params: Mapping[str, Any]) -> list[dict[str, Any]]:
    """``backlot.time_category.list``: the base categories and, with ``production_id``, that production's own."""
    production_id = params.get("production_id")
    cond = [t.time_category.c.production_id.is_(None)]
    if production_id is not None:
        cond.append(t.time_category.c.production_id == production_id)
    q = select(t.time_category).where(or_(*cond))
    if not params.get("include_retired"):
        q = q.where(t.time_category.c.retired_at.is_(None))
    with engine.connect() as conn:
        rows = conn.execute(q.order_by(t.time_category.c.ordinal, t.time_category.c.code)).mappings().all()
        return [view(r) for r in rows]
