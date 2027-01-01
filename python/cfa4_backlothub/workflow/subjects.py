"""SubjectAdapters: what the runner needs to know about a workflow subject (G2-04 section 3).

An adapter reads and locks the subject, resolves status codes of its status list, writes the new status and gives the guards a
read-only view. The subject's own ``status_id`` stays the one authoritative state (no second state field).
"""

from __future__ import annotations

import uuid
from dataclasses import dataclass
from datetime import date
from typing import Any, Protocol

from sqlalchemy import Connection, and_, func, or_, select, text, update

from ..db import schema as t
from ..errors import EntityNotFound, ProductionNotFound, StatusNotInList, StoryNotFound, TaskNotFound, TimeTimesheetNotFound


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

    def open_predecessors(self) -> int:
        return 0  # only a task has predecessors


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


TASK_STATUS_LIST = "task_default"  # the one status list of every task (G2-05 section 5)


class _TaskContext(_Context):
    """Guard view of a task: its subtasks and its dependency predecessors (G2-05 section 5)."""

    def __init__(self, conn: Connection, task_id: uuid.UUID, fields: dict[str, Any]) -> None:
        super().__init__(conn, None, None, fields)
        self._task_id = task_id

    def child_categories(self) -> list[str]:
        rows = self._conn.execute(
            select(t.status.c.category)
            .select_from(t.task.join(t.status, t.status.c.id == t.task.c.status_id))
            .where(and_(t.task.c.parent_task_id == self._task_id, t.task.c.retired_at.is_(None)))
        )
        return [str(c) for c in rows.scalars()]

    def open_predecessors(self) -> int:
        """Predecessors that do not yet allow this task to start: finish-to-start needs the predecessor finished (plus the lag),
        start-to-start needs it started (plus the lag). A cancelled or retired predecessor never blocks."""
        sql = text(
            "SELECT count(*) FROM backlot.task_dependency d JOIN backlot.task p ON p.id = d.predecessor_id "
            "JOIN backlot.status ps ON ps.id = p.status_id WHERE d.successor_id = :id AND p.retired_at IS NULL AND ps.category <> 'cancelled' "
            "AND ((d.kind = 'finish_to_start' AND NOT (ps.category = 'closed' AND (now() AT TIME ZONE 'UTC')::date >= "
            "((COALESCE(p.actual_end_at, p.updated_at) AT TIME ZONE 'UTC')::date + d.lag_days))) "
            "OR (d.kind = 'start_to_start' AND NOT (ps.category IN ('active', 'closed', 'on_hold') AND (now() AT TIME ZONE 'UTC')::date >= "
            "((COALESCE(p.actual_start_at, p.updated_at) AT TIME ZONE 'UTC')::date + d.lag_days))))"
        )
        return int(self._conn.execute(sql, {"id": self._task_id}).scalar_one())


class TaskAdapter:
    kind = "task"

    def lock(self, conn: Connection, subject_id: uuid.UUID) -> Subject:
        row = (
            conn.execute(
                select(t.task)
                .where(t.task.c.id == subject_id)
                .with_for_update(of=t.task)
            )
            .mappings()
            .first()
        )
        if row is None:
            raise TaskNotFound(str(subject_id))
        list_id = conn.execute(select(t.status_list.c.id).where(t.status_list.c.code == TASK_STATUS_LIST)).scalar_one_or_none()
        if list_id is None:
            raise StatusNotInList(TASK_STATUS_LIST)
        return Subject(
            "task", subject_id, row["production_id"], row["status_id"], status_code_of(conn, row["status_id"]),
            list_id, row["row_version"], row["updated_at"], None,
        )  # fmt: skip

    def write_status(self, conn: Connection, subject: Subject, status_id: uuid.UUID, actor_ref: str) -> bool:
        category = conn.execute(select(t.status.c.category).where(t.status.c.id == status_id)).scalar_one()
        values: dict[str, Any] = {"status_id": status_id, "updated_at": func.now(), "updated_by": actor_ref, "row_version": subject.row_version + 1}
        if category == "active":
            values["actual_start_at"] = func.coalesce(t.task.c.actual_start_at, func.now())  # the first time it is worked on
        values["actual_end_at"] = func.now() if category in ("closed", "cancelled") else None
        res = conn.execute(update(t.task).where(and_(t.task.c.id == subject.id, t.task.c.row_version == subject.row_version)).values(**values))
        return res.rowcount == 1

    def guard_context(self, conn: Connection, subject: Subject) -> _TaskContext:
        row = conn.execute(select(t.task).where(t.task.c.id == subject.id)).mappings().one()
        fields = {k: row[k] for k in ("description", "start_date", "due_date", "estimate_minutes", "priority")}
        return _TaskContext(conn, subject.id, fields)


STORY_STATUS_LIST = "story_default"  # the one status list of every story (RS-G2 section 3)


