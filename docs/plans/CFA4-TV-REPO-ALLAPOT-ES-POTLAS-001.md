# CFA4-TV-REPO-ALLAPOT-ES-POTLAS-001 – CFA4-editor repó: TV-tervek állapota és pótlás

**Állapot:** JÓVÁHAGYVA (István, 2026-12-06) – véglegesítve; a bevitel dokumentum-PR-ban történik (R1.14a)
**Dátum:** 2026-12-06 · **Kérte:** István
**Vizsgált:** `ubuntuokos/CFA4-editor`, `main` = f57c0347 (2026-12-06), minden távoli ág, PR-ok, `docs/plans/`, `crates/`.

## 1. Eredmény röviden
A TV-munka **nem került be** a CFA4-editor repóba. Sem commit, sem ág, sem PR nem tartalmaz TV-szerkesztőstúdiós vagy ingest/rundown anyagot. A két jóváhagyott terv (2026-11-27) **csak** a `/mnt/project-files/tv-editing-studio/` mappában él; a `docs/plans/`-ban nincs. Ez az R1.14a szerint szándékos volt (terv csak jóváhagyás után kerül a repóba), de a korábbi tároló megszűnése miatt a jóváhagyott tartalmat most a mostani repóba kell újra bevinni.

## 2. Mit találtam
| Vizsgálat | Eredmény |
|---|---|
| Ágak (`tv`, `ingest`, `rundown`, `studio`) | nincs ilyen ág |
| PR-ok (nyitott+lezárt, cím/ág keresés) | nincs TV-s PR (csak #100 F2 motion, #74 SKILLS) |
| `docs/plans/` TV-s terv | **nincs** `CFA4-TV-*`; csak LIVE-STUDIO-001 (+ST2110) és SUBTITLE-STUDIO |
| Hivatkozás a két terv címére a repóban | nincs |
| `crates/` : `cfa4-ingest` | **nincs** (az IN-1 nem indult, ez a terv szerint is így van) |
| `crates/qc` | van (TV-F1 bővítés alapja); a TV-02 hiányok nincsenek bevezetve |
| BacklotHub 27. lépcső (Rundown & Story) | nincs; a G2 dokumentumok 26-ig (G2-26 Archive) |
| LIVE-STUDIO-001 | S4a rundown (D6) és X. melléklet (Recorder-szerződés) megvan, ehhez kapcsolódik a TV-terv |

## 3. Összevetés a jóváhagyott tervvel
| Terv-elem | Állapot |
|---|---|
| Q1–Q11 elfogadott javaslatok (összevetés) | dokumentum csak a projektmappában |
| TV-F0 / IN-0 birtoklás rögzítése | **hiányzik**: nincs `coordination-log.md` sor |
| TV-F1 QC-bővítés (TV-02) | hiányzik |
| TV-F2 Csomag-validátor (TV-05) | hiányzik |
| TV-F3 `cfa4-ingest` IN-1…IN-4 | hiányzik (nincs crate) |
| TV-F4 Event Fabric nevek | hiányzik |
| TV-F5 Rundown/story BacklotHub RS-G1…G5 | hiányzik |
| File Services bővítés (4.4) | BLOCKED a FILE-SERVICES gazda jóváhagyásáig |
| DeckLink/Broadcast | külön szál, nem ez a terv |

## 4. Pótlási javaslat (jóváhagyandó, sorrendben)
1. **Tervek bevitele a repóba** a jóváhagyás után, **változatlan tartalommal**, `docs/plans/`-ba (R1.14a): `CFA4-TV-EDITING-STUDIO-001-OSSZEVETES-ES-JAVASLAT.md`, `CFA4-TV-INGEST-RUNDOWN-001-RESZLETES-TERV.md`, és ez a dokumentum. Külön, dokumentum-PR-ban (a gazda olvasztja be) – ehhez **István kifejezett „mehet”-je kell**, mert a mostani szabálya szerint a terv addig nem PR.
2. **IN-0**: `docs/coordination-log.md` sor a birtoklásról (a TV-szál a `cfa4-ingest` magot; LIVE-STUDIO és DeckLink háttér).
3. **TV-F1** (QC-hiányok): független, azonnal indítható kód-PR.
4. **IN-1** (`cfa4-ingest` váz) IN-0 után.
5. BacklotHub RS-G1 követelmény-dokumentum a BacklotHub projektnek átadva.

Tervmódosítás nincs: a fenti a már jóváhagyott terv végrehajtása. Kód nem készült, PR nem nyílt.

## 5. Döntés (István, 2026-12-06: „jóváhagyom, véglegesítsd”)
A tervek bevitele jóváhagyva.
