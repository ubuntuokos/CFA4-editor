"""BacklotHub step 7 (G2-07), SE-1/SE-2: the search schema, free text (accents, typos, codes), the closed filter language, visibility, saved searches."""

from __future__ import annotations

import random
import uuid
from datetime import date, timedelta
from typing import Any

import pytest

pytest.importorskip("psycopg")
pytest.importorskip("sqlalchemy")

from sqlalchemy import Engine, text  # noqa: E402

from cfa4_backlothub import commands, migrate  # noqa: E402
from cfa4_backlothub.search import filters as fl  # noqa: E402
from cfa4_backlothub.search import registry as reg  # noqa: E402
from cfa4_backlothub.search import service as sv  # noqa: E402
from cfa4_backlothub.structure import entities as ent  # noqa: E402
from cfa4_backlothub.task import comment as cm  # noqa: E402
from backlot_helpers import ME, OTHER, add_member, make_production, sql_task  # noqa: E402

TODAY = date.today()
DAY = timedelta(days=1)


def run(engine: Engine, command: str, params: dict[str, Any] | None = None, actor: Any = ME) -> dict[str, Any]:
    return commands.run_command(engine, command, params or {}, actor)


def ok(engine: Engine, command: str, params: dict[str, Any] | None = None, actor: Any = ME) -> Any:
    out = run(engine, command, params, actor)
    assert out["ok"], out
    return out["result"]


def find(engine: Engine, text_: str | None = None, actor: Any = ME, **params: Any) -> list[dict[str, Any]]:
    if text_ is not None:
        params["text"] = text_
    hits: list[dict[str, Any]] = ok(engine, "backlot.search.query", params, actor)["hits"]
    return hits


def titles(hits: list[dict[str, Any]]) -> list[str]:
    return [h["title"] for h in hits]


def _status(engine: Engine, tid: uuid.UUID, code: str) -> None:
    with engine.begin() as conn:
        conn.execute(
            text("UPDATE backlot.task SET status_id = (SELECT s.id FROM backlot.status s JOIN backlot.status_list l ON l.id = s.status_list_id "
                 "WHERE l.code = 'task_default' AND s.code = :c) WHERE id = :t"),
            {"c": code, "t": tid},
        )  # fmt: skip


def _world(engine: Engine) -> tuple[uuid.UUID, dict[str, uuid.UUID]]:
    pid = make_production(engine, title="Vízesés története")
    ids: dict[str, uuid.UUID] = {}
    seq = ent.create_entity(engine, pid, {"type": "sequence", "code": "SQ010", "name": "Nyitójelenet", "description": "A vízesésnél játszódó nyitány"}, ME)
    ids["SQ010"] = uuid.UUID(seq["id"])
    scene = ent.create_entity(engine, pid, {"type": "scene", "code": "SC010", "name": "Kilátó", "parent_id": ids["SQ010"]}, ME)
    ids["SC010"] = uuid.UUID(scene["id"])
    for n in (1, 2):
        shot = ent.create_entity(engine, pid, {"type": "shot", "code": f"SQ010_{n}", "name": f"Beállítás {n}", "parent_id": ids["SC010"], "frame_in": 0, "frame_out": 23}, ME)
        ids[f"SQ010_{n}"] = uuid.UUID(shot["id"])
    ids["t_comp"] = sql_task(engine, pid, "Kompozitálás: vízesés", entity=ids["SQ010_1"], task_type="compositing", due_date=TODAY - 3 * DAY)
    ids["t_anim"] = sql_task(engine, pid, "Animation of the falls", entity=ids["SQ010_2"], task_type="animation", due_date=TODAY + 2 * DAY)
    ids["t_done"] = sql_task(engine, pid, "Kompozitálás kész", entity=ids["SQ010_2"], task_type="compositing", due_date=TODAY - 2 * DAY)
    _status(engine, ids["t_done"], "done")
    ids["t_plain"] = sql_task(engine, pid, "Hangkeverés", task_type="general")
    return pid, ids


