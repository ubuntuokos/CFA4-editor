#!/usr/bin/env python3
"""WF-6: measure the Workflow Engine on a throw-away PostgreSQL cluster (BacklotHub step 4, G2-04 section 11).

Builds the S profile (500 shots) or the L profile (5 000 shots) of the G2-01/NYITOTT #9 scale (one production, one sequence,
shots under 10 scenes), binds every element to its flow, and times the real runner path. JSON on stdout. Run it under the
CFA4-MIN limits (``scripts/dev/run-minspec.sh``) for the numbers that count; elsewhere it is a stand-in and says so (``cpus``).

    PYTHONPATH=python:python/tests .venv/bin/python scripts/dev/workflow-measure.py --profile S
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
from cfa4_backlothub.workflow import runner
from cfa4_backlothub.workflow import service as wf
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
    parser.add_argument("--transitions", type=int, default=300)
    args = parser.parse_args()
    shots = PROFILES[args.profile]
    out: dict[str, Any] = {"profile": args.profile, "shots": shots, "cpus": len(os.sched_getaffinity(0)), "note": "stand-in unless run under CFA4-MIN"}
    with throwaway_cluster() as info:
        import psycopg

        with psycopg.connect(info, autocommit=True) as conn:
            for role in ("cfa4_audit_owner", "cfa4_audit_writer", "cfa4_audit_reader"):
                conn.execute(f"CREATE ROLE {role} NOLOGIN")  # type: ignore[arg-type]
            conn.execute("CREATE ROLE cfa4_test_app LOGIN IN ROLE cfa4_audit_writer, cfa4_audit_reader")
            conn.execute("CREATE DATABASE wfm")
            conn.execute("GRANT CREATE ON DATABASE wfm TO cfa4_test_app")
        from cfa4_audit.migrate import install

        wfinfo = info.replace("dbname=postgres", "dbname=wfm")
        with psycopg.connect(wfinfo) as conn:
            install(conn)
        engine = make_engine(wfinfo.replace("user=postgres", "user=cfa4_test_app"))
        migrate.upgrade(engine)
        pid = uuid.UUID(svc.create_production(engine, {"code": "M-1", "title": "m", "type": "film", "country": "HU", "currency": "EUR",
                                                       "reference_currency": "EUR", "fps_num": 24, "fps_den": 1}, ME)["id"])  # fmt: skip
        t0 = time.perf_counter()
        with engine.begin() as conn:  # bulk fixture: 1 sequence, 10 scenes, N shots (straight SQL; the triggers still check every row)
            conn.execute(text("SELECT set_config('app.measure', '1', true)"))
            ids = {r[0]: r[1] for r in conn.execute(text("SELECT code, id FROM backlot.entity_type WHERE code IN ('sequence','scene','shot')"))}
            waiting = conn.execute(text("SELECT id FROM backlot.status WHERE code = 'waiting' AND status_list_id = (SELECT id FROM backlot.status_list WHERE code = 'structure_default')")).scalar_one()
            seq = uuid.uuid4()
            sp = seq.hex
            base = {"p": pid, "w": waiting, "a": ME.ref}
            ins = ("INSERT INTO backlot.production_entity (id, production_id, entity_type_id, parent_id, path, code, name, ordinal, status_id, metadata, "
                   "created_by, updated_by) VALUES (:id, :p, :t, :par, CAST(:path AS ltree), :c, :c, :o, :w, '{}', :a, :a)")  # fmt: skip
            conn.execute(text(ins), {**base, "id": seq, "t": ids["sequence"], "par": None, "path": sp, "c": "SQ010", "o": 1})
            for s in range(10):
                scene = uuid.uuid4()
                path = f"{sp}.{scene.hex}"
                conn.execute(text(ins), {**base, "id": scene, "t": ids["scene"], "par": seq, "path": path, "c": f"SC{s:03d}", "o": s + 1})
                for k in range(shots // 10):
                    shot = uuid.uuid4()
                    conn.execute(text(ins), {**base, "id": shot, "t": ids["shot"], "par": scene, "path": f"{path}.{shot.hex}", "c": f"SH{s:03d}_{k:04d}", "o": k + 1})
            shot_ids = [r[0] for r in conn.execute(text("SELECT id FROM backlot.production_entity WHERE entity_type_id = :t"), {"t": ids["shot"]})]
        out["fixture_s"] = round(time.perf_counter() - t0, 2)

        rng = random.Random(1)
        # first transition per shot binds it lazily (the migration binds old data eagerly); time both
        bind: list[float] = []
        for shot in rng.sample(shot_ids, min(args.transitions, len(shot_ids))):
            s = time.perf_counter()
            runner.transition(engine, "entity", shot, "start", actor=ME)
            bind.append(time.perf_counter() - s)
        out["transition_first_bind"] = _stats(bind)
        more: list[float] = []
        wip = [r[0] for r in engine.connect().execute(text("SELECT subject_id FROM backlot.workflow_instance WHERE subject_kind = 'entity'"))]
        for shot in wip[: args.transitions]:
            s = time.perf_counter()
            runner.transition(engine, "entity", shot, "submit", actor=ME)
            more.append(time.perf_counter() - s)
        out["transition_bound"] = _stats(more)
        av: list[float] = []
        for shot in wip[: args.transitions]:
            s = time.perf_counter()
            wf.available(engine, "entity", shot, ME)
            av.append(time.perf_counter() - s)
        out["available"] = _stats(av)
        # the guard that reads every child: omit the sequence (its scenes are all waiting, so the guard holds)
        guard: list[float] = []
        for _ in range(5):
            s = time.perf_counter()
            res = wf.available(engine, "entity", seq, ME)
            guard.append(time.perf_counter() - s)
        out["available_sequence_guard_over_children"] = _stats(guard)
        s = time.perf_counter()
        rows = wf.overdue(engine, pid, ME)
        out["overdue_query_ms"] = round((time.perf_counter() - s) * 1000, 2)
        out["overdue_rows"] = len(rows)
        out["instances"] = int(engine.connect().execute(text("SELECT count(*) FROM backlot.workflow_instance")).scalar_one())
        engine.dispose()
    print(json.dumps(out, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
