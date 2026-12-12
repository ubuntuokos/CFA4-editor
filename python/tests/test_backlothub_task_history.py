"""BacklotHub step 5 (G2-05), TM-6: a task's history = the audit trail of the task, merged with its comments."""

from __future__ import annotations

import uuid
from typing import Any

import pytest

pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")

from sqlalchemy import Engine  # noqa: E402

from cfa4_backlothub import commands  # noqa: E402
from cfa4_backlothub.errors import InvalidInput, PermissionDenied, TaskNotFound  # noqa: E402
from cfa4_backlothub.task import comment as cm  # noqa: E402
from cfa4_backlothub.task import history as hs  # noqa: E402
from cfa4_backlothub.task import person as pe  # noqa: E402
from cfa4_backlothub.task import tasks as tk  # noqa: E402
from backlot_helpers import ME, OTHER, make_production  # noqa: E402


def _story(engine: Engine) -> tuple[uuid.UUID, dict[str, Any]]:
    pid = make_production(engine)
    task = tk.create_task(engine, pid, {"title": "Rig"}, ME)
    tid = uuid.UUID(task["id"])
    tk.update_task(engine, tid, 1, {"priority": "high"}, ME)
    anna = pe.create(engine, {"display_name": "Anna"}, ME)
    tk.assign(engine, tid, uuid.UUID(anna["id"]), "assignee", ME)
    return tid, anna


def test_the_history_lists_every_change_of_the_task_oldest_first(engine: Engine) -> None:
    tid, anna = _story(engine)
    commands.run_command(engine, "backlot.task.start", {"id": str(tid)}, ME)
    cm.add(engine, {"subject_kind": "task", "subject_id": tid, "body": "looks good"}, ME)
    entries = hs.history(engine, tid, None, ME)["entries"]
    assert [e["action"] for e in entries] == ["task.created", "task.updated", "task.assigned", "workflow.transition", "comment.added"]
    assert [e["seq"] for e in entries] == sorted(e["seq"] for e in entries)
    assert entries[1]["change"] == {"priority": {"old": "normal", "new": "high"}}
    assert entries[3]["change"]["status"] == {"old": "waiting", "new": "wip"}
    assert entries[4]["comment"]["body"] == "looks good" and entries[4]["change"] == {}
    assert entries[0]["actor"]["ref"] == ME.ref and "Anna" not in str(entries[:3])  # a name never comes out of the audit trail


def test_the_history_does_not_mix_in_other_tasks(engine: Engine) -> None:
    tid, _ = _story(engine)
    other = tk.create_task(engine, uuid.UUID(tk.get_task(engine, tid, ME)["production_id"]), {"title": "Other"}, ME)
    entries = hs.history(engine, uuid.UUID(other["id"]), None, ME)["entries"]
    assert [e["action"] for e in entries] == ["task.created"]


def test_an_edited_comment_shows_its_latest_text_and_a_deleted_one_nothing(engine: Engine) -> None:
    tid, _ = _story(engine)
    kept = cm.add(engine, {"subject_kind": "task", "subject_id": tid, "body": "first"}, ME)
    gone = cm.add(engine, {"subject_kind": "task", "subject_id": tid, "body": "secret"}, ME)
    cm.edit(engine, uuid.UUID(kept["id"]), 1, "second", ME)
    cm.retire(engine, uuid.UUID(gone["id"]), ME)
    entries = hs.history(engine, tid, None, ME)["entries"]
    shown = [(e["action"], e["comment"]["body"], e["comment"]["deleted"]) for e in entries if e["action"].startswith("comment.")]
    assert shown == [("comment.added", "second", False), ("comment.added", None, True), ("comment.edited", "second", False), ("comment.retired", None, True)]
    assert "secret" not in str(entries) and "first" not in str(entries)  # the old texts stay in the audit trail only


def test_a_refused_transition_is_in_the_history(engine: Engine) -> None:
    tid, _ = _story(engine)
    commands.run_command(engine, "backlot.task.approve", {"id": str(tid)}, ME)  # not allowed from waiting
    last = hs.history(engine, tid, None, ME)["entries"][-1]
    assert (last["action"], last["outcome"], last["reason_code"]) == ("workflow.transition", "rejected", "WF_TRANSITION_NOT_ALLOWED")


def test_an_actor_with_a_person_shows_by_name(engine: Engine) -> None:
    tid, _ = _story(engine)
    pe.create(engine, {"display_name": "István", "os_user_ref": ME.ref}, ME)
    assert hs.history(engine, tid, None, ME)["entries"][0]["actor"] == {"ref": ME.ref, "display_name": "István"}


def test_the_limit_keeps_the_latest_entries(engine: Engine) -> None:
    tid, _ = _story(engine)
    res = hs.history(engine, tid, {"limit": 2}, ME)
    assert res["truncated"] is True
    assert [e["action"] for e in res["entries"]] == ["task.updated", "task.assigned"]
    with pytest.raises(InvalidInput):
        hs.history(engine, tid, {"limit": 5001}, ME)


def test_only_members_read_a_history(engine: Engine) -> None:
    tid, _ = _story(engine)
    with pytest.raises(PermissionDenied):
        hs.history(engine, tid, None, OTHER)
    with pytest.raises(TaskNotFound):
        hs.history(engine, uuid.uuid4(), None, ME)


def test_the_history_command(engine: Engine) -> None:
    tid, _ = _story(engine)
    res = commands.run_command(engine, "backlot.task.history", {"id": str(tid)}, ME)
    assert res["ok"] and len(res["result"]["entries"]) == 3
