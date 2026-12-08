"""BacklotHub step 4 (G2-04), WF-3: the WorkflowRunner (one transition, one transaction) and the rejected-audit path."""

from __future__ import annotations

import json
import threading
import uuid
from typing import Any

import pytest

pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")

from sqlalchemy import Engine, text  # noqa: E402

from cfa4_audit import verify  # noqa: E402
from cfa4_backlothub.errors import (  # noqa: E402
    ConflictStaleVersion,
    HumanOnlyRefused,
    PermissionDenied,
    WorkflowCommentRequired,
    WorkflowGuardFailed,
    WorkflowNoActiveDefinition,
    WorkflowTransitionNotAllowed,
)
from cfa4_backlothub.production import service as svc  # noqa: E402
from cfa4_backlothub.structure import entities as ent  # noqa: E402
from cfa4_backlothub.workflow import definition as wd  # noqa: E402
from cfa4_backlothub.workflow import runner  # noqa: E402
from backlot_helpers import ME, OTHER  # noqa: E402
from backlot_helpers import backlot_events as _events  # noqa: E402
from backlot_helpers import params as _params  # noqa: E402

PRODUCTION_FLOW: dict[str, Any] = {
    "schema": "cfa4.backlot.workflow/1",
    "target": {"kind": "production"},
    "states": ["development", "pre_production", "production", "post_production", "delivered", "closed", "on_hold", "cancelled"],
    "initial": "development",
    "terminal": ["closed", "cancelled"],
    "transitions": [
        {"code": "start_pre", "command": "backlot.production.start_pre", "from": ["development"], "to": "pre_production",
         "roles": ["owner", "producer"], "guard": {"field_set": {"field": "description"}}},
        {"code": "start_shoot", "command": "backlot.production.start_shoot", "from": ["pre_production"], "to": "production",
         "roles": ["owner", "producer"]},
        {"code": "open_to_all", "command": "backlot.production.touch", "from": ["production"], "to": "post_production"},
        {"code": "deliver", "command": "backlot.production.deliver", "from": ["post_production"], "to": "delivered",
         "roles": ["owner"], "comment_required": True},
        {"code": "close", "command": "backlot.production.close", "from": ["delivered"], "to": "closed", "human_only": True},
        {"code": "hold", "command": "backlot.production.hold", "from": "*", "to": "on_hold"},
        {"code": "resume", "command": "backlot.production.resume", "from": ["on_hold"], "to": "production"},
        {"code": "cancel", "command": "backlot.production.cancel", "from": "*", "to": "cancelled",
         "guard": {"not": {"has_children_in_state": {"category": "active"}}}},
    ],
    "deadlines": [{"state": "pre_production", "max_days": 30}],
}  # fmt: skip


def activate(engine: Engine, raw: dict[str, Any], *, code: str = "pd_test", production_id: uuid.UUID | None = None,
             type_id: uuid.UUID | None = None) -> uuid.UUID:
    defn = wd.parse(raw)
    did = uuid.uuid4()
    with engine.begin() as conn:
        conn.execute(  # step aside the flow migration 0005 seeded for the same target
            text("UPDATE backlot.workflow_definition SET state = 'retired' WHERE state = 'active' AND target_kind = :k "
                 "AND target_type_id IS NOT DISTINCT FROM :t AND production_id IS NOT DISTINCT FROM :p"),
            {"k": defn.target_kind, "t": type_id, "p": production_id},
        )  # fmt: skip
        conn.execute(
            text("INSERT INTO backlot.workflow_definition (id, code, version, production_id, target_kind, target_type_id, state, definition, "
                 "digest, activated_at, created_by, updated_by) VALUES (:id, :c, 1, :p, :k, :t, 'active', CAST(:d AS jsonb), :dg, now(), 'x', 'x')"),
            {"id": did, "c": code, "p": production_id, "k": defn.target_kind, "t": type_id, "d": json.dumps(raw), "dg": wd.digest(raw)},
        )  # fmt: skip
    return did


def _prod(engine: Engine, code: str = "FILM-1", **more: Any) -> uuid.UUID:
    return uuid.UUID(svc.create_production(engine, _params(code=code, **more), ME)["id"])


