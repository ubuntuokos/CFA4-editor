"""BacklotHub step 4 (G2-04), WF-1: the Workflow Engine tables, the immutability guard and the overdue view."""

from __future__ import annotations

import uuid
from typing import Any

import pytest

pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")

from sqlalchemy import Engine, inspect, text  # noqa: E402
from sqlalchemy.exc import DBAPIError  # noqa: E402

from cfa4_backlothub import migrate  # noqa: E402
from cfa4_backlothub.db import schema as t  # noqa: E402
from cfa4_backlothub.production import service as svc  # noqa: E402
from backlot_helpers import ME  # noqa: E402
from backlot_helpers import params as _params  # noqa: E402

_DEF: dict[str, Any] = {
    "schema": "cfa4.backlot.workflow/1",
    "target": {"kind": "production"},
    "states": ["a", "b"],
    "initial": "a",
    "terminal": ["b"],
    "transitions": [],
}


def _insert_def(engine: Engine, *, state: str = "draft", code: str = "wf_a", version: int = 1, production_id: uuid.UUID | None = None,
                definition: dict[str, Any] | None = None, kind: str = "production") -> uuid.UUID:
    did = uuid.uuid4()
    active = state != "draft"
    with engine.begin() as conn:
        if state == "active":  # migration 0005 seeded an active shared definition for the production target: step aside
            conn.execute(
                text("UPDATE backlot.workflow_definition SET state = 'retired' WHERE state = 'active' AND target_kind = :k "
                     "AND target_type_id IS NULL AND production_id IS NOT DISTINCT FROM :p"), {"k": kind, "p": production_id})  # fmt: skip
        conn.execute(
            text(
                "INSERT INTO backlot.workflow_definition (id, code, version, production_id, target_kind, state, definition, digest, "
                "activated_at, created_by, updated_by) VALUES (:id, :c, :v, :p, :k, :s, CAST(:d AS jsonb), "
                "CASE WHEN :act THEN decode(repeat('ab', 32), 'hex') END, CASE WHEN :act THEN now() END, 'x', 'x')"
            ),
            {"id": did, "c": code, "v": version, "p": production_id, "k": kind, "s": state,
             "d": __import__("json").dumps(definition or _DEF), "act": active},
        )  # fmt: skip
    return did


def _sqlstate(engine: Engine, sql: str, **bind: Any) -> DBAPIError:
    with pytest.raises(DBAPIError) as err, engine.begin() as conn:
        conn.execute(text(sql), bind)
    return err.value


def test_migration_up_down_up(info: str) -> None:
    from cfa4_backlothub.db.engine import make_engine

    eng = make_engine(info.replace("user=postgres", "user=cfa4_test_app"))
    try:
        migrate.upgrade(eng)
        assert migrate.current(eng) == migrate.head() == "0011"
        migrate.downgrade(eng, "0003")
        with eng.connect() as conn:
            assert conn.execute(text("SELECT to_regclass('backlot.workflow_definition')")).scalar_one() is None
            assert conn.execute(text("SELECT to_regclass('backlot.workflow_overdue')")).scalar_one() is None
        migrate.upgrade(eng)
        assert migrate.current(eng) == "0011"
        with eng.connect() as conn:  # the seeded base flows: the production, the seven structural element types, the task, the story and the timesheet
            rows = conn.execute(text("SELECT code, state FROM backlot.workflow_definition ORDER BY code")).all()
        assert [r[0] for r in rows] == ["episode_default", "production_default", "scene_default", "season_default", "sequence_default",
                                        "shot_default", "spot_default", "story_default", "task_default", "timesheet_default", "unit_default"]  # fmt: skip
        assert {r[1] for r in rows} == {"active"}
    finally:
        eng.dispose()


def test_tables_match_the_database(engine: Engine) -> None:
    insp = inspect(engine)
    for name in ("workflow_definition", "workflow_instance", "workflow_state_period"):
        db_cols = {c["name"] for c in insp.get_columns(name, schema="backlot")}
        assert db_cols == {c.name for c in getattr(t, name).columns}, name