class StoryAdapter:
    kind = "story"

    def lock(self, conn: Connection, subject_id: uuid.UUID) -> Subject:
        row = conn.execute(select(t.story).where(t.story.c.id == subject_id).with_for_update(of=t.story)).mappings().first()
        if row is None:
            raise StoryNotFound(str(subject_id))
        list_id = conn.execute(select(t.status_list.c.id).where(t.status_list.c.code == STORY_STATUS_LIST)).scalar_one_or_none()
        if list_id is None:
            raise StatusNotInList(STORY_STATUS_LIST)
        return Subject(
            "story", subject_id, row["production_id"], row["status_id"], status_code_of(conn, row["status_id"]),
            list_id, row["row_version"], row["updated_at"], None,
        )  # fmt: skip

    def write_status(self, conn: Connection, subject: Subject, status_id: uuid.UUID, actor_ref: str) -> bool:
        res = conn.execute(
            update(t.story)
            .where(and_(t.story.c.id == subject.id, t.story.c.row_version == subject.row_version))
            .values(status_id=status_id, updated_at=func.now(), updated_by=actor_ref, row_version=subject.row_version + 1)
        )
        return res.rowcount == 1

    def guard_context(self, conn: Connection, subject: Subject) -> _Context:
        row = conn.execute(select(t.story).where(t.story.c.id == subject.id)).mappings().one()
        return _Context(conn, None, None, {"description": row["summary"], "planned_duration_tick": row["planned_duration_tick"]})


TIMESHEET_STATUS_LIST = "timesheet_default"


class _TimesheetContext(_Context):
    """Guard view of a timesheet: its person's running timer and its live entries (G2-16 section 4.3)."""

    def __init__(self, conn: Connection, sheet_id: uuid.UUID, person_id: uuid.UUID) -> None:
        super().__init__(conn, None, None, {})
        self._sheet, self._person = sheet_id, person_id

    def running_timer(self) -> bool:
        return self._conn.execute(select(t.time_timer.c.person_id).where(t.time_timer.c.person_id == self._person)).first() is not None

    def entry_count(self) -> int:
        return int(
            self._conn.execute(
                select(func.count()).select_from(t.time_entry).where(
                    and_(t.time_entry.c.timesheet_id == self._sheet, t.time_entry.c.retired_at.is_(None), t.time_entry.c.kind == "work")
                )
            ).scalar_one()
        )


class TimesheetAdapter:
    kind = "timesheet"

    def lock(self, conn: Connection, subject_id: uuid.UUID) -> Subject:
        row = conn.execute(select(t.timesheet).where(t.timesheet.c.id == subject_id).with_for_update(of=t.timesheet)).mappings().first()
        if row is None:
            raise TimeTimesheetNotFound(str(subject_id))
        list_id = conn.execute(select(t.status_list.c.id).where(t.status_list.c.code == TIMESHEET_STATUS_LIST)).scalar_one_or_none()
        if list_id is None:
            raise StatusNotInList(TIMESHEET_STATUS_LIST)
        return Subject(
            "timesheet", subject_id, row["production_id"], row["status_id"], status_code_of(conn, row["status_id"]),
            list_id, row["row_version"], row["updated_at"], None,
        )  # fmt: skip

    def write_status(self, conn: Connection, subject: Subject, status_id: uuid.UUID, actor_ref: str) -> bool:
        code = status_code_of(conn, status_id)
        values: dict[str, Any] = {"status_id": status_id, "updated_at": func.now(), "updated_by": actor_ref, "row_version": subject.row_version + 1}
        if code == "submitted":
            values["submitted_at"], values["decided_at"] = func.now(), None
        elif code in ("approved", "returned"):
            values["decided_at"] = func.now()
        res = conn.execute(
            update(t.timesheet).where(and_(t.timesheet.c.id == subject.id, t.timesheet.c.row_version == subject.row_version)).values(**values)
        )
        return res.rowcount == 1

    def guard_context(self, conn: Connection, subject: Subject) -> _TimesheetContext:
        person = conn.execute(select(t.timesheet.c.person_id).where(t.timesheet.c.id == subject.id)).scalar_one()
        return _TimesheetContext(conn, subject.id, uuid.UUID(str(person)))

    def actor_ok(self, conn: Connection, subject: Subject, actor: Any, role: str, transition: str) -> bool:
        """A timesheet is submitted by its person, or in their name by an owner / producer (G2-16 section 4.3)."""
        if transition != "submit" or role in ("owner", "producer"):
            return True
        person = conn.execute(select(t.timesheet.c.person_id).where(t.timesheet.c.id == subject.id)).scalar_one()
        mine = conn.execute(select(t.person.c.id).where(t.person.c.os_user_ref == actor.ref)).first()
        return mine is not None and mine[0] == person


ADAPTERS: dict[str, Adapter] = {"production": ProductionAdapter(), "entity": EntityAdapter(), "task": TaskAdapter(), "story": StoryAdapter(), "timesheet": TimesheetAdapter()}