def _status(engine: Engine, pid: uuid.UUID) -> str:
    with engine.connect() as conn:
        return str(conn.execute(text("SELECT s.code FROM backlot.production p JOIN backlot.status s ON s.id=p.status_id WHERE p.id=:p"), {"p": pid}).scalar_one())


def _add_member(engine: Engine, pid: uuid.UUID, role: str) -> None:
    with engine.begin() as conn:
        conn.execute(
            text("INSERT INTO backlot.production_member (production_id, actor_kind, actor_ref, role, created_by) VALUES (:p, :k, :r, :role, 'x')"),
            {"p": pid, "k": OTHER.kind, "r": OTHER.ref, "role": role},
        )


def _wf_events(engine: Engine) -> list[dict[str, Any]]:
    return [e for e in _events(engine) if e["action"] == "workflow.transition"]


def test_a_transition_writes_status_instance_period_and_audit_together(engine: Engine) -> None:
    activate(engine, PRODUCTION_FLOW)
    pid = _prod(engine)
    svc.update_production(engine, pid, 1, {"description": "ready"}, ME)
    res = runner.transition(engine, "production", pid, "start_pre", actor=ME)
    assert (res["from"], res["to"], _status(engine, pid)) == ("development", "pre_production", "pre_production")
    with engine.connect() as conn:
        assert conn.execute(text("SELECT count(*) FROM backlot.workflow_instance WHERE subject_id=:p"), {"p": pid}).scalar_one() == 1
        periods = conn.execute(text("SELECT status_code, left_at IS NULL FROM backlot.workflow_state_period WHERE subject_id=:p ORDER BY entered_at"), {"p": pid}).all()
    assert [tuple(r) for r in periods] == [("development", False), ("pre_production", True)]
    (ev,) = _wf_events(engine)
    assert ev["outcome"] == "success" and ev["command_id"] == "backlot.production.start_pre"
    assert ev["change"]["status"] == {"old": "development", "new": "pre_production"}
    assert ev["change"]["workflow"] == {"code": "pd_test", "version": 1}


def test_a_refusal_changes_nothing_but_is_audited(engine: Engine) -> None:
    activate(engine, PRODUCTION_FLOW)
    pid = _prod(engine)
    with pytest.raises(WorkflowTransitionNotAllowed):
        runner.transition(engine, "production", pid, "start_shoot", actor=ME)  # not from development
    with pytest.raises(WorkflowTransitionNotAllowed):
        runner.transition(engine, "production", pid, "nonsense", actor=ME)
    with pytest.raises(WorkflowGuardFailed) as err:
        runner.transition(engine, "production", pid, "start_pre", actor=ME)  # no description yet
    assert "field_set" in str(err.value)
    assert _status(engine, pid) == "development"
    events = _wf_events(engine)
    assert [(e["outcome"], e["reason_code"]) for e in events] == [
        ("rejected", "WF_TRANSITION_NOT_ALLOWED"), ("rejected", "WF_TRANSITION_NOT_ALLOWED"), ("rejected", "WF_GUARD_FAILED"),
    ]  # fmt: skip
    with engine.connect() as conn:
        assert verify(conn.connection.driver_connection).ok  # type: ignore[arg-type]
        # the lazily created instance of a refused call is rolled back with the business part
        assert conn.execute(text("SELECT count(*) FROM backlot.workflow_instance")).scalar_one() == 0


