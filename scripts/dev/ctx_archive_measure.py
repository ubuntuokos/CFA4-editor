# SPDX-License-Identifier: GPL-3.0-or-later
"""CFA4-DEV-CONTEXT-MODE-001 CM2/CM3: offline measurement of the developer context archive (plan G7, G11).

What it measures (no model is called, so USD, step and retry counts are NOT measured):
  A = the raw tool output an agent would read into its context (token proxy: UTF-8 bytes / 4);
  B = the framed search reply the agent reads instead (``ctx_archive search``, 1 query, top 5).
Quality = share of pre-recorded key facts present in what the agent sees. Key facts are derived from the
fixture by this script (not from the archive) before B runs. Evidence-loss check: the stored original
SHA-256 must equal the SHA-256 of the raw output, and the pointer must survive. Hungarian set (G11):
10 queries, the key fact must be in the top 3 hits.

Usage: python scripts/dev/ctx_archive_measure.py --out docs/plans/CFA4-DEV-CONTEXT-MODE-001/cm2-cm3-measurement.json
"""
from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import sys
import tempfile
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "python"))

from cfa4_devtools.ctx_archive import Archive, store  # noqa: E402

REPEATS = 3
TOP_N = 5


def tokens(text: str | bytes) -> int:
    raw = text if isinstance(text, bytes) else text.encode("utf-8")
    return (len(raw) + 3) // 4


def run(cmd: list[str], cwd: Path = ROOT, ok: tuple[int, ...] = (0,)) -> str:
    done = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, timeout=600, check=False)
    if done.returncode not in ok:
        raise RuntimeError(f"{' '.join(cmd)} -> {done.returncode}: {done.stderr[:300]}")
    return done.stdout + done.stderr


@dataclass
class Task:
    tid: str
    category: str
    tool: str
    output: str
    query: str
    facts: list[str]
    result: dict[str, Any] = field(default_factory=dict)


