"""Stories, story versions, rundowns, blocks and items (RS-G2 sections 3 to 5).

Every command is one transaction: the business change and its audit event (``story.created``, ``rundown.item.moved``, ...). The
status of a story changes only through the workflow (``backlot.story.approve`` and the other generated transition commands); a
rundown's status is set within its list (``set_rundown_status``). Times are whole ticks (``timing.py``), never floats.
"""

from __future__ import annotations

import re
import uuid
from collections.abc import Callable, Mapping, Sequence
from datetime import UTC, datetime
from typing import Any

from sqlalchemy import Connection, Engine, and_, func, insert, select, update
from sqlalchemy.exc import DBAPIError, IntegrityError

from cfa4_audit import uuid7

from ..db import schema as t
from ..db.uow import Actor, Uow, os_actor, uow
from ..errors import (
    ConflictStaleVersion,
    InvalidInput,
    PersonNotFound,
    RundownArchived,
    RundownBlockNotFound,
    RundownCodeTaken,
    RundownItemNotFound,
    RundownNotFound,
    StatusNotInList,
    StoryCodeTaken,
    StoryNotFound,
    StoryVersionNotFound,
)
from ..production.service import _guard_db, _jsonable, _require_member, _text
from ..workflow import runner
from ..workflow.subjects import ADAPTERS, STORY_STATUS_LIST
from . import timing

WRITE_ROLES = ("owner", "producer", "coordinator")
RUNDOWN_STATUS_LIST = "rundown_default"
PAGE_MAX = 500
_CODE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9_.-]{0,63}$")
_TITLE_MAX, _SUMMARY_MAX, _NOTE_MAX = 300, 20_000, 4000
_STORY_FIELDS = ("title", "summary", "owner_person_id", "planned_duration_tick", "script_ref")
_RUNDOWN_FIELDS = ("title", "air_ref", "planned_start")


def _db(exc: Exception) -> Exception:
    """Map the database's own refusals; everything else is the shared mapping."""
    text = str(getattr(exc, "orig", exc))
    if isinstance(exc, IntegrityError):
        if "story_code_key" in text:
            return StoryCodeTaken()
        if "rundown_code_key" in text:
            return RundownCodeTaken()
    return _guard_db(exc)


# ---------------------------------------------------------------- validation


def _code(value: Any) -> str:
    if not isinstance(value, str) or not _CODE.match(value):
        raise InvalidInput("code must be 1..64 letters, digits, '_', '.' or '-', starting with a letter or digit")
    return value


def _uuid(name: str, value: Any) -> uuid.UUID:
    if isinstance(value, uuid.UUID):
        return value
    raise InvalidInput(f"{name} must be a uuid")


def _row_version(value: Any) -> int:
    if isinstance(value, bool) or not isinstance(value, int) or value < 1:
        raise InvalidInput("row_version must be a whole number >= 1")
    return value


def _when(value: Any) -> datetime | None:
    if value is None:
        return None
    if isinstance(value, str):
        try:
            value = datetime.fromisoformat(value)
        except ValueError as exc:
            raise InvalidInput("planned_start must be an ISO date-time") from exc
    if not isinstance(value, datetime) or value.tzinfo is None:
        raise InvalidInput("planned_start must be a date-time with a time zone")
    return value.astimezone(UTC)


def _script_ref(value: Any) -> dict[str, Any] | None:
    if value is None:
        return None
    if not isinstance(value, dict) or len(repr(value)) > 4000:
        raise InvalidInput("script_ref must be an object of at most 4000 characters")
    return value


def _story_fields(conn: Connection, values: Mapping[str, Any]) -> dict[str, Any]:
    out: dict[str, Any] = {}
    if "title" in values:
        out["title"] = _text("title", values["title"], max_len=_TITLE_MAX)
    if "summary" in values:
        out["summary"] = None if values["summary"] is None else _text("summary", values["summary"], max_len=_SUMMARY_MAX, allow_empty=True)
    if "owner_person_id" in values:
        owner = values["owner_person_id"]
        if owner is not None:
            owner = _uuid("owner_person_id", owner)
            if conn.execute(select(t.person.c.id).where(t.person.c.id == owner)).first() is None:
                raise PersonNotFound(str(owner))
        out["owner_person_id"] = owner
    if "planned_duration_tick" in values:
        out["planned_duration_tick"] = timing.check_ticks("planned_duration_tick", values["planned_duration_tick"], allow_none=True)
    if "script_ref" in values:
        out["script_ref"] = _script_ref(values["script_ref"])
    return out


def _rundown_fields(values: Mapping[str, Any]) -> dict[str, Any]:
    out: dict[str, Any] = {}
    if "title" in values:
        out["title"] = _text("title", values["title"], max_len=_TITLE_MAX)
    if "air_ref" in values:
        out["air_ref"] = None if values["air_ref"] is None else _text("air_ref", values["air_ref"], max_len=200)
    if "planned_start" in values:
        out["planned_start"] = _when(values["planned_start"])
    return out


def _only(changes: Mapping[str, Any], allowed: Sequence[str]) -> None:
    bad = sorted(set(changes) - set(allowed))
    if bad or not changes:
        raise InvalidInput(f"cannot change: {', '.join(bad)}" if bad else "nothing to change")


# ---------------------------------------------------------------- stories: reading


def _status_row(conn: Connection, list_code: str, code: str | None = None) -> Mapping[Any, Any]:
    q = (
        select(t.status.c.id, t.status.c.code)
        .join(t.status_list, t.status_list.c.id == t.status.c.status_list_id)
        .where(t.status_list.c.code == list_code)
    )
    q = q.where(t.status.c.code == code) if code is not None else q.order_by(t.status.c.ordinal).limit(1)
    row = conn.execute(q).mappings().first()
    if row is None:
        raise StatusNotInList(code or list_code)
    return row


def _story_select() -> Any:
    return select(t.story, t.status.c.code.label("status_code"), t.status.c.category.label("status_category")).join(
        t.status, t.status.c.id == t.story.c.status_id
    )


