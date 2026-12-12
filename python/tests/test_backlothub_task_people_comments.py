"""BacklotHub step 5 (G2-05), TM-2: persons (#53) and comments, also with a workflow transition in one transaction."""

from __future__ import annotations

import json
import uuid
from typing import Any

import pytest

pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")

from sqlalchemy import Engine, text  # noqa: E402

from cfa4_backlothub import commands  # noqa: E402
from cfa4_backlothub.errors import (  # noqa: E402
    CommentNotFound,
    CommentTooLong,
    ConflictStaleVersion,
    InvalidInput,
    PermissionDenied,
    PersonNotFound,
    TaskNotFound,
    WorkflowTransitionNotAllowed,
)
from cfa4_backlothub.task import comment as cm  # noqa: E402
from cfa4_backlothub.task import person as pe  # noqa: E402
from backlot_helpers import ME, OTHER, add_member, backlot_events, count, make_production, sql_task  # noqa: E402


def _comment_row(engine: Engine, cid: str) -> Any:
    with engine.connect() as conn:
        return conn.execute(text("SELECT body, retired_at, row_version FROM backlot.comment WHERE id = :i"), {"i": uuid.UUID(cid)}).one()


# ---------------------------------------------------------------- persons


def test_a_person_is_created_updated_listed_and_retired(engine: Engine) -> None:
    anna = pe.create(engine, {"display_name": "Kiss Anna"}, ME)
    assert anna["display_name"] == "Kiss Anna" and anna["row_version"] == 1 and anna["os_user_ref"] is None
    upd = pe.update_person(engine, uuid.UUID(anna["id"]), 1, {"display_name": "Anna K.", "os_user_ref": "uid:1001/anna"}, ME)
    assert (upd["display_name"], upd["os_user_ref"], upd["row_version"]) == ("Anna K.", "uid:1001/anna", 2)
    assert [p["display_name"] for p in pe.list_persons(engine, {"query": "anna"})] == ["Anna K."]
    assert pe.list_persons(engine, {"query": "zzz"}) == []
    assert pe.retire(engine, uuid.UUID(anna["id"]), True, ME)["retired_at"] is not None
    assert pe.list_persons(engine, {}) == [] and len(pe.list_persons(engine, {"include_retired": True})) == 1
    assert pe.retire(engine, uuid.UUID(anna["id"]), False, ME)["retired_at"] is None


def test_person_input_is_checked(engine: Engine) -> None:
    with pytest.raises(InvalidInput):
        pe.create(engine, {"display_name": "  "}, ME)
    anna = pe.create(engine, {"display_name": "Anna", "os_user_ref": "uid:1001/anna"}, ME)
    with pytest.raises(InvalidInput):
        pe.create(engine, {"display_name": "Anna 2", "os_user_ref": "uid:1001/anna"}, ME)  # one person per operating-system user
    with pytest.raises(ConflictStaleVersion):
        pe.update_person(engine, uuid.UUID(anna["id"]), 5, {"display_name": "x"}, ME)
    with pytest.raises(InvalidInput):
        pe.update_person(engine, uuid.UUID(anna["id"]), 1, {"retired_at": "now"}, ME)
    with pytest.raises(PersonNotFound):
        pe.retire(engine, uuid.uuid4(), True, ME)


def test_the_audit_trail_never_holds_a_persons_name(engine: Engine) -> None:
    pe.create(engine, {"display_name": "Titkos Név"}, ME)
    person = pe.list_persons(engine, {})[0]
    pe.update_person(engine, uuid.UUID(person["id"]), 1, {"display_name": "Másik Név"}, ME)
    events = [e for e in backlot_events(engine) if e["action"].startswith("person.")]
    assert [e["action"] for e in events] == ["person.created", "person.updated"]
    blob = json.dumps(events, ensure_ascii=False)
    assert "Titkos" not in blob and "Másik" not in blob  # SEC-06: only the id and the fact that the name changed