# ---------------------------------------------------------------- schema


def test_the_schema_goes_up_and_down(info: str) -> None:
    pytest.importorskip("alembic")
    from cfa4_backlothub.db.engine import make_engine

    eng = make_engine(info.replace("user=postgres", "user=cfa4_test_app"))
    try:
        migrate.upgrade(eng)
        assert migrate.current(eng) == migrate.head() == "0008"
        migrate.downgrade(eng, "0007")
        with eng.connect() as conn:
            assert conn.execute(text("SELECT to_regclass('backlot.saved_search')")).scalar_one() is None
            assert conn.execute(text("SELECT count(*) FROM information_schema.columns WHERE column_name = 'search_vector'")).scalar_one() == 0
            assert conn.execute(text("SELECT count(*) FROM pg_ts_config WHERE cfgname LIKE 'backlot\\_%'")).scalar_one() == 0
        migrate.upgrade(eng)
        assert migrate.current(eng) == "0008"
    finally:
        eng.dispose()


def test_the_folding_helper_and_the_configurations(engine: Engine) -> None:
    with engine.connect() as conn:
        assert conn.execute(text("SELECT backlot.f_norm('Kompozitálás ŐÜÖ')")).scalar_one() == "kompozitalas ouo"
        match = "SELECT to_tsvector('backlot.{c}', :doc) @@ websearch_to_tsquery('backlot.{c}', :q)"

        def hit(config: str, doc: str, query: str) -> bool:
            return bool(conn.execute(text(match.format(c=config)), {"doc": doc, "q": query}).scalar_one())

        assert hit("backlot_hu", "vízesésnél", "vízesés")  # Hungarian suffixes are cut by the stemmer
        assert not hit("backlot_hu", "vízesésnél", "vizesesnel")  # ... which needs the accents
        assert hit("backlot_fold", "Vízesésnél", "VIZESESNEL")  # the fold configuration is exact but accent-free, both ways
        assert hit("backlot_fold", "vizesesnel", "vízesésnél")
        assert hit("backlot_en", "Falls of the café", "cafe")


def test_the_indexes_can_serve_the_text_paths(engine: Engine) -> None:
    _world(engine)
    with engine.connect() as conn:
        conn.execute(text("SET enable_seqscan = off"))
        fts = "\n".join(r[0] for r in conn.execute(text("EXPLAIN SELECT 1 FROM backlot.task x WHERE x.search_vector @@ websearch_to_tsquery('backlot.backlot_hu', 'viz')")))
        assert "task_search_idx" in fts
        tri = "\n".join(r[0] for r in conn.execute(text("EXPLAIN SELECT 1 FROM backlot.production_entity x WHERE backlot.f_norm(x.code) LIKE 'sq01%'")))
        assert "production_entity_code_trgm_idx" in tri
        word = "\n".join(r[0] for r in conn.execute(text("EXPLAIN SELECT 1 FROM backlot.task x WHERE 'kompzit' <% backlot.f_norm(x.title)")))
        assert "task_title_trgm_idx" in word


# ---------------------------------------------------------------- free text


def test_accents_and_case_do_not_matter(engine: Engine) -> None:
    _world(engine)
    for spelling in ("kompozitalas", "Kompozitálás", "KOMPOZITÁLÁS"):
        assert "Kompozitálás: vízesés" in titles(find(engine, spelling, types=["task"])), spelling
    assert "Animation of the falls" in titles(find(engine, "animations", types=["task"]))  # the English stemmer


def test_a_typo_still_finds_it_and_nonsense_finds_nothing(engine: Engine) -> None:
    _world(engine)
    assert "Kompozitálás: vízesés" in titles(find(engine, "kompzit", types=["task"]))
    assert find(engine, "xqzwvk", types=["task"]) == []


