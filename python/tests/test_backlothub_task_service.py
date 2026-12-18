"""BacklotHub step 5 (G2-05), TM-3: the task service and its commands."""

from __future__ import annotations

import uuid
from datetime import date, timedelta
from typing import Any

import pytest

pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")

from sqlalchemy import Engine, text  # noqa: E402

from cfa4_backlothub import commands  # noqa: E402
from cfa4_backlothub.errors import (  # noqa: E402
    ConflictStaleVersion,
    EntityNotFound,
    InvalidInput,
    PermissionDenied,
    PersonInUse,
    TaskCrossProduction,
    TaskDatesInvalid,
    TaskDependencyCycle,
    TaskInUse,
    TaskNotFound,
    TaskSubtaskDepth,
    TaskTypeMismatch,
    TaskTypeNotFound,
)
from cfa4_backlothub.structure import entities as ent  # noqa: E402
from cfa4_backlothub.task import comment as cm  # noqa: E402
from cfa4_backlothub.task import person as pe  # noqa: E402
from cfa4_backlothub.task import tasks as tk  # noqa: E402
from backlot_helpers import ME, OTHER, add_member, backlot_events, count, make_production  # noqa: E402


def _mk(engine: Engine, pid: uuid.UUID, title: str = "T", **fields: Any) -> dict[str, Any]:
    return tk.create_task(engine, pid, {"title": title, **fields}, ME)


def _id(task: dict[str, Any]) -> uuid.UUID:
    return uuid.UUID(task["id"])


def _tree(engine: Engine, pid: uuid.UUID) -> dict[str, uuid.UUID]:
    seq = ent.create_entity(engine, pid, {"type": "sequence", "code": "SQ010", "name": "Seq"}, ME)
    scene = ent.create_entity(engine, pid, {"type": "scene", "code": "SC010", "name": "Sc", "parent_id": uuid.UUID(seq["id"])}, ME)
    shots = {
        code: uuid.UUID(ent.create_entity(engine, pid, {"type": "shot", "code": code, "name": code, "parent_id": uuid.UUID(scene["id"]), "frame_in": 0, "frame_out": 23}, ME)["id"])
        for code in ("SH0010", "SH0020", "SH0030")
    }
    return {"seq": uuid.UUID(seq["id"]), "scene": uuid.UUID(scene["id"]), **shots}


# ---------------------------------------------------------------- create / read


def test_a_new_task_starts_waiting_is_bound_to_the_flow_and_audited(engine: Engine) -> None:
    pid = make_production(engine)
    task = _mk(engine, pid, "Rig the car", description="d", priority="high", estimate_minutes=90, due_date="2026-12-31")
    assert (task["status"], task["status_category"], task["task_type"], task["priority"]) == ("waiting", "planned", "general", "high")
    assert task["due_date"] == "2026-12-31" and task["estimate_minutes"] == 90 and task["row_version"] == 1
    assert (task["assignments"], task["predecessors"], task["subtask_count"]) == ([], [], 0)
    with engine.connect() as conn:
        assert conn.execute(text("SELECT count(*) FROM backlot.workflow_instance WHERE subject_kind = 'task' AND subject_id = :t"), {"t": _id(task)}).scalar_one() == 1
        assert conn.execute(text("SELECT status_code FROM backlot.workflow_state_period WHERE subject_id = :t AND left_at IS NULL"), {"t": _id(task)}).scalar_one() == "waiting"
    (ev,) = [e for e in backlot_events(engine) if e["action"] == "task.created"]
    assert ev["scope"]["task_id"] == task["id"] and ev["scope"]["production_id"] == str(pid) and ev["change"]["title"]["new"] == "Rig the car"
    assert tk.get_task(engine, _id(task), ME)["title"] == "Rig the car"


