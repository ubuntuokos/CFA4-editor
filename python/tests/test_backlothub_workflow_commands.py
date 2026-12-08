"""BacklotHub step 4 (G2-04), WF-4: definition management, activation, versioning, ``available``, ``overdue``, migration."""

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
from cfa4_backlothub.workflow import runner  # noqa: E402
from backlot_helpers import ME, OTHER  # noqa: E402
from backlot_helpers import backlot_events as _events  # noqa: E402
from backlot_helpers import params as _params  # noqa: E402
from test_backlothub_workflow_runner import PRODUCTION_FLOW  # noqa: E402


def _run(engine: Engine, command: str, params: dict[str, Any] | None = None, actor: Any = ME) -> dict[str, Any]:
    return commands.run_command(engine, command, params or {}, actor)


def _ok(engine: Engine, command: str, params: dict[str, Any] | None = None, actor: Any = ME) -> Any:
    out = _run(engine, command, params, actor)
    assert out["ok"], out
    return out["result"]


def _prod(engine: Engine, code: str = "FILM-1") -> uuid.UUID:
    return uuid.UUID(svc.create_production(engine, _params(code=code), ME)["id"])


def _activate(engine: Engine, flow: dict[str, Any], code: str = "pd_test") -> dict[str, Any]:
    d = _ok(engine, "backlot.wf.definition.create", {"code": code, "definition": flow})
    return _ok(engine, "backlot.wf.definition.activate", {"id": d["id"]})  # type: ignore[no-any-return]


def test_the_commands_are_in_the_registry() -> None:
    ids = {c["id"] for c in commands.list_commands()}
    for name in ("create", "update", "validate", "activate", "retire", "diagram", "list"):
        assert f"backlot.wf.definition.{name}" in ids
    assert {"backlot.wf.available", "backlot.wf.overdue", "backlot.wf.instance.migrate"} <= ids


def test_create_validate_activate_and_the_digest(engine: Engine) -> None:
    d = _ok(engine, "backlot.wf.definition.create", {"code": "pd_test", "definition": PRODUCTION_FLOW})
    assert (d["state"], d["version"], d["digest"]) == ("draft", 1, None)
    assert _ok(engine, "backlot.wf.definition.validate", {"id": d["id"]})["valid"]
    act = _ok(engine, "backlot.wf.definition.activate", {"id": d["id"]})
    assert act["state"] == "active" and len(act["digest"]) == 64
    assert "digraph workflow" in _ok(engine, "backlot.wf.definition.diagram", {"id": d["id"]})["dot"]
    # an active definition is immutable
    out = _run(engine, "backlot.wf.definition.update", {"id": d["id"], "row_version": act["row_version"], "definition": PRODUCTION_FLOW})
    assert (out["ok"], out["code"]) == (False, "WF_DEFINITION_IMMUTABLE")
    assert _run(engine, "backlot.wf.definition.activate", {"id": d["id"]})["code"] == "WF_DEFINITION_IMMUTABLE"
    actions = [e["action"] for e in _events(engine) if e["action"].startswith("workflow.definition")]
    assert actions == ["workflow.definition.created", "workflow.definition.retired", "workflow.definition.activated"]  # the seeded flow steps aside


def test_bad_definitions_are_refused_with_the_stable_code(engine: Engine) -> None:
    bad = copy.deepcopy(PRODUCTION_FLOW)
    bad["initial"] = "ghost"
    assert _run(engine, "backlot.wf.definition.create", {"code": "x_y", "definition": bad})["code"] == "WF_DEFINITION_INVALID"
    unknown_state = copy.deepcopy(PRODUCTION_FLOW)
    unknown_state["states"].append("not_a_status")
    unknown_state["transitions"].append({"code": "go", "command": "backlot.production.go", "from": ["development"], "to": "not_a_status"})
    d = _ok(engine, "backlot.wf.definition.create", {"code": "x_y", "definition": unknown_state})
    assert _run(engine, "backlot.wf.definition.validate", {"id": d["id"]})["code"] == "WF_DEFINITION_INVALID"
    assert _run(engine, "backlot.wf.definition.activate", {"id": d["id"]})["code"] == "WF_DEFINITION_INVALID"
    assert _run(engine, "backlot.wf.definition.create", {"code": "Bad Code", "definition": PRODUCTION_FLOW})["code"] == "INPUT_INVALID"
    assert _run(engine, "backlot.wf.definition.validate", {"id": str(uuid.uuid4())})["code"] == "WF_DEFINITION_NOT_FOUND"


def test_draft_update_and_stale_version(engine: Engine) -> None:
    d = _ok(engine, "backlot.wf.definition.create", {"code": "pd_test", "definition": PRODUCTION_FLOW})
    changed = copy.deepcopy(PRODUCTION_FLOW)
    changed["deadlines"] = [{"state": "pre_production", "max_days": 10}]
    up = _ok(engine, "backlot.wf.definition.update", {"id": d["id"], "row_version": 1, "definition": changed})
    assert up["row_version"] == 2 and up["definition"]["deadlines"][0]["max_days"] == 10
    assert _run(engine, "backlot.wf.definition.update", {"id": d["id"], "row_version": 1, "definition": changed})["code"] == "CONFLICT_STALE_VERSION"


