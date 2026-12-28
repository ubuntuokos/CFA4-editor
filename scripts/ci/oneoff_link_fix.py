#!/usr/bin/env python3
"""One-off: retarget references to the plans and measurements removed by this PR (CFA4-Plans R1.14d)."""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
U = "https://github.com/ubuntuokos/CFA4-Plans/blob/main/"
RENDER = U + "archive/source-documents/CFA4-editor/docs/plans/CFA4-RENDER-INTEGRATION-PLAN-001.md"
KDEN_PLAN = U + "archive/source-documents/CFA4-editor/docs/plans/CFA4-KDENLIVE-PLAN-001-FINAL-1.0.md"
KDEN_EXEC = U + "archive/source-documents/CFA4-editor/docs/plans/CFA4-KDENLIVE-EXECUTION-PLAN-001-1.0.md"
F2 = U + "archive/source-documents/CFA4-AI_modules/docs/plans/CFA4-AI-ORCHESTRATION-F2-001.md"
AI10 = U + "archive/source-documents/CFA4-AI_modules/docs/development/ai-orchestration/CFA4-DEV-AI-ORCHESTRATION-001-FINAL-1.0.md"
AI12 = U + "archive/source-documents/CFA4-AI_modules/docs/development/ai-orchestration/CFA4-DEV-AI-ORCHESTRATION-001-FINAL-1.2-felho.md"
CTXC0 = U + "archive/source-documents/CFA4-editor/docs/audit/CTX-C0-MEASUREMENTS-2026-11-28.md"
Z0 = U + "archive/source-documents/CFA4-editor/docs/audit/GREENSCREEN-Z0-KEYER-MEASUREMENT-2026-11-24.md"
F2A = U + "archive/source-documents/CFA4-AI_modules/https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-AI_modules/docs/audit/F2-01-RUNTIME-DEPS-2026-10-25.md"
F2B = U + "archive/source-documents/CFA4-AI_modules/https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-AI_modules/docs/audit/F2-01-RUNTIME-DEPS-2026-11-08.md"
CREDITS = U + "archive/source-documents/CFA4-editor/docs/credits-plan.md"
WORKTRUNK = U + "archive/source-documents/CFA4-AI_modules/docs/development/worktrunk/CFA4-DEV-WORKTRUNK-001-1.1.md"
SPECKIT = U + "archive/source-documents/CFA4-AI_modules/docs/development/spec-kit/integration-plan.md"

