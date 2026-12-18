"""BacklotHub step 5 (G2-05 section 5), TM-4: the task flow on the Workflow Engine: guards, roles, comment + transition."""

from __future__ import annotations

import uuid
from typing import Any

import pytest

pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")

from sqlalchemy import Engine, text  # noqa: E402

from cfa4_backlothub import commands  # noqa: E402
from cfa4_backlothub.errors import WorkflowDefinitionInvalid  # noqa: E402
from cfa4_backlothub.task import tasks as tk  # noqa: E402
from cfa4_backlothub.workflow import service as wfs  # noqa: E402
from backlot_helpers import ME, OTHER, add_member, backlot_events, count, make_production  # noqa: E402


def _mk(engine: Engine, pid: uuid.UUID, title: str = "T", **fields: Any) -> str:
    fields = {k: (uuid.UUID(v) if k.endswith("_id") and isinstance(v, str) else v) for k, v in fields.items()}
    return str(tk.create_task(engine, pid, {"title": title, **fields}, ME)["id"])


def _go(engine: Engine, command: str, task: str, actor: Any = ME, **extra: Any) -> dict[str, Any]:
    return commands.run_command(engine, f"backlot.task.{command}", {"id": task, **extra}, actor)


def _ok(engine: Engine, command: str, task: str, **extra: Any) -> None:
    res = _go(engine, command, task, **extra)
    assert res["ok"], res


def _status(engine: Engine, task: str) -> str:
    return str(tk.get_task(engine, uuid.UUID(task), ME)["status"])


def _row(engine: Engine, task: str) -> Any:
    with engine.connect() as conn:
        return conn.execute(text("SELECT actual_start_at, actual_end_at FROM backlot.task WHERE id = :t"), {"t": uuid.UUID(task)}).one()


def _dep(engine: Engine, pred: str, succ: str, kind: str = "finish_to_start", lag: int = 0) -> None:
    tk.add_dependency(engine, uuid.UUID(pred), uuid.UUID(succ), kind, lag, ME)


def test_the_task_flow_has_its_generated_commands(engine: Engine) -> None:
    ids = {c["id"] for c in commands.list_commands(engine) if c.get("generated")}
    assert {f"backlot.task.{c}" for c in ("make_ready", "start", "submit", "approve", "request_changes", "omit")} <= ids


def test_the_happy_path_sets_the_actual_dates(engine: Engine) -> None:
    pid = make_production(engine)
    task = _mk(engine, pid)
    assert _row(engine, task) == (None, None)
    for command, expected in (("make_ready", "ready"), ("start", "wip")):
        _ok(engine, command, task)
        assert _status(engine, task) == expected
    started, ended = _row(engine, task)
    assert started is not None and ended is None
    _ok(engine, "submit", task)
    assert _row(engine, task)[1] is None  # in review: not finished
    _ok(engine, "approve", task)
    assert _status(engine, task) == "done" and _row(engine, task)[1] is not None
    transitions = [e for e in backlot_events(engine) if e["action"] == "workflow.transition"]
    assert [e["change"]["status"]["new"] for e in transitions] == ["ready", "wip", "pending_review", "done"]
    assert all(e["scope"]["task_id"] == task for e in transitions)  # the task history sees them


def test_a_retake_goes_back_to_work_and_keeps_the_first_start(engine: Engine) -> None:
    pid = make_production(engine)
    task = _mk(engine, pid)
    _ok(engine, "start", task)  # waiting -> wip directly is allowed
    first = _row(engine, task)[0]
    _ok(engine, "submit", task)
    refused = _go(engine, "request_changes", task)  # a comment is required
    assert refused["ok"] is False and refused["code"] == "WF_COMMENT_REQUIRED"
    _ok(engine, "request_changes", task, comment="the wheels are square")
    assert _status(engine, task) == "retake"
    _ok(engine, "start", task)
    assert _status(engine, task) == "wip" and _row(engine, task)[0] == first


def test_a_transition_comment_becomes_a_comment_row(engine: Engine) -> None:
    pid = make_production(engine)
    task = _mk(engine, pid)
    _ok(engine, "start", task)
    _ok(engine, "submit", task)
    _ok(engine, "request_changes", task, comment="needs more work")
    listed = commands.run_command(engine, "backlot.comment.list", {"subject_kind": "task", "subject_id": task}, ME)["result"]
    assert [(c["body"], c["transition_code"]) for c in listed] == [("needs more work", "request_changes")]
    _ok(engine, "start", task)  # no comment given: no comment row
    assert count(engine, "comment") == 1
    _ok(engine, "submit", task)
    bad = _go(engine, "request_changes", task)  # a refusal (no comment given) must not leave a comment row behind
    assert bad["ok"] is False and bad["code"] == "WF_COMMENT_REQUIRED" and count(engine, "comment") == 1