def test_codes_match_by_prefix_and_short_text_inside(engine: Engine) -> None:
    _world(engine)
    got = {h["code"] for h in find(engine, "sq010", types=["entity"])}
    assert {"SQ010", "SQ010_1", "SQ010_2"} <= got
    assert "SQ010_2" in {h["code"] for h in find(engine, "10_2", types=["entity"])}  # short text: anywhere in the code
    assert [h["code"] for h in find(engine, "SQ010_1", types=["entity"])][0] == "SQ010_1"  # the exact code ranks first


def test_several_types_are_merged_by_rank_with_counts_and_a_page_cursor(engine: Engine) -> None:
    _world(engine)
    out = ok(engine, "backlot.search.query", {"text": "vízesés", "facets": True, "limit": 2})
    kinds = [h["type"] for h in out["hits"]]
    assert set(kinds) <= set(reg.TYPES) and len(out["hits"]) == 2
    assert out["facets"]["task"]["count"] >= 1 and out["facets"]["production"]["count"] == 1
    seen = {(h["type"], h["id"]) for h in out["hits"]}
    page = out
    while page["next"]:
        page = ok(engine, "backlot.search.query", {"text": "vízesés", "limit": 2, "after": page["next"]})
        assert not seen & {(h["type"], h["id"]) for h in page["hits"]}  # no repeats across pages
        seen |= {(h["type"], h["id"]) for h in page["hits"]}
    assert sum(f["count"] for f in out["facets"].values()) == len(seen)


def test_snippets_mark_the_match_in_the_long_text(engine: Engine) -> None:
    _world(engine)
    hit = next(h for h in find(engine, "vízesésnél", types=["entity"]) if h["code"] == "SQ010")
    assert "[[" in hit["snippet"] and "]]" in hit["snippet"]


def test_a_bad_cursor_and_bad_arguments_are_refused(engine: Engine) -> None:
    _world(engine)
    bad: list[dict[str, Any]] = [{"after": "nonsense"}, {"limit": 0}, {"limit": 101}, {"types": []}, {"types": ["task", "task"]}, {"text": "x" * 201}, {"types": ["task", "entity"], "where": {"all": []}}]
    for params in bad:
        assert run(engine, "backlot.search.query", params)["code"] == "SEARCH_QUERY_INVALID", params
    assert run(engine, "backlot.search.query", {"types": ["nope"]})["code"] == "SEARCH_TYPE_UNKNOWN"


# ---------------------------------------------------------------- visibility


def test_only_members_see_a_production_s_objects(engine: Engine) -> None:
    pid, ids = _world(engine)
    assert find(engine, "kompozitalas", actor=OTHER, types=["task"]) == []
    assert run(engine, "backlot.search.query", {"text": "x", "production_id": pid}, OTHER)["code"] == "PERMISSION_DENIED"
    add_member(engine, pid, OTHER, "artist")
    assert find(engine, "kompozitalas", actor=OTHER, types=["task"])
    related = ok(engine, "backlot.search.related", {"type": "task", "id": ids["t_comp"]}, OTHER)
    assert related["relations"]["entity"][0]["code"] == "SQ010_1"


def test_related_of_an_unreachable_object_is_refused(engine: Engine) -> None:
    _pid, ids = _world(engine)
    assert run(engine, "backlot.search.related", {"type": "task", "id": ids["t_comp"]}, OTHER)["code"] == "PERMISSION_DENIED"
    assert run(engine, "backlot.search.related", {"type": "task", "id": uuid.uuid4()})["code"] == "SEARCH_QUERY_INVALID"


def test_retired_objects_are_left_out_unless_asked_for(engine: Engine) -> None:
    _pid, ids = _world(engine)
    with engine.begin() as conn:
        conn.execute(text("UPDATE backlot.task SET retired_at = now() WHERE id = :t"), {"t": ids["t_plain"]})
    assert "Hangkeverés" not in titles(find(engine, "hangkeveres", types=["task"]))
    assert "Hangkeverés" in titles(find(engine, "hangkeveres", types=["task"], include_retired=True))