GLOBAL = [
    ("(https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-editor/docs/plans/CFA4-RENDER-INTEGRATION-PLAN-001.md)", f"({RENDER})"),
    ("(https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-editor/docs/plans/CFA4-RENDER-INTEGRATION-PLAN-001.md)", f"({RENDER})"),
    ("(https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-editor/docs/plans/CFA4-KDENLIVE-PLAN-001-FINAL-1.0.md)", f"({KDEN_PLAN})"),
    ("(https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-editor/docs/plans/CFA4-KDENLIVE-PLAN-001-FINAL-1.0.md)", f"({KDEN_PLAN})"),
    ("(https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-editor/docs/audit/CTX-C0-MEASUREMENTS-2026-11-28.md)", f"({CTXC0})"),
    ("(https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-editor/docs/audit/CTX-C0-MEASUREMENTS-2026-11-28.md)", f"({CTXC0})"),
    ("(https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-editor/docs/audit/GREENSCREEN-Z0-KEYER-MEASUREMENT-2026-11-24.md)", f"({Z0})"),
    ("(https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-editor/docs/audit/GREENSCREEN-Z0-KEYER-MEASUREMENT-2026-11-24.md)", f"({Z0})"),
    ("(https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-AI_modules/https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-AI_modules/docs/audit/F2-01-RUNTIME-DEPS-2026-10-25.md)", f"({F2A})"),
    ("(https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-editor/docs/credits-plan.md)", f"({CREDITS})"),
    ("(https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-AI_modules/docs/development/ai-orchestration/CFA4-DEV-AI-ORCHESTRATION-001-FINAL-1.0.md)", f"({AI10})"),
    ("(https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-AI_modules/docs/development/ai-orchestration/CFA4-DEV-AI-ORCHESTRATION-001-FINAL-1.2-felho.md)", f"({AI12})"),
    ("(https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-AI_modules/docs/development/ai-orchestration/CFA4-DEV-AI-ORCHESTRATION-001-FINAL-1.2-felho.md)", f"({AI12})"),
    ("(https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-AI_modules/docs/development/ai-orchestration/CFA4-DEV-AI-ORCHESTRATION-001-FINAL-1.2-felho.md)", f"({AI12})"),
    ("(https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-AI_modules/docs/development/spec-kit/integration-plan.md)", f"({SPECKIT})"),
    ("(https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-AI_modules/docs/development/worktrunk/CFA4-DEV-WORKTRUNK-001-1.1.md)", f"({WORKTRUNK})"),
    ("(https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-AI_modules/docs/plans/CFA4-AI-ORCHESTRATION-F2-001.md)", f"({F2})"),
    ("[`CFA4-RENDER-INTEGRATION-PLAN-001`](https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-editor/docs/plans/CFA4-RENDER-INTEGRATION-PLAN-001.md)", f"[`CFA4-RENDER-INTEGRATION-PLAN-001`]({RENDER})"),
    ("[`CFA4-KDENLIVE-PLAN-001`](https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-editor/docs/plans/CFA4-KDENLIVE-PLAN-001-FINAL-1.0.md)", f"[`CFA4-KDENLIVE-PLAN-001`]({KDEN_PLAN})"),
    ("[`CFA4-KDENLIVE-EXECUTION-PLAN-001`](https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-editor/docs/plans/CFA4-KDENLIVE-EXECUTION-PLAN-001-1.0.md)", f"[`CFA4-KDENLIVE-EXECUTION-PLAN-001`]({KDEN_EXEC})"),
    ("https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-AI_modules/docs/audit/F2-01-RUNTIME-DEPS-2026-10-25.md", F2A),
    ("https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-AI_modules/docs/audit/F2-01-RUNTIME-DEPS-2026-11-08.md", F2B),
]