def test_create_checks_its_input(engine: Engine) -> None:
    pid = make_production(engine)
    for bad in ({"title": ""}, {"title": "x" * 501}, {"title": "t", "priority": "meh"}, {"title": "t", "estimate_minutes": -1}, {"title": "t", "due_date": "soon"}, {}):
        with pytest.raises(InvalidInput):
            tk.create_task(engine, pid, bad, ME)
    with pytest.raises(TaskTypeNotFound):
        tk.create_task(engine, pid, {"title": "t", "task_type": "nope"}, ME)
    with pytest.raises(TaskDatesInvalid):
        tk.create_task(engine, pid, {"title": "t", "start_date": "2026-12-10", "due_date": "2026-12-01"}, ME)
    assert count(engine, "task") == 0


def test_only_members_with_a_write_role_change_tasks(engine: Engine) -> None:
    pid = make_production(engine)
    task = _mk(engine, pid)
    with pytest.raises(PermissionDenied):
        tk.create_task(engine, pid, {"title": "x"}, OTHER)  # not a member
    add_member(engine, pid, OTHER, "viewer")
    assert tk.get_task(engine, _id(task), OTHER)["id"] == task["id"]  # may read
    with pytest.raises(PermissionDenied):
        tk.update_task(engine, _id(task), 1, {"title": "x"}, OTHER)  # but not write


def test_a_task_of_another_production_is_not_found_for_a_stranger(engine: Engine) -> None:
    task = _mk(engine, make_production(engine))
    with pytest.raises(PermissionDenied):
        tk.get_task(engine, _id(task), OTHER)
    with pytest.raises(TaskNotFound):
        tk.get_task(engine, uuid.uuid4(), ME)


# ---------------------------------------------------------------- update / retire / delete


def test_update_audits_each_changed_field_and_never_touches_the_status(engine: Engine) -> None:
    pid = make_production(engine)
    task = _mk(engine, pid, "Old", priority="low")
    upd = tk.update_task(engine, _id(task), 1, {"title": "New", "priority": "urgent", "description": "x"}, ME)
    assert (upd["title"], upd["priority"], upd["row_version"], upd["status"]) == ("New", "urgent", 2, "waiting")
    (ev,) = [e for e in backlot_events(engine) if e["action"] == "task.updated"]
    assert ev["change"] == {"title": {"old": "Old", "new": "New"}, "priority": {"old": "low", "new": "urgent"}, "description": {"old": None, "new": "x"}}
    with pytest.raises(ConflictStaleVersion):
        tk.update_task(engine, _id(task), 1, {"title": "again"}, ME)
    for bad in ({"status": "done"}, {"production_id": str(uuid.uuid4())}, {}):
        with pytest.raises(InvalidInput):
            tk.update_task(engine, _id(task), 2, bad, ME)
    tk.update_task(engine, _id(task), 2, {"title": "New"}, ME)  # no real change: no event, no version bump
    assert len([e for e in backlot_events(engine) if e["action"] == "task.updated"]) == 1


def test_the_database_rules_surface_as_error_codes(engine: Engine) -> None:
    a, b = make_production(engine, "AAA-1"), make_production(engine, "BBB-1")
    seq_b = uuid.UUID(ent.create_entity(engine, b, {"type": "sequence", "code": "SQ010", "name": "S"}, ME)["id"])
    t1 = _mk(engine, a)
    with pytest.raises(TaskCrossProduction):
        tk.create_task(engine, a, {"title": "x", "entity_id": seq_b}, ME)
    l2 = _mk(engine, a, "2", parent_task_id=_id(t1))
    l3 = _mk(engine, a, "3", parent_task_id=_id(l2))
    with pytest.raises(TaskSubtaskDepth):
        tk.create_task(engine, a, {"title": "4", "parent_task_id": _id(l3)}, ME)
    with pytest.raises(TaskSubtaskDepth):
        tk.update_task(engine, _id(t1), 1, {"parent_task_id": _id(l3)}, ME)  # under its own descendant
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.task_type SET applies_to_entity_type_id = (SELECT id FROM backlot.entity_type WHERE code = 'shot') WHERE code = 'sound'"))
    with pytest.raises(TaskTypeMismatch):
        tk.create_task(engine, a, {"title": "x", "task_type": "sound"}, ME)  # needs a shot


