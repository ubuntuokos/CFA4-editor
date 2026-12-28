# SPEC – követelmény- és SPEC-gráf (CFA4-DEV-AI-ORCHESTRATION-001, F2 / WP3)

Generált nézet: ne szerkeszd kézzel. A forrás a [`requirements.toml`](requirements.toml);
újragenerálás: `.venv/bin/python -m cfa4_devtools.spec_graph --write`.
A követelmény szövege a forrásfájlban van, itt csak hivatkozás áll.

| Azonosító | Követelmény | Forrás | Modul | Terv | Szabály | Issue | Állapot |
|---|---|---|---|---|---|---|---|
| `CFA4-REQ-001` | Qt6 GUI first; Rust engine underneath; egui frozen | `VISION.md` | `python/cfa4_qt`, `crates/engine` | `docs/adr/ADR-F8-QT6-RUST-ENGINE-2026-10-23.md` | `CFA4-RULE-016` | – | active |
| `CFA4-REQ-002` | Own Rust engine is the base; FFmpeg and GStreamer only through the router | `VISION.md` | `crates/route`, `crates/gstreamer`, `crates/ffmpeg` | `docs/adr/ADR-0005-media-backends.md`, `docs/adr/ADR-0002-gstreamer-backend.md` | `CFA4-RULE-008` | – | active |
| `CFA4-REQ-003` | Runs on every graphical Ubuntu variant (now 26.04 LTS, AMD64) | `VISION.md` | – | – | `CFA4-RULE-002` | – | active |
| `CFA4-REQ-004` | AI is local by default; user data does not leave the machine | `VISION.md` | – | – | – | – | active |
| `CFA4-REQ-005` | GPU vendor neutrality, always a CPU fallback for media | `VISION.md` | `crates/gpu` | – | `CFA4-RULE-015` | – | active |
| `CFA4-REQ-006` | Evidence, not claims: a feature is done only when a test or a real measurement shows it | `VISION.md` | – | – | `CFA4-RULE-013`, `CFA4-RULE-034` | – | active |
| `CFA4-REQ-007` | Every plan lives on main | `VISION.md` | – | `docs/plans/README.md` | `CFA4-RULE-026`, `CFA4-RULE-027`, `CFA4-RULE-036` | – | active |
| `CFA4-REQ-008` | Separately launchable parts, one CFA4 (one engine, data model, commands) | `VISION.md` | – | – | – | – | active |
| `CFA4-REQ-009` | Never crash: errors are values, the UI keeps running | `AGENTS.md` | – | `docs/rules/never-crash.md` | `CFA4-RULE-001` | – | active |
| `CFA4-REQ-010` | Licence: GPL-3.0-or-later, no closed or incompatible code, no upstream brand | `AGENTS.md` | – | `docs/licensing.md` | `CFA4-RULE-004`, `CFA4-RULE-005` | – | active |
| `CFA4-REQ-011` | Assets: no Adobe assets, open licence and attribution for every asset | `AGENTS.md` | – | `docs/rules/assets.md` | `CFA4-RULE-006`, `CFA4-RULE-007` | – | active |
| `CFA4-REQ-012` | Layering, exact time (Tick) and chrono for calendar time | `AGENTS.md` | `crates/time` | – | `CFA4-RULE-009`, `CFA4-RULE-010`, `CFA4-RULE-011` | – | active |
| `CFA4-REQ-013` | Session, branch and PR discipline; only the merge host merges to main | `AGENTS.md` | – | `docs/coordination.md` | `CFA4-RULE-017`, `CFA4-RULE-018`, `CFA4-RULE-019`, `CFA4-RULE-020`, `CFA4-RULE-024`, `CFA4-RULE-032` | – | active |
| `CFA4-REQ-014` | Quality gates and CI before every commit | `AGENTS.md` | – | – | `CFA4-RULE-003`, `CFA4-RULE-013` | – | active |
| `CFA4-REQ-015` | TC-01: one agent rule register, checked in CI | `https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-AI_modules/docs/plans/CFA4-AI-ORCHESTRATION-F2-001.md` | `docs/development/ai-orchestration/rules.toml`, `python/tests/test_agent_rules_parity.py` | `https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-AI_modules/docs/plans/CFA4-AI-ORCHESTRATION-F2-001.md`, `docs/plans/CFA4-AI-ORCHESTRATION-F2-WP0-leltar.md` | – | #1925, #1926 | active |
| `CFA4-REQ-016` | TC-03: requirement and SPEC graph without dangling references | `https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-AI_modules/docs/plans/CFA4-AI-ORCHESTRATION-F2-001.md` | `docs/development/ai-orchestration/spec/requirements.toml`, `docs/development/ai-orchestration/spec/SPEC.md`, `python/cfa4_devtools/spec_graph.py`, `python/tests/test_spec_graph_parity.py` | `https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-AI_modules/docs/plans/CFA4-AI-ORCHESTRATION-F2-001.md` | – | – | active |
| `CFA4-REQ-017` | TC-02: one session, one container, one branch, at most one open PR | `https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-AI_modules/docs/development/ai-orchestration/CFA4-DEV-AI-ORCHESTRATION-001-FINAL-1.2-felho.md` | – | `https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-AI_modules/docs/plans/CFA4-AI-ORCHESTRATION-F2-001.md` | `CFA4-RULE-032`, `CFA4-RULE-031` | #336 | active |
| `CFA4-REQ-018` | AIQT 1.0.6 application profile (taken / skipped, with reasons) | `https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-AI_modules/docs/plans/CFA4-AI-ORCHESTRATION-F2-001.md` | `docs/development/ai-orchestration/CFA4-AIQT-PROFILE-001.md` | `https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-AI_modules/docs/plans/CFA4-AI-ORCHESTRATION-F2-001.md` | – | – | active |
| `CFA4-REQ-019` | Execution-level enforcement of the prohibitions (hooks, permissions) | `https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-AI_modules/docs/plans/CFA4-AI-ORCHESTRATION-F2-001.md` | – | `https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-AI_modules/docs/plans/CFA4-AI-ORCHESTRATION-F2-001.md` | – | – | planned |