def test_comment_role_channel_and_stale_version(engine: Engine) -> None:
    activate(engine, PRODUCTION_FLOW)
    pid = _prod(engine)
    svc.update_production(engine, pid, 1, {"description": "d"}, ME)
    _add_member(engine, pid, "artist")
    with pytest.raises(PermissionDenied):
        runner.transition(engine, "production", pid, "start_pre", actor=OTHER)
    runner.transition(engine, "production", pid, "start_pre", actor=ME)
    runner.transition(engine, "production", pid, "start_shoot", actor=ME)
    runner.transition(engine, "production", pid, "open_to_all", actor=OTHER)  # no roles: any member
    with pytest.raises(WorkflowCommentRequired):
        runner.transition(engine, "production", pid, "deliver", actor=ME)
    with pytest.raises(WorkflowCommentRequired):
        runner.transition(engine, "production", pid, "deliver", comment="   ", actor=ME)
    with pytest.raises(ConflictStaleVersion):
        runner.transition(engine, "production", pid, "deliver", comment="ok", row_version=1, actor=ME)
    runner.transition(engine, "production", pid, "deliver", comment="all delivered", actor=ME)
    with pytest.raises(HumanOnlyRefused):
        runner.transition(engine, "production", pid, "close", actor=ME)  # R5.12: not from the API/CLI/MCP
    assert _status(engine, pid) == "delivered"
    runner.transition(engine, "production", pid, "close", actor=ME, channel="gui")
    assert _status(engine, pid) == "closed"
    with pytest.raises(WorkflowTransitionNotAllowed):
        runner.transition(engine, "production", pid, "hold", actor=ME)  # a terminal state has no way out
    deliver = [e for e in _wf_events(engine) if e["command_id"] == "backlot.production.deliver"]
    assert deliver[-1]["change"]["comment"] == "all delivered"
    reasons = [e["reason_code"] for e in _wf_events(engine) if e["outcome"] == "rejected"]
    assert reasons == ["PERMISSION_DENIED", "WF_COMMENT_REQUIRED", "WF_COMMENT_REQUIRED", "CONFLICT_STALE_VERSION",
                       "HUMAN_ONLY_REFUSED", "WF_TRANSITION_NOT_ALLOWED"]  # fmt: skip


def test_no_active_definition_and_override_precedence(engine: Engine) -> None:
    pid = _prod(engine)
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.workflow_definition SET state = 'retired' WHERE target_kind = 'production' AND state = 'active'"))
    with pytest.raises(WorkflowNoActiveDefinition):
        runner.transition(engine, "production", pid, "hold", actor=ME)
    activate(engine, PRODUCTION_FLOW)
    other = _prod(engine, "FILM-2")
    override = {**PRODUCTION_FLOW, "transitions": [{**x, "command": x["command"] + "2"} for x in PRODUCTION_FLOW["transitions"]]}
    activate(engine, override, code="film_special", production_id=pid)
    runner.transition(engine, "production", pid, "hold", actor=ME)
    runner.transition(engine, "production", other, "hold", actor=ME)
    (a, b) = [e for e in _wf_events(engine) if e["outcome"] == "success"]
    assert a["change"]["workflow"]["code"] == "film_special" and b["change"]["workflow"]["code"] == "pd_test"


def test_two_concurrent_transitions_exactly_one_wins(engine: Engine) -> None:
    activate(engine, PRODUCTION_FLOW)
    pid = _prod(engine)
    runner.transition(engine, "production", pid, "hold", actor=ME)
    results: list[str] = []
    barrier = threading.Barrier(2)

    def go() -> None:
        barrier.wait()
        try:
            runner.transition(engine, "production", pid, "resume", actor=ME)
            results.append("ok")
        except WorkflowTransitionNotAllowed:
            results.append("refused")

    threads = [threading.Thread(target=go) for _ in range(2)]
    for th in threads:
        th.start()
    for th in threads:
        th.join()
    assert sorted(results) == ["ok", "refused"]
    assert _status(engine, pid) == "production"