def test_retire_needs_the_subtasks_retired_first(engine: Engine) -> None:
    pid = make_production(engine)
    parent = _mk(engine, pid)
    child = _mk(engine, pid, "c", parent_task_id=_id(parent))
    with pytest.raises(TaskInUse):
        tk.retire_task(engine, _id(parent), True, ME)
    assert tk.retire_task(engine, _id(child), True, ME)["retired_at"] is not None
    assert tk.retire_task(engine, _id(parent), True, ME)["retired_at"] is not None
    assert tk.list_tasks(engine, {"production_id": pid}, ME)["total"] == 0
    assert tk.list_tasks(engine, {"production_id": pid, "include_retired": True}, ME)["total"] == 2
    assert tk.retire_task(engine, _id(parent), False, ME)["retired_at"] is None


def test_only_an_empty_planned_young_task_can_be_deleted(engine: Engine) -> None:
    pid = make_production(engine)
    fresh = _mk(engine, pid)
    assert tk.delete_task(engine, _id(fresh), ME) == {"id": fresh["id"], "deleted": True}
    assert count(engine, "task") == 0
    with engine.connect() as conn:
        assert conn.execute(text("SELECT count(*) FROM backlot.workflow_instance WHERE subject_kind = 'task'")).scalar_one() == 0
    assert [e["action"] for e in backlot_events(engine) if e["action"].startswith("task.")] == ["task.created", "task.deleted"]  # the trail remembers
    with_comment = _mk(engine, pid, "c")
    cm.add(engine, {"subject_kind": "task", "subject_id": _id(with_comment), "body": "x"}, ME)
    with pytest.raises(TaskInUse):
        tk.delete_task(engine, _id(with_comment), ME)
    old = _mk(engine, pid, "old")
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.task SET created_at = now() - interval '2 days' WHERE id = :t"), {"t": _id(old)})
    with pytest.raises(TaskInUse):
        tk.delete_task(engine, _id(old), ME)


# ---------------------------------------------------------------- bulk create


def test_bulk_create_gives_one_task_type_to_many_elements(engine: Engine) -> None:
    pid = make_production(engine)
    tree = _tree(engine, pid)
    made = tk.bulk_create(engine, pid, {"task_type": "compositing", "under_entity_id": tree["seq"], "entity_type": "shot", "title": "Comp {code}"}, ME)
    assert sorted(t["title"] for t in made) == ["Comp SH0010", "Comp SH0020", "Comp SH0030"]
    assert {t["task_type"] for t in made} == {"compositing"} and count(engine, "task") == 3
    assert len([e for e in backlot_events(engine) if e["action"] == "task.created"]) == 3  # one event per task
    by_ids = tk.bulk_create(engine, pid, {"task_type": "sound", "entity_ids": [tree["SH0010"], tree["SH0010"], tree["SH0020"]]}, ME)
    assert [t["title"] for t in by_ids] == ["sound SH0010", "sound SH0020"]  # no duplicate
    with pytest.raises(InvalidInput):
        tk.bulk_create(engine, pid, {"task_type": "sound"}, ME)
    with pytest.raises(InvalidInput):
        tk.bulk_create(engine, pid, {"task_type": "sound", "entity_ids": [tree["SH0010"]], "under_entity_id": tree["seq"]}, ME)
    with pytest.raises(EntityNotFound):
        tk.bulk_create(engine, pid, {"task_type": "sound", "entity_ids": [uuid.uuid4()]}, ME)


def test_bulk_create_is_all_or_nothing(engine: Engine) -> None:
    pid = make_production(engine)
    tree = _tree(engine, pid)
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.task_type SET applies_to_entity_type_id = (SELECT id FROM backlot.entity_type WHERE code = 'shot') WHERE code = 'sound'"))
    with pytest.raises(TaskTypeMismatch):
        tk.bulk_create(engine, pid, {"task_type": "sound", "entity_ids": [tree["SH0010"], tree["scene"]]}, ME)  # the scene is not a shot
    assert count(engine, "task") == 0


# ---------------------------------------------------------------- assignments and dependencies


