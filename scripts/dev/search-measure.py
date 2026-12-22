#!/usr/bin/env python3
"""SE-3: measure the search (BacklotHub step 7, G2-07) on a throw-away PostgreSQL cluster: free text, typo, code prefix, filters, facets, saved search.

Builds the S profile (500 shots) or the L profile (5 000 shots) of the G2-01/NYITOTT #9 scale (one production, one sequence,
shots under 10 scenes, three tasks per shot with Hungarian titles, a third of them late or finished, a comment on every tenth task) plus 51 small
productions, and times the search commands, cold (first call) and warm. JSON on stdout. Run it under the
CFA4-MIN limits (``scripts/dev/run-minspec.sh``) for the numbers that count; elsewhere it is a stand-in and says so (``cpus``).

    PYTHONPATH=python:python/tests .venv/bin/python scripts/dev/search-measure.py --profile S
"""

from __future__ import annotations

import argparse
import json
import os
import statistics
import sys
import time
import uuid
from typing import Any

from sqlalchemy import text

from cfa4_backlothub import migrate
from cfa4_backlothub.db.engine import make_engine
from cfa4_backlothub.db.uow import Actor
from cfa4_backlothub.production import service as svc
from cfa4_backlothub import commands
from pg_throwaway import throwaway_cluster

PROFILES = {"S": 500, "L": 5000}
ME = Actor("os_user", "uid:1000/measure")


def _stats(samples: list[float]) -> dict[str, float]:
    ordered = sorted(samples)
    return {"n": len(ordered), "median_ms": round(statistics.median(ordered) * 1000, 2),
            "p95_ms": round(ordered[int(len(ordered) * 0.95) - 1] * 1000, 2), "max_ms": round(ordered[-1] * 1000, 2)}  # fmt: skip