def test_entity_subject_with_children_guard(engine: Engine) -> None:
    pid = _prod(engine)
    with engine.begin() as conn:  # a status list for sequences and scenes, with one category per state
        sl = uuid.uuid4()
        conn.execute(text("INSERT INTO backlot.status_list (id, code, target, created_by, updated_by) VALUES (:i, 'seq_test', 'entity', 'x', 'x')"), {"i": sl})
        for n, (code, cat) in enumerate([("waiting", "planned"), ("wip", "active"), ("done", "closed")], 1):
            conn.execute(text("INSERT INTO backlot.status (id, status_list_id, code, label_key, ordinal, category, created_by, updated_by) "
                              "VALUES (gen_random_uuid(), :l, :c, :k, :o, :cat, 'x', 'x')"), {"l": sl, "c": code, "k": f"s.{code}", "o": n, "cat": cat})  # fmt: skip
        conn.execute(text("UPDATE backlot.entity_type SET status_list_id = :l WHERE code IN ('sequence','scene')"), {"l": sl})
        type_id = conn.execute(text("SELECT id FROM backlot.entity_type WHERE code='sequence'")).scalar_one()
        waiting = conn.execute(text("SELECT id FROM backlot.status WHERE status_list_id=:l AND code='waiting'"), {"l": sl}).scalar_one()
        wip = conn.execute(text("SELECT id FROM backlot.status WHERE status_list_id=:l AND code='wip'"), {"l": sl}).scalar_one()
    flow = {
        "schema": "cfa4.backlot.workflow/1", "target": {"kind": "entity", "entity_type": "sequence"},
        "states": ["waiting", "wip", "done"], "initial": "waiting", "terminal": ["done"],
        "transitions": [
            {"code": "start", "command": "backlot.sequence.start", "from": ["waiting"], "to": "wip"},
            {"code": "finish", "command": "backlot.sequence.finish", "from": ["wip"], "to": "done",
             "guard": {"not": {"has_children_in_state": {"category": "active"}}}},
        ],
    }  # fmt: skip
    activate(engine, flow, code="sequence_flow", type_id=type_id)
    seq = ent.create_entity(engine, pid, {"type": "sequence", "code": "SQ010", "name": "Seq"}, ME)
    scene = ent.create_entity(engine, pid, {"type": "scene", "code": "SC010", "name": "Scene", "parent_id": uuid.UUID(seq["id"])}, ME)
    with engine.begin() as conn:  # the elements get their initial status (WF-5/6 will do it on create and migration)
        conn.execute(text("UPDATE backlot.production_entity SET status_id=:s WHERE id=:i"), {"s": waiting, "i": seq["id"]})
        conn.execute(text("UPDATE backlot.production_entity SET status_id=:s WHERE id=:i"), {"s": wip, "i": scene["id"]})
    seq_id = uuid.UUID(seq["id"])
    runner.transition(engine, "entity", seq_id, "start", actor=ME)
    with pytest.raises(WorkflowGuardFailed):  # the scene is still active
        runner.transition(engine, "entity", seq_id, "finish", actor=ME)
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.production_entity SET status_id=(SELECT id FROM backlot.status WHERE code='done' AND status_list_id=:l) WHERE id=:i"),
                     {"l": runner_list(engine), "i": scene["id"]})  # fmt: skip
    res = runner.transition(engine, "entity", seq_id, "finish", actor=ME)
    assert res["to"] == "done"


def runner_list(engine: Engine) -> uuid.UUID:
    with engine.connect() as conn:
        return uuid.UUID(str(conn.execute(text("SELECT id FROM backlot.status_list WHERE code='seq_test'")).scalar_one()))


def test_random_transition_sequences_keep_the_invariants(engine: Engine) -> None:
    """Whatever is asked, the status is always a state of the definition, a terminal state is never left, and a refused call
    changes nothing (but leaves a rejected audit event)."""
    import random

    from cfa4_backlothub.errors import BacklotError

    activate(engine, PRODUCTION_FLOW)
    defn = wd.parse(PRODUCTION_FLOW)
    codes = [x.code for x in defn.transitions] + ["nope"]
    rng = random.Random(7)
    pid = _prod(engine)
    svc.update_production(engine, pid, 1, {"description": "d"}, ME)
    for _ in range(60):
        before = _status(engine, pid)
        n_events = len(_wf_events(engine))
        try:
            runner.transition(engine, "production", pid, rng.choice(codes), comment=rng.choice([None, "c"]), actor=ME,
                              channel=rng.choice(["api", "gui"]))  # fmt: skip
            ok = True
        except BacklotError:
            ok = False
        after = _status(engine, pid)
        assert after in defn.states
        assert len(_wf_events(engine)) == n_events + 1  # success and refusal are both audited
        if not ok:
            assert after == before
        if before in defn.terminal:
            assert after == before
