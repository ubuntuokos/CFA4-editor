"""BacklotHub step 6 (G2-06), DB-1/DB-2: the Production Dashboard: schema, tiles, drill-down equality, summary, layouts."""

from __future__ import annotations

import uuid
from datetime import date, timedelta
from typing import Any

import pytest

pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")

from sqlalchemy import Engine, text  # noqa: E402

from cfa4_backlothub import commands, migrate  # noqa: E402
from cfa4_backlothub.dashboard import tiles as tl  # noqa: E402
from cfa4_backlothub.structure import entities as ent  # noqa: E402
from cfa4_backlothub.task import person as pe  # noqa: E402
from cfa4_backlothub.task import tasks as tk  # noqa: E402
from backlot_helpers import ME, OTHER, make_production, sql_task  # noqa: E402

TODAY = date.today()


def run(engine: Engine, command: str, params: dict[str, Any] | None = None, actor: Any = ME) -> dict[str, Any]:
    return commands.run_command(engine, command, params or {}, actor)


def ok(engine: Engine, command: str, params: dict[str, Any] | None = None, actor: Any = ME) -> Any:
    out = run(engine, command, params, actor)
    assert out["ok"], out
    return out["result"]


def _status(engine: Engine, tid: uuid.UUID, code: str) -> None:
    with engine.begin() as conn:
        conn.execute(
            text("UPDATE backlot.task SET status_id = (SELECT s.id FROM backlot.status s JOIN backlot.status_list l ON l.id = s.status_list_id "
                 "WHERE l.code = 'task_default' AND s.code = :c) WHERE id = :t"),
            {"c": code, "t": tid},
        )  # fmt: skip


def _world(engine: Engine) -> tuple[uuid.UUID, dict[str, uuid.UUID]]:
    """Two sequences with shots, tasks of several types, statuses and due dates, one retired task."""
    pid = make_production(engine)
    ids: dict[str, uuid.UUID] = {}
    for code in ("SQ010", "SQ020"):
        s = ent.create_entity(engine, pid, {"type": "sequence", "code": code, "name": code}, ME)
        ids[code] = uuid.UUID(s["id"])
        scene = ent.create_entity(engine, pid, {"type": "scene", "code": f"SC_{code}", "name": "sc", "parent_id": ids[code]}, ME)
        ids[f"SC_{code}"] = uuid.UUID(scene["id"])
        for n in (1, 2):
            shot = ent.create_entity(engine, pid, {"type": "shot", "code": f"{code}_{n}", "name": "s", "parent_id": ids[f"SC_{code}"], "frame_in": 0, "frame_out": 23}, ME)
            ids[f"{code}_{n}"] = uuid.UUID(shot["id"])
    day = timedelta(days=1)
    t1 = sql_task(engine, pid, "late anim", entity=ids["SQ010_1"], task_type="animation", due_date=TODAY - 3 * day)
    t2 = sql_task(engine, pid, "late comp done", entity=ids["SQ010_1"], task_type="compositing", due_date=TODAY - 2 * day)
    _status(engine, t2, "done")
    t3 = sql_task(engine, pid, "soon", entity=ids["SQ010_2"], task_type="animation", due_date=TODAY + 2 * day)
    t4 = sql_task(engine, pid, "far", entity=ids["SQ020_1"], task_type="sound", due_date=TODAY + 30 * day)
    t5 = sql_task(engine, pid, "omitted", entity=ids["SQ020_1"], task_type="sound", due_date=TODAY - day)
    _status(engine, t5, "omitted")
    t6 = sql_task(engine, pid, "no date", entity=ids["SQ020_2"])
    t7 = sql_task(engine, pid, "retired late", entity=ids["SQ020_2"], due_date=TODAY - day)
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.task SET retired_at = now() WHERE id = :t"), {"t": t7})
    ids.update(t1=t1, t2=t2, t3=t3, t4=t4, t5=t5, t6=t6, t7=t7)
    return pid, ids