def main() -> int:
    parser = argparse.ArgumentParser(description=(__doc__ or "").splitlines()[0])
    parser.add_argument("--profile", choices=sorted(PROFILES), default="S")
    parser.add_argument("--repeats", type=int, default=5)
    args = parser.parse_args()
    shots = PROFILES[args.profile]
    out: dict[str, Any] = {"profile": args.profile, "tasks_per_shot": 3, "shots": shots, "cpus": len(os.sched_getaffinity(0)), "note": "stand-in unless run under CFA4-MIN"}
    with throwaway_cluster() as info:
        import psycopg

        with psycopg.connect(info, autocommit=True) as conn:
            for role in ("cfa4_audit_owner", "cfa4_audit_writer", "cfa4_audit_reader"):
                conn.execute(f"CREATE ROLE {role} NOLOGIN")  # type: ignore[arg-type]
            conn.execute("CREATE ROLE cfa4_test_app LOGIN IN ROLE cfa4_audit_writer, cfa4_audit_reader")
            conn.execute("CREATE DATABASE dbm")
            conn.execute("GRANT CREATE ON DATABASE dbm TO cfa4_test_app")
        from cfa4_audit.migrate import install

        wfinfo = info.replace("dbname=postgres", "dbname=dbm")
        with psycopg.connect(wfinfo) as conn:
            install(conn)
        engine = make_engine(wfinfo.replace("user=postgres", "user=cfa4_test_app"))
        migrate.upgrade(engine)
        pid = uuid.UUID(svc.create_production(engine, {"code": "M-1", "title": "m", "type": "film", "country": "HU", "currency": "EUR",
                                                       "reference_currency": "EUR", "fps_num": 24, "fps_den": 1}, ME)["id"])  # fmt: skip
        t0 = time.perf_counter()
        with engine.begin() as conn:  # bulk fixture in SQL; the triggers still check every row
            ids = {r[0]: r[1] for r in conn.execute(text("SELECT code, id FROM backlot.entity_type WHERE code IN ('sequence','scene','shot')"))}
            waiting = conn.execute(text("SELECT id FROM backlot.status WHERE code = 'waiting' AND status_list_id = (SELECT id FROM backlot.status_list WHERE code = 'structure_default')")).scalar_one()
            ins = ("INSERT INTO backlot.production_entity (id, production_id, entity_type_id, parent_id, path, code, name, ordinal, status_id, metadata, "
                   "created_by, updated_by) VALUES (:id, :p, :t, :par, CAST(:path AS ltree), :c, :c, :o, :w, '{}', :a, :a)")  # fmt: skip
            base = {"p": pid, "w": waiting, "a": ME.ref}
            seq = uuid.uuid4()
            sp = seq.hex
            conn.execute(text(ins), {**base, "id": seq, "t": ids["sequence"], "par": None, "path": sp, "c": "SQ010", "o": 1})
            for s in range(10):
                scene = uuid.uuid4()
                path = f"{sp}.{scene.hex}"
                conn.execute(text(ins), {**base, "id": scene, "t": ids["scene"], "par": seq, "path": path, "c": f"SC{s:03d}", "o": s + 1})
                for k in range(shots // 10):
                    shot = uuid.uuid4()
                    conn.execute(text(ins), {**base, "id": shot, "t": ids["shot"], "par": scene, "path": f"{path}.{shot.hex}", "c": f"SH{s:03d}_{k:04d}", "o": k + 1})
            conn.execute(text("SELECT set_config('app.measure', '1', true)"))
            conn.execute(
                text(
                    """INSERT INTO backlot.task (id, production_id, entity_id, task_type_id, title, status_id, priority, due_date, created_by, updated_by)
                       SELECT gen_random_uuid(), x.production_id, x.eid, x.tt_id, (ARRAY['Kompozitálás','Animáció','Hangkeverés','Vízesés jelenet','Színkorrekció','Világítás'])[1 + x.rn % 6] || ' ' || x.ecode, sm.id, 'normal',
                              current_date + (x.rn % 40 - 20)::int, :a, :a
                       FROM (SELECT e.production_id, e.id AS eid, e.code AS ecode, tt.id AS tt_id, tt.code AS tt_code,
                                    row_number() OVER (ORDER BY e.id, tt.id) AS rn
                             FROM backlot.production_entity e JOIN backlot.entity_type et ON et.id = e.entity_type_id AND et.code = 'shot'
                             CROSS JOIN (SELECT id, code FROM backlot.task_type WHERE code IN ('animation', 'compositing', 'sound')) tt
                             WHERE e.production_id = :p) x
                       JOIN (SELECT s.id, s.code FROM backlot.status s JOIN backlot.status_list l ON l.id = s.status_list_id WHERE l.code = 'task_default') sm
                         ON sm.code = CASE x.rn % 3 WHEN 0 THEN 'done' WHEN 1 THEN 'wip' ELSE 'waiting' END"""
                ),
                {"a": ME.ref, "p": pid},
            )
            conn.execute(
                text(
                    """INSERT INTO backlot.person (id, display_name, created_by, updated_by) VALUES (gen_random_uuid(), 'Mérő', :a, :a)"""
                ),
                {"a": ME.ref},
            )
            conn.execute(
                text(
                    """INSERT INTO backlot.comment (id, production_id, subject_kind, subject_id, author_person_id, body, created_by, updated_by)
                       SELECT gen_random_uuid(), tk.production_id, 'task', tk.id, (SELECT id FROM backlot.person LIMIT 1),
                              'A ' || tk.title || ' változata túl sötét, a vízesés fénye javításra szorul', :a, :a
                       FROM backlot.task tk WHERE hashtext(tk.id::text) % 10 = 0"""
                ),
                {"a": ME.ref},
            )
        out["fixture_s"] = round(time.perf_counter() - t0, 2)
        for i in range(51):  # the overview has up to 52 active productions (#9)
            svc.create_production(engine, {"code": f"M-{i + 2}", "title": "x", "type": "film", "country": "HU", "currency": "EUR", "reference_currency": "EUR",
                                           "fps_num": 24, "fps_den": 1}, ME)  # fmt: skip
        with engine.connect().execution_options(isolation_level="AUTOCOMMIT") as conn:
            conn.execute(text("ANALYZE"))
        out["tasks"] = int(engine.connect().execute(text("SELECT count(*) FROM backlot.task")).scalar_one())
        out["productions"] = int(engine.connect().execute(text("SELECT count(*) FROM backlot.production")).scalar_one())

        def timed(fn: Any) -> dict[str, float]:
            samples = []
            for _ in range(args.repeats):
                s = time.perf_counter()
                fn()
                samples.append(time.perf_counter() - s)
            return {"first_ms": round(samples[0] * 1000, 1), **_stats(samples)}

        def q(params: dict[str, Any]) -> Any:
            return lambda: commands.run_command(engine, "backlot.search.query", params, ME)

        if os.environ.get("SEARCH_EXPLAIN"):
            from cfa4_backlothub.search import filters as fl_, service as sv_

            for params in ({"text": "vízesés", "types": ["task"]}, {"text": "kompzit", "types": ["task"]}):
                sql_, vals_ = sv_.compile_query(sv_.parse_query(params), fl_.Binds(), ME)
                vals_ = {**vals_, "actor_kind": ME.kind, "actor_ref": ME.ref}
                with engine.connect() as c_:
                    c_.execute(text("SET pg_trgm.word_similarity_threshold = 0.5"))
                    print("\n".join(r[0] for r in c_.execute(text("EXPLAIN (ANALYZE, BUFFERS) " + sql_), vals_)), file=sys.stderr)
        out["queries"] = {
            "text_common_word": timed(q({"text": "vízesés", "limit": 25})),
            "text_accent_free": timed(q({"text": "vizesesnel", "limit": 25})),
            "text_typo": timed(q({"text": "kompzit", "types": ["task"]})),
            "code_prefix": timed(q({"text": "SH003_00", "types": ["entity"]})),
            "short_text": timed(q({"text": "03_", "types": ["entity"]})),
            "all_types_with_facets": timed(q({"text": "kompozitálás", "facets": True})),
            "filter_only_overdue": timed(q({"types": ["task"], "production_id": pid, "where": {"field": "overdue", "op": "eq", "value": True}})),
            "filter_and_text": timed(q({"types": ["task"], "production_id": pid, "text": "hang", "where": {"all": [{"field": "open", "op": "eq", "value": True}, {"field": "due_date", "op": "between", "value": ["today-10d", "today+10d"]}]}})),
            "deep_page": timed(q({"text": "vízesés", "types": ["task"], "limit": 25, "after": __import__("cfa4_backlothub.search.service", fromlist=["x"]).encode_cursor(2000)})),
        }
        saved = commands.run_command(engine, "backlot.search.saved.save", {"name": "m", "production_id": pid, "query": {"types": ["task"], "text": "hang"}}, ME)["result"]
        out["queries"]["saved_run"] = timed(lambda: commands.run_command(engine, "backlot.search.saved.run", {"id": saved["id"]}, ME))
        some = commands.run_command(engine, "backlot.search.query", {"text": "SH003_0001", "types": ["entity"]}, ME)["result"]["hits"][0]["id"]
        out["queries"]["related_entity"] = timed(lambda: commands.run_command(engine, "backlot.search.related", {"type": "entity", "id": some}, ME))
        out["perf_04_limit_ms"] = 500  # PERF-04: search and complex filtering within one production
        out["perf_04_met"] = all(v["max_ms"] <= out["perf_04_limit_ms"] for v in out["queries"].values())
        engine.dispose()
    print(json.dumps(out, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
