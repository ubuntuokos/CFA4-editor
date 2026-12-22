"""BacklotHub step 5 (G2-05), TM-1: the Task Management tables, the database-enforced rules and the seeded base flow."""

from __future__ import annotations

import threading
import uuid
from datetime import date
from typing import Any

import pytest

pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")

from sqlalchemy import Engine, text  # noqa: E402
from sqlalchemy.exc import DBAPIError  # noqa: E402

from cfa4_backlothub import migrate  # noqa: E402
from cfa4_backlothub.db import schema as t  # noqa: E402
from cfa4_backlothub.db.engine import make_engine  # noqa: E402
from cfa4_backlothub.structure import entities as ent  # noqa: E402
from cfa4_backlothub.workflow import definition as wd  # noqa: E402
from backlot_helpers import ME, make_production, sql_task  # noqa: E402


def _sqlstate(engine: Engine, sql: str, **bind: Any) -> DBAPIError:
    with pytest.raises(DBAPIError) as err, engine.begin() as conn:
        conn.execute(text(sql), bind)
    return err.value


def _dep(engine: Engine, pred: uuid.UUID, succ: uuid.UUID, kind: str = "finish_to_start") -> None:
    with engine.begin() as conn:
        conn.execute(
            text("INSERT INTO backlot.task_dependency (predecessor_id, successor_id, kind, created_by) VALUES (:p, :s, :k, 'x')"),
            {"p": pred, "s": succ, "k": kind},
        )


def _state(err: DBAPIError) -> str | None:
    return getattr(err.orig, "sqlstate", None)


def test_the_tables_match_the_sqlalchemy_definitions(engine: Engine) -> None:
    names = {"person", "task_type", "task_recurrence", "task", "task_assignment", "task_dependency", "comment"}
    with engine.connect() as conn:
        for table in (t.metadata.tables[f"backlot.{n}"] for n in names):
            cols = {r[0] for r in conn.execute(text("SELECT column_name FROM information_schema.columns WHERE table_schema = 'backlot' AND table_name = :t"), {"t": table.name})}
            assert cols - {"search_vector"} == {c.name for c in table.columns}, table.name  # the generated search column (0008) is the search module's, not a mapped column


def test_migration_up_down_up(info: str) -> None:
    eng = make_engine(info.replace("user=postgres", "user=cfa4_test_app"))
    try:
        migrate.upgrade(eng)
        migrate.downgrade(eng, "0005")
        with eng.connect() as conn:
            assert conn.execute(text("SELECT to_regclass('backlot.task')")).scalar_one() is None
            assert conn.execute(text("SELECT count(*) FROM backlot.status_list WHERE code = 'task_default'")).scalar_one() == 0
            assert conn.execute(text("SELECT count(*) FROM backlot.workflow_definition WHERE target_kind = 'task'")).scalar_one() == 0
        migrate.upgrade(eng)
        with eng.connect() as conn:
            assert conn.execute(text("SELECT count(*) FROM backlot.task_type")).scalar_one() == 6
    finally:
        eng.dispose()


def test_the_seeded_task_flow_parses_and_matches_its_status_list(engine: Engine) -> None:
    with engine.connect() as conn:
        raw, digest = conn.execute(text("SELECT definition, digest FROM backlot.workflow_definition WHERE code = 'task_default'")).one()
        codes = [r[0] for r in conn.execute(text("SELECT s.code FROM backlot.status s JOIN backlot.status_list l ON l.id = s.status_list_id WHERE l.code = 'task_default' ORDER BY s.ordinal"))]
    defn = wd.parse(raw)
    assert bytes(digest) == wd.digest(raw)
    assert list(defn.states) == codes == ["waiting", "ready", "wip", "pending_review", "retake", "done", "omitted"]
    assert {tr.command for tr in defn.transitions} == {f"backlot.task.{c}" for c in ("make_ready", "start", "submit", "approve", "request_changes", "omit")}


def test_a_task_needs_its_element_and_parent_in_the_same_production(engine: Engine) -> None:
    a, b = make_production(engine, "AAA-1"), make_production(engine, "BBB-1")
    seq_b = uuid.UUID(ent.create_entity(engine, b, {"type": "sequence", "code": "SQ010", "name": "S"}, ME)["id"])
    task_a = sql_task(engine, a)
    with pytest.raises(DBAPIError) as err:
        sql_task(engine, a, entity=seq_b)
    assert _state(err.value) == "BL201"
    with pytest.raises(DBAPIError) as err:
        sql_task(engine, b, parent=task_a)
    assert _state(err.value) == "BL201"


