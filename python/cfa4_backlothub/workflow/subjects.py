"""SubjectAdapters: what the runner needs to know about a workflow subject (G2-04 section 3).

An adapter reads and locks the subject, resolves status codes of its status list, writes the new status and gives the guards a
read-only view. The subject's own ``status_id`` stays the one authoritative state (no second state field).
"""

from __future__ import annotations

import uuid
from dataclasses import dataclass
from datetime import date
from typing import Any, Protocol

from sqlalchemy import Connection, and_, func, or_, select, update

from ..db import schema as t
from ..errors import EntityNotFound, ProductionNotFound, StatusNotInList


@dataclass(frozen=True)
class Subject:
    kind: str
    id: uuid.UUID
    production_id: uuid.UUID
    status_id: uuid.UUID | None
    status_code: str | None
    status_list_id: uuid.UUID
    row_version: int
    updated_at: Any
    target_type_id: uuid.UUID | None  # entity type of an entity subject


class Adapter(Protocol):
    kind: str

    def lock(self, conn: Connection, subject_id: uuid.UUID) -> Subject: ...
    def write_status(self, conn: Connection, subject: Subject, status_id: uuid.UUID, actor_ref: str) -> bool: ...
    def guard_context(self, conn: Connection, subject: Subject) -> Any: ...


def status_code_of(conn: Connection, status_id: uuid.UUID | None) -> str | None:
    if status_id is None:
        return None
    return conn.execute(select(t.status.c.code).where(t.status.c.id == status_id)).scalar_one_or_none()


def status_id_of(conn: Connection, status_list_id: uuid.UUID, code: str) -> uuid.UUID:
    row = conn.execute(select(t.status.c.id).where(and_(t.status.c.status_list_id == status_list_id, t.status.c.code == code))).first()
    if row is None:
        raise StatusNotInList(code)
    return uuid.UUID(str(row[0]))


def status_codes(conn: Connection, status_list_id: uuid.UUID) -> list[str]:
    return list(conn.execute(select(t.status.c.code).where(t.status.c.status_list_id == status_list_id).order_by(t.status.c.ordinal)).scalars())


class _Context:
    """The read-only view guards get. Children and links are read lazily, once."""

    def __init__(self, conn: Connection, children_where: Any, link_where: Any, fields: dict[str, Any]) -> None:
        self._conn, self._children, self._links, self._fields = conn, children_where, link_where, fields

    def child_categories(self) -> list[str]:
        if self._children is None:
            return []
        rows = self._conn.execute(
            select(t.status.c.category)
            .select_from(t.production_entity.join(t.status, t.status.c.id == t.production_entity.c.status_id))
            .where(and_(self._children, t.production_entity.c.retired_at.is_(None)))
        )
        return [str(c) for c in rows.scalars()]

    def link_count(self, link_type: str) -> int:
        if self._links is None:
            return 0
        return int(
            self._conn.execute(
                select(func.count()).select_from(t.entity_link).where(and_(self._links, t.entity_link.c.link_type == link_type))
            ).scalar_one()
        )

    def field(self, name: str) -> Any:
        return self._fields.get(name)

    def today(self) -> date:
        return self._conn.execute(select(func.current_date())).scalar_one()


class ProductionAdapter:
    kind = "production"

    def lock(self, conn: Connection, subject_id: uuid.UUID) -> Subject:
        row = (
            conn.execute(
                select(t.production, t.production_type.c.status_list_id)
                .join(t.production_type, t.production_type.c.id == t.production.c.type_id)
                .where(t.production.c.id == subject_id)
                .with_for_update(of=t.production)
            )
            .mappings()
            .first()
        )
        if row is None:
            raise ProductionNotFound(str(subject_id))
        return Subject(
            "production", subject_id, subject_id, row["status_id"], status_code_of(conn, row["status_id"]),
            row["status_list_id"], row["row_version"], row["updated_at"], None,
        )  # fmt: skip

    def write_status(self, conn: Connection, subject: Subject, status_id: uuid.UUID, actor_ref: str) -> bool:
        res = conn.execute(
            update(t.production)
            .where(and_(t.production.c.id == subject.id, t.production.c.row_version == subject.row_version))
            .values(status_id=status_id, updated_at=func.now(), updated_by=actor_ref, row_version=subject.row_version + 1)
        )
        return res.rowcount == 1

    def guard_context(self, conn: Connection, subject: Subject) -> _Context:
        row = conn.execute(select(t.production).where(t.production.c.id == subject.id)).mappings().one()
        fields = {k: row[k] for k in ("description", "planned_start", "planned_end", "episode_count", "width", "height", "start_timecode")}
        children = and_(t.production_entity.c.production_id == subject.id, t.production_entity.c.parent_id.is_(None))
        return _Context(conn, children, None, fields)


class EntityAdapter:
    kind = "entity"

    def lock(self, conn: Connection, subject_id: uuid.UUID) -> Subject:
        row = (
            conn.execute(
                select(t.production_entity, t.entity_type.c.status_list_id.label("list_id"))
                .join(t.entity_type, t.entity_type.c.id == t.production_entity.c.entity_type_id)
                .where(t.production_entity.c.id == subject_id)
                .with_for_update(of=t.production_entity)
            )
            .mappings()
            .first()
        )
        if row is None:
            raise EntityNotFound(str(subject_id))
        if row["list_id"] is None:
            raise StatusNotInList("the element type has no status list")
        return Subject(
            "entity", subject_id, row["production_id"], row["status_id"], status_code_of(conn, row["status_id"]),
            row["list_id"], row["row_version"], row["updated_at"], row["entity_type_id"],
        )  # fmt: skip

    def write_status(self, conn: Connection, subject: Subject, status_id: uuid.UUID, actor_ref: str) -> bool:
        res = conn.execute(
            update(t.production_entity)
            .where(and_(t.production_entity.c.id == subject.id, t.production_entity.c.row_version == subject.row_version))
            .values(status_id=status_id, updated_at=func.now(), updated_by=actor_ref, row_version=subject.row_version + 1)
        )
        return res.rowcount == 1

    def guard_context(self, conn: Connection, subject: Subject) -> _Context:
        row = conn.execute(select(t.production_entity).where(t.production_entity.c.id == subject.id)).mappings().one()
        timing = conn.execute(select(t.entity_timing).where(t.entity_timing.c.entity_id == subject.id)).mappings().first()
        fields: dict[str, Any] = {"description": row["description"]}
        if timing is not None:
            fields.update({k: timing[k] for k in ("frame_in", "frame_out", "handle_in", "handle_out")})
        children = t.production_entity.c.parent_id == subject.id
        links = or_(t.entity_link.c.from_id == subject.id, t.entity_link.c.to_id == subject.id)
        return _Context(conn, children, links, fields)


ADAPTERS: dict[str, Adapter] = {"production": ProductionAdapter(), "entity": EntityAdapter()}
