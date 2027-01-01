"""BacklotHub step 4 (G2-04), WF-5: the seeded base flows, the generated transition commands and ``commands.changed``."""

from __future__ import annotations

import copy
import uuid
from typing import Any

import pytest

pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")

from sqlalchemy import Engine, text  # noqa: E402

from cfa4_audit import verify  # noqa: E402
from cfa4_backlothub import commands  # noqa: E402
from cfa4_backlothub.production import service as svc  # noqa: E402
from cfa4_backlothub.structure import entities as ent  # noqa: E402
from cfa4_backlothub.workflow import generated  # noqa: E402
from backlot_helpers import ME, OTHER  # noqa: E402
from backlot_helpers import params as _params  # noqa: E402
from test_backlothub_workflow_runner import PRODUCTION_FLOW  # noqa: E402


def _run(engine: Engine, command: str, params: dict[str, Any], actor: Any = ME) -> dict[str, Any]:
    return commands.run_command(engine, command, params, actor)


def _prod(engine: Engine) -> uuid.UUID:
    return uuid.UUID(svc.create_production(engine, _params(), ME)["id"])


def _shot(engine: Engine, pid: uuid.UUID) -> uuid.UUID:
    seq = ent.create_entity(engine, pid, {"type": "sequence", "code": "SQ010", "name": "Seq"}, ME)
    scene = ent.create_entity(engine, pid, {"type": "scene", "code": "SC010", "name": "Scene", "parent_id": uuid.UUID(seq["id"])}, ME)
    shot = ent.create_entity(engine, pid, {"type": "shot", "code": "SH0010", "name": "Shot", "parent_id": uuid.UUID(scene["id"]), "frame_in": 0, "frame_out": 47}, ME)
    return uuid.UUID(shot["id"])


def _state(engine: Engine, table: str, i: uuid.UUID) -> str:
    with engine.connect() as conn:
        return str(conn.execute(text(f"SELECT s.code FROM backlot.{table} x JOIN backlot.status s ON s.id = x.status_id WHERE x.id = :i"), {"i": i}).scalar_one())  # noqa: S608


def test_the_seeded_flows_are_valid_and_cover_every_status_and_structural_type(engine: Engine) -> None:
    from cfa4_backlothub.workflow import definition as wd

    with engine.connect() as conn:
        rows = conn.execute(text("SELECT code, definition, digest FROM backlot.workflow_definition WHERE state = 'active'")).all()
        statuses = {r[0] for r in conn.execute(text("SELECT code FROM backlot.status"))}
    assert len(rows) == 11  # the production, the seven structural types, the task (migration 0006), the story (0009) and the timesheet (0011)
    for code, raw, digest in rows:
        d = wd.parse(raw)
        assert set(d.states) <= statuses, code
        assert bytes(digest) == wd.digest(raw)  # the migration's own digest equals the engine's
    prod = wd.parse(next(r[1] for r in rows if r[0] == "production_default"))
    assert set(prod.states) == {"development", "pre_production", "production", "post_production", "delivered", "closed", "on_hold", "cancelled"}


def test_new_elements_start_in_the_first_status(engine: Engine) -> None:
    shot = _shot(engine, _prod(engine))
    assert _state(engine, "production_entity", shot) == "waiting"


