# CFA4-DEV-NVIDIA-SKILLEVALUATOR-001 – P1: a részterven túli feltevések (FINAL 1.0)

**Állapot:** **VÉGLEGES, JÓVÁHAGYVA (István, 2026-11-29):** az F1–F5 javaslatok elfogadva, majd a véglegesített lap végső jóváhagyása megtörtént. A fejlesztés folytatódik; a `docs/plans/`-másolat a jóváhagyott lapból készül.
**Alap:** [P réteg részterv FINAL 1.0](CFA4-SKILLEVALUATOR-001-P-RETEG-FINAL-1.0.md) (jóváhagyott). Ez a lap csak azt rögzíti, amit a P1 kódja (#1993) a részterven túl kimond.

| # | Döntés (elfogadott javaslat) | A kódra hatása |
|---|---|---|
| **F1** | A skillqa kapcsolói: `--id`, `--confirm`, `--override-reason`, `--reason`, `--path`, `--origin`, `--mode`, `--format`; a `--json` mindig utolsó argumentum. A **D-szál döntése az irányadó**, a P a D5-nél igazodik. | Nincs, ha a D1/D2 ugyanezt adja; eltérésnél a `skills.rs` kapcsoló-kiosztása igazodik. |
| **F2** | Az állapotnapló **`state.jsonl`** (soronként egy állapotváltozás: `seq`, `from`, `to`, `at`, `actor_kind`, `reason`; csak hozzáfűzött), a D-szál D-Q3 javaslata és a D1-intake dokumentuma szerint, a `state.json` helyett. A skill neve a `manifest.json`-ban van. A P olvasója soronként olvas, a sérült sort kihagyja, nem hibázik rá. | A `registry.rs` állapotolvasója `state.jsonl`-ra és a `manifest.json` névre igazodik. Az F2 István jóváhagyásával kötelező; ha a D-szál D-Q3 döntése eltér, a P igazodik. |
| **F3** | Két új hibakód a részterv 2.5 listáján túl: `REGISTRY_INVALID`, `SKILLQA_UNAVAILABLE`. A 2.5 lista ezzel bővül. | Nincs (már így van). |
| **F4** | A Runner alapértelmezései: 120 s időkorlát, 4 MiB kimenetkorlát, a gyerekfolyamat környezete engedélylistás (`PATH`, `HOME`, `LANG`, `LC_ALL`, `XDG_*`, `TMPDIR`, `CFA4_SKILLSPECTOR_HOME`). A P7 H2 döntése felülírhatja. | Nincs. |
| **F5** | A `skill.*` parancsok `menu` útja üres; a menüút adat, a Qt6 panellel (P3) dől el. | Nincs. |

## Következő lépések
1. A #1993 igazítása az F2-höz (`state.jsonl`, `manifest.json`); majd „Ready for review”, és felvétel a „Gazda:” issue-ba.
2. Ennek a lapnak az átvitele a `docs/plans/` mappába külön PR-ban (`coordination.md` §2.11).
