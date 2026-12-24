"""BacklotHub step 27, RS-4: the commands (RS-R8), ``human_only`` approval, and the G1 acceptance run (3 stories, 2 blocks)."""

from __future__ import annotations

import uuid
from typing import Any

import pytest

pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")

from sqlalchemy import Engine  # noqa: E402

from cfa4_audit import verify  # noqa: E402
from cfa4_backlothub import commands  # noqa: E402
from cfa4_backlothub.workflow import runner  # noqa: E402
from backlot_helpers import ME, OTHER, backlot_events, make_production  # noqa: E402

SEC = 254_016_000_000
_STATIC = {
    "story.create", "story.update", "story.get", "story.list", "story.archive", "story.unarchive", "story.version.list", "story.version.get",
    "story.version.restore", "story.link.add", "story.link.remove", "story.link.list", "story.trace", "trace.by_ref", "rundown.create",
    "rundown.update", "rundown.get", "rundown.list", "rundown.archive", "rundown.unarchive", "rundown.status.set", "rundown.timing",
    "rundown.block.add", "rundown.block.update", "rundown.block.remove", "rundown.block.move", "rundown.item.add", "rundown.item.update",
    "rundown.item.remove", "rundown.item.move",
}  # fmt: skip
_FLOW = ("start_ingest", "start_edit", "submit_review", "approve", "request_changes", "deliver")


def _run(engine: Engine, command: str, params: dict[str, Any] | None = None, actor: Any = ME) -> dict[str, Any]:
    return commands.run_command(engine, command, params or {}, actor)


def _ok(engine: Engine, command: str, params: dict[str, Any] | None = None, actor: Any = ME) -> Any:
    out = _run(engine, command, params, actor)
    assert out["ok"], out
    return out["result"]


def test_every_capability_is_a_command_with_a_descriptor_and_the_flow_commands_are_generated(engine: Engine) -> None:
    listed = {c["id"]: c for c in commands.list_commands(engine)}
    for name in _STATIC:
        d = listed[f"backlot.{name}"]
        assert d["label"] == f"command.backlot.{name}" and d["params"]["type"] == "object"
    for code in _FLOW:
        assert listed[f"backlot.story.{code}"]["generated"] is True
    assert {c for c in _FLOW if listed[f"backlot.story.{c}"]["human_only"]} == {"approve", "request_changes"}
    assert not any(c.get("human_only", False) for n, c in listed.items() if n.startswith("backlot.rundown."))


def test_the_g1_sample_runs_from_planned_to_delivered_with_an_audit_trail(engine: Engine) -> None:
    pid = make_production(engine)
    stories = [_ok(engine, "backlot.story.create", {"production_id": pid, "code": f"S{i}", "title": f"Story {i}", "planned_duration_tick": 30 * SEC})["id"] for i in (1, 2, 3)]
    r = _ok(engine, "backlot.rundown.create", {"production_id": pid, "code": "NEWS-1", "title": "Evening news", "planned_start": "2026-12-24T18:00:00+00:00"})["id"]
    blocks = [_ok(engine, "backlot.rundown.block.add", {"rundown_id": r, "title": t})["id"] for t in ("Headlines", "Reports")]
    for block, story in ((blocks[0], stories[0]), (blocks[1], stories[1]), (blocks[1], stories[2])):
        _ok(engine, "backlot.rundown.item.add", {"rundown_id": r, "block_id": block, "story_id": story})
    assert _ok(engine, "backlot.rundown.timing", {"id": r})["planned_total_tick"] == 90 * SEC
    assert [len(b["items"]) for b in _ok(engine, "backlot.rundown.get", {"id": r})["blocks"]] == [1, 2]
    for story in stories:
        for step in ("start_ingest", "start_edit", "submit_review"):
            _ok(engine, f"backlot.story.{step}", {"id": story})
        refused = _run(engine, "backlot.story.approve", {"id": story})  # not from the command layer (R5.12)
        assert refused["ok"] is False and refused["code"] == "HUMAN_ONLY_REFUSED"
        assert runner.transition(engine, "story", uuid.UUID(story), "approve", actor=ME, channel=runner.GUI_CHANNEL)["to"] == "approved"
        assert _ok(engine, "backlot.story.deliver", {"id": story})["to"] == "delivered"
    assert {s["status"] for s in _ok(engine, "backlot.story.list", {"production_id": pid})["items"]} == {"delivered"}
    _ok(engine, "backlot.rundown.status.set", {"id": r, "status": "on_air_ready"})
    _ok(engine, "backlot.rundown.status.set", {"id": r, "status": "done"})
    actions = [e["action"] for e in backlot_events(engine) if e["subject_type"] in ("story", "rundown")]
    assert actions.count("story.created") == 3 and actions.count("rundown.item.added") == 3 and actions.count("rundown.status.changed") == 2
    refused_events = [e for e in backlot_events(engine) if e.get("reason_code") == "HUMAN_ONLY_REFUSED"]
    assert len(refused_events) == 3  # every refusal is audited
    with engine.connect() as conn:
        assert verify(conn.connection.driver_connection).ok  # type: ignore[arg-type]


def test_bad_input_is_a_stable_code_not_a_crash(engine: Engine) -> None:
    pid = make_production(engine)
    assert _run(engine, "backlot.story.create", {"production_id": pid, "title": "x"})["code"] == "INPUT_INVALID"  # no code
    assert _run(engine, "backlot.story.create", {"production_id": pid, "code": "A", "title": "x", "planned_duration_tick": -4})["code"] == "RUNDOWN_DURATION_INVALID"
    assert _run(engine, "backlot.story.get", {"id": uuid.uuid4()})["code"] == "STORY_NOT_FOUND"
    assert _run(engine, "backlot.rundown.get", {"id": uuid.uuid4()})["code"] == "RUNDOWN_NOT_FOUND"
    assert _run(engine, "backlot.rundown.create", {"production_id": pid, "code": "R", "title": "t", "planned_start": "2026-12-24T18:00:00"})["code"] == "INPUT_INVALID"  # no time zone
    assert _run(engine, "backlot.story.link.add", {"id": uuid.uuid4(), "kind": "edit_project", "ref_id": str(uuid.uuid4())})["code"] == "STORY_NOT_FOUND"
    s = _ok(engine, "backlot.story.create", {"production_id": pid, "code": "A", "title": "x"})
    assert _run(engine, "backlot.story.link.add", {"id": s["id"], "kind": "media_item", "ref_id": "f"})["code"] == "RUNDOWN_LINK_KIND_UNAVAILABLE"
    assert _run(engine, "backlot.story.get", {"id": s["id"]}, OTHER)["code"] == "PERMISSION_DENIED"
    assert _run(engine, "backlot.story.update", {"id": s["id"], "row_version": 9, "title": "y"})["code"] == "CONFLICT_STALE_VERSION"