def test_the_acting_user_becomes_a_person_on_first_comment(engine: Engine) -> None:
    pid = make_production(engine)
    assert count(engine, "person") == 0
    c = cm.add(engine, {"subject_kind": "production", "subject_id": pid, "body": "hello"}, ME)
    assert count(engine, "person") == 1
    assert c["author"]["display_name"] == "istvan"
    cm.add(engine, {"subject_kind": "production", "subject_id": pid, "body": "again"}, ME)
    assert count(engine, "person") == 1  # the same person, not a second one


# ---------------------------------------------------------------- comments


def test_comments_on_a_task_an_element_and_a_production(engine: Engine) -> None:
    from cfa4_backlothub.structure import entities as ent

    pid = make_production(engine)
    seq = uuid.UUID(ent.create_entity(engine, pid, {"type": "sequence", "code": "SQ010", "name": "S"}, ME)["id"])
    task = sql_task(engine, pid)
    for kind, sid in (("task", task), ("entity", seq), ("production", pid)):
        c = cm.add(engine, {"subject_kind": kind, "subject_id": sid, "body": f"on a {kind}"}, ME)
        assert c["subject_kind"] == kind and c["body"] == f"on a {kind}" and c["deleted"] is False
        assert [x["body"] for x in cm.list_comments(engine, kind, sid, None, ME)] == [f"on a {kind}"]
    with pytest.raises(InvalidInput):
        cm.add(engine, {"subject_kind": "version", "subject_id": task, "body": "x"}, ME)  # no such subject yet
    with pytest.raises(TaskNotFound):
        cm.add(engine, {"subject_kind": "task", "subject_id": uuid.uuid4(), "body": "x"}, ME)


def test_a_comment_needs_membership_and_a_sensible_body(engine: Engine) -> None:
    pid = make_production(engine)
    task = sql_task(engine, pid)
    with pytest.raises(PermissionDenied):
        cm.add(engine, {"subject_kind": "task", "subject_id": task, "body": "hi"}, OTHER)
    for bad in ("", "   ", None, 5):
        with pytest.raises(InvalidInput):
            cm.add(engine, {"subject_kind": "task", "subject_id": task, "body": bad}, ME)
    with pytest.raises(CommentTooLong):
        cm.add(engine, {"subject_kind": "task", "subject_id": task, "body": "x" * 20_001}, ME)
    assert cm.add(engine, {"subject_kind": "task", "subject_id": task, "body": "x" * 20_000}, ME)["id"]


def test_a_reply_stays_on_its_subject(engine: Engine) -> None:
    pid = make_production(engine)
    t1, t2 = sql_task(engine, pid, "1"), sql_task(engine, pid, "2")
    root = cm.add(engine, {"subject_kind": "task", "subject_id": t1, "body": "question"}, ME)
    reply = cm.add(engine, {"subject_kind": "task", "subject_id": t1, "body": "answer", "reply_to_id": uuid.UUID(root["id"])}, ME)
    assert reply["reply_to_id"] == root["id"]
    with pytest.raises(InvalidInput):
        cm.add(engine, {"subject_kind": "task", "subject_id": t2, "body": "wrong", "reply_to_id": uuid.UUID(root["id"])}, ME)
    with pytest.raises(CommentNotFound):
        cm.add(engine, {"subject_kind": "task", "subject_id": t1, "body": "x", "reply_to_id": uuid.uuid4()}, ME)


def test_an_edit_keeps_the_old_text_in_the_audit_and_only_the_author_may_edit(engine: Engine) -> None:
    pid = make_production(engine)
    add_member(engine, pid, OTHER, "coordinator")
    task = sql_task(engine, pid)
    c = cm.add(engine, {"subject_kind": "task", "subject_id": task, "body": "first"}, ME)
    with pytest.raises(PermissionDenied):
        cm.edit(engine, uuid.UUID(c["id"]), 1, "hijacked", OTHER)
    with pytest.raises(ConflictStaleVersion):
        cm.edit(engine, uuid.UUID(c["id"]), 9, "x", ME)
    edited = cm.edit(engine, uuid.UUID(c["id"]), 1, "second", ME)
    assert edited["body"] == "second" and edited["edited_at"] is not None and edited["row_version"] == 2
    (ev,) = [e for e in backlot_events(engine) if e["action"] == "comment.edited"]
    assert ev["change"]["body"] == {"old": "first", "new": "second"} and ev["scope"]["task_id"] == str(task)