def test_assign_and_unassign(engine: Engine) -> None:
    pid = make_production(engine)
    task = _mk(engine, pid)
    anna = pe.create(engine, {"display_name": "Anna"}, ME)
    out = tk.assign(engine, _id(task), uuid.UUID(anna["id"]), "assignee", ME)
    assert out["assignments"] == [{"person_id": anna["id"], "display_name": "Anna", "role": "assignee"}]
    tk.assign(engine, _id(task), uuid.UUID(anna["id"]), "assignee", ME)  # again: no second row, no second event
    assert len([e for e in backlot_events(engine) if e["action"] == "task.assigned"]) == 1
    tk.assign(engine, _id(task), uuid.UUID(anna["id"]), "reviewer", ME)
    assert [a["role"] for a in tk.get_task(engine, _id(task), ME)["assignments"]] == ["assignee", "reviewer"]
    with pytest.raises(InvalidInput):
        tk.assign(engine, _id(task), uuid.UUID(anna["id"]), "boss", ME)
    assert [a["role"] for a in tk.unassign(engine, _id(task), uuid.UUID(anna["id"]), "assignee", ME)["assignments"]] == ["reviewer"]
    ev = [e for e in backlot_events(engine) if e["action"] == "task.assigned"][0]
    assert ev["change"]["assignment"]["new"] == {"person_id": anna["id"], "role": "assignee"} and "Anna" not in str(ev)  # SEC-06


def test_a_person_with_an_unfinished_task_cannot_be_retired(engine: Engine) -> None:
    pid = make_production(engine)
    task = _mk(engine, pid)
    anna = pe.create(engine, {"display_name": "Anna"}, ME)
    tk.assign(engine, _id(task), uuid.UUID(anna["id"]), "assignee", ME)
    with pytest.raises(PersonInUse):
        pe.retire(engine, uuid.UUID(anna["id"]), True, ME)
    tk.unassign(engine, _id(task), uuid.UUID(anna["id"]), "assignee", ME)
    assert pe.retire(engine, uuid.UUID(anna["id"]), True, ME)["retired_at"] is not None
    with pytest.raises(InvalidInput):
        tk.assign(engine, _id(task), uuid.UUID(anna["id"]), "assignee", ME)  # a retired person gets no new work


def test_dependencies_refuse_cycles_with_their_error_code(engine: Engine) -> None:
    pid = make_production(engine)
    a, b, c = (_mk(engine, pid, n) for n in "abc")
    tk.add_dependency(engine, _id(a), _id(b), "finish_to_start", 2, ME)
    out = tk.add_dependency(engine, _id(b), _id(c), "start_to_start", 0, ME)
    assert out["predecessors"] == [{"task_id": b["id"], "kind": "start_to_start", "lag_days": 0}]
    with pytest.raises(TaskDependencyCycle):
        tk.add_dependency(engine, _id(c), _id(a), "finish_to_start", 0, ME)
    with pytest.raises(InvalidInput):
        tk.add_dependency(engine, _id(a), _id(b), "finish_to_start", 0, ME)  # exists
    with pytest.raises(InvalidInput):
        tk.add_dependency(engine, _id(a), _id(c), "sideways", 0, ME)
    assert tk.get_task(engine, _id(a), ME)["successors"] == [{"task_id": b["id"], "kind": "finish_to_start", "lag_days": 2}]
    assert tk.remove_dependency(engine, _id(a), _id(b), ME)["predecessors"] == []
    tk.add_dependency(engine, _id(c), _id(a), "finish_to_start", 0, ME)  # fine now that a->b is gone... and b->c does not reach a


# ---------------------------------------------------------------- listing