def test_one_active_definition_per_target_and_override(engine: Engine) -> None:
    pid = uuid.UUID(svc.create_production(engine, _params(), ME)["id"])
    _insert_def(engine, state="active", code="wf_a", version=1)
    # a second active shared definition for the same target is refused
    err = _sqlstate(engine, "INSERT INTO backlot.workflow_definition (id, code, version, target_kind, state, definition, digest, "
                    "activated_at, created_by, updated_by) VALUES (gen_random_uuid(), 'wf_b', 1, 'production', 'active', '{}', "
                    "decode(repeat('ab', 32), 'hex'), now(), 'x', 'x')")  # fmt: skip
    assert err.orig.sqlstate == "23505"  # type: ignore[union-attr]
    # a production-specific override and a draft next to it are fine
    _insert_def(engine, state="active", code="wf_c", version=1, production_id=pid)
    _insert_def(engine, state="draft", code="wf_a", version=2)


def test_entity_target_needs_a_type_and_active_needs_a_digest(engine: Engine) -> None:
    base = ("INSERT INTO backlot.workflow_definition (id, code, version, target_kind, state, definition, created_by, updated_by) "
            "VALUES (gen_random_uuid(), 'wf_x', 1, '{k}', '{s}', '{{}}', 'x', 'x')")  # fmt: skip
    assert _sqlstate(engine, base.format(k="entity", s="draft")).orig.sqlstate == "23514"  # type: ignore[union-attr]
    assert _sqlstate(engine, base.format(k="production", s="active")).orig.sqlstate == "23514"  # type: ignore[union-attr]
    assert _sqlstate(engine, base.format(k="nonsense", s="draft")).orig.sqlstate == "23514"  # type: ignore[union-attr]


def test_activated_definition_is_immutable(engine: Engine) -> None:
    draft = _insert_def(engine, code="wf_d")
    with engine.begin() as conn:  # a draft may change
        conn.execute(text("UPDATE backlot.workflow_definition SET definition = '{\"x\": 1}' WHERE id = :i"), {"i": draft})
    active = _insert_def(engine, state="active", code="wf_e")
    err = _sqlstate(engine, "UPDATE backlot.workflow_definition SET definition = '{\"x\": 2}' WHERE id = :i", i=active)
    assert "WF_DEFINITION_IMMUTABLE" in str(err.orig)
    assert "WF_DEFINITION_IMMUTABLE" in str(_sqlstate(engine, "DELETE FROM backlot.workflow_definition WHERE id = :i", i=active).orig)
    # active -> retired is allowed, retired -> active is not
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.workflow_definition SET state = 'retired' WHERE id = :i"), {"i": active})
    assert "WF_DEFINITION_IMMUTABLE" in str(_sqlstate(engine, "UPDATE backlot.workflow_definition SET state = 'active' WHERE id = :i", i=active).orig)
    assert "WF_DEFINITION_IMMUTABLE" in str(_sqlstate(engine, "UPDATE backlot.workflow_definition SET state = 'draft' WHERE id = :i", i=active).orig)


def test_overdue_view_is_computed_at_query_time(engine: Engine) -> None:
    pid = uuid.UUID(svc.create_production(engine, _params(), ME)["id"])
    with engine.connect() as conn:
        code = conn.execute(text("SELECT s.code FROM backlot.production p JOIN backlot.status s ON s.id = p.status_id WHERE p.id = :p"), {"p": pid}).scalar_one()
    definition = {**_DEF, "deadlines": [{"state": code, "max_days": 3}]}
    did = _insert_def(engine, state="active", code="wf_f", definition=definition)
    with engine.begin() as conn:
        conn.execute(
            text("INSERT INTO backlot.workflow_instance (subject_kind, subject_id, production_id, definition_id, state_entered_at) "
                 "VALUES ('production', :p, :p, :d, now() - interval '2 days')"), {"p": pid, "d": did})  # fmt: skip
    with engine.connect() as conn:
        assert conn.execute(text("SELECT count(*) FROM backlot.workflow_overdue")).scalar_one() == 0
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.workflow_instance SET state_entered_at = now() - interval '4 days'"))
    with engine.connect() as conn:
        row = conn.execute(text("SELECT subject_id, state, max_days FROM backlot.workflow_overdue")).one()
    assert (row[0], row[1], row[2]) == (pid, code, 3)


def test_open_state_period_is_unique(engine: Engine) -> None:
    sid = uuid.uuid4()
    ins = "INSERT INTO backlot.workflow_state_period (subject_kind, subject_id, status_code, entered_at) VALUES ('entity', :s, 'wip', now() + (:n || ' seconds')::interval)"
    with engine.begin() as conn:
        conn.execute(text(ins), {"s": sid, "n": "0"})
    assert _sqlstate(engine, ins, s=sid, n="1").orig.sqlstate == "23505"  # type: ignore[union-attr]
