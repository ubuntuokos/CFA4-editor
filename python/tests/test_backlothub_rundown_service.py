"""BacklotHub step 27, RS-2: stories, versions, rundowns, blocks, items and their timing (the service layer)."""

from __future__ import annotations

import uuid

import pytest

pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")

from sqlalchemy import Engine  # noqa: E402

from cfa4_backlothub import errors as e  # noqa: E402
from cfa4_backlothub.rundown import service as svc  # noqa: E402
from cfa4_backlothub.workflow import runner  # noqa: E402
from backlot_helpers import ME, OTHER, backlot_events, count, make_production  # noqa: E402

SEC = 254_016_000_000


def _story(engine: Engine, pid: uuid.UUID, code: str = "S1", **extra: object) -> dict:
    return svc.create_story(engine, pid, {"code": code, "title": f"Story {code}", **extra}, ME)


def _rundown(engine: Engine, pid: uuid.UUID, code: str = "R1", **extra: object) -> dict:
    return svc.create_rundown(engine, pid, {"code": code, "title": f"Rundown {code}", **extra}, ME)


def _uid(d: dict) -> uuid.UUID:
    return uuid.UUID(d["id"])


def test_a_story_is_created_in_the_first_status_with_version_one_and_an_audit_event(engine: Engine) -> None:
    pid = make_production(engine)
    s = _story(engine, pid, summary="x", planned_duration_tick=90 * SEC)
    assert s["status"] == "planned" and s["current_version"] == 1 and s["row_version"] == 1 and s["links"] == []
    assert count(engine, "story_version") == 1 and count(engine, "workflow_instance") >= 1
    assert [ev["action"] for ev in backlot_events(engine) if ev["subject_type"] == "story"] == ["story.created"]
    with pytest.raises(e.StoryCodeTaken):
        _story(engine, pid)
    with pytest.raises(e.PermissionDenied):
        svc.create_story(engine, pid, {"code": "X", "title": "t"}, OTHER)
    for bad in ({"code": "bad code", "title": "t"}, {"code": "A", "title": ""}, {"code": "A", "title": "t", "planned_duration_tick": -1},
                {"code": "A", "title": "t", "planned_duration_tick": 1.5}, {"code": "A", "title": "t", "status": "approved"}):
        with pytest.raises((e.InvalidInput, e.RundownDurationInvalid)):
            svc.create_story(engine, pid, bad, ME)  # type: ignore[arg-type]


def test_a_content_change_makes_a_new_version_and_a_stale_write_is_refused(engine: Engine) -> None:
    pid = make_production(engine)
    s = _story(engine, pid)
    u = svc.update_story(engine, _uid(s), 1, {"title": "New title"}, ME)
    assert u["current_version"] == 2 and u["row_version"] == 2 and u["title"] == "New title"
    assert svc.update_story(engine, _uid(s), 2, {"title": "New title"}, ME)["current_version"] == 2  # nothing changed: no version
    with pytest.raises(e.ConflictStaleVersion):
        svc.update_story(engine, _uid(s), 1, {"title": "Other"}, ME)
    with pytest.raises(e.InvalidInput):
        svc.update_story(engine, _uid(s), 2, {"status": "approved"}, ME)
    assert [v["version"] for v in svc.list_versions(engine, _uid(s), ME)] == [2, 1]
    assert svc.get_version(engine, _uid(s), 1, ME)["snapshot"]["title"] == "Story S1"
    with pytest.raises(e.StoryVersionNotFound):
        svc.get_version(engine, _uid(s), 9, ME)


def test_restoring_makes_a_new_version_with_the_old_content(engine: Engine) -> None:
    pid = make_production(engine)
    s = _story(engine, pid)
    svc.update_story(engine, _uid(s), 1, {"title": "Second"}, ME)
    row_version = svc.get_story(engine, _uid(s), ME)["row_version"]
    r = svc.restore_version(engine, _uid(s), 1, row_version, ME)
    assert r["title"] == "Story S1" and r["current_version"] == 3
    assert svc.get_version(engine, _uid(s), 2, ME)["snapshot"]["title"] == "Second"  # the old one stays


def test_the_status_changes_only_through_the_flow_and_approval_is_human_only(engine: Engine) -> None:
    pid = make_production(engine)
    s = _uid(_story(engine, pid))
    for code in ("start_ingest", "start_edit", "submit_review"):
        runner.transition(engine, "story", s, code, actor=ME, channel="api")
    with pytest.raises(e.HumanOnlyRefused):
        runner.transition(engine, "story", s, "approve", actor=ME, channel="api")
    assert runner.transition(engine, "story", s, "approve", actor=ME, channel=runner.GUI_CHANNEL)["to"] == "approved"
    assert svc.get_story(engine, s, ME)["status"] == "approved"


def test_archiving_a_story(engine: Engine) -> None:
    pid = make_production(engine)
    s = _uid(_story(engine, pid))
    assert svc.archive_story(engine, s, True, ME)["archived_at"] is not None
    assert svc.list_stories(engine, {"production_id": pid}, ME)["total"] == 0
    assert svc.list_stories(engine, {"production_id": pid, "include_archived": True}, ME)["total"] == 1
    assert svc.archive_story(engine, s, False, ME)["archived_at"] is None
    with pytest.raises(e.InvalidInput):
        svc.list_stories(engine, {"production_id": pid, "limit": 0}, ME)


