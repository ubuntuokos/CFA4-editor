# Jóváhagyásra: a RAW-adapter sorrend és az átviteli mód változása

> **Állapot: a benne lévő javaslatok eldöntve (István, 2026-12-06: „javaslatok elfogadva”); a terv (md-fájl) jóváhagyása függőben.** A tartalom változatlan; a „jóváhagyásra / nem kerül PR-ba” megjegyzések a korábbi állapotot írják le.

Ez nem kerül PR-ba. Ha István jóváhagyja, utána kerül be a docs/camera-raw.md-be és a CFA4-PROCODEC-002 tervbe.

## 1. Sorrend (11. szakasz)

| | docs/camera-raw.md jelenlegi sorrendje | Javaslat (2026-11-23-án jóváhagyva, most véglegesítve) |
|---|---|---|
| 1 | ProRes RAW | **11.1 adapterprotokoll + mock adapter** (közös előfeltétel, kész PR-ban) |
| 2 | REDline / art-cmd import | **REDline import** (külső folyamat, SDK nélkül is fordul) |
| 3 | Sony / Canon metaadat | **BRAW adapter** (a 11.1 után) |
| 4 | BRAW a 11.1 után | Sony / Canon csak metaadat és proxy; ARRI Image SDK, ha megjön |

Indok: a 11.1 minden adapternek kell, a REDline és a BRAW SDK már a projektfájlokban van. A ProRes RAW-hoz nincs nyilvános specifikáció.

## 2. ProRes RAW natív dekóder: kihagyva

Nincs nyilvános specifikáció, az egyetlen elérhető megvalósítás (FFmpeg) táblái és kódja a tiszta szoba szabály miatt (AGENTS.md §2) nem olvashatók és nem portolhatók. Marad: metaadat, proxy és külső eszközös import, ha az Apple eszközei elérhetők. Ha István másképp dönt (például licencelt SDK), külön terv kell.

## 3. Eltérés a tervtől: csővezeték a megosztott memória helyett

A terv a 11.1-ben megosztott memóriás képátvitelt említ. A v1 protokoll csöveken (stdin/stdout) visz át képkockát, mert a munkaterületen nincs `unsafe` a `crates/platform` kívül (ADR 0001), a megosztott memória pedig `unsafe`-ot kívánna. Következmény: egy 6K-s képkocka (~ 6 bájt/pixel) bemásolódik a csövön, ez mérhető többletköltség a lejátszásnál; a proxy üzemmód (`GetFrame.proxy`) ezt csökkenti. Ha a mérés szerint szűk keresztmetszet, egy későbbi protokollverzió bevezethet megosztott memóriát a `crates/platform`-ban.

Döntés kell: jóváhagyod-e a 2. és 3. pontot és az 1. pont sorrendjét? Addig a fejlesztés a javasolt sorrendben halad.