def test_the_schema_goes_up_and_down(info: str) -> None:
    pytest.importorskip("alembic")
    from cfa4_backlothub.db.engine import make_engine

    eng = make_engine(info.replace("user=postgres", "user=cfa4_test_app"))
    try:
        migrate.upgrade(eng)
        assert migrate.current(eng) == migrate.head() == "0007"
        migrate.downgrade(eng, "0006")
        with eng.connect() as conn:
            assert conn.execute(text("SELECT to_regclass('backlot.dashboard_layout')")).scalar_one() is None
            assert conn.execute(text("SELECT to_regclass('backlot.task_overdue')")).scalar_one() is None
        migrate.upgrade(eng)
        assert migrate.current(eng) == "0007"
    finally:
        eng.dispose()


def test_the_overdue_view_and_the_task_list_say_the_same(engine: Engine) -> None:
    pid, ids = _world(engine)
    with engine.connect() as conn:
        view = {r[0] for r in conn.execute(text("SELECT id FROM backlot.task_overdue WHERE production_id = :p"), {"p": pid})}
    listed = ok(engine, "backlot.task.list", {"production_id": pid, "overdue": True, "limit": 500})["tasks"]
    assert view == {uuid.UUID(t["id"]) for t in listed} == {ids["t1"]}  # not the finished, the omitted or the retired one


def test_the_tiles_are_described_and_an_unknown_tile_is_refused(engine: Engine) -> None:
    pid, _ = _world(engine)
    described = ok(engine, "backlot.dashboard.tiles")["tiles"]
    assert {t["tile_id"] for t in described} == set(tl.TILES)
    out = run(engine, "backlot.dashboard.tile", {"tile_id": "nope", "production_id": pid})
    assert (out["ok"], out["code"]) == (False, "DASHBOARD_TILE_UNKNOWN")
    bad = run(engine, "backlot.dashboard.tile", {"tile_id": "tasks.overdue", "production_id": pid, "params": {"zzz": 1}})
    assert (bad["ok"], bad["code"]) == (False, "INPUT_INVALID")


def test_the_matrix_counts_equal_the_drill_down_lists(engine: Engine) -> None:
    pid, ids = _world(engine)
    flat = ok(engine, "backlot.dashboard.tile", {"tile_id": "tasks.matrix", "production_id": pid})
    cells = flat["data"]["rows"][0]["cells"]
    assert sum(sum(c.values()) for c in cells.values()) == 6  # the retired task is not counted
    for task_type, by_category in cells.items():
        for category, n in by_category.items():
            got = ok(engine, "backlot.task.list", {"production_id": pid, "task_type": task_type, "status_category": category, "limit": 500})["total"]
            assert got == n, (task_type, category)
    per_sequence = ok(engine, "backlot.dashboard.tile", {"tile_id": "tasks.matrix", "production_id": pid, "params": {"entity_type": "sequence"}})
    rows = {r["entity"]["code"]: r for r in per_sequence["data"]["rows"]}
    assert set(rows) == {"SQ010", "SQ020"}
    for code, row in rows.items():
        for task_type, by_category in row["cells"].items():
            for category, n in by_category.items():
                got = ok(engine, "backlot.task.list", {"production_id": pid, "under_entity_id": row["entity"]["id"], "task_type": task_type,
                                                        "status_category": category, "limit": 500})["total"]
                assert got == n, (code, task_type, category)


def test_overdue_due_soon_and_mine_equal_their_drill_downs(engine: Engine) -> None:
    pid, ids = _world(engine)
    me = pe.create(engine, {"display_name": "Me", "os_user_ref": ME.ref}, ME)
    tk.assign(engine, ids["t3"], uuid.UUID(me["id"]), "assignee", ME)
    tk.assign(engine, ids["t1"], uuid.UUID(me["id"]), "assignee", ME)
    for tile_id, expected in (("tasks.overdue", {ids["t1"]}), ("tasks.due_soon", {ids["t3"]}), ("tasks.mine", {ids["t1"], ids["t3"]})):
        out = ok(engine, "backlot.dashboard.tile", {"tile_id": tile_id, "production_id": pid})
        assert {uuid.UUID(x["id"]) for x in out["data"]["tasks"]} == expected, tile_id
        drill = out["drill"]
        listed = ok(engine, drill["command"], {**drill["params"], "limit": 500})
        assert listed["total"] == out["data"]["total"] == len(expected), tile_id