def test_a_new_version_retires_the_old_and_running_subjects_keep_their_version(engine: Engine) -> None:
    v1 = _activate(engine, PRODUCTION_FLOW)
    pid = _prod(engine)
    runner.transition(engine, "production", pid, "hold", actor=ME)  # binds the production to v1
    v2_flow = copy.deepcopy(PRODUCTION_FLOW)
    v2_flow["transitions"].append({"code": "reopen", "command": "backlot.production.reopen", "from": ["on_hold"], "to": "development"})
    v2 = _activate(engine, v2_flow)
    assert v2["version"] == 2
    assert {d["version"]: d["state"] for d in _ok(engine, "backlot.wf.definition.list", {"code": "pd_test"})} == {1: "retired", 2: "active"}
    # the production that started under v1 does not see v2's new transition; a new one does
    assert "reopen" not in {t["transition"] for t in _ok(engine, "backlot.wf.available", {"subject_kind": "production", "subject_id": str(pid)})["transitions"]}
    other = _prod(engine, "FILM-2")
    assert "reopen" not in {t["transition"] for t in _ok(engine, "backlot.wf.available", {"subject_kind": "production", "subject_id": str(other)})["transitions"] if t["enabled"]}  # not on hold
    runner.transition(engine, "production", other, "hold", actor=ME)
    assert "reopen" in {t["transition"] for t in _ok(engine, "backlot.wf.available", {"subject_kind": "production", "subject_id": str(other)})["transitions"] if t["enabled"]}

    # migration: the old subject moves to v2 explicitly, audited
    out = _ok(engine, "backlot.wf.instance.migrate", {"from_definition_id": v1["id"], "to_definition_id": v2["id"]})
    assert out["migrated"] == 1
    assert "reopen" in {t["transition"] for t in _ok(engine, "backlot.wf.available", {"subject_kind": "production", "subject_id": str(pid)})["transitions"] if t["enabled"]}
    assert [e for e in _events(engine) if e["action"] == "workflow.instance.migrated"]
    with engine.connect() as conn:
        assert verify(conn.connection.driver_connection).ok  # type: ignore[arg-type]


def test_migration_needs_an_explicit_map_for_a_state_that_is_gone(engine: Engine) -> None:
    v1 = _activate(engine, PRODUCTION_FLOW)
    pid = _prod(engine)
    runner.transition(engine, "production", pid, "hold", actor=ME)
    smaller = copy.deepcopy(PRODUCTION_FLOW)
    smaller["states"].remove("on_hold")
    smaller["transitions"] = [x for x in smaller["transitions"] if x["code"] not in ("hold", "resume")]
    v2 = _activate(engine, smaller)
    out = _run(engine, "backlot.wf.instance.migrate", {"from_definition_id": v1["id"], "to_definition_id": v2["id"]})
    assert (out["ok"], out["code"], out["detail"]) == (False, "WF_MIGRATION_UNMAPPED_STATE", "on_hold")
    with engine.connect() as conn:  # nothing was changed
        assert conn.execute(text("SELECT definition_id FROM backlot.workflow_instance WHERE subject_id=:p"), {"p": pid}).scalar_one() == uuid.UUID(v1["id"])
    out = _ok(engine, "backlot.wf.instance.migrate", {"from_definition_id": v1["id"], "to_definition_id": v2["id"], "state_map": {"on_hold": "production"}})
    assert out["migrated"] == 1
    with engine.connect() as conn:
        status = conn.execute(text("SELECT s.code FROM backlot.production p JOIN backlot.status s ON s.id=p.status_id WHERE p.id=:p"), {"p": pid}).scalar_one()
        open_periods = conn.execute(text("SELECT status_code FROM backlot.workflow_state_period WHERE subject_id=:p AND left_at IS NULL"), {"p": pid}).scalars().all()
    assert status == "production" and open_periods == ["production"]
    # a map that points at a state the new definition does not have is refused
    assert _run(engine, "backlot.wf.instance.migrate", {"from_definition_id": v1["id"], "to_definition_id": v2["id"], "state_map": {"x": "ghost"}})["code"] == "WF_DEFINITION_INVALID"


def test_available_names_the_reason_and_overdue_is_computed_now(engine: Engine) -> None:
    _activate(engine, PRODUCTION_FLOW)
    pid = _prod(engine)
    res = _ok(engine, "backlot.wf.available", {"subject_kind": "production", "subject_id": str(pid)})
    by = {t["transition"]: t for t in res["transitions"]}
    assert res["state"] == "development"
    assert by["hold"]["enabled"] and by["start_pre"]["reason"] == "WF_GUARD_FAILED:field_set"
    assert by["start_shoot"]["reason"] == "WF_TRANSITION_NOT_ALLOWED" and by["close"]["reason"] == "WF_TRANSITION_NOT_ALLOWED"
    svc.update_production(engine, pid, 1, {"description": "d"}, ME)
    runner.transition(engine, "production", pid, "start_pre", actor=ME)
    assert _ok(engine, "backlot.wf.overdue", {"production_id": str(pid)}) == []
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.workflow_instance SET state_entered_at = now() - interval '31 days' WHERE subject_id=:p"), {"p": pid})
    (row,) = _ok(engine, "backlot.wf.overdue", {"production_id": str(pid)})
    assert (row["state"], row["max_days"], row["subject_id"]) == ("pre_production", 30, str(pid))
    # a non-member cannot ask about someone else's production
    assert _run(engine, "backlot.wf.overdue", {"production_id": str(pid)}, OTHER)["code"] == "PERMISSION_DENIED"


def test_a_production_override_needs_the_owner_or_producer(engine: Engine) -> None:
    pid = _prod(engine)
    out = _run(engine, "backlot.wf.definition.create", {"code": "film_special", "definition": PRODUCTION_FLOW, "production_id": str(pid)}, OTHER)
    assert out["code"] == "PERMISSION_DENIED"
    assert _run(engine, "backlot.wf.definition.create", {"code": "film_special", "definition": PRODUCTION_FLOW, "production_id": str(pid)})["ok"]
