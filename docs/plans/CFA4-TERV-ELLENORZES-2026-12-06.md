# CFA4 – tervek ellenőrzése és hiánylista (2026-12-06)

**Állapot:** jóváhagyva (István, 2026-12-12); a hiánylista pótlása folyamatban.

## 1. Dolgoztunk-e a CFA4-editorban?
Igen. A régi tároló teljes története ide került át (~4170 commit). A WP-00…WP-10, R2-00…R2-05b és B-00…B-03 commitok mind a `main`-ben vannak. A régi PR-számok (#1901, #1978 stb.) a commitüzenetekben megmaradtak, de a régi tárolóban nyitott PR-ok nem jöttek át.

## 2. A tervek a `docs/plans/` alatt (main)
| Terv | Van? | Megjegyzés |
|---|---|---|
| CFA4-SMART-CUT-RENDER-R1.md | igen | |
| CFA4-SMART-CUT-RENDER-R2.md | igen | bájtra azonos a projektmappa változatával |
| CFA4-BINAURAL-MONITOR-001.md | igen | bájtra azonos a projektmappa változatával |
| docs/audit: smart-edit-baseline, WP09 jelentés, WP10 csomagolás, SMART-CUT-R2-BASELINE | igen | |
Tervszöveget nem kell újraírni, mind megvan.

## 3. Terv és kód összevetése
**R1 (WP-00…WP-10):** teljesül, a commitok és a kód (smart_cut*, boundary_reencode*, hevc/av1/mpeg) megvannak. A WP-09 jelentés és a WP-10 csomagolási jelentés a `docs/audit/`-ban van.

**R2:**
- R2-00…R2-05a, R2-05b (Dolby mintabejegyzés MKV→MP4): main-ben.
- HIÁNYZIK: **R2-05c** (DTS `ddts` MKV→MP4; a kód ma szándékosan hibát ad: `smart_cut_cross.rs:207`), **R2-06** (motor + Qt: MKV a `export.analyze/plan/start`-ban, kimeneti konténer-választó, hangsáv-jelentés), **R2-07** (validáció, fizikai próba az öt mintán). Az R2 szüneteltetve volt (a gazda-sor végén jön).

**Binaurális (B-00…B-09):**
- main-ben: B-00 (SADIE II), B-01 (`cfa4-hrtf`), B-02 (SpatialScene), B-03 (`audio.render` monitor, TrueHD/IAB).
- HIÁNYZIK (a régi tárolóban nyitott PR-ok elvesztek, kódjuk nincs a main-ben):
  - B-03b 7.1.4 szekvencia a keverőben (régi #1957)
  - B-04a SOFA betöltés (`sofar` + `.maudhrtf` konverzió, régi #1958)
  - B-04b Qt beállítások, fejhallgató-kapcsoló, HRTF-választó (`headphones.py`, régi #1959)
  - B-05a `cfa4-cli binaural` (régi #1962), B-05b export-motor (#1964), B-05c Qt Export ablak opció (#1988), B-05d `.sofa` az exportban (#2006)
  - B-06 DTS:X objektumok (`ObjectDecoder`, régi #2019)
  - B-08 objektumnézet, B-09 validációs jelentés (ezek még a régi tárolóban sem készültek el)
  - B-07 (E-AC-3 JOC) szándékosan külön terv.
  Ellenőrizve: a `main`-ben nincs `sofa` kód, nincs `headphones.py`, nincs `crates/export/src/binaural*`.

## 4. Javaslat (jóváhagyásra)
Mivel a régi PR-ok kódja nem él máshol, újra kell készíteni őket, friss `main`-ről, egy WP = egy PR, mindegyikhez „Gazda: …” issue. Sorrend:
1. B-04a SOFA, 2. B-04b Qt, 3. B-03b, 4. B-05a–b (CLI + export), 5. B-05c–d, 6. B-06, 7. B-08, 8. B-09.
Az R2-05c/06/07 a gazda-sor végén, ahogy korábban döntöttél.
Ha a régi ágak/PR-ok kódja valahol megvan (helyi klón, git bundle), azt vesszük alapul, az gyorsabb.

## 5. Javítás (2026-12-12, friss `main` alapján)
A 2026-12-06-i vizsgálat óta a `main` megkapta: **B-04** (headphone monitor beállítások, `audio.render` `monitor` mező a Qt-ban, 2acc3455) és **B-05** (`cfa4-cli binaural`, `audio.binaural` export és az Export ablak „Binaural stereo” doboza, e7501ed6, 368adedd). Ezek tehát nem hiányoznak.
Pótolva: **B-04a/B-05d** SOFA betöltés (a monitor, a CLI és az export is elfogadja a `.sofa`-t), PR #607.
Továbbra is hiányzik: B-03b (7.1.4 szekvencia a keverőben), B-06 (DTS:X objektumok), B-08, B-09, R2-05c, R2-06, R2-07.
