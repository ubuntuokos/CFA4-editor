# CFA4-LOSSLESS-MEDIA-TOOLS-001 – állapotfelmérés a CFA4-editor repón (2026-12-06)

Állapot: jóváhagyva (István, 2026-12-06), AGENTS.md R1.14a szerint került a docs/plans mappába. A felmérés csak olvasott; kód nem változott.
Vizsgált: `ubuntuokos/CFA4-editor`, `origin/main` (f57c0347), pontos `git grep` / `git log -S` keresésekkel.

## 1. Tervek a main ágon

| Terv | Helye a main-en | Egyezik a megosztott mappával |
|---|---|---|
| Terv 1.1 | `docs/plans/CFA4-LOSSLESS-MEDIA-TOOLS-001-1.1.md` | igen (bájtra azonos) |
| F0 jelentés | `docs/plans/CFA4-LOSSLESS-MEDIA-TOOLS-001-F0-jelentes.md` | igen |
| Következő fázis terv (D8–D13) | `docs/plans/CFA4-LOSSLESS-MEDIA-TOOLS-001-kovetkezo-fazis-terv.md` | igen |

Mindhárom a 19. PR-ral került be (09f108de, 2026-12-05). **A tervek tehát nem hiányoznak, újraírásuk nem kell.**
Az AGENTS.md R1.14a is a mainen van.

## 2. Kód: mi van meg a main-en

A munka a régi tárolóban folyt (#1124, #1198 PR-ok, `claude/project-thread-pzk4nu` ág). Ezek ebben a repóban nem léteznek
(404), az ág sincs meg. A régi tárolóból **csak** a következők jutottak át (commit-üzenet és szimbólum szerint ellenőrizve):

- **K13** (adatfolyam-lista): `cfa4_codecs::streams` (`crates/codecs/src/streams.rs`), az `export.analyze` használja
  (`crates/engine/src/smart_cut.rs` `with_streams`), ffprobe-orákulum `crates/codecs/tests/streams_oracle.rs`. Megvan.
  A K13 Ogg/WAV/FLAC-javítások és az MXF/AAC commitok is megvannak.
- Terv 1.1 + F0 + következő fázis terv (docs/plans).
- Az alap Smart Cut (`export.analyze/plan/start`, forrás-hatókör) és az R2 sorozat (MKV/MP4 keresztezés) megvan, de ez nem a
  mi munkánk.

## 3. Kód: mi hiányzik (újraírandó)

Keresés: `segments.add/remove`, `markers.importCsv/importEdl/exportEdl`, `replace_chapters`, `concat`/join az isobmff-ben,
`lossless_f4_tests`, F4 audit-jelentés, több tartományos Smart Cut, szegmens-nézet a Markers panelen: egyik sincs a main-en.
`file.exportFrame` létezik, de a K7-es webp/minőség/méret kiterjesztés nincs benne.

| Fázis | Tétel | Állapot a main-en |
|---|---|---|
| F1 | K1 több Smart Cut tartomány (+ join: `cfa4_isobmff::concat`, felülírás-megerősítés) | hiányzik |
| F1 | K2 szegmensek = tartománymarkerek (`segments.remove`, nézet a Markers panelen) | hiányzik |
| F1 | K3 szegmensek → alklipek | hiányzik |
| F1 | UI: szegmensek a Smart Export panelen | hiányzik |
| F2 | K4–K5 szegmensjavaslatok (jelenet/csend stb.) | hiányzik |
| F3 | K6 `markers.importCsv/importEdl/exportEdl` | hiányzik |
| F3 | K7 `file.exportFrame` webp/minőség/méret | hiányzik |
| F3 | K14 fejezetek a Smart Cut kimenetben (`replace_chapters`, ffprobe-orákulum) | hiányzik |
| F3 | 31 katalógus fordítása a fenti új szövegekhez | hiányzik |
| F4 | `lossless_f4_tests.rs`, `docs/audit/LOSSLESS-MEDIA-TOOLS-001-F4-…md` (licencszakasz) | hiányzik |
| F5-A | #1124 ütközésfeloldás | okafogyott (nincs PR) |

Nem a mi projektünk: K8–K12, K15, K16 (SCE-001/R1; K15/K16/K8 átvétele a D9 szerint külön jóváhagyással).

## 4. Mi segíthet az újraírásban

A projekt megosztott mappájában megvannak a régi munka mentései: `media-cutter-f1/patches/0001–0005` (K1, K2, K3, F1 UI, F2),
`f1-k1-k3.bundle`, `f1-f2.bundle`, `k6-wip.diff`. Ezek a K1–K5-re és a K6 töredékére nyújtanak alapot, de a main azóta
jelentősen változott (4167 commit, R2 Smart Cut sorozat), ezért ráillesztés helyett a main mai szerkezetéhez kell igazítani.
A K6 (kész része), K7, K14, join, F4 tesztek és auditjelentés mentése nincs meg: ezeket újra kell írni.

## 5. Javaslat (jóváhagyásra)

Sorrend, fázisonként külön jóváhagyással (terv §14):
1. F1: K1 → K2 → K3 → UI (a patch-ek igazítva a mai main-hez).
2. F2: K4–K5.
3. F3: K6, K7, K14.
4. F4: stabilizálás, tesztek, audit, fordítások.

Minden fázis egy-egy saját ágon, `claude/project-thread-tdup9c`-ből indulva, egy PR = egy téma; a beolvasztás a gazdáé.
Teljes munkaterület-tesztek >1 órások: leválasztva, `-j 4`-gyel futnak. Fejlesztést csak a jóváhagyás után kezdek.

Kérdés István felé: jóváhagyod-e az 5. pont szerinti újraírást F1-gyel kezdve?
