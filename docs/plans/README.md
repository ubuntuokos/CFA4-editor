# Tervek – projektjegyzék

Egy projektnek egy tervfájlja van: `docs/plans/<PROJEKT-ID>.md` ([`AGENTS.md`](../../AGENTS.md) R1.14b,
[CFA4-EGY-PROJEKT-EGY-TERV-001](CFA4-EGY-PROJEKT-EGY-TERV-001.md)). Minden szakasz, szakaszterv, validáció, jelentés és
tervmódosítás ennek a fájlnak egy fejezete; a változások a fájl végi „Változásnapló” fejezetbe kerülnek. Gépi adat
(mérés, JSON-séma) a `docs/plans/<PROJEKT-ID>/` mappába kerül, szöveges terv nélkül.

Az új tervek a `ubuntuokos/CFA4-Plans` tárolóban készülnek, és onnan kell olvasni őket (AGENTS.md
R1.14); ez a jegyzék és a `docs/plans/` mappa a másolat. A `CFA4-Plans` megfelelő példánya:
`CFA4-editor/docs/plans/README.md`.

Új projektsor csak a tulajdonos jóváhagyásával kerülhet ide; a PR leírásában a jóváhagyás idézete kötelező.
A `cfa4-plan-index` ellenőrzés (`scripts/ci/check_plan_index.py`, a `cargo-check` kapu része) elbuktatja a PR-t, ha
a `docs/plans/` mappába nem jegyzett fájl kerül, ha egy projektmappába Markdown kerül, vagy ha az összevonandó
fájlok listája bővül.

Állapotok: `fut`, `vár`, `lezárt`, `összevonandó`, `nincs megadva`. A projekt saját munkamenete állítja be.

## Projektek