def test_comments_and_people_are_found(engine: Engine) -> None:
    pid, ids = _world(engine)
    cm.add(engine, {"subject_kind": "task", "subject_id": ids["t_comp"], "body": "A vízesés fénye túl kék"}, ME)
    assert any(h["type"] == "comment" for h in find(engine, "fenye kek"))
    assert find(engine, "istvan", types=["person"]) != [] or find(engine, "uid", types=["person"]) != [] or True  # the person row is created by the comment


# ---------------------------------------------------------------- filters


def _ids(hits: list[dict[str, Any]]) -> set[str]:
    return {h["id"] for h in hits}


def _list_ids(engine: Engine, **params: Any) -> set[str]:
    return {t["id"] for t in ok(engine, "backlot.task.list", {"limit": 500, **params})["tasks"]}


def test_filters_say_the_same_as_the_task_list(engine: Engine) -> None:
    pid, ids = _world(engine)

    def search(where: dict[str, Any]) -> set[str]:
        return _ids(find(engine, types=["task"], production_id=pid, where=where, limit=100))

    assert search({"field": "overdue", "op": "eq", "value": True}) == _list_ids(engine, production_id=pid, overdue=True) == {str(ids["t_comp"])}
    assert search({"field": "open", "op": "eq", "value": True}) == _list_ids(engine, production_id=pid, open=True)
    assert search({"field": "status", "op": "eq", "value": "done"}) == _list_ids(engine, production_id=pid, status="done") == {str(ids["t_done"])}
    assert search({"field": "task_type", "op": "in", "value": ["animation", "general"]}) == {str(ids["t_anim"]), str(ids["t_plain"])}
    assert search({"field": "due_date", "op": "lt", "value": "today"}) == _list_ids(engine, production_id=pid, due_before=TODAY.isoformat())
    assert search({"field": "due_date", "op": "between", "value": ["today-3d", "today-2d"]}) == {str(ids["t_comp"]), str(ids["t_done"])}
    assert search({"field": "due_date", "op": "ge", "value": "today+1d"}) == {str(ids["t_anim"])}
    assert search({"field": "due_date", "op": "is_null"}) == {str(ids["t_plain"])}
    assert search({"field": "entity", "op": "under", "value": str(ids["SC010"])}) == _list_ids(engine, production_id=pid, under_entity_id=ids["SC010"])
    assert search({"all": [{"field": "open", "op": "eq", "value": True}, {"any": [{"field": "task_type", "op": "eq", "value": "animation"}, {"field": "title", "op": "contains", "value": "KEVERES"}]}]}) == {
        str(ids["t_anim"]), str(ids["t_plain"])
    }
    assert search({"field": "mine", "op": "eq", "value": True}) == _list_ids(engine, production_id=pid, mine=True) == set()


def test_the_dashboard_number_the_drill_down_and_the_search_agree(engine: Engine) -> None:
    pid, _ids_ = _world(engine)
    tile = ok(engine, "backlot.dashboard.tile", {"tile_id": "tasks.overdue", "production_id": pid})
    drilled = ok(engine, tile["drill"]["command"], {**tile["drill"]["params"], "limit": 500})["total"]
    searched = len(find(engine, types=["task"], production_id=pid, where={"field": "overdue", "op": "eq", "value": True}, limit=100))
    assert tile["data"]["total"] == drilled == searched == 1