def story_view(row: Mapping[Any, Any]) -> dict[str, Any]:
    out: dict[str, Any] = {"id": str(row["id"]), "production_id": str(row["production_id"])}
    for k in ("code", "title", "summary", "planned_duration_tick", "script_ref", "archived_at", "current_version", "created_at", "updated_at", "created_by", "updated_by", "row_version"):
        out[k] = _jsonable(row[k])
    out["owner_person_id"] = str(row["owner_person_id"]) if row["owner_person_id"] else None
    out["status"], out["status_category"] = row["status_code"], row["status_category"]
    return out


def load_story(conn: Connection, story_id: uuid.UUID, *, lock: bool = False) -> Mapping[Any, Any]:
    q = _story_select().where(t.story.c.id == story_id)
    if lock:
        q = q.with_for_update(of=t.story)
    row = conn.execute(q).mappings().first()
    if row is None:
        raise StoryNotFound(str(story_id))
    return row


def _links_of(conn: Connection, story_id: uuid.UUID) -> list[dict[str, Any]]:
    rows = conn.execute(
        select(t.story_link).where(and_(t.story_link.c.story_id == story_id, t.story_link.c.deleted_at.is_(None))).order_by(t.story_link.c.kind, t.story_link.c.ref_id)
    ).mappings()
    return [
        {"id": str(r["id"]), "kind": r["kind"], "ref_id": r["ref_id"], "ref_sha256": bytes(r["ref_sha256"]).hex() if r["ref_sha256"] else None}
        for r in rows
    ]