def test_progress_counts_finished_over_all_but_cancelled(engine: Engine) -> None:
    pid, ids = _world(engine)
    out = ok(engine, "backlot.dashboard.tile", {"tile_id": "entities.progress", "production_id": pid})
    by = {e["entity"]["code"]: e for e in out["data"]["entities"]}
    assert (by["SQ010"]["total"], by["SQ010"]["closed"], by["SQ010"]["percent"]) == (3, 1, 33.3)
    assert (by["SQ020"]["total"], by["SQ020"]["cancelled"], by["SQ020"]["percent"]) == (3, 1, 0.0)
    for item in by.values():
        d = item["drill"]
        assert ok(engine, d["command"], {**d["params"], "limit": 500})["total"] == item["total"]
    below = ok(engine, "backlot.dashboard.tile", {"tile_id": "entities.progress", "production_id": pid, "params": {"entity_id": str(ids["SC_SQ010"])}})
    assert {e["entity"]["code"] for e in below["data"]["entities"]} == {"SQ010_1", "SQ010_2"}
    foreign = run(engine, "backlot.dashboard.tile", {"tile_id": "entities.progress", "production_id": pid, "params": {"entity_id": str(uuid.uuid4())}})
    assert foreign["code"] == "INPUT_INVALID"


def test_the_overview_status_milestones_and_recent_changes(engine: Engine) -> None:
    pid, ids = _world(engine)
    ok(engine, "backlot.production.milestone.add", {"production_id": pid, "name": "Lock", "due_date": str(TODAY + timedelta(days=9))})
    ok(engine, "backlot.production.milestone.add", {"production_id": pid, "name": "Old", "due_date": str(TODAY - timedelta(days=9))})
    other = make_production(engine, "FILM-2")
    ov = ok(engine, "backlot.dashboard.tile", {"tile_id": "production.overview"})["data"]["productions"]
    mine = {p["code"]: p for p in ov}
    assert set(mine) == {"FILM-1", "FILM-2"}
    assert (mine["FILM-1"]["next_milestone"], mine["FILM-1"]["late_milestones"], mine["FILM-1"]["overdue_tasks"], mine["FILM-1"]["open_tasks"]) == (
        str(TODAY + timedelta(days=9)), 1, 1, 4)
    assert ok(engine, "backlot.dashboard.tile", {"tile_id": "production.overview"}, OTHER)["data"]["productions"] == []  # only the productions one belongs to
    st = ok(engine, "backlot.dashboard.tile", {"tile_id": "production.status", "production_id": pid})["data"]
    assert [m["name"] for m in st["milestones"]] == ["Lock", "Old"]
    up = ok(engine, "backlot.dashboard.tile", {"tile_id": "milestones.upcoming", "production_id": pid})["data"]["milestones"]
    assert [(m["name"], m["late"]) for m in up] == [("Old", True), ("Lock", False)]
    recent = ok(engine, "backlot.dashboard.tile", {"tile_id": "changes.recent", "production_id": pid, "params": {"limit": 3}})["data"]["changes"]
    assert len(recent) == 3 and recent[0]["seq"] > recent[1]["seq"] > recent[2]["seq"]
    assert recent[0]["action"] == "production.milestone.added"
    assert other != pid