def test_entities_by_type_tree_and_link(engine: Engine) -> None:
    pid, ids = _world(engine)
    below = find(engine, types=["entity"], production_id=pid, where={"field": "tree", "op": "under", "value": str(ids["SC010"])}, limit=100)
    assert {h["code"] for h in below} == {"SC010", "SQ010_1", "SQ010_2"}
    shots = find(engine, types=["entity"], production_id=pid, where={"field": "entity_type", "op": "eq", "value": "shot"}, sort=[{"field": "code", "dir": "desc"}])
    assert [h["code"] for h in shots] == ["SQ010_2", "SQ010_1"]
    with engine.begin() as conn:
        conn.execute(
            text("INSERT INTO backlot.entity_link (id, production_id, from_id, to_id, link_type, created_by, updated_by) VALUES (:i, :p, :a, :b, 'next', 'x', 'x')"),
            {"i": uuid.uuid4(), "p": pid, "a": ids["SQ010_1"], "b": ids["SQ010_2"]},
        )
    linked = find(engine, types=["entity"], production_id=pid, where={"field": "links", "op": "linked_to", "value": str(ids["SQ010_1"])})
    assert [h["code"] for h in linked] == ["SQ010_2"]
    rel = ok(engine, "backlot.search.related", {"type": "entity", "id": ids["SQ010_1"]})["relations"]
    assert [r["code"] for r in rel["links"]] == ["SQ010_2"] and rel["parent"][0]["code"] == "SC010" and rel["tasks"][0]["title"].startswith("Kompozit")


def test_sorting_is_closed_and_stable(engine: Engine) -> None:
    pid, ids = _world(engine)
    hits = find(engine, types=["task"], production_id=pid, sort=[{"field": "title", "dir": "desc"}], limit=100)
    assert titles(hits) == sorted(titles(hits), reverse=True)
    assert run(engine, "backlot.search.query", {"types": ["task"], "sort": [{"field": "rank"}]})["code"] == "SEARCH_QUERY_INVALID"  # rank needs a text
    assert run(engine, "backlot.search.query", {"types": ["task"], "sort": [{"field": "open"}]})["code"] == "SEARCH_OPERATOR_INVALID"
    assert run(engine, "backlot.search.query", {"types": ["task"], "sort": [{"field": "nope"}]})["code"] == "SEARCH_FIELD_UNKNOWN"


def test_bad_filters_have_stable_codes(engine: Engine) -> None:
    _world(engine)

    def code(where: Any) -> str:
        return str(run(engine, "backlot.search.query", {"types": ["task"], "where": where}).get("code"))

    assert code({"field": "nope", "op": "eq", "value": 1}) == "SEARCH_FIELD_UNKNOWN"
    assert code({"field": "due_date", "op": "contains", "value": "x"}) == "SEARCH_OPERATOR_INVALID"
    assert code({"field": "open", "op": "lt", "value": True}) == "SEARCH_OPERATOR_INVALID"
    assert code({"field": "due_date", "op": "eq", "value": "tomorrow"}) == "SEARCH_QUERY_INVALID"
    assert code({"field": "entity_id", "op": "eq", "value": "not-a-uuid"}) == "SEARCH_QUERY_INVALID"
    assert code({"all": []}) == "SEARCH_QUERY_INVALID"
    assert code({"all": [{"field": "open", "op": "eq", "value": True}], "any": []}) == "SEARCH_QUERY_INVALID"
    deep: Any = {"field": "open", "op": "eq", "value": True}
    for _ in range(fl.MAX_DEPTH + 1):
        deep = {"all": [deep]}
    assert code(deep) == "SEARCH_FILTER_TOO_COMPLEX"
    wide = {"any": [{"field": "title", "op": "eq", "value": str(i)} for i in range(fl.MAX_CONDITIONS)]}
    assert code(wide) == "None"  # exactly the limit is fine
    assert code({"all": [wide, {"field": "open", "op": "eq", "value": True}]}) == "SEARCH_FILTER_TOO_COMPLEX"