def test_a_deleted_comment_keeps_its_place_but_not_its_text(engine: Engine) -> None:
    pid = make_production(engine)
    add_member(engine, pid, OTHER, "coordinator")
    task = sql_task(engine, pid)
    mine = cm.add(engine, {"subject_kind": "task", "subject_id": task, "body": "mine"}, ME)
    theirs = cm.add(engine, {"subject_kind": "task", "subject_id": task, "body": "theirs"}, OTHER)
    with pytest.raises(PermissionDenied):
        cm.retire(engine, uuid.UUID(mine["id"]), OTHER)  # a coordinator may not delete someone else's comment
    assert cm.retire(engine, uuid.UUID(theirs["id"]), ME)["deleted"] is True  # the owner may
    listed = cm.list_comments(engine, "task", task, None, ME)
    assert [(c["body"], c["deleted"]) for c in listed] == [("mine", False), (None, True)]
    assert _comment_row(engine, theirs["id"]).body == "theirs"  # the row keeps it (the UI never shows it)
    (ev,) = [e for e in backlot_events(engine) if e["action"] == "comment.retired"]
    assert ev["change"]["body"] == {"old": "theirs", "new": None}
    with pytest.raises(CommentNotFound):
        cm.edit(engine, uuid.UUID(theirs["id"]), 2, "undelete", OTHER)


# ---------------------------------------------------------------- comment + transition (one transaction)


def test_a_comment_with_a_transition_is_one_transaction(engine: Engine) -> None:
    pid = make_production(engine)
    task = sql_task(engine, pid)
    res = cm.add(engine, {"subject_kind": "task", "subject_id": task, "body": "ready to go", "transition": "make_ready"}, ME)
    assert res["transition"]["to"] == "ready" and res["body"] == "ready to go" and res["transition_code"] == "make_ready"
    with pytest.raises(WorkflowTransitionNotAllowed):  # not from "ready"
        cm.add(engine, {"subject_kind": "task", "subject_id": task, "body": "again", "transition": "make_ready"}, ME)
    assert count(engine, "comment") == 1  # the refused transition left no comment behind
    rejected = [e for e in backlot_events(engine) if e["action"] == "workflow.transition" and e["outcome"] == "rejected"]
    assert len(rejected) == 1


def test_a_failing_comment_rolls_the_transition_back(engine: Engine) -> None:
    pid = make_production(engine)
    task = sql_task(engine, pid)
    with pytest.raises(CommentTooLong):
        cm.add(engine, {"subject_kind": "task", "subject_id": task, "body": "x" * 2_001, "transition": "make_ready"}, ME)
    with engine.connect() as conn:
        status = conn.execute(text("SELECT s.code FROM backlot.task k JOIN backlot.status s ON s.id = k.status_id WHERE k.id = :t"), {"t": task}).scalar_one()
    assert status == "waiting" and count(engine, "comment") == 0


def test_the_comment_commands_run_through_the_registry(engine: Engine) -> None:
    pid = make_production(engine)
    task = sql_task(engine, pid)
    added = commands.run_command(engine, "backlot.comment.add", {"subject_kind": "task", "subject_id": str(task), "body": "via command"}, ME)
    assert added["ok"] and added["result"]["body"] == "via command"
    listed = commands.run_command(engine, "backlot.comment.list", {"subject_kind": "task", "subject_id": str(task)}, ME)
    assert [c["body"] for c in listed["result"]] == ["via command"]
    bad = commands.run_command(engine, "backlot.comment.add", {"subject_kind": "task", "subject_id": str(task), "body": ""}, ME)
    assert bad == {"ok": False, "code": "INPUT_INVALID", "detail": "body must be a non-empty text"}
    made = commands.run_command(engine, "backlot.person.create", {"display_name": "Béla"}, ME)
    assert made["ok"] and commands.run_command(engine, "backlot.person.list", {}, ME)["result"][-1]["display_name"] in ("Béla", "istvan")
