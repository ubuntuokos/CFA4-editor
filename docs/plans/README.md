# Tervek – projektjegyzék

Egy projektnek egy tervfájlja van: `docs/plans/<PROJEKT-ID>.md` ([`AGENTS.md`](../../AGENTS.md) R1.14b,
[CFA4-EGY-PROJEKT-EGY-TERV-001](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-EGY-PROJEKT-EGY-TERV-001.md)). Minden szakasz, szakaszterv, validáció, jelentés és
tervmódosítás ennek a fájlnak egy fejezete; a változások a fájl végi „Változásnapló” fejezetbe kerülnek. Gépi adat
(mérés, JSON-séma) a `docs/plans/<PROJEKT-ID>/` mappába kerül, szöveges terv nélkül.

Az új tervek a `ubuntuokos/CFA4-Plans` tárolóban készülnek, és onnan kell olvasni őket (AGENTS.md
R1.14). Ez a jegyzék a projektek központi terveire mutat. A `kanonikus-plans` állapotú
tervek helyi másolatát nem tároljuk.

Új projektsor csak a tulajdonos jóváhagyásával kerülhet ide; a PR leírásában a jóváhagyás idézete kötelező.
A `cfa4-plan-index` ellenőrzés (`scripts/ci/check_plan_index.py`, a `cargo-check` kapu része) elbuktatja a PR-t, ha
a `docs/plans/` mappába nem jegyzett fájl kerül, ha egy projektmappába Markdown kerül, vagy ha az összevonandó
fájlok listája bővül.

Állapotok: `fut`, `vár`, `lezárt`, `összevonandó`, `nincs megadva`, `kanonikus-plans`. A projekt saját munkamenete állítja be. A `kanonikus-plans` állapotú projekt tervfájlja csak a `CFA4-Plans` tárolóban van (AGENTS.md R1.14d), itt nincs másolata.

## Projektek