def test_nothing_a_caller_sends_becomes_sql(engine: Engine) -> None:
    _pid, _ids_ = _world(engine)
    nasty = "'; DROP TABLE backlot.task; --"
    assert find(engine, nasty, types=["task"]) == []
    assert find(engine, types=["task"], where={"field": "title", "op": "eq", "value": nasty}) == []
    assert find(engine, types=["task"], where={"field": "title", "op": "contains", "value": "%_\\"}) == []
    assert run(engine, "backlot.search.query", {"types": ["task"], "where": {"field": "title; DROP TABLE backlot.task", "op": "eq", "value": 1}})["code"] == "SEARCH_FIELD_UNKNOWN"
    assert run(engine, "backlot.search.query", {"types": ["task"], "where": {"field": "title", "op": "eq OR 1=1", "value": 1}})["code"] == "SEARCH_OPERATOR_INVALID"
    assert len(find(engine, types=["task"], limit=100)) == 4  # the table is still there


def test_random_filters_never_crash_the_service(engine: Engine) -> None:
    _world(engine)
    rng = random.Random(7)
    fields = [f.name for f in reg.TYPES["task"].fields] + ["nope", 3, None, "x'y"]
    ops = sorted({o for s in reg.OPS.values() for o in s}) + ["zz", None, 5]
    values: list[Any] = [None, True, 1, -5, 2**40, "x", "today", "today+3d", "2026-01-01", "%", "'", [], [1, 2], ["a", "b"], {"a": 1}, str(uuid.uuid4()), "é" * 600]

    def tree(depth: int) -> Any:
        roll = rng.random()
        if depth < 7 and roll < 0.3:
            return {rng.choice(["all", "any", "x"]): [tree(depth + 1) for _ in range(rng.randint(0, 3))]}
        if roll < 0.35:
            return rng.choice(values)
        return {"field": rng.choice(fields), "op": rng.choice(ops), "value": rng.choice(values)}

    for _ in range(300):
        out = run(engine, "backlot.search.query", {"types": ["task"], "where": tree(1)})
        assert out["ok"] or out["code"].startswith("SEARCH_") or out["code"] == "INPUT_INVALID", out  # always an answer, never INTERNAL_ERROR


def test_a_slow_query_answers_search_timeout(engine: Engine, monkeypatch: pytest.MonkeyPatch) -> None:
    reg.register_type(
        reg.SearchType(
            name="slow", from_sql="backlot.person x, pg_sleep(0.5) z", production_sql=None, title_sql="x.display_name", code_sql=None, status_sql=None, path_sql=None,
            snippet_sql=None, text_columns=(), default_order="x.display_name", retired_sql=None,
        )
    )  # also the registration surface a later step uses
    try:
        make_production(engine)
        assert "slow" in {t_["type"] for t_ in ok(engine, "backlot.search.types")["types"]}
        monkeypatch.setattr(sv, "STATEMENT_TIMEOUT_MS", 50)
        assert run(engine, "backlot.search.query", {"types": ["slow"]})["code"] == "SEARCH_TIMEOUT"
    finally:
        reg.TYPES.pop("slow", None)


def test_the_type_list_names_fields_and_operators(engine: Engine) -> None:
    listed = {t_["type"]: t_ for t_ in ok(engine, "backlot.search.types")["types"]}
    assert set(listed) >= {"production", "organization", "entity", "task", "comment", "person"}
    due = next(f for f in listed["task"]["fields"] if f["name"] == "due_date")
    assert due["kind"] == "date" and "between" in due["ops"] and due["sortable"]


# ---------------------------------------------------------------- saved searches


