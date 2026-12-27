"""BacklotHub step 27 (RS-G2 sections 3 and 4), RS-1: the story and rundown tables, the database-enforced rules, the seeded flow."""

from __future__ import annotations

import uuid
from typing import Any

import pytest

pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")

from sqlalchemy import Engine, text  # noqa: E402
from sqlalchemy.exc import DBAPIError  # noqa: E402

from cfa4_backlothub import migrate  # noqa: E402
from cfa4_backlothub.db import schema as t  # noqa: E402
from cfa4_backlothub.db.engine import make_engine  # noqa: E402
from cfa4_backlothub.workflow import definition as wd  # noqa: E402
from backlot_helpers import make_production, sql_rundown, sql_story  # noqa: E402

_TABLES = ("story", "story_version", "rundown", "rundown_block", "rundown_item", "story_link")


def _state(err: DBAPIError) -> str | None:
    return getattr(err.orig, "sqlstate", None)


def _sql(engine: Engine, sql: str, **bind: Any) -> None:
    with engine.begin() as conn:
        conn.execute(text(sql), bind)


def _block(engine: Engine, pid: uuid.UUID, rid: uuid.UUID, position: int | None = 0, title: str = "B") -> uuid.UUID:
    bid = uuid.uuid4()
    _sql(engine, "INSERT INTO backlot.rundown_block (id, production_id, rundown_id, position, title, created_by, updated_by) "
                 "VALUES (:i, :p, :r, :pos, :t, 'x', 'x')", i=bid, p=pid, r=rid, pos=position, t=title)  # fmt: skip
    return bid


def _item(engine: Engine, pid: uuid.UUID, rid: uuid.UUID, bid: uuid.UUID, sid: uuid.UUID, position: int = 0, planned: int = 10) -> uuid.UUID:
    iid = uuid.uuid4()
    _sql(engine, "INSERT INTO backlot.rundown_item (id, production_id, rundown_id, block_id, story_id, position, planned_duration_tick, created_by, updated_by) "
                 "VALUES (:i, :p, :r, :b, :s, :pos, :d, 'x', 'x')", i=iid, p=pid, r=rid, b=bid, s=sid, pos=position, d=planned)  # fmt: skip
    return iid


def test_the_tables_match_the_sqlalchemy_definitions(engine: Engine) -> None:
    with engine.connect() as conn:
        for name in _TABLES:
            cols = {r[0] for r in conn.execute(text("SELECT column_name FROM information_schema.columns WHERE table_schema = 'backlot' AND table_name = :t"), {"t": name})}
            assert cols - {"search_vector"} == {c.name for c in t.metadata.tables[f"backlot.{name}"].columns}, name


def test_migration_up_down_up(info: str) -> None:
    eng = make_engine(info.replace("user=postgres", "user=cfa4_test_app"))
    try:
        migrate.upgrade(eng)
        migrate.downgrade(eng, "0008")
        with eng.connect() as conn:
            assert conn.execute(text("SELECT to_regclass('backlot.story')")).scalar_one() is None
            assert conn.execute(text("SELECT count(*) FROM backlot.status_list WHERE code IN ('story_default', 'rundown_default')")).scalar_one() == 0
            assert conn.execute(text("SELECT count(*) FROM backlot.workflow_definition WHERE target_kind = 'story'")).scalar_one() == 0
        migrate.upgrade(eng)
        with eng.connect() as conn:
            assert conn.execute(text("SELECT count(*) FROM backlot.status s JOIN backlot.status_list l ON l.id = s.status_list_id WHERE l.code = 'story_default'")).scalar_one() == 6
    finally:
        eng.dispose()


def test_the_seeded_story_flow_parses_and_matches_its_status_list(engine: Engine) -> None:
    with engine.connect() as conn:
        raw, digest = conn.execute(text("SELECT definition, digest FROM backlot.workflow_definition WHERE code = 'story_default'")).one()
        codes = [r[0] for r in conn.execute(text("SELECT s.code FROM backlot.status s JOIN backlot.status_list l ON l.id = s.status_list_id WHERE l.code = 'story_default' ORDER BY s.ordinal"))]
    defn = wd.parse(raw)
    assert bytes(digest) == wd.digest(raw)
    assert list(defn.states) == codes == ["planned", "ingesting", "editing", "review", "approved", "delivered"]
    human_only = {tr.command for tr in defn.transitions if tr.human_only}
    assert human_only == {"backlot.story.approve", "backlot.story.request_changes"}