EDITS = {
    "CLAUDE.md": [(
        "Public: [`ROADMAP.md`](ROADMAP.md), then [`docs/gaps.md`](docs/gaps.md) (ranked shortfalls) and [`docs/roadmap.md`](docs/roadmap.md) (current focus).",
        "Public: [`docs/target-app-parity.md`](docs/target-app-parity.md) (stage, readiness numbers), then [`docs/gaps.md`](docs/gaps.md) (ranked shortfalls).")],
    "CONTRIBUTING.md": [(
        "[docs/agents.md](docs/agents.md), [ROADMAP.md](ROADMAP.md).",
        "[docs/agents.md](docs/agents.md), [docs/target-app-parity.md](docs/target-app-parity.md).")],
    "docs/agents.md": [
        ("3. [ROADMAP.md](../ROADMAP.md) for the summary, then [gaps.md](gaps.md) (the ranked shortfalls) first,\n   [target-app-parity.md](target-app-parity.md) and [roadmap.md](roadmap.md) (milestones, current focus).",
         "3. [target-app-parity.md](target-app-parity.md) for the summary (stage, readiness numbers), then\n   [gaps.md](gaps.md) (the ranked shortfalls) and the other parity docs."),
        ("the progress docs when a milestone moves (ROADMAP.md, docs/roadmap.md, the relevant parity doc\n   and gaps.md, with their timestamps)",
         "the progress docs when a milestone moves (the relevant parity doc and gaps.md, with their timestamps)"),
        ("the crate README and the progress docs (ROADMAP.md, docs/gaps.md, the parity docs) are updated where relevant;",
         "the crate README and the progress docs (docs/gaps.md, the parity docs) are updated where relevant;"),
        ("ROADMAP.md and [target-app-parity.md](target-app-parity.md) keep two numbers:",
         "[target-app-parity.md](target-app-parity.md) keeps two numbers:"),
    ],
    "docs/contributing.md": [
        ("[roadmap.md](roadmap.md) (summary in [ROADMAP.md](../ROADMAP.md)).", "[target-app-parity.md](target-app-parity.md)."),
        ("update its row in [roadmap.md](roadmap.md) (status, what's done, estimates), the summary in `ROADMAP.md`, and the parity doc and [gaps.md](gaps.md) entry it moves",
         "update [target-app-parity.md](target-app-parity.md) (status, what's done, estimates), and the parity doc and [gaps.md](gaps.md) entry it moves"),
    ],
    "docs/testing.md": [("[ROADMAP.md](../ROADMAP.md).", "[target-app-parity.md](target-app-parity.md).")],
    "docs/target-app-parity.md": [
        ("[ROADMAP.md](../ROADMAP.md) summarizes it; [gaps.md](gaps.md) lists every shortfall one at a time.",
         "This page is the summary; [gaps.md](gaps.md) lists every shortfall one at a time."),
        ("[core-workflow gate](roadmap.md#alpha-gate).", "core-workflow gate."),
        ("([roadmap.md](roadmap.md#alpha-gate): all six", "(the core-workflow gate: all six"),
        ("(docs/roadmap.md#alpha-gate)", "(`docs/roadmap.md#alpha-gate`, historical)"),
        ("It passes the core-workflow gate (the core-workflow gate: all six", "It passes the core-workflow gate (all six"),
    ],
    "docs/rules/platform.md": [(
        "- [ROADMAP.md](../../ROADMAP.md), [docs/target-app-parity.md](../../docs/target-app-parity.md), [docs/gaps.md](../../docs/gaps.md):",
        "- [docs/target-app-parity.md](../../docs/target-app-parity.md), [docs/gaps.md](../../docs/gaps.md):")],
    "docs/adr/ADR-0003-aswf-and-conversion-sources.md": [(
        "- A render-terv ([`CFA4-RENDER-INTEGRATION-PLAN-001`](https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-editor/docs/plans/CFA4-RENDER-INTEGRATION-PLAN-001.md)) Natron-sorait",
        f"- A render-terv ([`CFA4-RENDER-INTEGRATION-PLAN-001`]({RENDER})) Natron-sorait")],
    "docs/adr/ADR-0012-control-surface.md": [(
        "`CFA4-KDENLIVE-PLAN-001-FINAL-1.0.md`", f"[`CFA4-KDENLIVE-PLAN-001`]({KDEN_PLAN})")],
    "docs/audit/smart-edit-baseline.md": [(
        "A `docs/roadmap.md` M6-sora és a `docs/gaps.md` a\n  „smart render”-t",
        "A `docs/gaps.md` a\n  „smart render”-t")],
    "docs/audit/SCE-001-P0-AUDIT-2026-11-08.md": [("(`docs/roadmap.md`)", "(`docs/target-app-parity.md`)")],
    "crates/render/src/key_measure_tests.rs": [(
        "`docs/audit/GREENSCREEN-Z0-KEYER-MEASUREMENT-2026-11-24.md`",
        "the GREENSCREEN Z0 measurement in CFA4-Plans\n//! (`archive/source-documents/CFA4-editor/docs/audit/GREENSCREEN-Z0-KEYER-MEASUREMENT-2026-11-24.md`)")],
    "python/tests/test_render_fixtures.py": [
        ('PLAN = rf.ROOT / "docs" / "plans" / "CFA4-RENDER-INTEGRATION-PLAN-001.md"',
         '# The plan lives in CFA4-Plans (AGENTS.md R1.14d); the surviving local AC meter map names every AC.\nPLAN = rf.ROOT / "docs" / "audit" / "render-f0v" / "F0V-ac-meter-map.md"'),
        ('defined = set(re.findall(r"\\| (AC-\\d\\d[abc]?) \\|", PLAN.read_text(encoding="utf-8")))\n    assert defined, "plan copy has no AC table"',
         'defined = set(re.findall(r"\\| (AC-\\d\\d[abc]?) ", PLAN.read_text(encoding="utf-8")))\n    assert defined, "AC meter map has no AC rows"'),
    ],
    "python/tests/test_spec_graph_parity.py": [(
        '"scope_plans": ["docs/plans/CFA4-AI-ORCHESTRATION-F2-001.md"],',
        '"scope_plans": ["docs/plans/README.md"],')],
    "scripts/dev/ctx_archive_measure.py": [
        ('    plan = (ROOT / "docs/plans/CFA4-DEV-CONTEXT-MODE-001-ERTEKELES-FEJLESZTES.md").read_text()\n    docs = [\n        ("docs/plans/CFA4-DEV-CONTEXT-MODE-001-ERTEKELES-FEJLESZTES.md", "G11 Magyar nyelvű keresés trigram", ["unicode61 remove_diacritics 2"]),\n        ("docs/plans/CFA4-DEV-CONTEXT-MODE-001-ERTEKELES-FEJLESZTES.md", "CM-L5 Gateway fiók előfizetés hosztolt hívás", ["Nincs Gateway, fiók, előfizetés"]),\n',
         '    plan = (ROOT / "docs/development/context-archive.md").read_text()\n    docs = [\n        ("docs/development/context-archive.md", "G11 Magyar nyelvű keresés trigram", ["SQLite FTS5"]),\n        ("docs/development/context-archive.md", "CM-L5 Gateway fiók előfizetés hosztolt hívás", ["No network, no command execution"]),\n'),
        ('HU_SOURCES = ["docs/plans/CFA4-DEV-CONTEXT-MODE-001-ERTEKELES-FEJLESZTES.md", "docs/coordination.md", "AGENTS.md",\n              "docs/plans/CFA4-DEV-CONTEXT-MODE-001-CM1-JEGYZOKONYV.md"]',
         'HU_SOURCES = ["docs/development/context-archive.md", "docs/coordination.md", "AGENTS.md"]'),
    ],
    "python/cfa4_devtools/spec_graph.py": [(
        "def norm(text: str) -> str:",
        "def external(path: object) -> bool:\n"
        '    """A reference may point outside the repository: plans and measurements live in CFA4-Plans (R1.14d)."""\n'
        '    return str(path).startswith(("https://", "http://"))\n\n\n'
        "def norm(text: str) -> str:"),
        ("        source = ROOT / str(req.get(\"source\", \"\"))\n        if not source.is_file():",
         "        source = ROOT / str(req.get(\"source\", \"\"))\n        if external(req.get(\"source\")):\n"
         "            pass  # external source: the anchor cannot be checked offline, the link is the reference\n"
         "        elif not source.is_file():"),
        ("            if not (ROOT / str(path)).exists():\n                problems.append(f\"{rid}: dangling path {path}\")",
         "            if not external(path) and not (ROOT / str(path)).exists():\n                problems.append(f\"{rid}: dangling path {path}\")"),
        ("        if not (ROOT / str(plan)).is_file():\n            problems.append(f\"scope plan {plan} does not exist\")",
         "        if not external(plan) and not (ROOT / str(plan)).is_file():\n            problems.append(f\"scope plan {plan} does not exist\")"),
    ],
    "docs/development/ai-orchestration/spec/requirements.toml": [
        ('"docs/plans/CFA4-AI-ORCHESTRATION-F2-001.md"', f'"{F2}"'),
        ('"docs/development/ai-orchestration/CFA4-DEV-AI-ORCHESTRATION-001-FINAL-1.2-felho.md"', f'"{AI12}"'),
    ],
}


def main() -> int:
    for rel, pairs in EDITS.items():
        path = ROOT / rel
        text = path.read_text(encoding="utf-8")
        for old, new in pairs:
            if old not in text:
                print(f"missing in {rel}: {old[:70]!r}", file=sys.stderr)
                return 1
            text = text.replace(old, new)
        path.write_text(text, encoding="utf-8")

    seen = 0
    for path in ROOT.rglob("*"):
        rel = path.relative_to(ROOT).as_posix()
        if not path.is_file() or rel.startswith((".git/", ".venv/", "target/")) or path.suffix in {".png", ".ico", ".ttf", ".woff"}:
            continue
        try:
            text = path.read_text(encoding="utf-8")
        except (UnicodeDecodeError, OSError):
            continue
        new = text
        for old, rep in GLOBAL:
            new = new.replace(old, rep)
        if new != text:
            path.write_text(new, encoding="utf-8")
            seen += 1
    print(f"link files updated: {seen}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