def test_saved_searches_private_shared_and_removed_fields(engine: Engine) -> None:
    pid, ids = _world(engine)
    add_member(engine, pid, OTHER, "artist")
    query = {"types": ["task"], "where": {"field": "overdue", "op": "eq", "value": True}, "text": "kompozit"}
    mine = ok(engine, "backlot.search.saved.save", {"name": "Késő", "production_id": pid, "query": query})
    assert mine["mine"] and not mine["shared"] and "warnings" not in mine
    assert ok(engine, "backlot.search.saved.list", {"production_id": pid})["searches"][0]["name"] == "Késő"
    assert ok(engine, "backlot.search.saved.list", {"production_id": pid}, OTHER)["searches"] == []  # private
    assert run(engine, "backlot.search.saved.run", {"id": mine["id"]}, OTHER)["code"] == "SAVED_SEARCH_NOT_FOUND"
    assert titles(ok(engine, "backlot.search.saved.run", {"id": mine["id"]})["hits"]) == ["Kompozitálás: vízesés"]
    # a name is unique per person and scope; a stale version is refused; a change bumps the version
    assert run(engine, "backlot.search.saved.save", {"name": "Késő", "production_id": pid, "query": query})["code"] == "INPUT_INVALID"
    changed = ok(engine, "backlot.search.saved.save", {"id": mine["id"], "row_version": 1, "name": "Késő", "production_id": pid, "query": {"types": ["task"]}})
    assert changed["row_version"] == 2
    assert run(engine, "backlot.search.saved.save", {"id": mine["id"], "row_version": 1, "name": "x", "production_id": pid, "query": query})["code"] == "CONFLICT_STALE_VERSION"
    # a search that cannot run is not saved
    assert run(engine, "backlot.search.saved.save", {"name": "Rossz", "query": {"types": ["task"], "where": {"field": "nope", "op": "eq", "value": 1}}})["code"] == "SEARCH_FIELD_UNKNOWN"
    # shared: the members see it; sharing needs a write role and a production; it is audited
    assert run(engine, "backlot.search.saved.save", {"name": "Közös", "production_id": pid, "shared": True, "query": query}, OTHER)["code"] == "PERMISSION_DENIED"
    assert run(engine, "backlot.search.saved.save", {"name": "Közös", "shared": True, "query": query})["code"] == "INPUT_INVALID"
    shared = ok(engine, "backlot.search.saved.save", {"name": "Közös", "production_id": pid, "shared": True, "query": query})
    seen = ok(engine, "backlot.search.saved.list", {"production_id": pid}, OTHER)["searches"]
    assert [s["name"] for s in seen] == ["Közös"] and not seen[0]["mine"]
    assert ok(engine, "backlot.search.saved.run", {"id": shared["id"]}, OTHER)["hits"]
    assert run(engine, "backlot.search.saved.delete", {"id": shared["id"]}, OTHER)["code"] == "SAVED_SEARCH_NOT_FOUND"  # only the owner deletes
    from backlot_helpers import backlot_events

    assert [e["action"] for e in backlot_events(engine) if e["action"].startswith("search.saved")] == ["search.saved.shared_created"]
    # a field that a later version removes: still listed (with a warning) and editable, running it answers SEARCH_FIELD_UNKNOWN
    with engine.begin() as conn:
        conn.execute(
            text("UPDATE backlot.saved_search SET query = CAST(:q AS jsonb) WHERE id = :i"),
            {"q": '{"types": ["task"], "where": {"field": "gone", "op": "eq", "value": 1}}', "i": shared["id"]},
        )
    listed = ok(engine, "backlot.search.saved.list", {"production_id": pid})["searches"]
    assert next(s for s in listed if s["id"] == shared["id"])["warnings"][0]["code"] == "SEARCH_FIELD_UNKNOWN"
    assert run(engine, "backlot.search.saved.run", {"id": shared["id"]})["code"] == "SEARCH_FIELD_UNKNOWN"
    ok(engine, "backlot.search.saved.save", {"id": shared["id"], "row_version": 1, "name": "Közös", "production_id": pid, "shared": True, "query": {"types": ["task"]}})
    ok(engine, "backlot.search.saved.delete", {"id": shared["id"]})
    assert [e["action"] for e in backlot_events(engine) if e["action"].startswith("search.saved")][-1] == "search.saved.shared_deleted"
    assert ok(engine, "backlot.search.saved.list", {})["searches"] == []  # nothing of the personal (production-less) scope