def test_a_shot_goes_through_its_flow_by_generated_commands(engine: Engine) -> None:
    pid = _prod(engine)
    shot = _shot(engine, pid)
    ids = {c["id"] for c in commands.list_commands(engine) if c.get("generated")}
    assert {"backlot.shot.start", "backlot.shot.approve", "backlot.production.start_pre_production", "backlot.sequence.omit"} <= ids
    assert "backlot.shot.start" not in {c["id"] for c in commands.list_commands()}  # the static list does not carry them

    def go(action: str, **more: Any) -> dict[str, Any]:
        return _run(engine, f"backlot.shot.{action}", {"id": str(shot), **more})

    assert go("approve")["code"] == "WF_TRANSITION_NOT_ALLOWED"
    assert go("start")["ok"] and go("submit")["ok"]
    assert go("request_changes")["code"] == "WF_COMMENT_REQUIRED"
    assert go("request_changes", comment="grade is too warm")["ok"]
    assert _state(engine, "production_entity", shot) == "retake"
    assert go("start")["ok"] and go("submit")["ok"] and go("approve")["ok"]
    assert _state(engine, "production_entity", shot) == "approved"
    assert go("omit")["code"] == "WF_TRANSITION_NOT_ALLOWED"  # approved is terminal
    assert _run(engine, "backlot.shot.start", {"id": str(shot), "bogus": 1})["code"] == "INPUT_INVALID"
    assert _run(engine, "backlot.shot.start", {})["code"] == "INPUT_INVALID"
    assert _run(engine, "backlot.nothing.here", {"id": str(shot)})["code"] == "BACKLOT_UNKNOWN_COMMAND"
    with engine.connect() as conn:
        assert verify(conn.connection.driver_connection).ok  # type: ignore[arg-type]


def test_a_sequence_cannot_be_omitted_while_a_scene_is_active(engine: Engine) -> None:
    pid = _prod(engine)
    shot = _shot(engine, pid)
    with engine.connect() as conn:
        seq, scene = (uuid.UUID(str(x)) for x in conn.execute(text(
            "SELECT e.id FROM backlot.production_entity e JOIN backlot.entity_type t ON t.id = e.entity_type_id "
            "WHERE t.code IN ('sequence','scene') ORDER BY t.code DESC")).scalars())  # fmt: skip
    assert _run(engine, "backlot.scene.start", {"id": str(scene)})["ok"]  # the scene is active now
    assert _run(engine, "backlot.sequence.omit", {"id": str(seq)})["code"] == "WF_GUARD_FAILED"
    assert _state(engine, "production_entity", seq) == "waiting" and shot


def test_the_production_flow_replaces_free_status_changes(engine: Engine) -> None:
    pid = _prod(engine)
    assert _run(engine, "backlot.production.start_production", {"id": str(pid)})["code"] == "WF_TRANSITION_NOT_ALLOWED"  # skips a step
    assert _run(engine, "backlot.production.start_pre_production", {"id": str(pid)})["ok"]
    assert _run(engine, "backlot.production.hold", {"id": str(pid)})["code"] == "WF_COMMENT_REQUIRED"
    assert _run(engine, "backlot.production.hold", {"id": str(pid), "comment": "waiting for funds"})["ok"]
    assert _run(engine, "backlot.production.resume_pre_production", {"id": str(pid)})["ok"]
    assert _state(engine, "production", pid) == "pre_production"
    assert _run(engine, "backlot.production.cancel", {"id": str(pid), "comment": "stopped"})["ok"]
    assert _run(engine, "backlot.production.hold", {"id": str(pid), "comment": "x"})["code"] == "WF_TRANSITION_NOT_ALLOWED"  # terminal
    # a member without the role is refused
    other = uuid.UUID(svc.create_production(engine, _params(code="FILM-2"), ME)["id"])
    assert _run(engine, "backlot.production.start_pre_production", {"id": str(other)}, OTHER)["code"] == "PERMISSION_DENIED"


def test_human_only_transitions_are_refused_on_the_command_path(engine: Engine) -> None:
    flow = copy.deepcopy(PRODUCTION_FLOW)  # its ``close`` is human_only
    d = commands.run_command(engine, "backlot.wf.definition.create", {"code": "pd_human", "definition": flow}, ME)["result"]
    commands.run_command(engine, "backlot.wf.definition.activate", {"id": d["id"]}, ME)
    listed = {c["id"]: c for c in commands.list_commands(engine) if c.get("generated")}
    assert listed["backlot.production.close"]["human_only"] is True
    pid = _prod(engine)
    svc.update_production(engine, pid, 1, {"description": "d"}, ME)
    for step, extra in (("start_pre", {}), ("start_shoot", {}), ("touch", {}), ("deliver", {"comment": "done"})):
        assert _run(engine, f"backlot.production.{step}", {"id": str(pid), **extra})["ok"], step
    out = _run(engine, "backlot.production.close", {"id": str(pid)})
    assert (out["ok"], out["code"]) == (False, "HUMAN_ONLY_REFUSED")  # R5.12: not from the command layer
    assert _state(engine, "production", pid) == "delivered"


