#!/usr/bin/env python3
"""TM-8: measure Task Management on a throw-away PostgreSQL cluster (BacklotHub step 5, G2-05).

Builds the S profile (500 tasks) or the L profile (5 000 tasks) of the G2-01/NYITOTT #9 scale (one production, a tenth of the tasks
top level, the rest subtasks, every task assigned) through the real service calls, and times the paths a person waits for. JSON on stdout. Run it under the
CFA4-MIN limits (``scripts/dev/run-minspec.sh``) for the numbers that count; elsewhere it is a stand-in and says so (``cpus``).

    PYTHONPATH=python:python/tests .venv/bin/python scripts/dev/task-measure.py --profile S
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
from cfa4_backlothub.task import person as pe
from cfa4_backlothub.task import tasks as tk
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
    out: dict[str, Any] = {"profile": args.profile, "tasks": shots, "cpus": len(os.sched_getaffinity(0)), "note": "stand-in unless run under CFA4-MIN"}
    with throwaway_cluster() as info:
        import psycopg

        with psycopg.connect(info, autocommit=True) as conn:
            for role in ("cfa4_audit_owner", "cfa4_audit_writer", "cfa4_audit_reader"):
                conn.execute(f"CREATE ROLE {role} NOLOGIN")  # type: ignore[arg-type]
            conn.execute("CREATE ROLE cfa4_test_app LOGIN IN ROLE cfa4_audit_writer, cfa4_audit_reader")
            conn.execute("CREATE DATABASE tkm")
            conn.execute("GRANT CREATE ON DATABASE tkm TO cfa4_test_app")
        from cfa4_audit.migrate import install

        wfinfo = info.replace("dbname=postgres", "dbname=tkm")
        with psycopg.connect(wfinfo) as conn:
            install(conn)
        engine = make_engine(wfinfo.replace("user=postgres", "user=cfa4_test_app"))
        migrate.upgrade(engine)
        pid = uuid.UUID(svc.create_production(engine, {"code": "M-1", "title": "m", "type": "film", "country": "HU", "currency": "EUR",
                                                       "reference_currency": "EUR", "fps_num": 24, "fps_den": 1}, ME)["id"])  # fmt: skip
        people = [uuid.UUID(pe.create(engine, {"display_name": f"P{i}"}, ME)["id"]) for i in range(10)]
        t0 = time.perf_counter()
        ids: list[uuid.UUID] = []
        top: uuid.UUID | None = None
        create: list[float] = []
        for i in range(shots):
            values: dict[str, Any] = {"title": f"Task {i}", "task_type": "general", "due_date": f"2027-{1 + i % 12:02d}-{1 + i % 28:02d}"}
            if i % 10 and top is not None:
                values["parent_task_id"] = top
            s = time.perf_counter()
            made = uuid.UUID(tk.create_task(engine, pid, values, ME)["id"])
            create.append(time.perf_counter() - s)
            if i % 10 == 0:
                top = made
            ids.append(made)
            tk.assign(engine, made, people[i % 10], "assignee", ME)
        out["fixture_s"] = round(time.perf_counter() - t0, 2)
        out["create_task"] = _stats(create[:300])

        rng = random.Random(1)
        sample = rng.sample(ids, min(args.transitions, len(ids)))

        def timed(fn: Any, items: list[Any]) -> dict[str, float]:
            samples = []
            for item in items:
                s = time.perf_counter()
                fn(item)
                samples.append(time.perf_counter() - s)
            return _stats(samples)

        out["task_get"] = timed(lambda t: commands.run_command(engine, "backlot.task.get", {"id": str(t)}, ME), sample)
        out["wf_available"] = timed(lambda t: commands.run_command(engine, "backlot.wf.available", {"subject_kind": "task", "subject_id": str(t)}, ME), sample)
        out["transition_first_bind_start"] = timed(lambda t: commands.run_command(engine, "backlot.task.start", {"id": str(t)}, ME), sample)
        out["transition_submit"] = timed(lambda t: commands.run_command(engine, "backlot.task.submit", {"id": str(t)}, ME), sample)
        out["history"] = timed(lambda t: commands.run_command(engine, "backlot.task.history", {"id": str(t)}, ME), sample[:50])
        out["list_page_500"] = timed(lambda _: commands.run_command(engine, "backlot.task.list", {"production_id": str(pid), "limit": 500}, ME), range(10))
        out["list_mine"] = timed(lambda _: commands.run_command(engine, "backlot.task.list", {"production_id": str(pid), "mine": True, "limit": 500}, ME), range(10))
        out["list_overdue"] = timed(lambda _: commands.run_command(engine, "backlot.task.list", {"production_id": str(pid), "overdue": True, "limit": 500}, ME), range(10))
        out["list_status_category_active"] = timed(lambda _: commands.run_command(engine, "backlot.task.list", {"production_id": str(pid), "status_category": "active", "limit": 500}, ME), range(10))
        dep = [(sample[i], sample[i + 1]) for i in range(0, len(sample) - 1, 2)]
        out["dependency_add"] = timed(lambda p: commands.run_command(engine, "backlot.task.dependency.add", {"predecessor_id": str(p[0]), "successor_id": str(p[1])}, ME), dep)
        out["tasks_total"] = int(engine.connect().execute(text("SELECT count(*) FROM backlot.task")).scalar_one())
        engine.dispose()
    print(json.dumps(out, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