def test_a_task_type_that_applies_to_an_element_type_needs_that_element(engine: Engine) -> None:
    pid = make_production(engine)
    seq = uuid.UUID(ent.create_entity(engine, pid, {"type": "sequence", "code": "SQ010", "name": "S"}, ME)["id"])
    scene = uuid.UUID(ent.create_entity(engine, pid, {"type": "scene", "code": "SC010", "name": "S", "parent_id": seq}, ME)["id"])
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.task_type SET applies_to_entity_type_id = (SELECT id FROM backlot.entity_type WHERE code = 'scene') WHERE code = 'animation'"))
    assert sql_task(engine, pid, entity=scene, task_type="animation")
    for wrong in (seq, None):
        with pytest.raises(DBAPIError) as err:
            sql_task(engine, pid, entity=wrong, task_type="animation")
        assert _state(err.value) == "BL202"


def test_subtasks_go_three_levels_deep_and_never_form_a_loop(engine: Engine) -> None:
    pid = make_production(engine)
    l1 = sql_task(engine, pid, "1")
    l2 = sql_task(engine, pid, "2", parent=l1)
    l3 = sql_task(engine, pid, "3", parent=l2)
    with pytest.raises(DBAPIError) as err:
        sql_task(engine, pid, "4", parent=l3)
    assert _state(err.value) == "BL203"
    err2 = _sqlstate(engine, "UPDATE backlot.task SET parent_task_id = :c WHERE id = :p", c=l3, p=l1)  # an ancestor under its own descendant
    assert _state(err2) == "BL203"
    self_parent = _sqlstate(engine, "UPDATE backlot.task SET parent_task_id = id WHERE id = :p", p=l1)
    assert _state(self_parent) == "BL203"
    other = sql_task(engine, pid, "other")  # moving a task with subtasks under another task must keep the whole subtree within 3
    child_of_other = sql_task(engine, pid, "c", parent=other)
    err3 = _sqlstate(engine, "UPDATE backlot.task SET parent_task_id = :c WHERE id = :p", c=child_of_other, p=l1)  # l1 has 2 levels below it
    assert _state(err3) == "BL203"


def test_dependencies_stay_in_one_production_and_never_close_a_cycle(engine: Engine) -> None:
    pid, other = make_production(engine, "AAA-1"), make_production(engine, "BBB-1")
    a, b, c = (sql_task(engine, pid, n) for n in "abc")
    _dep(engine, a, b)
    _dep(engine, b, c)
    with pytest.raises(DBAPIError) as err:
        _dep(engine, c, a)
    assert _state(err.value) == "BL204"
    with pytest.raises(DBAPIError) as err:
        _dep(engine, a, sql_task(engine, other, "x"))
    assert _state(err.value) == "BL201"
    with pytest.raises(DBAPIError):
        _dep(engine, a, a)  # the CHECK, not the trigger


def test_parallel_dependency_inserts_cannot_close_a_cycle(engine: Engine) -> None:
    """a->b and b->a inserted at the very same time: the production-wide advisory lock lets only one of them in."""
    pid = make_production(engine)
    a, b = sql_task(engine, pid, "a"), sql_task(engine, pid, "b")
    barrier = threading.Barrier(2)
    results: list[str | None] = []

    def work(pred: uuid.UUID, succ: uuid.UUID) -> None:
        barrier.wait()
        try:
            _dep(engine, pred, succ)
            results.append("ok")
        except DBAPIError as exc:
            results.append(_state(exc))

    threads = [threading.Thread(target=work, args=(a, b)), threading.Thread(target=work, args=(b, a))]
    for th in threads:
        th.start()
    for th in threads:
        th.join()
    assert sorted(str(r) for r in results) == ["BL204", "ok"]


def test_a_due_date_before_the_start_date_is_refused(engine: Engine) -> None:
    pid = make_production(engine)
    with pytest.raises(DBAPIError) as err:
        sql_task(engine, pid, start_date=date(2026, 12, 10), due_date=date(2026, 12, 1))
    assert "task_dates_check" in str(err.value)
    assert sql_task(engine, pid, start_date=date(2026, 12, 1), due_date=date(2026, 12, 1))