def test_a_rundown_with_blocks_and_items_sums_in_ticks(engine: Engine) -> None:
    pid = make_production(engine)
    stories = [_uid(_story(engine, pid, f"S{i}", planned_duration_tick=(i + 1) * 10 * SEC)) for i in range(3)]
    r = _uid(_rundown(engine, pid, planned_start="2026-12-24T18:00:00+00:00"))
    b1, b2 = (_uid(svc.add_block(engine, r, {"title": t}, ME)) for t in ("Opening", "Closing"))
    items = [_uid(svc.add_item(engine, r, {"block_id": b, "story_id": s}, ME)) for b, s in ((b1, stories[0]), (b1, stories[1]), (b2, stories[2]))]
    out = svc.rundown_timing(engine, r, ME)
    assert out["planned_total_tick"] == 60 * SEC and out["actual_complete"] is False and out["planned_end"] == "2026-12-24T18:01:00+00:00"
    svc.update_item(engine, items[0], 1, {"actual_duration_tick": 12 * SEC}, ME)
    out = svc.rundown_timing(engine, r, ME)
    assert out["slip_tick"] == 2 * SEC and out["slip_scope"] == 1 and out["actual_total_tick"] == 12 * SEC
    assert [b["title"] for b in svc.get_rundown(engine, r, ME)["blocks"]] == ["Opening", "Closing"]
    assert "rundown.timing.changed" in [ev["action"] for ev in backlot_events(engine)]


def test_moving_keeps_the_order_whole_and_unique(engine: Engine) -> None:
    pid = make_production(engine)
    s = _uid(_story(engine, pid))
    r = _uid(_rundown(engine, pid))
    b1, b2 = (_uid(svc.add_block(engine, r, {"title": t}, ME)) for t in ("A", "B"))
    ids = [_uid(svc.add_item(engine, r, {"block_id": b1, "story_id": s}, ME)) for _ in range(3)]  # the same story three times: allowed
    moved = svc.move_item(engine, ids[2], {"position": 0}, ME)
    assert [i["id"] for i in moved] == [str(ids[2]), str(ids[0]), str(ids[1])] and [i["position"] for i in moved] == [0, 1, 2]
    across = svc.move_item(engine, ids[0], {"block_id": b2, "position": 0}, ME)
    assert [i["id"] for i in across] == [str(ids[0])]
    assert [i["position"] for i in svc.get_rundown(engine, r, ME)["blocks"][0]["items"]] == [0, 1]  # the source closed up
    assert [b["id"] for b in svc.move_block(engine, b2, 0, ME)] == [str(b2), str(b1)]
    with pytest.raises(e.RundownPositionInvalid):
        svc.move_item(engine, ids[1], {"position": 5}, ME)


def test_removal_is_logical_and_closes_the_gap(engine: Engine) -> None:
    pid = make_production(engine)
    s = _uid(_story(engine, pid))
    r = _uid(_rundown(engine, pid))
    b = _uid(svc.add_block(engine, r, {"title": "A"}, ME))
    ids = [_uid(svc.add_item(engine, r, {"block_id": b, "story_id": s, "planned_duration_tick": 5}, ME)) for _ in range(3)]
    svc.remove_item(engine, ids[0], ME)
    assert [i["position"] for i in svc.get_rundown(engine, r, ME)["blocks"][0]["items"]] == [0, 1]
    with pytest.raises(e.RundownItemNotFound):
        svc.remove_item(engine, ids[0], ME)
    assert svc.rundown_timing(engine, r, ME)["planned_total_tick"] == 10
    svc.remove_block(engine, b, ME)  # takes its items with it
    assert svc.rundown_timing(engine, r, ME)["item_count"] == 0 and svc.get_rundown(engine, r, ME)["blocks"] == []


def test_an_archived_rundown_cannot_change_and_the_status_comes_from_its_list(engine: Engine) -> None:
    pid = make_production(engine)
    r = _uid(_rundown(engine, pid))
    assert svc.set_rundown_status(engine, r, "on_air_ready", None, ME)["status"] == "on_air_ready"
    with pytest.raises(e.StatusNotInList):
        svc.set_rundown_status(engine, r, "editing", None, ME)
    svc.archive_rundown(engine, r, True, ME)
    with pytest.raises(e.RundownArchived):
        svc.add_block(engine, r, {"title": "A"}, ME)
    with pytest.raises(e.RundownArchived):
        svc.update_rundown(engine, r, 4, {"title": "x"}, ME)


def test_an_item_cannot_mix_rundowns_or_productions(engine: Engine) -> None:
    a, b = make_production(engine, "AAA-1"), make_production(engine, "BBB-1")
    story_b = _uid(_story(engine, b))
    story_a = _uid(_story(engine, a))
    r1, r2 = _uid(_rundown(engine, a)), _uid(_rundown(engine, a, "R2"))
    block1 = _uid(svc.add_block(engine, r1, {"title": "A"}, ME))
    with pytest.raises(e.RundownCrossProduction):
        svc.add_item(engine, r1, {"block_id": block1, "story_id": story_b}, ME)
    with pytest.raises(e.RundownBlockMismatch):
        svc.add_item(engine, r2, {"block_id": block1, "story_id": story_a}, ME)


def test_durations_overflow_is_a_controlled_error(engine: Engine) -> None:
    pid = make_production(engine)
    s = _uid(_story(engine, pid))
    r = _uid(_rundown(engine, pid))
    b = _uid(svc.add_block(engine, r, {"title": "A"}, ME))
    svc.add_item(engine, r, {"block_id": b, "story_id": s, "planned_duration_tick": 2**63 - 1}, ME)
    with pytest.raises(e.RundownDurationOverflow):
        svc.add_item(engine, r, {"block_id": b, "story_id": s, "planned_duration_tick": 1}, ME)
    assert count(engine, "rundown_item") == 1  # the failed add left nothing behind