def test_commands_changed_listeners_hear_an_activation_and_a_retirement(engine: Engine) -> None:
    calls: list[int] = []
    generated.on_commands_changed(lambda: calls.append(1))
    generated.on_commands_changed(lambda: print(1 / 0))  # a broken listener never breaks the activation
    d = _run(engine, "backlot.wf.definition.create", {"code": "pd_notify", "definition": PRODUCTION_FLOW})["result"]
    assert _run(engine, "backlot.wf.definition.activate", {"id": d["id"]})["ok"]
    assert _run(engine, "backlot.wf.definition.retire", {"id": d["id"]})["ok"]
    assert len(calls) >= 2
    generated._LISTENERS.clear()


# ---------------------------------------------------------------- migration 0005 on existing data (G2-04 section 9)


def test_the_migration_binds_existing_productions_and_elements(info: str) -> None:
    from cfa4_backlothub import migrate
    from cfa4_backlothub.db.engine import make_engine

    eng = make_engine(info.replace("user=postgres", "user=cfa4_test_app"))
    try:
        migrate.upgrade(eng, "0004")
        pid = _prod(eng)
        shot = _shot(eng, pid)
        assert _count_instances(eng) == 0
        migrate.upgrade(eng)
        assert _count_instances(eng) == 4  # the production, a sequence, a scene and a shot
        assert _state(eng, "production_entity", shot) == "waiting"  # elements that had no status got the first one
        with eng.connect() as conn:
            entered = conn.execute(text("SELECT state_entered_at FROM backlot.workflow_instance WHERE subject_id = :p"), {"p": pid}).scalar_one()
            created = conn.execute(text("SELECT max(occurred_at) FROM cfa4_audit.event WHERE subject_id = :p"), {"p": pid}).scalar_one()
            periods = conn.execute(text("SELECT count(*) FROM backlot.workflow_state_period WHERE left_at IS NULL")).scalar_one()
        assert entered == created and periods == 4  # from the audit event of the creation, not "now"
        assert _run(eng, "backlot.production.start_pre_production", {"id": str(pid)})["ok"]  # works without a lazy bind
        migrate.downgrade(eng, "0004")  # the revert removes the seeded flows and the status list again
        assert migrate.current(eng) == "0004"
    finally:
        eng.dispose()


def test_the_migration_stops_and_lists_a_status_the_base_flow_does_not_know(info: str) -> None:
    from cfa4_backlothub import migrate
    from cfa4_backlothub.db.engine import make_engine
    from cfa4_backlothub.production import config as cfg

    eng = make_engine(info.replace("user=postgres", "user=cfa4_test_app"))
    try:
        migrate.upgrade(eng, "0004")
        cfg.create_status_list(eng, "doc_flow", ME)
        cfg.add_status(eng, "doc_flow", {"code": "research", "label": "Research", "category": "planned"}, ME)
        cfg.create_type(eng, {"code": "documentary", "label": "Documentary", "status_list": "doc_flow"}, ME)
        svc.create_production(eng, _params(code="DOC-1", type="documentary"), ME)
        with pytest.raises(Exception, match=r"WF_MIGRATION_UNMAPPED_STATE.*DOC-1 \(research\)"):
            migrate.upgrade(eng)
        assert migrate.current(eng) == "0004"  # nothing was changed (one transaction)
        with eng.connect() as conn:
            assert conn.execute(text("SELECT to_regclass('backlot.workflow_definition')")).scalar_one() is not None
            assert conn.execute(text("SELECT count(*) FROM backlot.workflow_definition")).scalar_one() == 0
    finally:
        eng.dispose()


def _count_instances(engine: Engine) -> int:
    with engine.connect() as conn:
        return int(conn.execute(text("SELECT count(*) FROM backlot.workflow_instance")).scalar_one())