def test_a_foreign_or_unknown_production_is_refused(engine: Engine) -> None:
    pid, _ = _world(engine)
    denied = run(engine, "backlot.dashboard.tile", {"tile_id": "tasks.overdue", "production_id": pid}, OTHER)
    assert (denied["ok"], denied["code"]) == (False, "PERMISSION_DENIED")
    assert run(engine, "backlot.dashboard.summary", {"production_id": uuid.uuid4()})["code"] == "PRODUCTION_NOT_FOUND"
    assert run(engine, "backlot.dashboard.summary", {"production_id": pid}, OTHER)["code"] == "PERMISSION_DENIED"
    assert run(engine, "backlot.dashboard.tile", {"tile_id": "tasks.overdue"})["code"] == "INPUT_INVALID"  # a production tile needs its production


def test_an_empty_production_has_zero_tiles_not_errors(engine: Engine) -> None:
    pid = make_production(engine)
    summary = ok(engine, "backlot.dashboard.summary", {"production_id": pid})
    assert set(summary["tiles"]) == set(tl.SUMMARY_TILES)
    assert all(t["ok"] for t in summary["tiles"].values()), summary
    assert summary["tiles"]["tasks.overdue"]["data"] == {"total": 0, "tasks": []}
    assert summary["tiles"]["tasks.matrix"]["data"]["rows"] == []


def test_one_failing_tile_does_not_take_the_others_down(engine: Engine, monkeypatch: pytest.MonkeyPatch) -> None:
    pid, _ = _world(engine)

    def boom(*_a: Any, **_k: Any) -> dict[str, Any]:
        raise RuntimeError("secret internals")

    monkeypatch.setitem(tl.TILES, "tasks.mine", tl.Tile("tasks.mine", "x", "production", (), boom))
    summary = ok(engine, "backlot.dashboard.summary", {"production_id": pid})
    assert summary["tiles"]["tasks.mine"] == {"ok": False, "code": "DASHBOARD_TILE_FAILED", "detail": "RuntimeError"}  # no message leaks
    assert summary["tiles"]["tasks.overdue"]["ok"] and summary["tiles"]["production.status"]["ok"]


def test_the_change_signal_follows_the_audit_chain(engine: Engine) -> None:
    pid = make_production(engine)
    first = ok(engine, "backlot.dashboard.changed", {})
    assert first["changed"] is True and first["seq"] >= 1
    assert ok(engine, "backlot.dashboard.changed", {"since_seq": first["seq"]})["changed"] is False
    sql_task(engine, pid)  # straight SQL writes no audit event: the signal stays (and the tiles' own queries still see it)
    assert ok(engine, "backlot.dashboard.changed", {"since_seq": first["seq"]})["changed"] is False
    tk.create_task(engine, pid, {"title": "via the service"}, ME)
    assert ok(engine, "backlot.dashboard.changed", {"since_seq": first["seq"]})["changed"] is True


# ---------------------------------------------------------------- layouts


def _cell(tile_id: str = "tasks.overdue", **kw: Any) -> dict[str, Any]:
    return {"tile_id": tile_id, "x": 0, "y": 0, "w": 6, "h": 4, "params": {}, **kw}


def test_the_built_in_views_show_until_the_person_saves_their_own(engine: Engine) -> None:
    pid = make_production(engine)
    over = ok(engine, "backlot.dashboard.layout.list", {})
    assert len(over) == 1 and over[0]["builtin"] and over[0]["layout"][0]["tile_id"] == "production.overview"
    prod = ok(engine, "backlot.dashboard.layout.list", {"production_id": pid})
    assert prod[0]["builtin"] and {c["tile_id"] for c in prod[0]["layout"]} == set(tl.SUMMARY_TILES)
    assert run(engine, "backlot.dashboard.layout.list", {"production_id": pid}, OTHER)["code"] == "PERMISSION_DENIED"


