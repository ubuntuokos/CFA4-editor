"""Shared helpers of the BacklotHub tests (the PostgreSQL fixtures are in ``conftest.py``)."""

from __future__ import annotations

import uuid
from typing import Any

import psycopg
import psycopg.sql
from sqlalchemy import Engine, text

from cfa4_audit import list_events
from cfa4_audit.migrate import install
from cfa4_backlothub.db.uow import Actor

ME = Actor("os_user", "uid:1000/istvan")
OTHER = Actor("os_user", "uid:1001/anna")


def new_db(cluster: str) -> str:
    """A fresh database of the throw-away cluster with the audit schema installed; returns its connection string."""
    name = "t" + uuid.uuid4().hex[:12]
    with psycopg.connect(cluster, autocommit=True) as conn:
        conn.execute(psycopg.sql.SQL("CREATE DATABASE {}").format(psycopg.sql.Identifier(name)))
        conn.execute(psycopg.sql.SQL("GRANT CREATE ON DATABASE {} TO cfa4_test_app").format(psycopg.sql.Identifier(name)))
    info = cluster.replace("dbname=postgres", f"dbname={name}")
    with psycopg.connect(info) as conn:
        install(conn)
    return info


def params(**changes: Any) -> dict[str, Any]:
    base: dict[str, Any] = {
        "code": "FILM-1", "title": "A film", "type": "film", "country": "HU", "currency": "HUF",
        "reference_currency": "EUR", "fps_num": 24000, "fps_den": 1001,
    }  # fmt: skip
    base.update(changes)
    return base


def audit_events(engine: Engine) -> list[Any]:
    with engine.connect() as conn:
        return list_events(conn.connection.driver_connection, None, limit=1000)  # type: ignore[arg-type]


def backlot_events(engine: Engine) -> list[dict[str, Any]]:
    return [e.as_export() for e in audit_events(engine) if e.hashable["app"] == "backlot"]


def count(engine: Engine, table: str) -> int:
    with engine.connect() as conn:
        return int(conn.execute(text(f"SELECT count(*) FROM backlot.{table}")).scalar_one())  # noqa: S608


def force_status(engine: Engine, production_id: uuid.UUID, code: str) -> None:
    """Set a production's status straight in the database (test set-up only: since step 4 the status changes by workflow
    transitions, and a test about something else just needs the production to be in a given state)."""
    with engine.begin() as conn:
        done = conn.execute(
            text("UPDATE backlot.production SET status_id = (SELECT s.id FROM backlot.status s JOIN backlot.production_type pt "
                 "ON pt.status_list_id = s.status_list_id JOIN backlot.production p ON p.type_id = pt.id "
                 "WHERE p.id = :p AND s.code = :c) WHERE id = :p"), {"p": production_id, "c": code})  # fmt: skip
        assert done.rowcount == 1


def make_production(engine: Engine, code: str = "FILM-1", **changes: Any) -> uuid.UUID:
    """A production with its creator as owner (test set-up)."""
    from cfa4_backlothub.production import service as svc

    return uuid.UUID(svc.create_production(engine, params(code=code, **changes), ME)["id"])


def sql_task(engine: Engine, production_id: uuid.UUID, title: str = "T", *, parent: uuid.UUID | None = None, entity: uuid.UUID | None = None,
             task_type: str = "general", **cols: Any) -> uuid.UUID:
    """Insert a task straight in SQL (schema tests: the rules under test are the database's)."""
    tid = uuid.uuid4()
    with engine.begin() as conn:
        conn.execute(
            text(
                "INSERT INTO backlot.task (id, production_id, entity_id, parent_task_id, task_type_id, title, status_id, created_by, updated_by, "
                "start_date, due_date) SELECT :id, :p, :e, :pt, tt.id, :title, "
                "(SELECT s.id FROM backlot.status s JOIN backlot.status_list sl ON sl.id = s.status_list_id "
                "WHERE sl.code = 'task_default' AND s.code = 'waiting'), 'x', 'x', :sd, :dd FROM backlot.task_type tt WHERE tt.code = :tt"
            ),
            {"id": tid, "p": production_id, "e": entity, "pt": parent, "title": title, "tt": task_type,
             "sd": cols.get("start_date"), "dd": cols.get("due_date")},
        )  # fmt: skip
    return tid


def add_member(engine: Engine, production_id: uuid.UUID, actor: Actor, role: str) -> None:
    """Make ``actor`` a member of the production (test set-up)."""
    with engine.begin() as conn:
        conn.execute(
            text("INSERT INTO backlot.production_member (production_id, actor_kind, actor_ref, role, created_by) VALUES (:p, :k, :r, :role, 'x')"),
            {"p": production_id, "k": actor.kind, "r": actor.ref, "role": role},
        )


def sql_story(engine: Engine, production_id: uuid.UUID, code: str = "S1", title: str = "Story", **cols: Any) -> uuid.UUID:
    """Insert a story straight in SQL, in the first status of its list (schema tests: the rules under test are the database's)."""
    sid = uuid.uuid4()
    with engine.begin() as conn:
        conn.execute(
            text("INSERT INTO backlot.story (id, production_id, code, title, status_id, created_by, updated_by) VALUES (:i, :p, :c, :t, "
                 "(SELECT s.id FROM backlot.status s JOIN backlot.status_list l ON l.id = s.status_list_id WHERE l.code = 'story_default' AND s.ordinal = 1), 'x', 'x')"),
            {"i": sid, "p": production_id, "c": code, "t": title},
        )  # fmt: skip
        for name, value in cols.items():
            conn.execute(text(f"UPDATE backlot.story SET {name} = :v WHERE id = :i"), {"v": value, "i": sid})  # noqa: S608
    return sid


def sql_rundown(engine: Engine, production_id: uuid.UUID, code: str = "R1", title: str = "Rundown") -> uuid.UUID:
    rid = uuid.uuid4()
    with engine.begin() as conn:
        conn.execute(
            text("INSERT INTO backlot.rundown (id, production_id, code, title, status_id, created_by, updated_by) VALUES (:i, :p, :c, :t, "
                 "(SELECT s.id FROM backlot.status s JOIN backlot.status_list l ON l.id = s.status_list_id WHERE l.code = 'rundown_default' AND s.ordinal = 1), 'x', 'x')"),
            {"i": rid, "p": production_id, "c": code, "t": title},
        )  # fmt: skip
    return rid