def test_the_list_filters(engine: Engine) -> None:
    pid, other = make_production(engine, "AAA-1"), make_production(engine, "BBB-1")
    tree = _tree(engine, pid)
    anna = pe.create(engine, {"display_name": "Anna", "os_user_ref": ME.ref}, ME)  # the acting user is Anna in this test
    late = _mk(engine, pid, "late", due_date=(date.today() - timedelta(days=3)).isoformat())
    soon = _mk(engine, pid, "soon", due_date=(date.today() + timedelta(days=3)).isoformat(), entity_id=tree["SH0010"], task_type="animation")
    child = _mk(engine, pid, "child", parent_task_id=_id(soon))
    _mk(engine, other, "elsewhere")
    tk.assign(engine, _id(late), uuid.UUID(anna["id"]), "assignee", ME)

    def titles(**f: Any) -> list[str]:
        return [t["title"] for t in tk.list_tasks(engine, {"production_id": pid, **f}, ME)["tasks"]]

    assert titles() == ["late", "soon", "child"]  # by due date, undated last
    assert titles(overdue=True) == ["late"]
    assert titles(due_before=date.today().isoformat()) == ["late"]
    assert titles(mine=True) == ["late"] and titles(assignee_person_id=uuid.UUID(anna["id"])) == ["late"]
    assert titles(task_type="animation") == ["soon"] and titles(top_level=True) == ["late", "soon"]
    assert titles(parent_task_id=_id(soon)) == ["child"] and titles(entity_id=tree["SH0010"]) == ["soon"]
    assert titles(under_entity_id=tree["seq"]) == ["soon"] and titles(under_entity_id=tree["SH0020"]) == []
    assert titles(status="waiting") == ["late", "soon", "child"] and titles(status_category="closed") == []
    assert tk.list_tasks(engine, {"limit": 2}, ME)["total"] == 4 and len(tk.list_tasks(engine, {"limit": 2}, ME)["tasks"]) == 2  # all productions of mine
    assert tk.list_tasks(engine, {}, OTHER) == {"tasks": [], "total": 0}  # a stranger sees nothing
    assert child["id"] in [t["id"] for t in tk.list_tasks(engine, {"production_id": pid, "limit": 500}, ME)["tasks"]]
    with pytest.raises(InvalidInput):
        tk.list_tasks(engine, {"limit": 501}, ME)


# ---------------------------------------------------------------- the commands


def test_the_task_commands_run_through_the_registry(engine: Engine) -> None:
    pid = make_production(engine)
    def run(cid: str, **p: Any) -> dict[str, Any]:
        return commands.run_command(engine, cid, p, ME)

    made = run("backlot.task.create", production_id=str(pid), title="Via command", due_date="2026-12-24", priority="high")
    assert made["ok"] and made["result"]["status"] == "waiting"
    tid = made["result"]["id"]
    assert run("backlot.task.update", id=tid, row_version=1, title="Renamed")["result"]["title"] == "Renamed"
    assert run("backlot.task.get", id=tid)["result"]["title"] == "Renamed"
    assert run("backlot.task.list", production_id=str(pid))["result"]["total"] == 1
    assert run("backlot.task.type.list")["ok"]
    person = run("backlot.person.create", display_name="Béla")["result"]
    assert run("backlot.task.assign", task_id=tid, person_id=person["id"])["ok"]
    other = run("backlot.task.create", production_id=str(pid), title="Other")["result"]["id"]
    assert run("backlot.task.dependency.add", predecessor_id=tid, successor_id=other)["ok"]
    cycle = run("backlot.task.dependency.add", predecessor_id=other, successor_id=tid)
    assert cycle["ok"] is False and cycle["code"] == "TASK_DEPENDENCY_CYCLE"
    assert run("backlot.task.dependency.remove", predecessor_id=tid, successor_id=other)["ok"]
    bulk = run("backlot.task.bulk_create", production_id=str(pid), task_type="general", entity_ids=[])
    assert bulk["ok"] is False and bulk["code"] == "INPUT_INVALID"
    assert run("backlot.task.retire", id=other)["result"]["retired_at"] is not None
    assert run("backlot.task.delete", id=tid)["ok"] is False  # it has an assignment
    missing = run("backlot.task.get", id=str(uuid.uuid4()))
    assert missing["ok"] is False and missing["code"] == "TASK_NOT_FOUND"
    ids = {c["id"] for c in commands.list_commands(engine)}
    assert {"backlot.task.create", "backlot.task.bulk_create", "backlot.comment.add", "backlot.person.create", "backlot.task.start"} <= ids