def get_story(engine: Engine, story_id: uuid.UUID, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.story.get``: the story with its stored links (members only; the links' live state is ``backlot.story.trace``)."""
    actor = actor or os_actor()
    try:
        with engine.connect() as conn:
            row = load_story(conn, story_id)
            _require_member(conn, row["production_id"], actor, None)
            out = story_view(row)
            out["links"] = _links_of(conn, story_id)
            return out
    except DBAPIError as exc:
        raise _db(exc) from exc


def list_stories(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.story.list``: ``production_id`` (+ ``status``, ``include_archived``, ``limit``, ``offset``)."""
    actor = actor or os_actor()
    pid = _uuid("production_id", params.get("production_id"))
    limit, offset = params.get("limit", 100), params.get("offset", 0)
    if isinstance(limit, bool) or not isinstance(limit, int) or not 1 <= limit <= PAGE_MAX:
        raise InvalidInput(f"limit must be between 1 and {PAGE_MAX}")
    if isinstance(offset, bool) or not isinstance(offset, int) or offset < 0:
        raise InvalidInput("offset must be a whole number >= 0")
    q = _story_select().where(t.story.c.production_id == pid)
    if params.get("status") is not None:
        q = q.where(t.status.c.code == str(params["status"]))
    if not params.get("include_archived"):
        q = q.where(t.story.c.archived_at.is_(None))
    try:
        with engine.connect() as conn:
            _require_member(conn, pid, actor, None)
            total = conn.execute(select(func.count()).select_from(q.subquery())).scalar_one()
            rows = conn.execute(q.order_by(t.story.c.code, t.story.c.id).limit(limit).offset(offset)).mappings().all()
            return {"items": [story_view(r) for r in rows], "total": int(total)}
    except DBAPIError as exc:
        raise _db(exc) from exc


# ---------------------------------------------------------------- stories: writing


def _snapshot(conn: Connection, story_id: uuid.UUID) -> dict[str, Any]:
    row = load_story(conn, story_id)
    return {
        "code": row["code"], "title": row["title"], "summary": row["summary"],
        "owner_person_id": str(row["owner_person_id"]) if row["owner_person_id"] else None,
        "planned_duration_tick": row["planned_duration_tick"], "script_ref": row["script_ref"],
        "links": [{"kind": link["kind"], "ref_id": link["ref_id"], "ref_sha256": link["ref_sha256"]} for link in _links_of(conn, story_id)],
    }  # fmt: skip


def new_version(u: Uow, story_id: uuid.UUID, note: str | None = None) -> int:
    """A content change: ``current_version`` grows and a snapshot is written, in the caller's transaction (RS-G2 section 4)."""
    row = load_story(u.conn, story_id, lock=True)
    version = int(row["current_version"]) + 1
    u.conn.execute(update(t.story).where(t.story.c.id == story_id).values(current_version=version, updated_at=func.now(), updated_by=u.actor.ref, row_version=row["row_version"] + 1))
    u.conn.execute(insert(t.story_version).values(story_id=story_id, version=version, snapshot=_snapshot(u.conn, story_id), note=note, created_by=u.actor.ref))
    u.audit("story.version.created", "story", story_id, production_id=row["production_id"], change={"version": {"old": version - 1, "new": version}}, command_id="backlot.story")
    return version


def create_story(engine: Engine, production_id: uuid.UUID, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.story.create``: ``code`` and ``title`` (+ ``summary``, ``owner_person_id``, ``planned_duration_tick``, ``script_ref``).
    It starts in the first status of the story list, bound to the story flow, with version 1."""
    actor = actor or os_actor()
    bad = sorted(set(params) - {"code", *_STORY_FIELDS})
    if bad:
        raise InvalidInput(f"unknown parameter(s): {', '.join(bad)}")
    try:
        with uow(engine, actor) as u:
            _require_member(u.conn, production_id, actor, WRITE_ROLES)
            code = _code(params.get("code"))
            cols = _story_fields(u.conn, params)
            if "title" not in cols:
                raise InvalidInput("title is required")
            sid = uuid7()
            u.conn.execute(
                insert(t.story).values(
                    id=sid, production_id=production_id, code=code, status_id=_status_row(u.conn, STORY_STATUS_LIST)["id"], current_version=1,
                    created_by=actor.ref, updated_by=actor.ref, row_version=1, **cols,
                )
            )
            subject = ADAPTERS["story"].lock(u.conn, sid)  # bind to the flow now: "time in this status" starts at creation
            runner._bind(u.conn, subject, runner.find_active_definition(u.conn, subject))  # noqa: SLF001 - the engine's own helper
            u.conn.execute(insert(t.story_version).values(story_id=sid, version=1, snapshot=_snapshot(u.conn, sid), created_by=actor.ref))
            change = {k: {"old": None, "new": _jsonable(v)} for k, v in {"code": code, **cols}.items() if v is not None}
            u.audit("story.created", "story", sid, production_id=production_id, change=change, command_id="backlot.story.create")
            row = load_story(u.conn, sid)
            return {**story_view(row), "links": []}
    except (IntegrityError, DBAPIError) as exc:
        raise _db(exc) from exc


def update_story(engine: Engine, story_id: uuid.UUID, row_version: int, changes: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.story.update``: the content fields; a real change makes a new version. The status is not one of them."""
    actor = actor or os_actor()
    _row_version(row_version)
    _only(changes, _STORY_FIELDS)
    try:
        with uow(engine, actor) as u:
            row = load_story(u.conn, story_id, lock=True)
            _require_member(u.conn, row["production_id"], actor, WRITE_ROLES)
            if row["row_version"] != row_version:
                raise ConflictStaleVersion(f"current version is {row['row_version']}")
            cols = _story_fields(u.conn, changes)
            changed = {k: v for k, v in cols.items() if row[k] != v}
            if changed:
                u.conn.execute(update(t.story).where(t.story.c.id == story_id).values(**changed))
                u.audit(
                    "story.updated", "story", story_id, production_id=row["production_id"],
                    change={k: {"old": _jsonable(row[k]), "new": _jsonable(v)} for k, v in changed.items()}, command_id="backlot.story.update",
                )  # fmt: skip
                new_version(u, story_id)
            out = story_view(load_story(u.conn, story_id))
            out["links"] = _links_of(u.conn, story_id)
            return out
    except (IntegrityError, DBAPIError) as exc:
        raise _db(exc) from exc


def archive_story(engine: Engine, story_id: uuid.UUID, archived: bool = True, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.story.archive`` / ``.unarchive``."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            row = load_story(u.conn, story_id, lock=True)
            _require_member(u.conn, row["production_id"], actor, WRITE_ROLES)
            if (row["archived_at"] is not None) != archived:
                u.conn.execute(
                    update(t.story).where(t.story.c.id == story_id)
                    .values(archived_at=func.now() if archived else None, updated_at=func.now(), updated_by=actor.ref, row_version=row["row_version"] + 1)
                )  # fmt: skip
                u.audit("story.archived" if archived else "story.unarchived", "story", story_id, production_id=row["production_id"], command_id="backlot.story.archive")
            return story_view(load_story(u.conn, story_id))
    except DBAPIError as exc:
        raise _db(exc) from exc


def list_versions(engine: Engine, story_id: uuid.UUID, actor: Actor | None = None) -> list[dict[str, Any]]:
    """``backlot.story.version.list``: the versions, newest first, without their snapshots."""
    actor = actor or os_actor()
    try:
        with engine.connect() as conn:
            row = load_story(conn, story_id)
            _require_member(conn, row["production_id"], actor, None)
            rows = conn.execute(select(t.story_version).where(t.story_version.c.story_id == story_id).order_by(t.story_version.c.version.desc())).mappings()
            return [{"version": r["version"], "note": r["note"], "created_at": _jsonable(r["created_at"]), "created_by": r["created_by"]} for r in rows]
    except DBAPIError as exc:
        raise _db(exc) from exc


def get_version(engine: Engine, story_id: uuid.UUID, version: int, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.story.version.get``: one snapshot."""
    actor = actor or os_actor()
    try:
        with engine.connect() as conn:
            row = load_story(conn, story_id)
            _require_member(conn, row["production_id"], actor, None)
            v = conn.execute(select(t.story_version).where(and_(t.story_version.c.story_id == story_id, t.story_version.c.version == version))).mappings().first()
            if v is None:
                raise StoryVersionNotFound(f"{story_id} v{version}")
            return {"version": v["version"], "snapshot": v["snapshot"], "note": v["note"], "created_at": _jsonable(v["created_at"]), "created_by": v["created_by"]}
    except DBAPIError as exc:
        raise _db(exc) from exc


def restore_version(engine: Engine, story_id: uuid.UUID, version: int, row_version: int, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.story.version.restore``: the old content becomes a NEW version (the old one stays); links are restored too."""
    actor = actor or os_actor()
    _row_version(row_version)
    try:
        with uow(engine, actor) as u:
            row = load_story(u.conn, story_id, lock=True)
            _require_member(u.conn, row["production_id"], actor, WRITE_ROLES)
            if row["row_version"] != row_version:
                raise ConflictStaleVersion(f"current version is {row['row_version']}")
            v = u.conn.execute(select(t.story_version.c.snapshot).where(and_(t.story_version.c.story_id == story_id, t.story_version.c.version == version))).first()
            if v is None:
                raise StoryVersionNotFound(f"{story_id} v{version}")
            snap = v[0]
            cols = _story_fields(u.conn, {k: snap.get(k) for k in _STORY_FIELDS})
            u.conn.execute(update(t.story).where(t.story.c.id == story_id).values(**cols))
            wanted = {(link["kind"], link["ref_id"]): link.get("ref_sha256") for link in snap.get("links", [])}
            have = {(link["kind"], link["ref_id"]): link for link in _links_of(u.conn, story_id)}
            for key, link in have.items():
                if key not in wanted:
                    u.conn.execute(update(t.story_link).where(t.story_link.c.id == uuid.UUID(link["id"])).values(deleted_at=func.now(), updated_at=func.now(), updated_by=actor.ref))
            for (kind, ref_id), sha in wanted.items():
                if (kind, ref_id) not in have:
                    u.conn.execute(
                        insert(t.story_link).values(
                            id=uuid7(), production_id=row["production_id"], story_id=story_id, kind=kind, ref_id=ref_id,
                            ref_sha256=bytes.fromhex(sha) if sha else None, created_by=actor.ref, updated_by=actor.ref, row_version=1,
                        )
                    )  # fmt: skip
            u.audit("story.updated", "story", story_id, production_id=row["production_id"], change={"restored_from": {"old": None, "new": version}}, command_id="backlot.story.version.restore")
            new_version(u, story_id, note=f"restored from version {version}")
            out = story_view(load_story(u.conn, story_id))
            out["links"] = _links_of(u.conn, story_id)
            return out
    except (IntegrityError, DBAPIError) as exc:
        raise _db(exc) from exc


# ---------------------------------------------------------------- rundowns


def _rundown_select() -> Any:
    return select(t.rundown, t.status.c.code.label("status_code"), t.status.c.category.label("status_category")).join(
        t.status, t.status.c.id == t.rundown.c.status_id
    )


def load_rundown(conn: Connection, rundown_id: uuid.UUID, *, lock: bool = False) -> Mapping[Any, Any]:
    q = _rundown_select().where(t.rundown.c.id == rundown_id)
    if lock:
        q = q.with_for_update(of=t.rundown)
    row = conn.execute(q).mappings().first()
    if row is None:
        raise RundownNotFound(str(rundown_id))
    return row


def rundown_view(row: Mapping[Any, Any]) -> dict[str, Any]:
    out: dict[str, Any] = {"id": str(row["id"]), "production_id": str(row["production_id"])}
    for k in ("code", "title", "air_ref", "planned_start", "archived_at", "created_at", "updated_at", "created_by", "updated_by", "row_version"):
        out[k] = _jsonable(row[k])
    out["status"], out["status_category"] = row["status_code"], row["status_category"]
    return out


def _writable(row: Mapping[Any, Any]) -> None:
    if row["archived_at"] is not None:
        raise RundownArchived(str(row["id"]))


def create_rundown(engine: Engine, production_id: uuid.UUID, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.rundown.create``: ``code`` and ``title`` (+ ``air_ref``, ``planned_start``)."""
    actor = actor or os_actor()
    bad = sorted(set(params) - {"code", *_RUNDOWN_FIELDS})
    if bad:
        raise InvalidInput(f"unknown parameter(s): {', '.join(bad)}")
    try:
        with uow(engine, actor) as u:
            _require_member(u.conn, production_id, actor, WRITE_ROLES)
            code, cols = _code(params.get("code")), _rundown_fields(params)
            if "title" not in cols:
                raise InvalidInput("title is required")
            rid = uuid7()
            u.conn.execute(
                insert(t.rundown).values(
                    id=rid, production_id=production_id, code=code, status_id=_status_row(u.conn, RUNDOWN_STATUS_LIST)["id"],
                    created_by=actor.ref, updated_by=actor.ref, row_version=1, **cols,
                )
            )
            change = {k: {"old": None, "new": _jsonable(v)} for k, v in {"code": code, **cols}.items() if v is not None}
            u.audit("rundown.created", "rundown", rid, production_id=production_id, change=change, command_id="backlot.rundown.create")
            return rundown_view(load_rundown(u.conn, rid))
    except (IntegrityError, DBAPIError) as exc:
        raise _db(exc) from exc


def update_rundown(engine: Engine, rundown_id: uuid.UUID, row_version: int, changes: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.rundown.update``: title, air reference, planned start."""
    actor = actor or os_actor()
    _row_version(row_version)
    _only(changes, _RUNDOWN_FIELDS)
    try:
        with uow(engine, actor) as u:
            row = load_rundown(u.conn, rundown_id, lock=True)
            _require_member(u.conn, row["production_id"], actor, WRITE_ROLES)
            _writable(row)
            if row["row_version"] != row_version:
                raise ConflictStaleVersion(f"current version is {row['row_version']}")
            cols = _rundown_fields(changes)
            changed = {k: v for k, v in cols.items() if row[k] != v}
            if changed:
                u.conn.execute(update(t.rundown).where(t.rundown.c.id == rundown_id).values(**changed, updated_at=func.now(), updated_by=actor.ref, row_version=row["row_version"] + 1))
                u.audit("rundown.updated", "rundown", rundown_id, production_id=row["production_id"], change={k: {"old": _jsonable(row[k]), "new": _jsonable(v)} for k, v in changed.items()}, command_id="backlot.rundown.update")
                if "planned_start" in changed:
                    u.audit("rundown.timing.changed", "rundown", rundown_id, production_id=row["production_id"], change={"planned_start": {"old": _jsonable(row["planned_start"]), "new": _jsonable(changed["planned_start"])}}, command_id="backlot.rundown.update")
            return rundown_view(load_rundown(u.conn, rundown_id))
    except (IntegrityError, DBAPIError) as exc:
        raise _db(exc) from exc


def archive_rundown(engine: Engine, rundown_id: uuid.UUID, archived: bool = True, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.rundown.archive`` / ``.unarchive``."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            row = load_rundown(u.conn, rundown_id, lock=True)
            _require_member(u.conn, row["production_id"], actor, WRITE_ROLES)
            if (row["archived_at"] is not None) != archived:
                u.conn.execute(
                    update(t.rundown).where(t.rundown.c.id == rundown_id)
                    .values(archived_at=func.now() if archived else None, updated_at=func.now(), updated_by=actor.ref, row_version=row["row_version"] + 1)
                )  # fmt: skip
                u.audit("rundown.archived" if archived else "rundown.unarchived", "rundown", rundown_id, production_id=row["production_id"], command_id="backlot.rundown.archive")
            return rundown_view(load_rundown(u.conn, rundown_id))
    except DBAPIError as exc:
        raise _db(exc) from exc


def set_rundown_status(engine: Engine, rundown_id: uuid.UUID, status: str, row_version: int | None = None, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.rundown.status.set``: a status of the rundown list (``STATUS_NOT_IN_LIST`` otherwise)."""
    actor = actor or os_actor()
    if not isinstance(status, str):
        raise InvalidInput("status must be a status code")
    try:
        with uow(engine, actor) as u:
            row = load_rundown(u.conn, rundown_id, lock=True)
            _require_member(u.conn, row["production_id"], actor, WRITE_ROLES)
            _writable(row)
            if row_version is not None and row["row_version"] != _row_version(row_version):
                raise ConflictStaleVersion(f"current version is {row['row_version']}")
            new = _status_row(u.conn, RUNDOWN_STATUS_LIST, status)
            if new["code"] != row["status_code"]:
                u.conn.execute(update(t.rundown).where(t.rundown.c.id == rundown_id).values(status_id=new["id"], updated_at=func.now(), updated_by=actor.ref, row_version=row["row_version"] + 1))
                u.audit("rundown.status.changed", "rundown", rundown_id, production_id=row["production_id"], change={"status": {"old": row["status_code"], "new": new["code"]}}, command_id="backlot.rundown.status.set")
            return rundown_view(load_rundown(u.conn, rundown_id))
    except DBAPIError as exc:
        raise _db(exc) from exc


def list_rundowns(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.rundown.list``: ``production_id`` (+ ``status``, ``include_archived``, ``limit``, ``offset``)."""
    actor = actor or os_actor()
    pid = _uuid("production_id", params.get("production_id"))
    limit, offset = params.get("limit", 100), params.get("offset", 0)
    if isinstance(limit, bool) or not isinstance(limit, int) or not 1 <= limit <= PAGE_MAX:
        raise InvalidInput(f"limit must be between 1 and {PAGE_MAX}")
    if isinstance(offset, bool) or not isinstance(offset, int) or offset < 0:
        raise InvalidInput("offset must be a whole number >= 0")
    q = _rundown_select().where(t.rundown.c.production_id == pid)
    if params.get("status") is not None:
        q = q.where(t.status.c.code == str(params["status"]))
    if not params.get("include_archived"):
        q = q.where(t.rundown.c.archived_at.is_(None))
    try:
        with engine.connect() as conn:
            _require_member(conn, pid, actor, None)
            total = conn.execute(select(func.count()).select_from(q.subquery())).scalar_one()
            rows = conn.execute(q.order_by(t.rundown.c.planned_start.nulls_last(), t.rundown.c.code, t.rundown.c.id).limit(limit).offset(offset)).mappings().all()
            return {"items": [rundown_view(r) for r in rows], "total": int(total)}
    except DBAPIError as exc:
        raise _db(exc) from exc


# ---------------------------------------------------------------- blocks and items


def _live_blocks(conn: Connection, rundown_id: uuid.UUID) -> list[Mapping[Any, Any]]:
    b = t.rundown_block
    return list(conn.execute(select(b).where(and_(b.c.rundown_id == rundown_id, b.c.deleted_at.is_(None))).order_by(b.c.position)).mappings())


def _live_items(conn: Connection, *, block_id: uuid.UUID | None = None, rundown_id: uuid.UUID | None = None) -> list[Mapping[Any, Any]]:
    i = t.rundown_item
    q = select(i).where(i.c.deleted_at.is_(None))
    q = q.where(i.c.block_id == block_id) if block_id is not None else q.where(i.c.rundown_id == rundown_id)
    return list(conn.execute(q.order_by(i.c.block_id, i.c.position)).mappings())


def _renumber(conn: Connection, table: Any, rows: Sequence[Mapping[Any, Any]], order: Sequence[str], actor_ref: str, extra: Mapping[str, Mapping[str, Any]] | None = None) -> int:
    """Give the rows the positions of ``order`` (ids as text); only a changed row is written and gets a new ``row_version``.
    The position constraint is deferred, so a swap inside the transaction is fine. Returns how many rows changed."""
    by_id = {str(r["id"]): r for r in rows}
    changed = 0
    for position, rid in enumerate(order):
        r = by_id.get(rid)
        values = dict((extra or {}).get(rid, {}))
        if r is not None and r["position"] == position and not values:
            continue
        values.update(position=position, updated_at=func.now(), updated_by=actor_ref, row_version=(r["row_version"] + 1) if r is not None else 1)
        conn.execute(update(table).where(table.c.id == uuid.UUID(rid)).values(**values))
        changed += 1
    return changed


def _block_in(conn: Connection, block_id: uuid.UUID) -> Mapping[Any, Any]:
    row = conn.execute(select(t.rundown_block).where(and_(t.rundown_block.c.id == block_id, t.rundown_block.c.deleted_at.is_(None))).with_for_update()).mappings().first()
    if row is None:
        raise RundownBlockNotFound(str(block_id))
    return row


def _item_in(conn: Connection, item_id: uuid.UUID) -> Mapping[Any, Any]:
    row = conn.execute(select(t.rundown_item).where(and_(t.rundown_item.c.id == item_id, t.rundown_item.c.deleted_at.is_(None))).with_for_update()).mappings().first()
    if row is None:
        raise RundownItemNotFound(str(item_id))
    return row


def _item_view(r: Mapping[Any, Any]) -> dict[str, Any]:
    return {
        "id": str(r["id"]), "rundown_id": str(r["rundown_id"]), "block_id": str(r["block_id"]), "story_id": str(r["story_id"]), "position": r["position"],
        "planned_duration_tick": r["planned_duration_tick"], "actual_duration_tick": r["actual_duration_tick"], "note": r["note"], "row_version": r["row_version"],
    }  # fmt: skip


def _block_view(r: Mapping[Any, Any]) -> dict[str, Any]:
    return {"id": str(r["id"]), "rundown_id": str(r["rundown_id"]), "position": r["position"], "title": r["title"], "row_version": r["row_version"]}


def _timing_of(conn: Connection, rundown_id: uuid.UUID) -> dict[str, Any]:
    items = [timing.TimedItem(str(r["id"]), str(r["block_id"]), r["position"], r["planned_duration_tick"], r["actual_duration_tick"]) for r in _live_items(conn, rundown_id=rundown_id)]
    out = timing.summarize(items)
    per_block: dict[str, list[timing.TimedItem]] = {}
    for it in items:
        per_block.setdefault(it.block_id, []).append(it)
    out["blocks"] = [{"block_id": bid, **timing.summarize(group)} for bid, group in per_block.items()]
    out["items"] = [
        {"id": i.id, "block_id": i.block_id, "position": i.position, "planned_duration_tick": i.planned, "actual_duration_tick": i.actual,
         "slip_tick": None if i.actual is None else i.actual - i.planned}
        for i in sorted(items, key=lambda x: (x.block_id, x.position))
    ]  # fmt: skip
    return out


def _timing_event(u: Uow, row: Mapping[Any, Any], before: Mapping[str, Any], after: Mapping[str, Any]) -> None:
    if before["planned_total_tick"] != after["planned_total_tick"] or before["actual_total_tick"] != after["actual_total_tick"]:
        u.audit(
            "rundown.timing.changed", "rundown", row["id"], production_id=row["production_id"],
            change={"planned_total_tick": {"old": before["planned_total_tick"], "new": after["planned_total_tick"]},
                    "actual_total_tick": {"old": before["actual_total_tick"], "new": after["actual_total_tick"]}},
            command_id="backlot.rundown",
        )  # fmt: skip


def _content_tx[T](engine: Engine, rundown_id: uuid.UUID, actor: Actor, work: Callable[[Uow, Mapping[Any, Any]], T]) -> T:
    """Lock the rundown, check the writer and that it is not archived, run ``work(u, rundown_row)``, add the timing event."""
    try:
        with uow(engine, actor) as u:
            row = load_rundown(u.conn, rundown_id, lock=True)
            _require_member(u.conn, row["production_id"], actor, WRITE_ROLES)
            _writable(row)
            before = _timing_of(u.conn, rundown_id)
            result = work(u, row)
            _timing_event(u, row, before, _timing_of(u.conn, rundown_id))
            return result
    except (IntegrityError, DBAPIError) as exc:
        raise _db(exc) from exc


def add_block(engine: Engine, rundown_id: uuid.UUID, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.rundown.block.add``: ``title`` (+ ``position``, default the end)."""
    actor = actor or os_actor()
    bad = sorted(set(params) - {"title", "position"})
    if bad:
        raise InvalidInput(f"unknown parameter(s): {', '.join(bad)}")

    def work(u: Uow, row: Mapping[Any, Any]) -> dict[str, Any]:
        title = _text("title", params.get("title"), max_len=_TITLE_MAX)
        blocks = _live_blocks(u.conn, rundown_id)
        bid = uuid7()
        order = timing.reorder([str(b["id"]) for b in blocks], str(bid), params.get("position", len(blocks)))
        u.conn.execute(insert(t.rundown_block).values(id=bid, production_id=row["production_id"], rundown_id=rundown_id, position=order.index(str(bid)), title=title, created_by=actor.ref, updated_by=actor.ref, row_version=1))
        _renumber(u.conn, t.rundown_block, [*blocks, *_live_blocks_by_id(u.conn, bid)], order, actor.ref)
        u.audit("rundown.block.added", "rundown", rundown_id, production_id=row["production_id"], change={"block_id": {"old": None, "new": str(bid)}, "title": {"old": None, "new": title}}, command_id="backlot.rundown.block.add")
        return _block_view(conn_row(u.conn, t.rundown_block, bid))

    return _content_tx(engine, rundown_id, actor, work)


def _live_blocks_by_id(conn: Connection, block_id: uuid.UUID) -> list[Mapping[Any, Any]]:
    return list(conn.execute(select(t.rundown_block).where(t.rundown_block.c.id == block_id)).mappings())


def conn_row(conn: Connection, table: Any, row_id: uuid.UUID) -> Mapping[Any, Any]:
    return conn.execute(select(table).where(table.c.id == row_id)).mappings().one()


def update_block(engine: Engine, block_id: uuid.UUID, row_version: int, changes: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.rundown.block.update``: the title."""
    actor = actor or os_actor()
    _row_version(row_version)
    _only(changes, ("title",))
    with engine.connect() as probe:
        rundown_id = _block_in(probe, block_id)["rundown_id"]

    def work(u: Uow, row: Mapping[Any, Any]) -> dict[str, Any]:
        block = _block_in(u.conn, block_id)
        if block["row_version"] != row_version:
            raise ConflictStaleVersion(f"current version is {block['row_version']}")
        title = _text("title", changes["title"], max_len=_TITLE_MAX)
        if title != block["title"]:
            u.conn.execute(update(t.rundown_block).where(t.rundown_block.c.id == block_id).values(title=title, updated_at=func.now(), updated_by=actor.ref, row_version=block["row_version"] + 1))
            u.audit("rundown.updated", "rundown", rundown_id, production_id=row["production_id"], change={"block_title": {"old": block["title"], "new": title}}, command_id="backlot.rundown.block.update")
        return _block_view(conn_row(u.conn, t.rundown_block, block_id))

    return _content_tx(engine, rundown_id, actor, work)


def remove_block(engine: Engine, block_id: uuid.UUID, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.rundown.block.remove``: the block and its items are removed (logically; the audit keeps what they were)."""
    actor = actor or os_actor()
    with engine.connect() as probe:
        rundown_id = _block_in(probe, block_id)["rundown_id"]

    def work(u: Uow, row: Mapping[Any, Any]) -> dict[str, Any]:
        _block_in(u.conn, block_id)
        for it in _live_items(u.conn, block_id=block_id):
            u.conn.execute(update(t.rundown_item).where(t.rundown_item.c.id == it["id"]).values(deleted_at=func.now(), position=None, updated_at=func.now(), updated_by=actor.ref, row_version=it["row_version"] + 1))
            u.audit("rundown.item.removed", "rundown", rundown_id, production_id=row["production_id"], change={"item_id": {"old": str(it["id"]), "new": None}, "story_id": {"old": str(it["story_id"]), "new": None}}, command_id="backlot.rundown.block.remove")
        u.conn.execute(update(t.rundown_block).where(t.rundown_block.c.id == block_id).values(deleted_at=func.now(), position=None, updated_at=func.now(), updated_by=actor.ref))
        blocks = _live_blocks(u.conn, rundown_id)
        _renumber(u.conn, t.rundown_block, blocks, [str(b["id"]) for b in blocks], actor.ref)
        u.audit("rundown.block.removed", "rundown", rundown_id, production_id=row["production_id"], change={"block_id": {"old": str(block_id), "new": None}}, command_id="backlot.rundown.block.remove")
        return {"id": str(block_id), "removed": True}

    return _content_tx(engine, rundown_id, actor, work)


def move_block(engine: Engine, block_id: uuid.UUID, position: int, actor: Actor | None = None) -> list[dict[str, Any]]:
    """``backlot.rundown.block.move``: the block to ``position``; returns the blocks in their new order."""
    actor = actor or os_actor()
    with engine.connect() as probe:
        rundown_id = _block_in(probe, block_id)["rundown_id"]

    def work(u: Uow, row: Mapping[Any, Any]) -> list[dict[str, Any]]:
        _block_in(u.conn, block_id)
        blocks = _live_blocks(u.conn, rundown_id)
        order = timing.reorder([str(b["id"]) for b in blocks], str(block_id), position)
        if _renumber(u.conn, t.rundown_block, blocks, order, actor.ref):
            u.audit("rundown.block.moved", "rundown", rundown_id, production_id=row["production_id"], change={"block_id": {"old": str(block_id), "new": str(block_id)}, "position": {"old": next(b["position"] for b in blocks if b["id"] == block_id), "new": position}}, command_id="backlot.rundown.block.move")
        return [_block_view(b) for b in _live_blocks(u.conn, rundown_id)]

    return _content_tx(engine, rundown_id, actor, work)


def add_item(engine: Engine, rundown_id: uuid.UUID, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.rundown.item.add``: ``block_id``, ``story_id`` (+ ``position`` default the end, ``planned_duration_tick`` default the
    story's own, ``note``). A story may be in several rundowns, and twice in one."""
    actor = actor or os_actor()
    bad = sorted(set(params) - {"block_id", "story_id", "position", "planned_duration_tick", "note"})
    if bad:
        raise InvalidInput(f"unknown parameter(s): {', '.join(bad)}")

    def work(u: Uow, row: Mapping[Any, Any]) -> dict[str, Any]:
        block = _block_in(u.conn, _uuid("block_id", params.get("block_id")))
        story = load_story(u.conn, _uuid("story_id", params.get("story_id")))
        if block["rundown_id"] != rundown_id or story["production_id"] != row["production_id"]:
            from ..errors import RundownBlockMismatch, RundownCrossProduction

            raise RundownBlockMismatch("the block belongs to another rundown") if block["rundown_id"] != rundown_id else RundownCrossProduction("the story is in another production")
        planned = timing.check_ticks("planned_duration_tick", params["planned_duration_tick"]) if "planned_duration_tick" in params else (story["planned_duration_tick"] or 0)
        note = None if params.get("note") is None else _text("note", params["note"], max_len=_NOTE_MAX, allow_empty=True)
        items = _live_items(u.conn, block_id=block["id"])
        iid = uuid7()
        order = timing.reorder([str(i["id"]) for i in items], str(iid), params.get("position", len(items)))
        u.conn.execute(insert(t.rundown_item).values(id=iid, production_id=row["production_id"], rundown_id=rundown_id, block_id=block["id"], story_id=story["id"], position=order.index(str(iid)), planned_duration_tick=planned, note=note, created_by=actor.ref, updated_by=actor.ref, row_version=1))
        _renumber(u.conn, t.rundown_item, [*items, *_live_items_by_id(u.conn, iid)], order, actor.ref)
        u.audit("rundown.item.added", "rundown", rundown_id, production_id=row["production_id"], change={"item_id": {"old": None, "new": str(iid)}, "story_id": {"old": None, "new": str(story["id"])}, "planned_duration_tick": {"old": None, "new": planned}}, command_id="backlot.rundown.item.add")
        return _item_view(conn_row(u.conn, t.rundown_item, iid))

    return _content_tx(engine, rundown_id, actor, work)


def _live_items_by_id(conn: Connection, item_id: uuid.UUID) -> list[Mapping[Any, Any]]:
    return list(conn.execute(select(t.rundown_item).where(t.rundown_item.c.id == item_id)).mappings())


def update_item(engine: Engine, item_id: uuid.UUID, row_version: int, changes: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.rundown.item.update``: ``planned_duration_tick``, ``actual_duration_tick`` (None clears the fact), ``note``."""
    actor = actor or os_actor()
    _row_version(row_version)
    _only(changes, ("planned_duration_tick", "actual_duration_tick", "note"))
    with engine.connect() as probe:
        rundown_id = _item_in(probe, item_id)["rundown_id"]

    def work(u: Uow, row: Mapping[Any, Any]) -> dict[str, Any]:
        item = _item_in(u.conn, item_id)
        if item["row_version"] != row_version:
            raise ConflictStaleVersion(f"current version is {item['row_version']}")
        cols: dict[str, Any] = {}
        if "planned_duration_tick" in changes:
            cols["planned_duration_tick"] = timing.check_ticks("planned_duration_tick", changes["planned_duration_tick"])
        if "actual_duration_tick" in changes:
            cols["actual_duration_tick"] = timing.check_ticks("actual_duration_tick", changes["actual_duration_tick"], allow_none=True)
        if "note" in changes:
            cols["note"] = None if changes["note"] is None else _text("note", changes["note"], max_len=_NOTE_MAX, allow_empty=True)
        changed = {k: v for k, v in cols.items() if item[k] != v}
        if changed:
            u.conn.execute(update(t.rundown_item).where(t.rundown_item.c.id == item_id).values(**changed, updated_at=func.now(), updated_by=actor.ref, row_version=item["row_version"] + 1))
            u.audit("rundown.updated", "rundown", rundown_id, production_id=row["production_id"], change={f"item.{k}": {"old": item[k], "new": v} for k, v in changed.items()} | {"item_id": {"old": str(item_id), "new": str(item_id)}}, command_id="backlot.rundown.item.update")
        return _item_view(conn_row(u.conn, t.rundown_item, item_id))

    return _content_tx(engine, rundown_id, actor, work)


def remove_item(engine: Engine, item_id: uuid.UUID, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.rundown.item.remove``: logical removal; the others close up."""
    actor = actor or os_actor()
    with engine.connect() as probe:
        rundown_id = _item_in(probe, item_id)["rundown_id"]

    def work(u: Uow, row: Mapping[Any, Any]) -> dict[str, Any]:
        item = _item_in(u.conn, item_id)
        u.conn.execute(update(t.rundown_item).where(t.rundown_item.c.id == item_id).values(deleted_at=func.now(), position=None, updated_at=func.now(), updated_by=actor.ref, row_version=item["row_version"] + 1))
        rest = _live_items(u.conn, block_id=item["block_id"])
        _renumber(u.conn, t.rundown_item, rest, [str(i["id"]) for i in rest], actor.ref)
        u.audit("rundown.item.removed", "rundown", rundown_id, production_id=row["production_id"], change={"item_id": {"old": str(item_id), "new": None}, "story_id": {"old": str(item["story_id"]), "new": None}}, command_id="backlot.rundown.item.remove")
        return {"id": str(item_id), "removed": True}

    return _content_tx(engine, rundown_id, actor, work)


def move_item(engine: Engine, item_id: uuid.UUID, params: Mapping[str, Any], actor: Actor | None = None) -> list[dict[str, Any]]:
    """``backlot.rundown.item.move``: ``position`` (+ ``block_id`` to another block of the same rundown); returns the destination's items."""
    actor = actor or os_actor()
    bad = sorted(set(params) - {"position", "block_id"})
    if bad:
        raise InvalidInput(f"unknown parameter(s): {', '.join(bad)}")
    with engine.connect() as probe:
        rundown_id = _item_in(probe, item_id)["rundown_id"]

    def work(u: Uow, row: Mapping[Any, Any]) -> list[dict[str, Any]]:
        item = _item_in(u.conn, item_id)
        target = _block_in(u.conn, _uuid("block_id", params["block_id"])) if params.get("block_id") is not None else None
        dest_id = target["id"] if target is not None else item["block_id"]
        if target is not None and target["rundown_id"] != rundown_id:
            from ..errors import RundownBlockMismatch

            raise RundownBlockMismatch("the block belongs to another rundown")
        dest = _live_items(u.conn, block_id=dest_id)
        order = timing.reorder([str(i["id"]) for i in dest], str(item_id), params.get("position", len(dest) if dest_id != item["block_id"] else item["position"]))
        old = (str(item["block_id"]), item["position"])
        if dest_id != item["block_id"]:  # leave the old block first, then join the new one
            u.conn.execute(update(t.rundown_item).where(t.rundown_item.c.id == item_id).values(block_id=dest_id, position=order.index(str(item_id)), updated_at=func.now(), updated_by=actor.ref, row_version=item["row_version"] + 1))
            src = [i for i in _live_items(u.conn, block_id=item["block_id"])]
            _renumber(u.conn, t.rundown_item, src, [str(i["id"]) for i in src], actor.ref)
            dest = [*dest, *_live_items_by_id(u.conn, item_id)]
        _renumber(u.conn, t.rundown_item, dest, order, actor.ref)
        new = (str(dest_id), order.index(str(item_id)))
        if new != old:
            u.audit("rundown.item.moved", "rundown", rundown_id, production_id=row["production_id"], change={"item_id": {"old": str(item_id), "new": str(item_id)}, "block_id": {"old": old[0], "new": new[0]}, "position": {"old": old[1], "new": new[1]}}, command_id="backlot.rundown.item.move")
        return [_item_view(i) for i in _live_items(u.conn, block_id=dest_id)]

    return _content_tx(engine, rundown_id, actor, work)


def rundown_timing(engine: Engine, rundown_id: uuid.UUID, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.rundown.timing``: totals, slip (RS-R6) and the planned end; always computed from the live items."""
    actor = actor or os_actor()
    try:
        with engine.connect() as conn:
            row = load_rundown(conn, rundown_id)
            _require_member(conn, row["production_id"], actor, None)
            out = _timing_of(conn, rundown_id)
            end = timing.planned_end(row["planned_start"], int(out["planned_total_tick"]))
            out["planned_start"] = _jsonable(row["planned_start"])
            out["planned_end"] = _jsonable(end)
            out["rundown_id"] = str(rundown_id)
            return out
    except DBAPIError as exc:
        raise _db(exc) from exc


def get_rundown(engine: Engine, rundown_id: uuid.UUID, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.rundown.get``: the rundown with its blocks, their items and the timing."""
    actor = actor or os_actor()
    try:
        with engine.connect() as conn:
            row = load_rundown(conn, rundown_id)
            _require_member(conn, row["production_id"], actor, None)
            items = _live_items(conn, rundown_id=rundown_id)
            out = rundown_view(row)
            out["blocks"] = [{**_block_view(b), "items": [_item_view(i) for i in items if i["block_id"] == b["id"]]} for b in _live_blocks(conn, rundown_id)]
            out["timing"] = rundown_timing(engine, rundown_id, actor)
            return out
    except DBAPIError as exc:
        raise _db(exc) from exc
