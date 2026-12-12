#!/usr/bin/env python3
"""DB-4: measure the Production Dashboard (PERF-05, refresh <= 2 s) on a throw-away PostgreSQL cluster (BacklotHub step 6, G2-06).

Builds the S profile (500 shots) or the L profile (5 000 shots) of the G2-01/NYITOTT #9 scale (one production, one sequence,
shots under 10 scenes, three tasks per shot, a third of them late or finished) plus 51 small productions for the overview, and times
every tile and the all-in-one summary, cold (first call) and warm. JSON on stdout. Run it under the
CFA4-MIN limits (``scripts/dev/run-minspec.sh``) for the numbers that count; elsewhere it is a stand-in and says so (``cpus``).

    PYTHONPATH=python:python/tests .venv/bin/python scripts/dev/dashboard-measure.py --profile S
"""

from __future__ import annotations

import argparse
import json
import os
import random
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
from cfa4_backlothub.dashboard import tiles as tl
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
                       SELECT gen_random_uuid(), x.production_id, x.eid, x.tt_id, x.tt_code || ' ' || x.ecode, sm.id, 'normal',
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
        out["fixture_s"] = round(time.perf_counter() - t0, 2)
        for i in range(51):  # the overview has up to 52 active productions (#9)
            svc.create_production(engine, {"code": f"M-{i + 2}", "title": "x", "type": "film", "country": "HU", "currency": "EUR", "reference_currency": "EUR",
                                           "fps_num": 24, "fps_den": 1}, ME)  # fmt: skip
        out["tasks"] = int(engine.connect().execute(text("SELECT count(*) FROM backlot.task")).scalar_one())
        out["productions"] = int(engine.connect().execute(text("SELECT count(*) FROM backlot.production")).scalar_one())

        def timed(fn: Any) -> dict[str, float]:
            samples = []
            for _ in range(args.repeats):
                s = time.perf_counter()
                fn()
                samples.append(time.perf_counter() - s)
            return {"first_ms": round(samples[0] * 1000, 1), **_stats(samples)}

        per_tile: dict[str, Any] = {}
        for tile_id, tile in tl.TILES.items():
            params = {"tile_id": tile_id} if tile.scope == "global" else {"tile_id": tile_id, "production_id": pid}
            per_tile[tile_id] = timed(lambda p=params: commands.run_command(engine, "backlot.dashboard.tile", p, ME))
        out["tiles"] = per_tile
        out["tiles_matrix_per_sequence"] = timed(lambda: commands.run_command(
            engine, "backlot.dashboard.tile", {"tile_id": "tasks.matrix", "production_id": pid, "params": {"entity_type": "sequence"}}, ME))  # fmt: skip
        out["summary_all_tiles"] = timed(lambda: commands.run_command(engine, "backlot.dashboard.summary", {"production_id": pid}, ME))
        out["changed_signal"] = timed(lambda: commands.run_command(engine, "backlot.dashboard.changed", {"since_seq": 1}, ME))
        out["perf_05_limit_ms"] = 2000
        out["perf_05_met"] = out["summary_all_tiles"]["max_ms"] <= 2000 and per_tile["production.overview"]["max_ms"] <= 2000
        engine.dispose()
    print(json.dumps(out, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