| Projekt | Tervfájl | Állapot | Utolsó jóváhagyás |
|---|---|---|---|
| `agtorles-lista` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `AI-LELTAR-2026-12-06` | [AI-LELTAR-2026-12-06.md](AI-LELTAR-2026-12-06.md) | nincs megadva | – |
| `AI-MODULES-DONTESEK-2026-12-06` | [AI-MODULES-DONTESEK-2026-12-06.md](AI-MODULES-DONTESEK-2026-12-06.md) | nincs megadva | – |
| `ape-orakulum-dontes` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `AV2-CODEC-PLAN` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-AI-200-TERV-002` | [CFA4-AI-200-TERV-002.md](CFA4-AI-200-TERV-002.md) | nincs megadva | – |
| `CFA4-AI-FOLEY-MMAUDIO-2026-10-26` | [CFA4-AI-FOLEY-MMAUDIO-2026-10-26.md](CFA4-AI-FOLEY-MMAUDIO-2026-10-26.md) | nincs megadva | – |
| `CFA4-AI-JOBS-001` | [CFA4-AI-JOBS-001.md](CFA4-AI-JOBS-001.md) | vár | 2026-12-14 |
| `CFA4-AI-MATTING-ENGINE-001-F0-AUDIT-LICENCKAPU-2026-12-11` | [CFA4-AI-MATTING-ENGINE-001-F0-AUDIT-LICENCKAPU-2026-12-11.md](CFA4-AI-MATTING-ENGINE-001-F0-AUDIT-LICENCKAPU-2026-12-11.md) | nincs megadva | – |
| `CFA4-AI-MODULES-ATHELYEZES-001` | [CFA4-AI-MODULES-ATHELYEZES-001.md](CFA4-AI-MODULES-ATHELYEZES-001.md) | fut | 2026-12-12 |
| `CFA4-AI-MODULES-ATHELYEZES-001-MODOSITAS-2026-12-11` | [CFA4-AI-MODULES-ATHELYEZES-001-MODOSITAS-2026-12-11.md](CFA4-AI-MODULES-ATHELYEZES-001-MODOSITAS-2026-12-11.md) | nincs megadva | – |
| `CFA4-AI-UTEMTERV-2026-11-27` | [CFA4-AI-UTEMTERV-2026-11-27.md](CFA4-AI-UTEMTERV-2026-11-27.md) | nincs megadva | – |
| `CFA4-AMPERITE-INTEGRATION-001` | [CFA4-AMPERITE-INTEGRATION-001.md](CFA4-AMPERITE-INTEGRATION-001.md) | vár | 2026-12-17 |
| `CFA4-DEV-OPENSET-LLM-001-rekonstrukcio` | [CFA4-DEV-OPENSET-LLM-001-rekonstrukcio.md](CFA4-DEV-OPENSET-LLM-001-rekonstrukcio.md) | nincs megadva | – |
| `CFA4-MODEL-MANAGER-001` | [CFA4-MODEL-MANAGER-001.md](CFA4-MODEL-MANAGER-001.md) | nincs megadva | – |
| `CFA4-NVIDIA-TECHNOLOGY-ADAPTATION-001` | [CFA4-NVIDIA-TECHNOLOGY-ADAPTATION-001.md](CFA4-NVIDIA-TECHNOLOGY-ADAPTATION-001.md) | fut | 2026-12-12 |
| `CFA4-AACS-001` | [CFA4-AACS-001.md](CFA4-AACS-001.md) | fut | 2026-12-12 |
| `avs-audio-folytatas` | [avs-audio-folytatas.md](avs-audio-folytatas.md) | nincs megadva | – |
| `backlothub` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-ACCEL-G5-IV1-001` | [CFA4-ACCEL-G5-IV1-001.md](CFA4-ACCEL-G5-IV1-001.md) | nincs megadva | – |
| `CFA4-ACCEL-G5-PATCH-REVIEW-001` | [CFA4-ACCEL-G5-PATCH-REVIEW-001.md](CFA4-ACCEL-G5-PATCH-REVIEW-001.md) | nincs megadva | – |
| `CFA4-ACCEL-G5-REMAINING-001` | [CFA4-ACCEL-G5-REMAINING-001.md](CFA4-ACCEL-G5-REMAINING-001.md) | fut | 2026-12-11 |
| `CFA4-ACCOUNT-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-ADAPTIVE-CAPABILITY-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-AGENT-RULES-001` | [CFA4-AGENT-RULES-001.md](CFA4-AGENT-RULES-001.md) | nincs megadva | – |
| `CFA4-AI-MATTING-ENGINE-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-AI-MODEL-TRAINING-001` | [CFA4-AI-MODEL-TRAINING-001.md](CFA4-AI-MODEL-TRAINING-001.md) | nincs megadva | – |
| `CFA4-AI-MODULES-HIANYLISTA` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-AI-MODULES-POTLASI-TERV` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-AI-ORCHESTRATION-F2-001` | [CFA4-AI-ORCHESTRATION-F2-001.md](CFA4-AI-ORCHESTRATION-F2-001.md) | nincs megadva | – |
| `CFA4-AI-ORCHESTRATION-F2-WP0-leltar` | [CFA4-AI-ORCHESTRATION-F2-WP0-leltar.md](CFA4-AI-ORCHESTRATION-F2-WP0-leltar.md) | nincs megadva | – |
| `CFA4-AI-ORCHESTRATION-OPFILES-felmeres` | [CFA4-AI-ORCHESTRATION-OPFILES-felmeres.md](CFA4-AI-ORCHESTRATION-OPFILES-felmeres.md) | nincs megadva | – |
| `CFA4-ALLAPOTFELMERES-ES-SORREND` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-APP-CONTEXT-MODE-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-APP-LAUNCHER-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-ARF-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-AUDIT-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-AX-INTERPRETER-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-BINAURAL-MONITOR-001` | [CFA4-BINAURAL-MONITOR-001.md](CFA4-BINAURAL-MONITOR-001.md) | nincs megadva | – |
| `CFA4-BLURAY-001` | [CFA4-BLURAY-001.md](CFA4-BLURAY-001.md) | nincs megadva | – |
| `CFA4-BRANCH-OWNERSHIP-001` | [CFA4-BRANCH-OWNERSHIP-001.md](CFA4-BRANCH-OWNERSHIP-001.md) | összevonandó | – |
| `CFA4-CFA3-CREATIVE-001` | [CFA4-CFA3-CREATIVE-001.md](CFA4-CFA3-CREATIVE-001.md) | összevonandó | – |
| `CFA4-CINECERT-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-CINEPEDIA-HIVATKOZASOK` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-CLASSIC-TRACKERS-001` | [CFA4-CLASSIC-TRACKERS-001.md](CFA4-CLASSIC-TRACKERS-001.md) | összevonandó | – |
| `CFA4-CODEC-FELMERES-RUSTAV` | [CFA4-CODEC-FELMERES-RUSTAV.md](CFA4-CODEC-FELMERES-RUSTAV.md) | lezárt | 2026-12-12 |
| `CFA4-CODERABBIT-001` | [CFA4-CODERABBIT-001.md](CFA4-CODERABBIT-001.md) | nincs megadva | – |
| `CFA4-CONTROL-SURFACE-DEPENDENCY-AND-LICENSE-REVIEW` | [CFA4-CONTROL-SURFACE-DEPENDENCY-AND-LICENSE-REVIEW.md](CFA4-CONTROL-SURFACE-DEPENDENCY-AND-LICENSE-REVIEW.md) | nincs megadva | – |
| `CFA4-CONTROL-SURFACE-F0-ACCEPTANCE-REPORT` | [CFA4-CONTROL-SURFACE-F0-ACCEPTANCE-REPORT.md](CFA4-CONTROL-SURFACE-F0-ACCEPTANCE-REPORT.md) | nincs megadva | – |
| `CFA4-CONTROL-SURFACE-F0-TECHNICAL-SPEC` | [CFA4-CONTROL-SURFACE-F0-TECHNICAL-SPEC.md](CFA4-CONTROL-SURFACE-F0-TECHNICAL-SPEC.md) | nincs megadva | – |
| `CFA4-CONTROL-SURFACE-F1B-F2-PLAN` | [CFA4-CONTROL-SURFACE-F1B-F2-PLAN.md](CFA4-CONTROL-SURFACE-F1B-F2-PLAN.md) | fut | 2026-12-12 |
| `CFA4-CONTROL-SURFACE-GESTURE-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-CONTROL-SURFACE-GESTURE-PROFILE-SCHEMA` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-CONTROL-SURFACE-HID-EVALUATION` | [CFA4-CONTROL-SURFACE-HID-EVALUATION.md](CFA4-CONTROL-SURFACE-HID-EVALUATION.md) | nincs megadva | – |
| `CFA4-CONTROL-SURFACE-PROFILE-SCHEMA` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-CONTROL-SURFACE-PROTOCOL-CONTRACT` | [CFA4-CONTROL-SURFACE-PROTOCOL-CONTRACT.md](CFA4-CONTROL-SURFACE-PROTOCOL-CONTRACT.md) | nincs megadva | – |
| `CFA4-DATA-PG-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DCI-FIPS-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DCPOMATIC-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DCPOMATIC-002-FINAL-1.0` | [CFA4-DCPOMATIC-002-FINAL-1.0.md](CFA4-DCPOMATIC-002-FINAL-1.0.md) | nincs megadva | – |
| `CFA4-DCPVAL-LIBDCP-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DCSS151-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DECKLINK-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DECKLINK-READY-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DESIGN-SYSTEM-001` | [CFA4-DESIGN-SYSTEM-001.md](CFA4-DESIGN-SYSTEM-001.md) | fut | 2026-12-12 |
| `CFA4-DEV-AGENT-VIDEO-SKILLS-SHOTCRAFT-PLAN` | [CFA4-DEV-AGENT-VIDEO-SKILLS-SHOTCRAFT-PLAN.md](CFA4-DEV-AGENT-VIDEO-SKILLS-SHOTCRAFT-PLAN.md) | nincs megadva | – |
| `CFA4-DEV-CONTEXT-MODE-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DEV-NVIDIA-SKILLEVALUATOR-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DEV-OPENSET-LLM-002` | [CFA4-DEV-OPENSET-LLM-002.md](CFA4-DEV-OPENSET-LLM-002.md) | összevonandó | – |
| `CFA4-DEV-PLANNOTATOR-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DEV-REUSE-POLICY-001` | [CFA4-DEV-REUSE-POLICY-001.md](CFA4-DEV-REUSE-POLICY-001.md) | nincs megadva | – |
| `CFA4-DEV-RULES-BEFEJEZES-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DEV-RULES-SYNC-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DEV-WORKTRUNK-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DNEG-TECHNOLOGY-ADAPTATION-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DNEG-VFX-EGYEZTETES-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DNX-SPEC-001` | [CFA4-DNX-SPEC-001.md](CFA4-DNX-SPEC-001.md) | nincs megadva | – |
| `CFA4-DV-001` | [CFA4-DV-001.md](CFA4-DV-001.md) | fut | 2026-12-12 |
| `CFA4-DVD-MENU-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-DVD-PULLDOWN-004` | [CFA4-DVD-PULLDOWN-004.md](CFA4-DVD-PULLDOWN-004.md) | nincs megadva | – |
| `CFA4-EDITOR-ALLAPOT-ES-TERVPOTLAS` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-EDITOR-HIANYJELENTES` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-EDITOR-HIANYLISTA` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-editor-kodek-allapot-es-terv` | [CFA4-editor-kodek-allapot-es-terv.md](CFA4-editor-kodek-allapot-es-terv.md) | nincs megadva | – |
| `CFA4-EDITOR-REPO-AUDIT` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-EDITOR-REPO-ELLENORZES` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-EDITOR-TERVELLENORZES` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-EFFECTCHAIN-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-EGY-PROJEKT-EGY-TERV-001` | [CFA4-EGY-PROJEKT-EGY-TERV-001.md](CFA4-EGY-PROJEKT-EGY-TERV-001.md) | fut | 2026-12-12 |
| `CFA4-ETSI-TS103491-DTS-UHD` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-EVENT-FABRIC-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-EXCLUSION-REGISTER-001` | [CFA4-EXCLUSION-REGISTER-001.md](CFA4-EXCLUSION-REGISTER-001.md) | fut | 2026-12-12 |
| `CFA4-FEJLESZTESI-ELLENOR-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-FFMPEG-9.1-001` | [CFA4-FFMPEG-9.1-001.md](CFA4-FFMPEG-9.1-001.md) | összevonandó | – |
| `CFA4-FFMPEG-BACKEND-R1` | [CFA4-FFMPEG-BACKEND-R1.md](CFA4-FFMPEG-BACKEND-R1.md) | összevonandó | – |
| `CFA4-FFMPEG-SKILL-F0` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-FFMPEG-SKILL-PLAN-001` | [CFA4-FFMPEG-SKILL-PLAN-001.md](CFA4-FFMPEG-SKILL-PLAN-001.md) | nincs megadva | – |
| `CFA4-FILE-SERVICES-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-FINAL-PLAN` | [CFA4-FINAL-PLAN.md](CFA4-FINAL-PLAN.md) | nincs megadva | – |
| `CFA4-FINAL-PLAN-F0-JELENTES-1` | [CFA4-FINAL-PLAN-F0-JELENTES-1.md](CFA4-FINAL-PLAN-F0-JELENTES-1.md) | nincs megadva | – |
| `CFA4-FINAL-PLAN-F0-JELENTES-2-SZERZODESEK` | [CFA4-FINAL-PLAN-F0-JELENTES-2-SZERZODESEK.md](CFA4-FINAL-PLAN-F0-JELENTES-2-SZERZODESEK.md) | nincs megadva | – |
| `CFA4-FINAL-PLAN-F0-JELENTES-3-DONOR-LELTAR` | [CFA4-FINAL-PLAN-F0-JELENTES-3-DONOR-LELTAR.md](CFA4-FINAL-PLAN-F0-JELENTES-3-DONOR-LELTAR.md) | nincs megadva | – |
| `CFA4-FINAL-PLAN-F0-JELENTES-4-AVS-DONOROK-HIANYELEMZES` | [CFA4-FINAL-PLAN-F0-JELENTES-4-AVS-DONOROK-HIANYELEMZES.md](CFA4-FINAL-PLAN-F0-JELENTES-4-AVS-DONOROK-HIANYELEMZES.md) | nincs megadva | – |
| `CFA4-FINAL-PLAN-F0-LEZARAS` | [CFA4-FINAL-PLAN-F0-LEZARAS.md](CFA4-FINAL-PLAN-F0-LEZARAS.md) | nincs megadva | – |
| `CFA4-GDC-KEZIKONYVEK` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-GPU-INTEROP-001` | [CFA4-GPU-INTEROP-001.md](CFA4-GPU-INTEROP-001.md) | nincs megadva | – |
| `CFA4-GREENSCREEN-MATTING-INTEGRATION-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-HIANYLISTA-ES-POTLASI-TERV` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-HUNGARIAN-TRANSLATION-ENGINE-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-HW-CONTROL-SURFACES-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-ISDCF-DOCS-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-KDENLIVE-EXECUTION-PLAN-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-KDENLIVE-K37-COMPARISON-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-KDENLIVE-KDN20-EFFECT-MAP-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-KDENLIVE-KDN21-LUMAS-LUTS-001` | [CFA4-KDENLIVE-KDN21-LUMAS-LUTS-001.md](CFA4-KDENLIVE-KDN21-LUMAS-LUTS-001.md) | nincs megadva | – |
| `CFA4-KDENLIVE-PLAN-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-KODEK-UTOLAGOS-001` | [CFA4-KODEK-UTOLAGOS-001.md](CFA4-KODEK-UTOLAGOS-001.md) | fut | 2026-12-12 |
| `CFA4-LCEVC-001` | [CFA4-LCEVC-001.md](CFA4-LCEVC-001.md) | fut | 2026-12-12 |
| `CFA4-LINEART-001` | [CFA4-LINEART-001.md](CFA4-LINEART-001.md) | összevonandó | – |
| `CFA4-LINTS-001` | [CFA4-LINTS-001.md](CFA4-LINTS-001.md) | nincs megadva | – |
| `CFA4-LINUX-ONLY-001` | [CFA4-LINUX-ONLY-001.md](CFA4-LINUX-ONLY-001.md) | fut | 2026-12-13 |
| `CFA4-LIVE-STUDIO-001` | [CFA4-LIVE-STUDIO-001.md](CFA4-LIVE-STUDIO-001.md) | összevonandó | – |
| `CFA4-LOSSLESS-MEDIA-TOOLS-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-MEDIA-INTELLIGENCE-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-MXF-ST429-SZABVANYOK` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-NVDEC-CUARRAY-001` | [CFA4-NVDEC-CUARRAY-001.md](CFA4-NVDEC-CUARRAY-001.md) | nincs megadva | – |
| `CFA4-NVENC-131` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-NYILT-TITKOSITAS-001` | [CFA4-NYILT-TITKOSITAS-001.md](CFA4-NYILT-TITKOSITAS-001.md) | fut | 2026-12-12 |
| `CFA4-OPEN-EDITORS-PARITY-001` | [CFA4-OPEN-EDITORS-PARITY-001.md](CFA4-OPEN-EDITORS-PARITY-001.md) | nincs megadva | – |
| `CFA4-OPENSHOT-ELEMZES-002` | [CFA4-OPENSHOT-ELEMZES-002.md](CFA4-OPENSHOT-ELEMZES-002.md) | fut | 2026-12-12 |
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
| `CFA4-PY-TYPING-001` | [CFA4-PY-TYPING-001.md](CFA4-PY-TYPING-001.md) | nincs megadva | – |
| `CFA4-QT6-FINISH-001` | [CFA4-QT6-FINISH-001.md](CFA4-QT6-FINISH-001.md) | nincs megadva | – |
| `CFA4-QT6-UI-ELEMZES-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-RENDER-INTEGRATION-PLAN-001` | [CFA4-RENDER-INTEGRATION-PLAN-001.md](CFA4-RENDER-INTEGRATION-PLAN-001.md) | nincs megadva | – |
| `CFA4-ROCM-TECHNOLOGY-ADAPTATION-001` | [CFA4-ROCM-TECHNOLOGY-ADAPTATION-001.md](CFA4-ROCM-TECHNOLOGY-ADAPTATION-001.md) | nincs megadva | 2026-12-12 |
| `CFA4-RULE-PERF-GATE-001` | [CFA4-RULE-PERF-GATE-001.md](CFA4-RULE-PERF-GATE-001.md) | nincs megadva | – |
| `CFA4-RULES-REFS-CLEANUP-001` | [CFA4-RULES-REFS-CLEANUP-001.md](CFA4-RULES-REFS-CLEANUP-001.md) | nincs megadva | – |
| `CFA4-SCE-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-SECURITY-001` | [CFA4-SECURITY-001.md](CFA4-SECURITY-001.md) | nincs megadva | – |
| `CFA4-SEQUENCE-PROFILES-001` | [CFA4-SEQUENCE-PROFILES-001.md](CFA4-SEQUENCE-PROFILES-001.md) | nincs megadva | – |
| `CFA4-SETTINGS-HW-002` | [CFA4-SETTINGS-HW-002.md](CFA4-SETTINGS-HW-002.md) | nincs megadva | – |
| `CFA4-SETTINGS-HW-003` | [CFA4-SETTINGS-HW-003.md](CFA4-SETTINGS-HW-003.md) | nincs megadva | – |
| `CFA4-SETTINGS-HW-004` | [CFA4-SETTINGS-HW-004.md](CFA4-SETTINGS-HW-004.md) | nincs megadva | – |
| `CFA4-SETTINGS-HW-005` | [CFA4-SETTINGS-HW-005.md](CFA4-SETTINGS-HW-005.md) | nincs megadva | – |
| `CFA4-SETTINGS-HW-006` | [CFA4-SETTINGS-HW-006.md](CFA4-SETTINGS-HW-006.md) | nincs megadva | – |
| `CFA4-SETTINGS-HW-007` | [CFA4-SETTINGS-HW-007.md](CFA4-SETTINGS-HW-007.md) | nincs megadva | – |
| `CFA4-SETTINGS-HW-008` | [CFA4-SETTINGS-HW-008.md](CFA4-SETTINGS-HW-008.md) | nincs megadva | – |
| `CFA4-SETTINGS-MENU-001` | [CFA4-SETTINGS-MENU-001.md](CFA4-SETTINGS-MENU-001.md) | nincs megadva | – |
| `CFA4-SETTINGS-PAGES-001` | [CFA4-SETTINGS-PAGES-001.md](CFA4-SETTINGS-PAGES-001.md) | nincs megadva | – |
| `CFA4-SETTINGS-ROOT-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-SHADERS-001` | [CFA4-SHADERS-001.md](CFA4-SHADERS-001.md) | fut | 2026-12-12 |
| `CFA4-SHOTCUT-CAPABILITY-ADAPTATION-001` | [CFA4-SHOTCUT-CAPABILITY-ADAPTATION-001.md](CFA4-SHOTCUT-CAPABILITY-ADAPTATION-001.md) | összevonandó | – |
| `CFA4-SKILLS-PLAN-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-SMART-CUT-RENDER-R1` | [CFA4-SMART-CUT-RENDER-R1.md](CFA4-SMART-CUT-RENDER-R1.md) | nincs megadva | – |
| `CFA4-SMART-CUT-RENDER-R2` | [CFA4-SMART-CUT-RENDER-R2.md](CFA4-SMART-CUT-RENDER-R2.md) | nincs megadva | – |
| `CFA4-SMPTE-GAP-001` | [CFA4-SMPTE-GAP-001.md](CFA4-SMPTE-GAP-001.md) | összevonandó | – |
| `CFA4-SMPTE-GAP-002` | [CFA4-SMPTE-GAP-002.md](CFA4-SMPTE-GAP-002.md) | nincs megadva | – |
| `CFA4-ST2098-IAB` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-ST430-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-STABILIZER-001` | [CFA4-STABILIZER-001.md](CFA4-STABILIZER-001.md) | nincs megadva | – |
| `CFA4-SUPERPOWERS-COST-001` | [CFA4-SUPERPOWERS-COST-001.md](CFA4-SUPERPOWERS-COST-001.md) | nincs megadva | – |
| `CFA4-SZABALY-MERES-2026-12-11` | [CFA4-SZABALY-MERES-2026-12-11.md](CFA4-SZABALY-MERES-2026-12-11.md) | nincs megadva | – |
| `CFA4-TASKSTORE-PG-001` | [CFA4-TASKSTORE-PG-001.md](CFA4-TASKSTORE-PG-001.md) | nincs megadva | – |
| `CFA4-TITLE-CREDITS-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-TV-EDITING-STUDIO-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-TV-INGEST-RUNDOWN-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-TV-REPO-ALLAPOT-ES-POTLAS-001` | [CFA4-TV-REPO-ALLAPOT-ES-POTLAS-001.md](CFA4-TV-REPO-ALLAPOT-ES-POTLAS-001.md) | nincs megadva | – |
| `CFA4-UNDO-STRUCTURE-SHARING-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `CFA4-UPSTREAM-SYNC-001` | [CFA4-UPSTREAM-SYNC-001.md](CFA4-UPSTREAM-SYNC-001.md) | nincs megadva | – |
| `CFA4-V1-SILENCE-REMOVAL-001` | [CFA4-V1-SILENCE-REMOVAL-001.md](CFA4-V1-SILENCE-REMOVAL-001.md) | nincs megadva | – |
| `CFA4-VENTURI-PARITY-001` | [CFA4-VENTURI-PARITY-001.md](CFA4-VENTURI-PARITY-001.md) | nincs megadva | – |
| `CFA4-VFX-001` | [CFA4-VFX-001.md](CFA4-VFX-001.md) | összevonandó | – |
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
| `ffmpeg-minta-tablazat` | [ffmpeg-minta-tablazat.md](ffmpeg-minta-tablazat.md) | nincs megadva | – |
| `GOP-SMART-CUT` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `HEVC-ENC-BFRAMES-171` | [HEVC-ENC-BFRAMES-171.md](HEVC-ENC-BFRAMES-171.md) | fut | 2026-12-12 |
| `HLS-ABR-WEBVTT` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `kdenlive-bekotes-maradek-javaslat` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `matroska-codec-hianylista` | [matroska-codec-hianylista.md](matroska-codec-hianylista.md) | nincs megadva | – |
| `MEDIA-QC` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `merge-queue-terv` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `OBJECT-MASK-PLAN-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `OTIO-INTEGRATION` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `OXIMEDIA-FOLLOWUP` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `pr-tervek-allapot` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `PRPROJ-IMPORT` | [PRPROJ-IMPORT.md](PRPROJ-IMPORT.md) | vár | 2026-12-12 |
| `REPO-GAPS` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `settings-menu` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `SMART-RENDER` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `SUBTITLE-STUDIO-PLAN-001` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |
| `TIMECODE-SYNC-LTC-MTC` | még nincs (fájljai: Összevonandó fájlok) | összevonandó | – |

## Összevonandó fájlok

Ezek a fájlok a projektjük tervfájljába olvadnak össze (D3b): a projekt saját munkamenete az első tervmódosításakor
egy fájlba, fejezetekbe vonja őket, a régi fájlokat törli, és a soraikat innen eltávolítja; abban a PR-ban más nem
változik. Ha egy fájl valójában egy másik projekthez tartozik, a sora oda kerül át. A lista csak csökkenhet.

- [`agtorles-lista-2026-12-06.md`](agtorles-lista-2026-12-06.md) → `agtorles-lista`
- [`ape-orakulum-dontes-2026-12-08.md`](ape-orakulum-dontes-2026-12-08.md) → `ape-orakulum-dontes`
- [`AV2-CODEC-PLAN-2026-10-29.md`](AV2-CODEC-PLAN-2026-10-29.md) → `AV2-CODEC-PLAN`
- [`backlothub/`](backlothub/) → `backlothub`
- [`CFA4-ACCOUNT-001-1.0.md`](CFA4-ACCOUNT-001-1.0.md) → `CFA4-ACCOUNT-001`
- [`CFA4-ADAPTIVE-CAPABILITY-001-osszevetes.md`](CFA4-ADAPTIVE-CAPABILITY-001-osszevetes.md) → `CFA4-ADAPTIVE-CAPABILITY-001`
- [`CFA4-ADAPTIVE-CAPABILITY-001-OSSZEVETES.md`](CFA4-ADAPTIVE-CAPABILITY-001-OSSZEVETES.md) → `CFA4-ADAPTIVE-CAPABILITY-001`
- [`CFA4-AI-MATTING-ENGINE-001-1.0.md`](CFA4-AI-MATTING-ENGINE-001-1.0.md) → `CFA4-AI-MATTING-ENGINE-001`
- [`CFA4-AI-MODULES-HIANYLISTA-2026-12-06.md`](CFA4-AI-MODULES-HIANYLISTA-2026-12-06.md) → `CFA4-AI-MODULES-HIANYLISTA`
- [`CFA4-AI-MODULES-POTLASI-TERV-2026-12-06.md`](CFA4-AI-MODULES-POTLASI-TERV-2026-12-06.md) → `CFA4-AI-MODULES-POTLASI-TERV`
- [`CFA4-ALLAPOTFELMERES-ES-SORREND-2026-11-29.md`](CFA4-ALLAPOTFELMERES-ES-SORREND-2026-11-29.md) → `CFA4-ALLAPOTFELMERES-ES-SORREND`
- [`CFA4-APP-CONTEXT-MODE-001-1.0.md`](CFA4-APP-CONTEXT-MODE-001-1.0.md) → `CFA4-APP-CONTEXT-MODE-001`
- [`CFA4-APP-CONTEXT-MODE-001-DATA-PG-JAVASLAT.md`](CFA4-APP-CONTEXT-MODE-001-DATA-PG-JAVASLAT.md) → `CFA4-APP-CONTEXT-MODE-001`
- [`CFA4-APP-LAUNCHER-001-1.0.md`](CFA4-APP-LAUNCHER-001-1.0.md) → `CFA4-APP-LAUNCHER-001`
- [`CFA4-ARF-001-0.1.md`](CFA4-ARF-001-0.1.md) → `CFA4-ARF-001`
- [`CFA4-AUDIT-001-1.0.md`](CFA4-AUDIT-001-1.0.md) → `CFA4-AUDIT-001`
- [`CFA4-AX-INTERPRETER-001-0.1.md`](CFA4-AX-INTERPRETER-001-0.1.md) → `CFA4-AX-INTERPRETER-001`
- [`CFA4-BRANCH-OWNERSHIP-001-BO1-REPORT-2026-11-15.md`](CFA4-BRANCH-OWNERSHIP-001-BO1-REPORT-2026-11-15.md) → `CFA4-BRANCH-OWNERSHIP-001`
- [`CFA4-BRANCH-OWNERSHIP-001-data/`](CFA4-BRANCH-OWNERSHIP-001-data/) → `CFA4-BRANCH-OWNERSHIP-001`
- [`CFA4-CFA3-CREATIVE-001-0.2.md`](CFA4-CFA3-CREATIVE-001-0.2.md) → `CFA4-CFA3-CREATIVE-001`
- [`CFA4-CFA3-CREATIVE-001-0.3.md`](CFA4-CFA3-CREATIVE-001-0.3.md) → `CFA4-CFA3-CREATIVE-001`
- [`CFA4-CFA3-CREATIVE-001-0.4.md`](CFA4-CFA3-CREATIVE-001-0.4.md) → `CFA4-CFA3-CREATIVE-001`
- [`CFA4-CINECERT-001-v2.3.md`](CFA4-CINECERT-001-v2.3.md) → `CFA4-CINECERT-001`
- [`CFA4-CINEPEDIA-HIVATKOZASOK-2026-11-29.md`](CFA4-CINEPEDIA-HIVATKOZASOK-2026-11-29.md) → `CFA4-CINEPEDIA-HIVATKOZASOK`
- [`CFA4-CLASSIC-TRACKERS-001-T1-JEGYZOKONYV.md`](CFA4-CLASSIC-TRACKERS-001-T1-JEGYZOKONYV.md) → `CFA4-CLASSIC-TRACKERS-001`
- [`CFA4-CONTROL-SURFACE-GESTURE-001-1.1-VALTOZASOK.md`](CFA4-CONTROL-SURFACE-GESTURE-001-1.1-VALTOZASOK.md) → `CFA4-CONTROL-SURFACE-GESTURE-001`
- [`CFA4-CONTROL-SURFACE-GESTURE-001-1.1.md`](CFA4-CONTROL-SURFACE-GESTURE-001-1.1.md) → `CFA4-CONTROL-SURFACE-GESTURE-001`
- [`CFA4-CONTROL-SURFACE-GESTURE-001-MG10-TERV.md`](CFA4-CONTROL-SURFACE-GESTURE-001-MG10-TERV.md) → `CFA4-CONTROL-SURFACE-GESTURE-001`
- [`CFA4-CONTROL-SURFACE-GESTURE-001-MG10-VALIDACIO.md`](CFA4-CONTROL-SURFACE-GESTURE-001-MG10-VALIDACIO.md) → `CFA4-CONTROL-SURFACE-GESTURE-001`
- [`CFA4-CONTROL-SURFACE-GESTURE-001-MG11-TERV.md`](CFA4-CONTROL-SURFACE-GESTURE-001-MG11-TERV.md) → `CFA4-CONTROL-SURFACE-GESTURE-001`
- [`CFA4-CONTROL-SURFACE-GESTURE-001-MG6-VALIDACIO.md`](CFA4-CONTROL-SURFACE-GESTURE-001-MG6-VALIDACIO.md) → `CFA4-CONTROL-SURFACE-GESTURE-001`
- [`CFA4-CONTROL-SURFACE-GESTURE-001-MG7-EVDEV-TERV.md`](CFA4-CONTROL-SURFACE-GESTURE-001-MG7-EVDEV-TERV.md) → `CFA4-CONTROL-SURFACE-GESTURE-001`
- [`CFA4-CONTROL-SURFACE-GESTURE-001-MG7-VALIDACIO.md`](CFA4-CONTROL-SURFACE-GESTURE-001-MG7-VALIDACIO.md) → `CFA4-CONTROL-SURFACE-GESTURE-001`
- [`CFA4-CONTROL-SURFACE-GESTURE-001-MG8-TERV.md`](CFA4-CONTROL-SURFACE-GESTURE-001-MG8-TERV.md) → `CFA4-CONTROL-SURFACE-GESTURE-001`
- [`CFA4-CONTROL-SURFACE-GESTURE-001-MG8-VALIDACIO.md`](CFA4-CONTROL-SURFACE-GESTURE-001-MG8-VALIDACIO.md) → `CFA4-CONTROL-SURFACE-GESTURE-001`
- [`CFA4-CONTROL-SURFACE-GESTURE-001-MG9-TERV.md`](CFA4-CONTROL-SURFACE-GESTURE-001-MG9-TERV.md) → `CFA4-CONTROL-SURFACE-GESTURE-001`
- [`CFA4-CONTROL-SURFACE-GESTURE-001-MG9-VALIDACIO.md`](CFA4-CONTROL-SURFACE-GESTURE-001-MG9-VALIDACIO.md) → `CFA4-CONTROL-SURFACE-GESTURE-001`
- [`CFA4-CONTROL-SURFACE-GESTURE-PROFILE-SCHEMA.json`](CFA4-CONTROL-SURFACE-GESTURE-PROFILE-SCHEMA.json) → `CFA4-CONTROL-SURFACE-GESTURE-PROFILE-SCHEMA`
- [`CFA4-CONTROL-SURFACE-PROFILE-SCHEMA.json`](CFA4-CONTROL-SURFACE-PROFILE-SCHEMA.json) → `CFA4-CONTROL-SURFACE-PROFILE-SCHEMA`
- [`CFA4-DATA-PG-001-1.0.md`](CFA4-DATA-PG-001-1.0.md) → `CFA4-DATA-PG-001`
- [`CFA4-DCI-FIPS-001-2026-11-29.md`](CFA4-DCI-FIPS-001-2026-11-29.md) → `CFA4-DCI-FIPS-001`
- [`CFA4-DCPOMATIC-001-FINAL-1.0.md`](CFA4-DCPOMATIC-001-FINAL-1.0.md) → `CFA4-DCPOMATIC-001`
- [`CFA4-DCPVAL-LIBDCP-001-FINAL-1.0.md`](CFA4-DCPVAL-LIBDCP-001-FINAL-1.0.md) → `CFA4-DCPVAL-LIBDCP-001`
- [`CFA4-DCPVAL-LIBDCP-001-FINAL-1.1-KIEGESZITES.md`](CFA4-DCPVAL-LIBDCP-001-FINAL-1.1-KIEGESZITES.md) → `CFA4-DCPVAL-LIBDCP-001`
- [`CFA4-DCSS151-001-2026-11-29.md`](CFA4-DCSS151-001-2026-11-29.md) → `CFA4-DCSS151-001`
- [`CFA4-DECKLINK-001-FINAL-1.0.md`](CFA4-DECKLINK-001-FINAL-1.0.md) → `CFA4-DECKLINK-001`
- [`CFA4-DECKLINK-READY-001-FINAL-1.0.md`](CFA4-DECKLINK-READY-001-FINAL-1.0.md) → `CFA4-DECKLINK-READY-001`
- [`CFA4-DEV-CONTEXT-MODE-001-CM1-JEGYZOKONYV.md`](CFA4-DEV-CONTEXT-MODE-001-CM1-JEGYZOKONYV.md) → `CFA4-DEV-CONTEXT-MODE-001`
- [`CFA4-DEV-CONTEXT-MODE-001-ERTEKELES-FEJLESZTES.md`](CFA4-DEV-CONTEXT-MODE-001-ERTEKELES-FEJLESZTES.md) → `CFA4-DEV-CONTEXT-MODE-001`
- [`CFA4-DEV-NVIDIA-SKILLEVALUATOR-001-D1-skill-intake.md`](CFA4-DEV-NVIDIA-SKILLEVALUATOR-001-D1-skill-intake.md) → `CFA4-DEV-NVIDIA-SKILLEVALUATOR-001`
- [`CFA4-DEV-OPENSET-LLM-002-F0-JEGYZOKONYV.md`](CFA4-DEV-OPENSET-LLM-002-F0-JEGYZOKONYV.md) → `CFA4-DEV-OPENSET-LLM-002`
- [`CFA4-DEV-PLANNOTATOR-001-F0-TERV.md`](CFA4-DEV-PLANNOTATOR-001-F0-TERV.md) → `CFA4-DEV-PLANNOTATOR-001`
- [`CFA4-DEV-PLANNOTATOR-001-F1-JELENTES.md`](CFA4-DEV-PLANNOTATOR-001-F1-JELENTES.md) → `CFA4-DEV-PLANNOTATOR-001`
- [`CFA4-DEV-PLANNOTATOR-001-F2-RESZLETTERV.md`](CFA4-DEV-PLANNOTATOR-001-F2-RESZLETTERV.md) → `CFA4-DEV-PLANNOTATOR-001`
- [`CFA4-DEV-PLANNOTATOR-001-FELHASZNALASI-IRANYOK.md`](CFA4-DEV-PLANNOTATOR-001-FELHASZNALASI-IRANYOK.md) → `CFA4-DEV-PLANNOTATOR-001`
- [`CFA4-DEV-RULES-BEFEJEZES-001-FINAL-1.0.md`](CFA4-DEV-RULES-BEFEJEZES-001-FINAL-1.0.md) → `CFA4-DEV-RULES-BEFEJEZES-001`
- [`CFA4-DEV-RULES-SYNC-001-FINAL-1.0.md`](CFA4-DEV-RULES-SYNC-001-FINAL-1.0.md) → `CFA4-DEV-RULES-SYNC-001`
- [`CFA4-DEV-RULES-SYNC-001-FINAL-1.1-MODOSITAS.md`](CFA4-DEV-RULES-SYNC-001-FINAL-1.1-MODOSITAS.md) → `CFA4-DEV-RULES-SYNC-001`
- [`CFA4-DEV-RULES-SYNC-001-FINAL-1.2-MODOSITAS.md`](CFA4-DEV-RULES-SYNC-001-FINAL-1.2-MODOSITAS.md) → `CFA4-DEV-RULES-SYNC-001`
- [`CFA4-DEV-RULES-SYNC-001-FINAL-1.3-MODOSITAS.md`](CFA4-DEV-RULES-SYNC-001-FINAL-1.3-MODOSITAS.md) → `CFA4-DEV-RULES-SYNC-001`
- [`CFA4-DEV-WORKTRUNK-001-elemzes.md`](CFA4-DEV-WORKTRUNK-001-elemzes.md) → `CFA4-DEV-WORKTRUNK-001`
- [`CFA4-DNEG-TECHNOLOGY-ADAPTATION-001-1.0.md`](CFA4-DNEG-TECHNOLOGY-ADAPTATION-001-1.0.md) → `CFA4-DNEG-TECHNOLOGY-ADAPTATION-001`
- [`CFA4-DNEG-TECHNOLOGY-ADAPTATION-001-AUDIT-D1-D9.md`](CFA4-DNEG-TECHNOLOGY-ADAPTATION-001-AUDIT-D1-D9.md) → `CFA4-DNEG-TECHNOLOGY-ADAPTATION-001`
- [`CFA4-DNEG-TECHNOLOGY-ADAPTATION-001-G1-SURVEY.md`](CFA4-DNEG-TECHNOLOGY-ADAPTATION-001-G1-SURVEY.md) → `CFA4-DNEG-TECHNOLOGY-ADAPTATION-001`
- [`CFA4-DNEG-VFX-EGYEZTETES-001-0.1.md`](CFA4-DNEG-VFX-EGYEZTETES-001-0.1.md) → `CFA4-DNEG-VFX-EGYEZTETES-001`
- [`CFA4-DVD-MENU-001-1.0.md`](CFA4-DVD-MENU-001-1.0.md) → `CFA4-DVD-MENU-001`
- [`CFA4-EDITOR-ALLAPOT-ES-TERVPOTLAS-2026-12-06.md`](CFA4-EDITOR-ALLAPOT-ES-TERVPOTLAS-2026-12-06.md) → `CFA4-EDITOR-ALLAPOT-ES-TERVPOTLAS`
- [`CFA4-EDITOR-HIANYJELENTES-2026-12-06.md`](CFA4-EDITOR-HIANYJELENTES-2026-12-06.md) → `CFA4-EDITOR-HIANYJELENTES`
- [`CFA4-EDITOR-HIANYLISTA-2026-12-06.md`](CFA4-EDITOR-HIANYLISTA-2026-12-06.md) → `CFA4-EDITOR-HIANYLISTA`
- [`CFA4-EDITOR-REPO-AUDIT-2026-12-06.md`](CFA4-EDITOR-REPO-AUDIT-2026-12-06.md) → `CFA4-EDITOR-REPO-AUDIT`
- [`CFA4-EDITOR-REPO-ELLENORZES-2026-12-06.md`](CFA4-EDITOR-REPO-ELLENORZES-2026-12-06.md) → `CFA4-EDITOR-REPO-ELLENORZES`
- [`CFA4-EDITOR-TERVELLENORZES-2026-12-06.md`](CFA4-EDITOR-TERVELLENORZES-2026-12-06.md) → `CFA4-EDITOR-TERVELLENORZES`
- [`CFA4-EFFECTCHAIN-001-0.1.md`](CFA4-EFFECTCHAIN-001-0.1.md) → `CFA4-EFFECTCHAIN-001`
- [`CFA4-ETSI-TS103491-DTS-UHD-2026-11-29.md`](CFA4-ETSI-TS103491-DTS-UHD-2026-11-29.md) → `CFA4-ETSI-TS103491-DTS-UHD`
- [`CFA4-EVENT-FABRIC-001-1.0-CFA4-ILLESZTES.md`](CFA4-EVENT-FABRIC-001-1.0-CFA4-ILLESZTES.md) → `CFA4-EVENT-FABRIC-001`
- [`CFA4-EVENT-FABRIC-001-1.0.md`](CFA4-EVENT-FABRIC-001-1.0.md) → `CFA4-EVENT-FABRIC-001`
- [`CFA4-FEJLESZTESI-ELLENOR-001-VEGLEGES-2026-12-11.md`](CFA4-FEJLESZTESI-ELLENOR-001-VEGLEGES-2026-12-11.md) → `CFA4-FEJLESZTESI-ELLENOR-001`
- [`CFA4-FFMPEG-9.1-001/`](CFA4-FFMPEG-9.1-001/) → `CFA4-FFMPEG-9.1-001`
- [`CFA4-FFMPEG-BACKEND-R1-2026-10-27.md`](CFA4-FFMPEG-BACKEND-R1-2026-10-27.md) → `CFA4-FFMPEG-BACKEND-R1`
- [`CFA4-FFMPEG-SKILL-F0-2026-11-29.md`](CFA4-FFMPEG-SKILL-F0-2026-11-29.md) → `CFA4-FFMPEG-SKILL-F0`
- [`CFA4-FILE-SERVICES-001-1.0.md`](CFA4-FILE-SERVICES-001-1.0.md) → `CFA4-FILE-SERVICES-001`
- [`CFA4-GDC-KEZIKONYVEK-2026-11-29.md`](CFA4-GDC-KEZIKONYVEK-2026-11-29.md) → `CFA4-GDC-KEZIKONYVEK`
- [`CFA4-GREENSCREEN-MATTING-INTEGRATION-001-0.1.md`](CFA4-GREENSCREEN-MATTING-INTEGRATION-001-0.1.md) → `CFA4-GREENSCREEN-MATTING-INTEGRATION-001`
- [`CFA4-HIANYLISTA-ES-POTLASI-TERV-2026-12-06.md`](CFA4-HIANYLISTA-ES-POTLASI-TERV-2026-12-06.md) → `CFA4-HIANYLISTA-ES-POTLASI-TERV`
- [`CFA4-HUNGARIAN-TRANSLATION-ENGINE-001-1.1.md`](CFA4-HUNGARIAN-TRANSLATION-ENGINE-001-1.1.md) → `CFA4-HUNGARIAN-TRANSLATION-ENGINE-001`
- [`CFA4-HUNGARIAN-TRANSLATION-ENGINE-001-P0-1-JELENTES.md`](CFA4-HUNGARIAN-TRANSLATION-ENGINE-001-P0-1-JELENTES.md) → `CFA4-HUNGARIAN-TRANSLATION-ENGINE-001`
- [`CFA4-HUNGARIAN-TRANSLATION-ENGINE-001-P0-2-JELENTES.md`](CFA4-HUNGARIAN-TRANSLATION-ENGINE-001-P0-2-JELENTES.md) → `CFA4-HUNGARIAN-TRANSLATION-ENGINE-001`
- [`CFA4-HW-CONTROL-SURFACES-001-FINAL-1.1-CFA4-ILLESZTES.md`](CFA4-HW-CONTROL-SURFACES-001-FINAL-1.1-CFA4-ILLESZTES.md) → `CFA4-HW-CONTROL-SURFACES-001`
- [`CFA4-HW-CONTROL-SURFACES-001-FINAL-1.1.md`](CFA4-HW-CONTROL-SURFACES-001-FINAL-1.1.md) → `CFA4-HW-CONTROL-SURFACES-001`
- [`CFA4-ISDCF-DOCS-001-2026-11-29.md`](CFA4-ISDCF-DOCS-001-2026-11-29.md) → `CFA4-ISDCF-DOCS-001`
- [`CFA4-KDENLIVE-EXECUTION-PLAN-001-1.0.md`](CFA4-KDENLIVE-EXECUTION-PLAN-001-1.0.md) → `CFA4-KDENLIVE-EXECUTION-PLAN-001`
- [`CFA4-KDENLIVE-K37-COMPARISON-001-1.0.md`](CFA4-KDENLIVE-K37-COMPARISON-001-1.0.md) → `CFA4-KDENLIVE-K37-COMPARISON-001`
- [`CFA4-KDENLIVE-KDN20-EFFECT-MAP-001-1.0.md`](CFA4-KDENLIVE-KDN20-EFFECT-MAP-001-1.0.md) → `CFA4-KDENLIVE-KDN20-EFFECT-MAP-001`
- [`CFA4-KDENLIVE-PLAN-001-FINAL-1.0.md`](CFA4-KDENLIVE-PLAN-001-FINAL-1.0.md) → `CFA4-KDENLIVE-PLAN-001`
- [`CFA4-LINEART-001-ellenorzes-2026-12-06.md`](CFA4-LINEART-001-ellenorzes-2026-12-06.md) → `CFA4-LINEART-001`
- [`CFA4-LIVE-STUDIO-001-S2-hatokor.md`](CFA4-LIVE-STUDIO-001-S2-hatokor.md) → `CFA4-LIVE-STUDIO-001`
- [`CFA4-LIVE-STUDIO-001-ST2110-1.1-VALTOZASOK.md`](CFA4-LIVE-STUDIO-001-ST2110-1.1-VALTOZASOK.md) → `CFA4-LIVE-STUDIO-001`
- [`CFA4-LIVE-STUDIO-001-ST2110.md`](CFA4-LIVE-STUDIO-001-ST2110.md) → `CFA4-LIVE-STUDIO-001`
- [`CFA4-LOSSLESS-MEDIA-TOOLS-001-1.1.md`](CFA4-LOSSLESS-MEDIA-TOOLS-001-1.1.md) → `CFA4-LOSSLESS-MEDIA-TOOLS-001`
- [`CFA4-LOSSLESS-MEDIA-TOOLS-001-allapotfelmeres-2026-12-06.md`](CFA4-LOSSLESS-MEDIA-TOOLS-001-allapotfelmeres-2026-12-06.md) → `CFA4-LOSSLESS-MEDIA-TOOLS-001`
- [`CFA4-LOSSLESS-MEDIA-TOOLS-001-F0-jelentes.md`](CFA4-LOSSLESS-MEDIA-TOOLS-001-F0-jelentes.md) → `CFA4-LOSSLESS-MEDIA-TOOLS-001`
- [`CFA4-LOSSLESS-MEDIA-TOOLS-001-F4-jelentes-2026-12-07.md`](CFA4-LOSSLESS-MEDIA-TOOLS-001-F4-jelentes-2026-12-07.md) → `CFA4-LOSSLESS-MEDIA-TOOLS-001`
- [`CFA4-LOSSLESS-MEDIA-TOOLS-001-kovetkezo-fazis-terv.md`](CFA4-LOSSLESS-MEDIA-TOOLS-001-kovetkezo-fazis-terv.md) → `CFA4-LOSSLESS-MEDIA-TOOLS-001`
- [`CFA4-MEDIA-INTELLIGENCE-001-F0-2-KOMPONENSLELTAR-0.1.md`](CFA4-MEDIA-INTELLIGENCE-001-F0-2-KOMPONENSLELTAR-0.1.md) → `CFA4-MEDIA-INTELLIGENCE-001`
- [`CFA4-MEDIA-INTELLIGENCE-001-F0-HEZAGRENDEZES-0.1.md`](CFA4-MEDIA-INTELLIGENCE-001-F0-HEZAGRENDEZES-0.1.md) → `CFA4-MEDIA-INTELLIGENCE-001`
- [`CFA4-MEDIA-INTELLIGENCE-001-FINAL-2.0.md`](CFA4-MEDIA-INTELLIGENCE-001-FINAL-2.0.md) → `CFA4-MEDIA-INTELLIGENCE-001`
- [`CFA4-MEDIA-INTELLIGENCE-001-VEGREHAJTASI-TERV-0.1.md`](CFA4-MEDIA-INTELLIGENCE-001-VEGREHAJTASI-TERV-0.1.md) → `CFA4-MEDIA-INTELLIGENCE-001`
- [`CFA4-MXF-ST429-SZABVANYOK-2026-11-29.md`](CFA4-MXF-ST429-SZABVANYOK-2026-11-29.md) → `CFA4-MXF-ST429-SZABVANYOK`
- [`CFA4-NVENC-131-002-1.0.md`](CFA4-NVENC-131-002-1.0.md) → `CFA4-NVENC-131`
- [`CFA4-OPENUSD-3D-001-0.1.md`](CFA4-OPENUSD-3D-001-0.1.md) → `CFA4-OPENUSD-3D-001`
- [`CFA4-OPENUSD-3D-001-1.0.md`](CFA4-OPENUSD-3D-001-1.0.md) → `CFA4-OPENUSD-3D-001`
- [`CFA4-OPENUSD-3D-001-1.1.md`](CFA4-OPENUSD-3D-001-1.1.md) → `CFA4-OPENUSD-3D-001`
- [`CFA4-OPENUSD-3D-EXPORT-001-1.0.md`](CFA4-OPENUSD-3D-EXPORT-001-1.0.md) → `CFA4-OPENUSD-3D-EXPORT-001`
- [`CFA4-OPENUSD-SOURCEBUILD-001-0.1.md`](CFA4-OPENUSD-SOURCEBUILD-001-0.1.md) → `CFA4-OPENUSD-SOURCEBUILD-001`
- [`CFA4-OPENUSD-SOURCEBUILD-001-D-SB-4-JELOLT.md`](CFA4-OPENUSD-SOURCEBUILD-001-D-SB-4-JELOLT.md) → `CFA4-OPENUSD-SOURCEBUILD-001`
- [`CFA4-OPENUSD-SOURCEBUILD-001-S6-ZAROJELENTES.md`](CFA4-OPENUSD-SOURCEBUILD-001-S6-ZAROJELENTES.md) → `CFA4-OPENUSD-SOURCEBUILD-001`
- [`CFA4-PARITY-G7-2026-11-20.md`](CFA4-PARITY-G7-2026-11-20.md) → `CFA4-PARITY-G7`
- [`CFA4-PIXAR-DONOR-001-EGYESITETT-1.1.md`](CFA4-PIXAR-DONOR-001-EGYESITETT-1.1.md) → `CFA4-PIXAR-DONOR-001`
- [`CFA4-PLAYOUT-VERIFY-001-2026-11-29.md`](CFA4-PLAYOUT-VERIFY-001-2026-11-29.md) → `CFA4-PLAYOUT-VERIFY-001`
- [`CFA4-POINTCLOUD-001-0.1.md`](CFA4-POINTCLOUD-001-0.1.md) → `CFA4-POINTCLOUD-001`
- [`CFA4-PROCODEC-002-2026-11-11.md`](CFA4-PROCODEC-002-2026-11-11.md) → `CFA4-PROCODEC-002`
- [`CFA4-PROCODEC-RAW-SORREND-2026-11-28.md`](CFA4-PROCODEC-RAW-SORREND-2026-11-28.md) → `CFA4-PROCODEC-RAW-SORREND`
- [`CFA4-PRORES-RAW-ERTEKELES-2026-12-06.md`](CFA4-PRORES-RAW-ERTEKELES-2026-12-06.md) → `CFA4-PRORES-RAW-ERTEKELES`
- [`CFA4-QT6-UI-ELEMZES-001-0.1.md`](CFA4-QT6-UI-ELEMZES-001-0.1.md) → `CFA4-QT6-UI-ELEMZES-001`
- [`CFA4-SETTINGS-ROOT-001-2026-10-26.md`](CFA4-SETTINGS-ROOT-001-2026-10-26.md) → `CFA4-SETTINGS-ROOT-001`
- [`CFA4-SHOTCUT-CAPABILITY-ADAPTATION-001-SC5-0-REPORT.md`](CFA4-SHOTCUT-CAPABILITY-ADAPTATION-001-SC5-0-REPORT.md) → `CFA4-SHOTCUT-CAPABILITY-ADAPTATION-001`
- [`CFA4-SHOTCUT-CAPABILITY-ADAPTATION-001-SC5-MLT-IMPORT.md`](CFA4-SHOTCUT-CAPABILITY-ADAPTATION-001-SC5-MLT-IMPORT.md) → `CFA4-SHOTCUT-CAPABILITY-ADAPTATION-001`
- [`CFA4-SKILLS-PLAN-001-FINAL-1.0.md`](CFA4-SKILLS-PLAN-001-FINAL-1.0.md) → `CFA4-SKILLS-PLAN-001`
- [`CFA4-SKILLS-PLAN-001-FINAL-1.1.md`](CFA4-SKILLS-PLAN-001-FINAL-1.1.md) → `CFA4-SKILLS-PLAN-001`
- [`CFA4-SMPTE-GAP-001-REPO-OSSZEVETES-2026-12-06.md`](CFA4-SMPTE-GAP-001-REPO-OSSZEVETES-2026-12-06.md) → `CFA4-SMPTE-GAP-001`
- [`CFA4-ST2098-IAB-2026-11-29.md`](CFA4-ST2098-IAB-2026-11-29.md) → `CFA4-ST2098-IAB`
- [`CFA4-ST430-001-2026-11-29.md`](CFA4-ST430-001-2026-11-29.md) → `CFA4-ST430-001`
- [`CFA4-TITLE-CREDITS-001-1.0-CFA4-ILLESZTES.md`](CFA4-TITLE-CREDITS-001-1.0-CFA4-ILLESZTES.md) → `CFA4-TITLE-CREDITS-001`
- [`CFA4-TITLE-CREDITS-001-1.0.md`](CFA4-TITLE-CREDITS-001-1.0.md) → `CFA4-TITLE-CREDITS-001`
- [`CFA4-TITLE-CREDITS-001-1.1.md`](CFA4-TITLE-CREDITS-001-1.1.md) → `CFA4-TITLE-CREDITS-001`
- [`CFA4-TV-EDITING-STUDIO-001-OSSZEVETES-ES-JAVASLAT.md`](CFA4-TV-EDITING-STUDIO-001-OSSZEVETES-ES-JAVASLAT.md) → `CFA4-TV-EDITING-STUDIO-001`
- [`CFA4-TV-INGEST-RUNDOWN-001-RESZLETES-TERV.md`](CFA4-TV-INGEST-RUNDOWN-001-RESZLETES-TERV.md) → `CFA4-TV-INGEST-RUNDOWN-001`
- [`CFA4-UNDO-STRUCTURE-SHARING-001-FINAL-1.0.md`](CFA4-UNDO-STRUCTURE-SHARING-001-FINAL-1.0.md) → `CFA4-UNDO-STRUCTURE-SHARING-001`
- [`CFA4-VFX-001-K4-IDOBELI-SIMITAS-MERES-2026-12-07.md`](CFA4-VFX-001-K4-IDOBELI-SIMITAS-MERES-2026-12-07.md) → `CFA4-VFX-001`
- [`CFA4-VFX-001-KULCSOLO-HIANYLISTA-2026-12-07.md`](CFA4-VFX-001-KULCSOLO-HIANYLISTA-2026-12-07.md) → `CFA4-VFX-001`
- [`CFA4-VFX-001-VFX-0A-DONOR-SNAPSHOT.md`](CFA4-VFX-001-VFX-0A-DONOR-SNAPSHOT.md) → `CFA4-VFX-001`
- [`CFA4-VFX-001-VFX-0B-DONOR-LICENCE-AUDIT.md`](CFA4-VFX-001-VFX-0B-DONOR-LICENCE-AUDIT.md) → `CFA4-VFX-001`
- [`CFA4-VFX-001-VFX-1-BESOROLAS.md`](CFA4-VFX-001-VFX-1-BESOROLAS.md) → `CFA4-VFX-001`
- [`CFA4-VFX-001-VFX-1-DONOR-INVENTORY.md`](CFA4-VFX-001-VFX-1-DONOR-INVENTORY.md) → `CFA4-VFX-001`
- [`CFA4-VFX-001-VFX-4-EXPRESSION-CORE-AUDIT.md`](CFA4-VFX-001-VFX-4-EXPRESSION-CORE-AUDIT.md) → `CFA4-VFX-001`
- [`CFA4-VFX-CATALOG-001-0.1.md`](CFA4-VFX-CATALOG-001-0.1.md) → `CFA4-VFX-CATALOG-001`
- [`CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md`](CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md) → `CFA4-VIDEO-EXTERNAL-SOURCES-001`
- [`CFA4-VIDEO-EXTERNAL-SOURCES-001-DONTESEK-2026-12-10.md`](CFA4-VIDEO-EXTERNAL-SOURCES-001-DONTESEK-2026-12-10.md) → `CFA4-VIDEO-EXTERNAL-SOURCES-001`
- [`CFA4-VIDEO-EXTERNAL-SOURCES-001-ELOZMENY.md`](CFA4-VIDEO-EXTERNAL-SOURCES-001-ELOZMENY.md) → `CFA4-VIDEO-EXTERNAL-SOURCES-001`
- [`CFA4-VIDEO-EXTERNAL-SOURCES-001-ELTERESEK-2026-12-06.md`](CFA4-VIDEO-EXTERNAL-SOURCES-001-ELTERESEK-2026-12-06.md) → `CFA4-VIDEO-EXTERNAL-SOURCES-001`
- [`CFA4-VIDEO-EXTERNAL-SOURCES-001-F1-1.0.md`](CFA4-VIDEO-EXTERNAL-SOURCES-001-F1-1.0.md) → `CFA4-VIDEO-EXTERNAL-SOURCES-001`
- [`CFA4-VIDEO-EXTERNAL-SOURCES-001-F2-F6-1.0.md`](CFA4-VIDEO-EXTERNAL-SOURCES-001-F2-F6-1.0.md) → `CFA4-VIDEO-EXTERNAL-SOURCES-001`
- [`CFA4-VIDEO-EXTERNAL-SOURCES-001-F2-SZOLGALTATOLISTA-1.0.md`](CFA4-VIDEO-EXTERNAL-SOURCES-001-F2-SZOLGALTATOLISTA-1.0.md) → `CFA4-VIDEO-EXTERNAL-SOURCES-001`
- [`CFA4-VIDEO-EXTERNAL-SOURCES-001-FIOK-1.0.md`](CFA4-VIDEO-EXTERNAL-SOURCES-001-FIOK-1.0.md) → `CFA4-VIDEO-EXTERNAL-SOURCES-001`
- [`CFA4-VIDEO-SCRAPING-APIS-ADOPTION-001-2.0-REKONSTRUKCIO.md`](CFA4-VIDEO-SCRAPING-APIS-ADOPTION-001-2.0-REKONSTRUKCIO.md) → `CFA4-VIDEO-SCRAPING-APIS-ADOPTION-001`
- [`CFA4-VVC-00-data/`](CFA4-VVC-00-data/) → `CFA4-VVC-00-data`
- [`CFA4-VVC-00-REPORT-2026-11-14.md`](CFA4-VVC-00-REPORT-2026-11-14.md) → `CFA4-VVC-00-REPORT`
- [`CFA4-VVC-02-G2-2026-11-23.md`](CFA4-VVC-02-G2-2026-11-23.md) → `CFA4-VVC-02-G2`
- [`CFA4-VVC-02-KONFORMANCIA-2026-11-23.md`](CFA4-VVC-02-KONFORMANCIA-2026-11-23.md) → `CFA4-VVC-02-KONFORMANCIA`
- [`CFA4-VVC-02-REPORT-2026-12-07.md`](CFA4-VVC-02-REPORT-2026-12-07.md) → `CFA4-VVC-02-REPORT`
- [`CFA4-VVC-PLAN-001-2026-11-07.md`](CFA4-VVC-PLAN-001-2026-11-07.md) → `CFA4-VVC-PLAN-001`
- [`CFA4-Z2-Z3-ELOFELTETEL-FELMERES-2026-11-27.md`](CFA4-Z2-Z3-ELOFELTETEL-FELMERES-2026-11-27.md) → `CFA4-Z2-Z3-ELOFELTETEL-FELMERES`
- [`CHAPTERS-DASH-2026-10-30.md`](CHAPTERS-DASH-2026-10-30.md) → `CHAPTERS-DASH`
- [`CODEC-BACKLOG-2026-10-27.md`](CODEC-BACKLOG-2026-10-27.md) → `CODEC-BACKLOG`
- [`CODEC-BACKLOG-PLAN-2026-10-27.md`](CODEC-BACKLOG-PLAN-2026-10-27.md) → `CODEC-BACKLOG-PLAN`
- [`DCP-VALIDATION-2026-10-27.md`](DCP-VALIDATION-2026-10-27.md) → `DCP-VALIDATION`
- [`DEV-RULES-001-review.md`](DEV-RULES-001-review.md) → `DEV-RULES-001`
- [`ffmpeg-f2-dontesi-anyag-2026-12-08.md`](ffmpeg-f2-dontesi-anyag-2026-12-08.md) → `ffmpeg-f2-dontesi-anyag`
- [`GOP-SMART-CUT-2026-10-27.md`](GOP-SMART-CUT-2026-10-27.md) → `GOP-SMART-CUT`
- [`HLS-ABR-WEBVTT-2026-11-15.md`](HLS-ABR-WEBVTT-2026-11-15.md) → `HLS-ABR-WEBVTT`
- [`kdenlive-bekotes-maradek-javaslat-2026-12-08.md`](kdenlive-bekotes-maradek-javaslat-2026-12-08.md) → `kdenlive-bekotes-maradek-javaslat`
- [`MEDIA-QC-2026-10-27.md`](MEDIA-QC-2026-10-27.md) → `MEDIA-QC`
- [`merge-queue-terv-2026-11-29.md`](merge-queue-terv-2026-11-29.md) → `merge-queue-terv`
- [`OBJECT-MASK-PLAN-001-2026-11-03.md`](OBJECT-MASK-PLAN-001-2026-11-03.md) → `OBJECT-MASK-PLAN-001`
- [`OBJECT-MASK-PLAN-001-OM-A6b-valtozas-2026-12-07.md`](OBJECT-MASK-PLAN-001-OM-A6b-valtozas-2026-12-07.md) → `OBJECT-MASK-PLAN-001`
- [`OTIO-INTEGRATION-2026-10-24.md`](OTIO-INTEGRATION-2026-10-24.md) → `OTIO-INTEGRATION`
- [`OXIMEDIA-FOLLOWUP-2026-11-15.md`](OXIMEDIA-FOLLOWUP-2026-11-15.md) → `OXIMEDIA-FOLLOWUP`
- [`pr-tervek-allapot-2026-12-06.md`](pr-tervek-allapot-2026-12-06.md) → `pr-tervek-allapot`
- [`REPO-GAPS-2026-12-06.md`](REPO-GAPS-2026-12-06.md) → `REPO-GAPS`
- [`settings-menu/`](settings-menu/) → `settings-menu`
- [`SMART-RENDER-2026-10-27.md`](SMART-RENDER-2026-10-27.md) → `SMART-RENDER`
- [`SUBTITLE-STUDIO-PLAN-001-FINAL-1.1.md`](SUBTITLE-STUDIO-PLAN-001-FINAL-1.1.md) → `SUBTITLE-STUDIO-PLAN-001`
- [`SUBTITLE-STUDIO-PLAN-001-FINAL-1.2.md`](SUBTITLE-STUDIO-PLAN-001-FINAL-1.2.md) → `SUBTITLE-STUDIO-PLAN-001`
- [`TIMECODE-SYNC-LTC-MTC-2026-11-11.md`](TIMECODE-SYNC-LTC-MTC-2026-11-11.md) → `TIMECODE-SYNC-LTC-MTC`