def test_layouts_are_saved_changed_defaulted_and_deleted_per_person(engine: Engine) -> None:
    pid = make_production(engine)
    a = ok(engine, "backlot.dashboard.layout.save", {"name": "Mine", "layout": [_cell()], "production_id": pid})
    assert a["row_version"] == 1 and not a["is_default"] and a["layout"] == [_cell()]
    again = run(engine, "backlot.dashboard.layout.save", {"name": "Mine", "layout": [_cell()], "production_id": pid})
    assert again["code"] == "DASHBOARD_LAYOUT_INVALID"  # the name is taken in this scope
    b = ok(engine, "backlot.dashboard.layout.save", {"name": "Other", "layout": [_cell("tasks.mine")], "production_id": pid})
    upd = ok(engine, "backlot.dashboard.layout.save", {"id": a["id"], "row_version": 1, "name": "Mine v2", "layout": [_cell(), _cell("changes.recent", y=4)], "production_id": pid})
    assert upd["row_version"] == 2 and len(upd["layout"]) == 2
    assert run(engine, "backlot.dashboard.layout.save", {"id": a["id"], "row_version": 1, "name": "x", "layout": [], "production_id": pid})["code"] == "CONFLICT_STALE_VERSION"
    ok(engine, "backlot.dashboard.layout.set_default", {"id": a["id"]})
    ok(engine, "backlot.dashboard.layout.set_default", {"id": b["id"]})  # the previous default is released
    listed = ok(engine, "backlot.dashboard.layout.list", {"production_id": pid})
    assert [(v["name"], v["is_default"]) for v in listed] == [("Other", True), ("Mine v2", False)]
    # another person neither sees nor changes them
    assert ok(engine, "backlot.dashboard.layout.list", {}, OTHER)[0]["builtin"]
    assert run(engine, "backlot.dashboard.layout.delete", {"id": a["id"]}, OTHER)["code"] == "DASHBOARD_LAYOUT_NOT_FOUND"
    assert ok(engine, "backlot.dashboard.layout.delete", {"id": a["id"]})["deleted"] is True
    assert [v["name"] for v in ok(engine, "backlot.dashboard.layout.list", {"production_id": pid})] == ["Other"]


def test_a_layout_is_validated(engine: Engine) -> None:
    pid = make_production(engine)

    def save(layout: Any) -> dict[str, Any]:
        return run(engine, "backlot.dashboard.layout.save", {"name": uuid.uuid4().hex, "layout": layout, "production_id": pid})

    assert save([_cell("no.such")])["code"] == "DASHBOARD_TILE_UNKNOWN"
    for bad in ([{"x": 1}], [_cell(w=0)], [_cell(x=20, w=8)], [_cell(x=-1)], [_cell(h=True)], [_cell(extra=1)], [_cell(params="x")], [_cell()] * 61, ["tile"]):
        assert save(bad)["code"] == "DASHBOARD_LAYOUT_INVALID", bad
    assert run(engine, "backlot.dashboard.layout.save", {"name": "n", "layout": {"a": 1}, "production_id": pid})["code"] == "INPUT_INVALID"  # not a list at all
    assert save([])["ok"]  # an empty view is fine


def test_a_tile_that_disappeared_is_left_out_with_a_warning(engine: Engine) -> None:
    pid = make_production(engine)
    saved = ok(engine, "backlot.dashboard.layout.save", {"name": "Old", "layout": [_cell()], "production_id": pid})
    with engine.begin() as conn:  # a later release dropped a tile: the stored view still names it
        conn.execute(text("UPDATE backlot.dashboard_layout SET layout = CAST(:l AS jsonb) WHERE id = :i"),
                     {"l": '[{"tile_id": "tasks.overdue", "x": 0, "y": 0, "w": 6, "h": 4}, {"tile_id": "gone.tile", "x": 6, "y": 0, "w": 6, "h": 4}]', "i": saved["id"]})  # fmt: skip
    view = ok(engine, "backlot.dashboard.layout.list", {"production_id": pid})[0]
    assert [c["tile_id"] for c in view["layout"]] == ["tasks.overdue"]
    assert view["warnings"] == [{"code": "DASHBOARD_TILE_UNKNOWN", "tile_id": "gone.tile"}]