| Projekt | Tervfájl | Állapot | Utolsó jóváhagyás |
|---|---|---|---|
| `agtorles-lista` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `AI-LELTAR-2026-12-06` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/AI-LELTAR-2026-12-06.md) | kanonikus-plans | – |
| `AI-MODULES-DONTESEK-2026-12-06` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/AI-MODULES-DONTESEK-2026-12-06.md) | kanonikus-plans | – |
| `ape-orakulum-dontes` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `AV2-CODEC-PLAN` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-AI-200-TERV-002` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-AI-200-TERV-002.md) | kanonikus-plans | – |
| `CFA4-AI-FOLEY-MMAUDIO-2026-10-26` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-AI-FOLEY-MMAUDIO-2026-10-26.md) | kanonikus-plans | – |
| `CFA4-AI-JOBS-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-AI-JOBS-001.md) | kanonikus-plans | 2026-12-14 |
| `CFA4-AI-MATTING-ENGINE-001-F0-AUDIT-LICENCKAPU-2026-12-11` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-AI-MATTING-ENGINE-001-F0-AUDIT-LICENCKAPU-2026-12-11.md) | kanonikus-plans | – |
| `CFA4-AI-MODULES-ATHELYEZES-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-AI-MODULES-ATHELYEZES-001.md) | kanonikus-plans | 2026-12-12 |
| `CFA4-AI-MODULES-ATHELYEZES-001-MODOSITAS-2026-12-11` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-AI-MODULES-ATHELYEZES-001-MODOSITAS-2026-12-11.md) | kanonikus-plans | – |
| `CFA4-AMPERITE-INTEGRATION-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-AMPERITE-INTEGRATION-001.md) | kanonikus-plans | 2026-12-17 |
| `CFA4-DEV-OPENSET-LLM-001-rekonstrukcio` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-DEV-OPENSET-LLM-001-rekonstrukcio.md) | kanonikus-plans | – |
| `CFA4-NVIDIA-TECHNOLOGY-ADAPTATION-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-NVIDIA-TECHNOLOGY-ADAPTATION-001.md) | kanonikus-plans | 2026-12-12 |
| `CFA4-AACS-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-AACS-001.md) | kanonikus-plans | 2026-12-12 |
| `avs-audio-folytatas` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/avs-audio-folytatas.md) | kanonikus-plans | – |
| `backlothub` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/backlothub.md) | kanonikus-plans | 2026-12-19 |
| `CFA4-ACCEL-G5-IV1-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-ACCEL-G5-IV1-001.md) | kanonikus-plans | – |
| `CFA4-ACCEL-G5-PATCH-REVIEW-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-ACCEL-G5-PATCH-REVIEW-001.md) | kanonikus-plans | – |
| `CFA4-ACCEL-G5-REMAINING-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-ACCEL-G5-REMAINING-001.md) | kanonikus-plans | 2026-12-11 |
| `CFA4-ACCOUNT-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-ACCOUNT-001-1.0.md) | kanonikus-plans | – |
| `CFA4-ADAPTIVE-CAPABILITY-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-ADAPTIVE-CAPABILITY-001.md) | kanonikus-plans | 2026-11-14 |
| `CFA4-AGENT-RULES-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-AGENT-RULES-001.md) | kanonikus-plans | – |
| `CFA4-AI-MATTING-ENGINE-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-AI-MODULES-HIANYLISTA` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-AI-MODULES-POTLASI-TERV` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-AI-ORCHESTRATION-F2-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-AI_modules/docs/plans/CFA4-AI-ORCHESTRATION-F2-001.md) | kanonikus-plans | – |
| `CFA4-AI-ORCHESTRATION-F2-WP0-leltar` | [CFA4-AI-ORCHESTRATION-F2-WP0-leltar.md](CFA4-AI-ORCHESTRATION-F2-WP0-leltar.md) | nincs megadva | – |
| `CFA4-AI-ORCHESTRATION-OPFILES-felmeres` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-AI-ORCHESTRATION-OPFILES-felmeres.md) | kanonikus-plans | – |
| `CFA4-ALLAPOTFELMERES-ES-SORREND` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-APP-CONTEXT-MODE-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-APP-LAUNCHER-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-ARF-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-AX-INTERPRETER-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-BINAURAL-MONITOR-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-BINAURAL-MONITOR-001.md) | kanonikus-plans | – |
| `CFA4-BLURAY-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-BLURAY-001.md) | kanonikus-plans | – |
| `CFA4-BRANCH-OWNERSHIP-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-BRANCH-OWNERSHIP-001.md) | kanonikus-plans | – |
| `CFA4-CFA3-CREATIVE-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-CFA3-CREATIVE-001.md) | kanonikus-plans | – |
| `CFA4-CINECERT-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-CINEPEDIA-HIVATKOZASOK` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-CLASSIC-TRACKERS-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-CLASSIC-TRACKERS-001.md) | kanonikus-plans | – |
| `CFA4-CODEC-FELMERES-RUSTAV` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-CODEC-FELMERES-RUSTAV.md) | kanonikus-plans | 2026-12-12 |
| `CFA4-CODERABBIT-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-CODERABBIT-001.md) | kanonikus-plans | – |
| `CFA4-CONTROL-SURFACE-DEPENDENCY-AND-LICENSE-REVIEW` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-CONTROL-SURFACE-DEPENDENCY-AND-LICENSE-REVIEW.md) | kanonikus-plans | – |
| `CFA4-CONTROL-SURFACE-F0-ACCEPTANCE-REPORT` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-CONTROL-SURFACE-F0-ACCEPTANCE-REPORT.md) | kanonikus-plans | – |
| `CFA4-CONTROL-SURFACE-F0-TECHNICAL-SPEC` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-CONTROL-SURFACE-F0-TECHNICAL-SPEC.md) | kanonikus-plans | – |
| `CFA4-CONTROL-SURFACE-F1B-F2-PLAN` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-CONTROL-SURFACE-F1B-F2-PLAN.md) | kanonikus-plans | 2026-12-12 |
| `CFA4-CONTROL-SURFACE-GESTURE-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-CONTROL-SURFACE-GESTURE-PROFILE-SCHEMA` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-CONTROL-SURFACE-HID-EVALUATION` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-CONTROL-SURFACE-HID-EVALUATION.md) | kanonikus-plans | – |
| `CFA4-CONTROL-SURFACE-PROFILE-SCHEMA` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-CONTROL-SURFACE-PROTOCOL-CONTRACT` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-CONTROL-SURFACE-PROTOCOL-CONTRACT.md) | kanonikus-plans | – |
| `CFA4-DCI-FIPS-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DCPOMATIC-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DCPOMATIC-002-FINAL-1.0` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-DCPOMATIC-002-FINAL-1.0.md) | kanonikus-plans | – |
| `CFA4-DCPVAL-LIBDCP-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DCSS151-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DECKLINK-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DECKLINK-READY-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DESIGN-SYSTEM-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-DESIGN-SYSTEM-001.md) | kanonikus-plans | 2026-12-12 |
| `CFA4-DEV-AGENT-VIDEO-SKILLS-SHOTCRAFT-PLAN` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-DEV-AGENT-VIDEO-SKILLS-SHOTCRAFT-PLAN.md) | kanonikus-plans | – |
| `CFA4-DEV-CONTEXT-MODE-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-editor/docs/plans/CFA4-DEV-CONTEXT-MODE-001-ERTEKELES-FEJLESZTES.md) | kanonikus-plans | – |
| `CFA4-DEV-NVIDIA-SKILLEVALUATOR-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DEV-OPENSET-LLM-002` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-DEV-OPENSET-LLM-002.md) | kanonikus-plans | – |
| `CFA4-DEV-PLANNOTATOR-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DEV-REUSE-POLICY-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-DEV-REUSE-POLICY-001.md) | kanonikus-plans | – |
| `CFA4-DEV-RULES-BEFEJEZES-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DEV-RULES-SYNC-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DEV-WORKTRUNK-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DNEG-TECHNOLOGY-ADAPTATION-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DNEG-VFX-EGYEZTETES-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DNX-SPEC-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-DNX-SPEC-001.md) | kanonikus-plans | – |
| `CFA4-DV-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-DV-001.md) | kanonikus-plans | 2026-12-12 |
| `CFA4-DVD-MENU-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DVD-PULLDOWN-004` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-DVD-PULLDOWN-004.md) | kanonikus-plans | – |
| `CFA4-EDITOR-ALLAPOT-ES-TERVPOTLAS` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-EDITOR-HIANYJELENTES` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-EDITOR-HIANYLISTA` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-editor-kodek-allapot-es-terv` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-editor-kodek-allapot-es-terv.md) | kanonikus-plans | – |
| `CFA4-EDITOR-REPO-AUDIT` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-EDITOR-REPO-ELLENORZES` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-EDITOR-TERVELLENORZES` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-EFFECTCHAIN-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-EGY-PROJEKT-EGY-TERV-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-EGY-PROJEKT-EGY-TERV-001.md) | kanonikus-plans | 2026-12-12 |
| `CFA4-ETSI-TS103491-DTS-UHD` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-EVENT-FABRIC-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-EXCLUSION-REGISTER-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-EXCLUSION-REGISTER-001.md) | kanonikus-plans | 2026-12-12 |
| `CFA4-FEJLESZTESI-ELLENOR-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-FFMPEG-9.1-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-FFMPEG-9.1-001.md) | kanonikus-plans | – |
| `CFA4-FFMPEG-BACKEND-R1` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-FFMPEG-BACKEND-R1.md) | kanonikus-plans | – |
| `CFA4-FFMPEG-SKILL-F0` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-FFMPEG-SKILL-PLAN-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-FFMPEG-SKILL-PLAN-001.md) | kanonikus-plans | – |
| `CFA4-FILE-SERVICES-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-FINAL-PLAN` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-FINAL-PLAN.md) | kanonikus-plans | – |
| `CFA4-FINAL-PLAN-F0-JELENTES-1` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-FINAL-PLAN-F0-JELENTES-1.md) | kanonikus-plans | – |
| `CFA4-FINAL-PLAN-F0-JELENTES-2-SZERZODESEK` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-FINAL-PLAN-F0-JELENTES-2-SZERZODESEK.md) | kanonikus-plans | – |
| `CFA4-FINAL-PLAN-F0-JELENTES-3-DONOR-LELTAR` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-FINAL-PLAN-F0-JELENTES-3-DONOR-LELTAR.md) | kanonikus-plans | – |
| `CFA4-FINAL-PLAN-F0-JELENTES-4-AVS-DONOROK-HIANYELEMZES` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-FINAL-PLAN-F0-JELENTES-4-AVS-DONOROK-HIANYELEMZES.md) | kanonikus-plans | – |
| `CFA4-FINAL-PLAN-F0-LEZARAS` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-FINAL-PLAN-F0-LEZARAS.md) | kanonikus-plans | – |
| `CFA4-GDC-KEZIKONYVEK` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-GPU-INTEROP-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-GPU-INTEROP-001.md) | kanonikus-plans | – |
| `CFA4-GREENSCREEN-MATTING-INTEGRATION-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-HIANYLISTA-ES-POTLASI-TERV` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-HUNGARIAN-TRANSLATION-ENGINE-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-HW-CONTROL-SURFACES-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-ISDCF-DOCS-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-KDENLIVE-EXECUTION-PLAN-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-editor/docs/plans/CFA4-KDENLIVE-EXECUTION-PLAN-001-1.0.md) | kanonikus-plans | – |
| `CFA4-KDENLIVE-K37-COMPARISON-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-KDENLIVE-KDN20-EFFECT-MAP-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-KDENLIVE-KDN21-LUMAS-LUTS-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-KDENLIVE-KDN21-LUMAS-LUTS-001.md) | kanonikus-plans | – |
| `CFA4-KDENLIVE-PLAN-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-editor/docs/plans/CFA4-KDENLIVE-PLAN-001-FINAL-1.0.md) | kanonikus-plans | – |
| `CFA4-KODEK-UTOLAGOS-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-KODEK-UTOLAGOS-001.md) | kanonikus-plans | 2026-12-12 |
| `CFA4-LCEVC-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-LCEVC-001.md) | kanonikus-plans | 2026-12-12 |
| `CFA4-LINEART-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-LINEART-001.md) | kanonikus-plans | – |
| `CFA4-LINTS-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-LINTS-001.md) | kanonikus-plans | – |
| `CFA4-LINUX-ONLY-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-LINUX-ONLY-001.md) | kanonikus-plans | 2026-12-13 |
| `CFA4-LIVE-STUDIO-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-LIVE-STUDIO-001.md) | kanonikus-plans | – |
| `CFA4-LOSSLESS-MEDIA-TOOLS-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-MEDIA-INTELLIGENCE-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-MEDIA-INTELLIGENCE-001.md) | kanonikus-plans | 2026-12-18 |
| `CFA4-MXF-ST429-SZABVANYOK` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-NVDEC-CUARRAY-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-NVDEC-CUARRAY-001.md) | kanonikus-plans | – |
| `CFA4-NVENC-131` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-NYILT-TITKOSITAS-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-NYILT-TITKOSITAS-001.md) | kanonikus-plans | 2026-12-12 |
| `CFA4-OPEN-EDITORS-PARITY-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-OPEN-EDITORS-PARITY-001.md) | kanonikus-plans | – |
| `CFA4-OPENSHOT-ELEMZES-002` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-OPENSHOT-ELEMZES-002.md) | kanonikus-plans | 2026-12-12 |
| `CFA4-OPENUSD-3D-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-OPENUSD-3D-EXPORT-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-OPENUSD-SOURCEBUILD-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-PARITY-G7` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-PIXAR-DONOR-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-PLAYOUT-VERIFY-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-POINTCLOUD-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-PROCODEC-002` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-PROCODEC-RAW-SORREND` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-PRORES-RAW-ERTEKELES` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-PY-TYPING-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-PY-TYPING-001.md) | kanonikus-plans | – |
| `CFA4-QT6-FINISH-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-QT6-FINISH-001.md) | kanonikus-plans | – |
| `CFA4-QT6-UI-ELEMZES-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-RENDER-INTEGRATION-PLAN-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/archive/source-documents/CFA4-editor/docs/plans/CFA4-RENDER-INTEGRATION-PLAN-001.md) | kanonikus-plans | – |
| `CFA4-ROCM-TECHNOLOGY-ADAPTATION-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-ROCM-TECHNOLOGY-ADAPTATION-001.md) | kanonikus-plans | 2026-12-12 |
| `CFA4-RULE-PERF-GATE-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-RULE-PERF-GATE-001.md) | kanonikus-plans | – |
| `CFA4-RULES-REFS-CLEANUP-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-RULES-REFS-CLEANUP-001.md) | kanonikus-plans | – |
| `CFA4-RUST-MIGRATION-VALIDATION-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-RUST-MIGRATION-VALIDATION-001.md) | kanonikus-plans | 2026-12-18 |
| `CFA4-SCE-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SCE-001.md) | kanonikus-plans | 2026-12-14 |
| `CFA4-SECURITY-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SECURITY-001.md) | kanonikus-plans | – |
| `CFA4-SEQUENCE-PROFILES-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SEQUENCE-PROFILES-001.md) | kanonikus-plans | – |
| `CFA4-SETTINGS-HW-002` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SETTINGS-HW-002.md) | kanonikus-plans | – |
| `CFA4-SETTINGS-HW-003` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SETTINGS-HW-003.md) | kanonikus-plans | – |
| `CFA4-SETTINGS-HW-004` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SETTINGS-HW-004.md) | kanonikus-plans | – |
| `CFA4-SETTINGS-HW-005` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SETTINGS-HW-005.md) | kanonikus-plans | – |
| `CFA4-SETTINGS-HW-006` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SETTINGS-HW-006.md) | kanonikus-plans | – |
| `CFA4-SETTINGS-HW-007` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SETTINGS-HW-007.md) | kanonikus-plans | – |
| `CFA4-SETTINGS-HW-008` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SETTINGS-HW-008.md) | kanonikus-plans | – |
| `CFA4-SETTINGS-MENU-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SETTINGS-MENU-001.md) | kanonikus-plans | – |
| `CFA4-SETTINGS-PAGES-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SETTINGS-PAGES-001.md) | kanonikus-plans | – |
| `CFA4-SETTINGS-ROOT-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-SHADERS-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SHADERS-001.md) | kanonikus-plans | 2026-12-12 |
| `CFA4-SHOTCUT-CAPABILITY-ADAPTATION-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SHOTCUT-CAPABILITY-ADAPTATION-001.md) | kanonikus-plans | – |
| `CFA4-SKILLS-PLAN-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-SMART-CUT-RENDER-R1` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SMART-CUT-RENDER-R1.md) | kanonikus-plans | – |
| `CFA4-SMART-CUT-RENDER-R2` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SMART-CUT-RENDER-R2.md) | kanonikus-plans | – |
| `CFA4-SMPTE-GAP-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SMPTE-GAP-001.md) | kanonikus-plans | – |
| `CFA4-SMPTE-GAP-002` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SMPTE-GAP-002.md) | kanonikus-plans | – |
| `CFA4-ST2098-IAB` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-ST430-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-STABILIZER-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-STABILIZER-001.md) | kanonikus-plans | – |
| `CFA4-SUPERPOWERS-COST-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SUPERPOWERS-COST-001.md) | kanonikus-plans | – |
| `CFA4-SZABALY-MERES-2026-12-11` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SZABALY-MERES-2026-12-11.md) | kanonikus-plans | – |
| `CFA4-TITLE-CREDITS-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-TV-EDITING-STUDIO-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-TV-INGEST-RUNDOWN-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-TV-LOKALIZACIO-ES-CSOMAGOLAS-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-TV-LOKALIZACIO-ES-CSOMAGOLAS-001.md) | kanonikus-plans | 2026-12-19 |
| `CFA4-TV-REPO-ALLAPOT-ES-POTLAS-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-TV-REPO-ALLAPOT-ES-POTLAS-001.md) | kanonikus-plans | – |
| `CFA4-UNDO-STRUCTURE-SHARING-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-UPSTREAM-SYNC-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-UPSTREAM-SYNC-001.md) | kanonikus-plans | – |
| `CFA4-V1-SILENCE-REMOVAL-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-V1-SILENCE-REMOVAL-001.md) | kanonikus-plans | – |
| `CFA4-VENTURI-PARITY-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-VENTURI-PARITY-001.md) | kanonikus-plans | – |
| `CFA4-VFX-001` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-VFX-001.md) | kanonikus-plans | – |
| `CFA4-VFX-CATALOG-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-VIDEO-EXTERNAL-SOURCES-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-VIDEO-SCRAPING-APIS-ADOPTION-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-VVC-00-data` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-VVC-00-REPORT` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-VVC-02-G2` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-VVC-02-KONFORMANCIA` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-VVC-02-REPORT` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-VVC-PLAN-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-Z2-Z3-ELOFELTETEL-FELMERES` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CHAPTERS-DASH` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CODEC-BACKLOG` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CODEC-BACKLOG-PLAN` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `DCP-VALIDATION` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `DEV-RULES-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `ffmpeg-f2-dontesi-anyag` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `ffmpeg-minta-tablazat` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/ffmpeg-minta-tablazat.md) | kanonikus-plans | – |
| `GOP-SMART-CUT` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `HEVC-ENC-BFRAMES-171` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/HEVC-ENC-BFRAMES-171.md) | kanonikus-plans | 2026-12-12 |
| `HLS-ABR-WEBVTT` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `kdenlive-bekotes-maradek-javaslat` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `matroska-codec-hianylista` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/matroska-codec-hianylista.md) | kanonikus-plans | – |
| `MEDIA-QC` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `merge-queue-terv` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `OBJECT-MASK-PLAN-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `OTIO-INTEGRATION` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `OXIMEDIA-FOLLOWUP` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `pr-tervek-allapot` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `PRPROJ-IMPORT` | [CFA4-Plans](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/PRPROJ-IMPORT.md) | kanonikus-plans | 2026-12-12 |
| `REPO-GAPS` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `settings-menu` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `SMART-RENDER` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `SUBTITLE-STUDIO-PLAN-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `TIMECODE-SYNC-LTC-MTC` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |

## Összevonandó fájlok

Ezek a fájlok a projektjük tervfájljába olvadnak össze (D3b): a projekt saját munkamenete az első tervmódosításakor
egy fájlba, fejezetekbe vonja őket, a régi fájlokat törli, és a soraikat innen eltávolítja; abban a PR-ban más nem
változik. Ha egy fájl valójában egy másik projekthez tartozik, a sora oda kerül át. A lista csak csökkenhet.

- [`backlothub/`](backlothub/) → `backlothub`
- [`CFA4-BRANCH-OWNERSHIP-001-data/`](CFA4-BRANCH-OWNERSHIP-001-data/) → `CFA4-BRANCH-OWNERSHIP-001`
- [`CFA4-CONTROL-SURFACE-GESTURE-PROFILE-SCHEMA.json`](CFA4-CONTROL-SURFACE-GESTURE-PROFILE-SCHEMA.json) → `CFA4-CONTROL-SURFACE-GESTURE-PROFILE-SCHEMA`
- [`CFA4-CONTROL-SURFACE-PROFILE-SCHEMA.json`](CFA4-CONTROL-SURFACE-PROFILE-SCHEMA.json) → `CFA4-CONTROL-SURFACE-PROFILE-SCHEMA`
- [`CFA4-VVC-00-data/`](CFA4-VVC-00-data/) → `CFA4-VVC-00-data`
- [`settings-menu/`](settings-menu/) → `settings-menu`