def test_a_task_cannot_start_before_its_finish_to_start_predecessor_is_done(engine: Engine) -> None:
    pid = make_production(engine)
    a, b = _mk(engine, pid, "a"), _mk(engine, pid, "b")
    _dep(engine, a, b)
    refused = _go(engine, "start", b)
    assert refused["ok"] is False and refused["code"] == "WF_GUARD_FAILED" and "predecessors_done" in refused["detail"]
    avail = {t["transition"]: t for t in wfs.available(engine, "task", uuid.UUID(b), ME)["transitions"]}
    assert avail["start"]["enabled"] is False and avail["start"]["reason"] == "WF_GUARD_FAILED:predecessors_done"
    assert avail["make_ready"]["enabled"] is True
    for c in ("start", "submit", "approve"):
        _ok(engine, c, a)
    _ok(engine, "start", b)
    assert _status(engine, b) == "wip"


def test_the_lag_postpones_the_start(engine: Engine) -> None:
    pid = make_production(engine)
    a, late, early = _mk(engine, pid, "a"), _mk(engine, pid, "late"), _mk(engine, pid, "early")
    _dep(engine, a, late, lag=1)  # one day after the predecessor finished
    _dep(engine, a, early, lag=-1)  # may start a day before
    for c in ("start", "submit", "approve"):
        _ok(engine, c, a)
    assert _go(engine, "start", late)["code"] == "WF_GUARD_FAILED"
    _ok(engine, "start", early)


def test_a_start_to_start_predecessor_only_needs_to_have_started(engine: Engine) -> None:
    pid = make_production(engine)
    a, b = _mk(engine, pid, "a"), _mk(engine, pid, "b")
    _dep(engine, a, b, "start_to_start")
    assert _go(engine, "start", b)["code"] == "WF_GUARD_FAILED"
    _ok(engine, "start", a)
    _ok(engine, "start", b)


def test_an_omitted_or_retired_predecessor_does_not_block(engine: Engine) -> None:
    pid = make_production(engine)
    a, c, b = _mk(engine, pid, "a"), _mk(engine, pid, "c"), _mk(engine, pid, "b")
    _dep(engine, a, b)
    _dep(engine, c, b)
    _ok(engine, "omit", a)
    assert _go(engine, "start", b)["code"] == "WF_GUARD_FAILED"  # c is still open
    tk.retire_task(engine, uuid.UUID(c), True, ME)
    _ok(engine, "start", b)


def test_a_task_is_done_only_when_its_subtasks_are_finished(engine: Engine) -> None:
    pid = make_production(engine)
    parent = _mk(engine, pid, "parent")
    child, other = _mk(engine, pid, "child", parent_task_id=parent), _mk(engine, pid, "other", parent_task_id=parent)
    _ok(engine, "start", parent)
    _ok(engine, "submit", parent)
    assert _go(engine, "approve", parent)["code"] == "WF_GUARD_FAILED"  # waiting subtasks
    for c in ("start", "submit", "approve"):
        _ok(engine, c, child)
    assert _go(engine, "approve", parent)["code"] == "WF_GUARD_FAILED"  # one is still open
    _ok(engine, "omit", other)  # an omitted subtask is finished too
    _ok(engine, "approve", parent)
    assert _status(engine, parent) == "done"


def test_a_task_with_open_subtasks_cannot_be_omitted(engine: Engine) -> None:
    pid = make_production(engine)
    parent = _mk(engine, pid, "parent")
    child = _mk(engine, pid, "child", parent_task_id=parent)
    _ok(engine, "start", child)
    assert _go(engine, "omit", parent)["code"] == "WF_GUARD_FAILED"  # an active subtask
    _ok(engine, "submit", child)
    assert _go(engine, "omit", parent)["code"] == "WF_GUARD_FAILED"  # in review is still active
    _ok(engine, "approve", child)
    _ok(engine, "omit", parent)


def test_only_a_producer_style_role_approves(engine: Engine) -> None:
    pid = make_production(engine)
    add_member(engine, pid, OTHER, "viewer")
    task = _mk(engine, pid)
    _ok(engine, "start", task)  # anyone who is a member may work on it...
    assert _go(engine, "submit", task, OTHER)["ok"]
    refused = _go(engine, "approve", task, OTHER)  # ...but approval is the producers'
    assert refused["ok"] is False and refused["code"] == "PERMISSION_DENIED"
    _ok(engine, "approve", task)


def test_the_new_predicates_are_for_tasks_only(engine: Engine) -> None:
    from cfa4_backlothub.workflow import definition as wd

    base = {"schema": "cfa4.backlot.workflow/1", "target": {"kind": "production"}, "states": ["development", "closed"], "initial": "development",
            "terminal": ["closed"], "transitions": [{"code": "x", "command": "backlot.production.x", "from": ["development"], "to": "closed",
                                                     "guard": {"predecessors_done": {}}}]}  # fmt: skip
    with pytest.raises(WorkflowDefinitionInvalid):
        wd.parse(base)