def test_a_status_must_come_from_the_right_list(engine: Engine) -> None:
    pid = make_production(engine)
    sid = sql_story(engine, pid)
    rid = sql_rundown(engine, pid)
    with pytest.raises(DBAPIError) as err:  # a rundown status on a story
        _sql(engine, "UPDATE backlot.story SET status_id = (SELECT s.id FROM backlot.status s JOIN backlot.status_list l ON l.id = s.status_list_id "
                     "WHERE l.code = 'rundown_default' AND s.code = 'done') WHERE id = :i", i=sid)  # fmt: skip
    assert _state(err.value) == "BL303"
    with pytest.raises(DBAPIError) as err:
        _sql(engine, "UPDATE backlot.rundown SET status_id = (SELECT s.id FROM backlot.status s WHERE s.code = 'editing' LIMIT 1) WHERE id = :i", i=rid)
    assert _state(err.value) == "BL303"


def test_rows_stay_in_their_production_and_rundown(engine: Engine) -> None:
    a, b = make_production(engine, "AAA-1"), make_production(engine, "BBB-1")
    story_b = sql_story(engine, b)
    story_a = sql_story(engine, a)
    run_a, run_a2 = sql_rundown(engine, a), sql_rundown(engine, a, "R2")
    block = _block(engine, a, run_a)
    with pytest.raises(DBAPIError) as err:  # the story is in another production
        _item(engine, a, run_a, block, story_b)
    assert _state(err.value) == "BL301"
    with pytest.raises(DBAPIError) as err:  # the block is in another rundown
        _item(engine, a, run_a2, block, story_a)
    assert _state(err.value) == "BL302"
    with pytest.raises(DBAPIError) as err:  # the block says another production than its rundown
        _block(engine, b, run_a)
    assert _state(err.value) == "BL301"


def test_positions_are_unique_but_can_be_swapped_in_one_transaction(engine: Engine) -> None:
    pid = make_production(engine)
    sid, rid = sql_story(engine, pid), sql_rundown(engine, pid)
    block = _block(engine, pid, rid)
    first, second = _item(engine, pid, rid, block, sid, 0), _item(engine, pid, rid, block, sid, 1)
    with pytest.raises(DBAPIError):
        _item(engine, pid, rid, block, sid, 1)
    with engine.begin() as conn:  # the deferred constraint is checked at the commit
        conn.execute(text("UPDATE backlot.rundown_item SET position = 1 WHERE id = :i"), {"i": first})
        conn.execute(text("UPDATE backlot.rundown_item SET position = 0 WHERE id = :i"), {"i": second})
    with pytest.raises(DBAPIError):  # a position and the deletion go together
        _sql(engine, "UPDATE backlot.rundown_item SET deleted_at = now() WHERE id = :i", i=first)
    _sql(engine, "UPDATE backlot.rundown_item SET deleted_at = now(), position = NULL WHERE id = :i", i=first)
    _item(engine, pid, rid, block, sid, 1)  # the freed position is usable again


def test_durations_are_not_negative(engine: Engine) -> None:
    pid = make_production(engine)
    sid, rid = sql_story(engine, pid), sql_rundown(engine, pid)
    block = _block(engine, pid, rid)
    with pytest.raises(DBAPIError):
        _item(engine, pid, rid, block, sid, 0, planned=-1)
    with pytest.raises(DBAPIError):
        _sql(engine, "UPDATE backlot.story SET planned_duration_tick = -5 WHERE id = :i", i=sid)


def test_a_story_version_never_changes(engine: Engine) -> None:
    pid = make_production(engine)
    sid = sql_story(engine, pid)
    _sql(engine, "INSERT INTO backlot.story_version (story_id, version, snapshot, created_by) VALUES (:s, 1, '{}', 'x')", s=sid)
    for sql in ("UPDATE backlot.story_version SET note = 'n'", "DELETE FROM backlot.story_version"):
        with pytest.raises(DBAPIError) as err:
            _sql(engine, sql)
        assert _state(err.value) == "BL304"


def test_a_link_needs_its_digest_exactly_for_a_qc_report(engine: Engine) -> None:
    pid = make_production(engine)
    sid = sql_story(engine, pid)

    def link(kind: str, ref: str, sha: bytes | None) -> None:
        _sql(engine, "INSERT INTO backlot.story_link (id, production_id, story_id, kind, ref_id, ref_sha256, created_by, updated_by) "
                     "VALUES (gen_random_uuid(), :p, :s, :k, :r, :h, 'x', 'x')", p=pid, s=sid, k=kind, r=ref, h=sha)  # fmt: skip

    link("media_item", "m1", None)
    link("qc_report", "q1", b"\x01" * 32)
    for kind, sha in (("qc_report", None), ("media_item", b"\x01" * 32), ("qc_report", b"\x01" * 5), ("nonsense", None)):
        with pytest.raises(DBAPIError):
            link(kind, "z", sha)
    with pytest.raises(DBAPIError):  # the same link twice
        link("media_item", "m1", None)
    _sql(engine, "UPDATE backlot.story_link SET deleted_at = now() WHERE ref_id = 'm1'")
    link("media_item", "m1", None)  # after a removal it can be added again