def fixtures(work: Path) -> list[Task]:
    tasks: list[Task] = []
    py = sys.executable

    # -- 1. build/test log: pytest -v, one deliberately failing test per fixture, in a temp dir ------------
    for n, (count, bad) in enumerate([(120, 77), (200, 163), (300, 12), (400, 391)], start=1):
        d = work / f"pytest{n}"
        d.mkdir()
        body = "".join(
            f"def test_case_{i:03d}_decoder_round_trip():\n    assert {i} == {i if i != bad else i + 1}\n\n" for i in range(count))
        (d / "test_gen.py").write_text(body)
        out = run([py, "-m", "pytest", "-v", "-p", "no:cacheprovider", str(d / "test_gen.py")], cwd=d, ok=(0, 1))
        name = f"test_case_{bad:03d}_decoder_round_trip"
        tasks.append(Task(f"T{len(tasks)+1:02d}", "build/test-log", "pytest", out,
                          "FAILED assertion error failing test", [name, f"assert {bad} == {bad + 1}"]))

    # -- 2. clippy / compile errors: temp crate with N warnings -----------------------------------------------
    for n, count in enumerate([10, 25, 40, 60], start=1):
        d = work / f"crate{n}"
        d.mkdir()
        (d / "Cargo.toml").write_text(f'[package]\nname = "m{n}"\nversion = "0.1.0"\nedition = "2021"\n')
        (d / "src").mkdir()
        funcs = "".join(
            f"pub fn f{i}(v: &Vec<u8>) -> usize {{\n    let x = v.len() as usize;\n    return x + {i};\n}}\n\n" for i in range(count))
        (d / "src/lib.rs").write_text(funcs)
        out = run(["cargo", "clippy", "--offline", "-q"], cwd=d, ok=(0, 101))
        last = count - 1
        tasks.append(Task(f"T{len(tasks)+1:02d}", "clippy/compile", "cargo clippy", out,
                          f"needless_return f{last} ptr_arg Vec<u8>", [f"src/lib.rs:{last*5+3}", "clippy::needless_return"]))

    # -- 3. git diff / status / log ---------------------------------------------------------------------------
    revs = run(["git", "rev-list", "--max-count=400", "HEAD"]).split()
    pairs = [(40, 0), (120, 80), (250, 200), (390, 300)]
    for a, b in pairs:
        old, new = revs[min(a, len(revs) - 1)], revs[b]
        out = run(["git", "diff", "--stat=200", "-M", f"{old}..{new}"]) + run(["git", "diff", "-U2", f"{old}..{new}"])
        files = run(["git", "diff", "--name-only", f"{old}..{new}"]).split("\n")
        target = [f for f in files if f][len([f for f in files if f]) // 2] if any(files) else ""
        tasks.append(Task(f"T{len(tasks)+1:02d}", "git diff/status", "git diff", out,
                          f"diff --git {target}", [f"a/{target}", target]))

    # -- 4. gh JSON (read live; the raw input hash is recorded) ------------------------------------------------
    gh_calls = [
        ("pulls?state=closed&per_page=100", ".[]|{number,title,state,merged_at,head:.head.ref,user:.user.login}"),
        ("pulls?state=closed&per_page=100&page=2", ".[]|{number,title,state,merged_at,head:.head.ref,user:.user.login}"),
        ("issues?state=all&per_page=100", ".[]|{number,title,state,labels:[.labels[].name],created_at}"),
        ("commits?per_page=100", ".[]|{sha,message:.commit.message,date:.commit.author.date}"),
    ]
    for path, jq in gh_calls:
        out = run(["gh", "api", f"repos/ubuntuokos/CFA4-editor/{path}", "--jq", jq])
        rows = [json.loads(line) for line in out.splitlines() if line.strip()]
        pick = rows[len(rows) // 2]
        if "number" in pick:
            facts = [f'"number":{pick["number"]},', pick["title"][:60]]
            query = pick["title"].split()[:3]
        else:
            facts = [pick["sha"], pick["message"].splitlines()[0][:60]]
            query = pick["message"].splitlines()[0].split()[:3]
        tasks.append(Task(f"T{len(tasks)+1:02d}", "gh JSON", "gh api", out, " ".join(query), facts))

    # -- 5. long plan / ADR reading (Hungarian) ----------------------------------------------------------------
    plan = (ROOT / "docs/plans/CFA4-DEV-CONTEXT-MODE-001-ERTEKELES-FEJLESZTES.md").read_text()
    docs = [
        ("docs/plans/CFA4-DEV-CONTEXT-MODE-001-ERTEKELES-FEJLESZTES.md", "G11 Magyar nyelvű keresés trigram", ["unicode61 remove_diacritics 2"]),
        ("docs/plans/CFA4-DEV-CONTEXT-MODE-001-ERTEKELES-FEJLESZTES.md", "CM-L5 Gateway fiók előfizetés hosztolt hívás", ["Nincs Gateway, fiók, előfizetés"]),
        ("docs/coordination.md", "gazda beolvasztás jóváhagyás tulajdonos", ["beolvasztási gazda"]),
        ("AGENTS.md", "R1.14b egy projektnek egy tervfájlja", ["docs/plans/<PROJEKT-ID>.md"]),
    ]
    assert plan
    for rel, query, facts in docs:
        text = (ROOT / rel).read_text()
        for f in facts:
            if f not in text:
                raise RuntimeError(f"key fact {f!r} missing from {rel}")
        tasks.append(Task(f"T{len(tasks)+1:02d}", "plan/ADR (hu)", "read", text, query, facts))
    return tasks


# G11: Hungarian queries; each key fact must be in the top 3 hits (snippet as the agent sees it).
HU_SOURCES = ["docs/plans/CFA4-DEV-CONTEXT-MODE-001-ERTEKELES-FEJLESZTES.md", "docs/coordination.md", "AGENTS.md",
              "docs/plans/CFA4-DEV-CONTEXT-MODE-001-CM1-JEGYZOKONYV.md"]
HU_QUERIES: list[tuple[str, str]] = [
    ("ellenőrzés", "Ellenőrzés"),
    ("jóváhagyás", "jóváhagy"),
    ("ellenorzes jovahagyas", "jóváhagy"),
    ("titokszűrés", "Titokszűrés"),
    ("titokszures FAIL", "Titokszűrés (G6)"),
    ("beolvasztási gazda", "beolvasztási gazda"),
    ("beolvasztasi gazda main", "beolvasztási gazda"),
    ("tervfájlja", "tervfájl"),
    ("megőrzés napos retention", "retention"),
    ("kihagyva mérés", "Kihagyva"),
]


def measure_tasks(tasks: list[Task], work: Path) -> None:
    for t in tasks:
        raw = t.output.encode("utf-8")
        sha = hashlib.sha256(raw).hexdigest()
        reps = []
        for rep in range(REPEATS):
            arc = Archive(f"measure-{t.tid}-{rep}", work / f"arc-{t.tid}-{rep}")
            info = arc.index(raw, task=t.tid, session="m", agent="measure", tool=t.tool, label=t.tid, kind="work")
            hits = arc.search([t.query], limit=TOP_N)
            reply = store.render(hits)
            seen = [f for f in t.facts if f in reply]
            fetched = [f for f in t.facts if any(f in arc.fetch(h.source_id, h.seq) for h in hits)]
            fetch_cost = sum(tokens(arc.fetch(h.source_id, h.seq)) for h in hits[:1])
            stats = arc.stats()
            arc.close()
            reps.append({
                "A_tokens": tokens(raw), "B_tokens": tokens(reply), "B_plus_one_fetch_tokens": tokens(reply) + fetch_cost,
                "facts_total": len(t.facts), "facts_in_reply": len(seen), "facts_in_hit_chunks": len(fetched),
                "sha_ok": info["orig_sha256"] == sha, "redactions": info["redactions"], "stats": stats})
        t.result = {"id": t.tid, "category": t.category, "tool": t.tool, "raw_sha256": sha, "raw_bytes": len(raw),
                    "query": t.query, "facts": t.facts, "repeats": reps}


def measure_hungarian(work: Path) -> list[dict[str, Any]]:
    arc = Archive("measure-hu", work / "arc-hu")
    for rel in HU_SOURCES:
        arc.index((ROOT / rel).read_bytes(), task="HU", session="m", agent="measure", tool="read", label=rel, kind="work")
    rows: list[dict[str, Any]] = []
    for query, fact in HU_QUERIES:
        hits = arc.search([query], limit=TOP_N)
        rank = next((i for i, h in enumerate(hits, start=1) if fact.lower() in h.snippet.lower()), None)
        rows.append({"query": query, "fact": fact, "rank": rank, "pass_top3": rank is not None and rank <= 3})
    arc.close()
    return rows


def summarize(tasks: list[Task]) -> dict[str, Any]:
    a = sum(int(t.result["repeats"][0]["A_tokens"]) for t in tasks)
    b = sum(int(t.result["repeats"][0]["B_tokens"]) for t in tasks)
    b2 = sum(int(t.result["repeats"][0]["B_plus_one_fetch_tokens"]) for t in tasks)
    ft = sum(int(t.result["repeats"][0]["facts_total"]) for t in tasks)
    fr = sum(int(t.result["repeats"][0]["facts_in_reply"]) for t in tasks)
    fh = sum(int(t.result["repeats"][0]["facts_in_hit_chunks"]) for t in tasks)
    return {"A_tokens": a, "B_tokens": b, "B_plus_fetch_tokens": b2, "ratio_B_over_A": round(b / a, 4),
            "facts_total": ft, "facts_in_reply": fr, "facts_in_hit_chunks": fh,
            "evidence_sha_all_ok": all(r["sha_ok"] for t in tasks for r in t.result["repeats"]),
            "repeats_identical": all(len({r["B_tokens"] for r in t.result["repeats"]}) == 1 for t in tasks)}


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--out", type=Path, required=True)
    args = ap.parse_args()
    with tempfile.TemporaryDirectory(prefix="ctxmeasure-") as tmp:
        work = Path(tmp)
        tasks = fixtures(work)
        measure_tasks(tasks, work)
        hu = measure_hungarian(work)
    report = {"plan": "CFA4-DEV-CONTEXT-MODE-001", "phase": "CM2-CM3", "repeats": REPEATS, "top_n": TOP_N,
              "token_proxy": "utf8_bytes/4", "tasks": [t.result for t in tasks], "summary": summarize(tasks),
              "hungarian": hu, "hungarian_pass": sum(1 for r in hu if r["pass_top3"])}
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    print(json.dumps({"summary": report["summary"], "hungarian_pass": f"{report['hungarian_pass']}/{len(hu)}"}, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
