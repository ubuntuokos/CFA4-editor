# CineCert magyar szószedet (CC-L1, a közös L-13 szószedet digitális mozi szakasza)

> **Állapot: JÓVÁHAGYVA (István, 2027-01-02).** A CFA4-CINECERT-001 tervfájl 18. fejezete (C-2, C-4, 18.7 CC-L1) szerint a közös L-13 szószedet digitális mozi szakasza; a `docs/tv-glossary.md` mintájára.
> **Dátum:** 2027-01-02 · **Hatókör:** csak a CineCert saját felületi szövegei: WP09 (ISDCF-név), WP13 (átadás, archiválás, meghajtó-ellenőrzés), WP08 (digest, VTFP). A WP11, WP12, WP14, WP15 szavait az ő tulajdonosaik adják (C-10).

## 1. Mi van és mi nincs még

- A CineCert-funkcióknak ma **nincs Qt-felületük**: a `cfa4-cinema-pkg` crate és a CLI adja őket, a CLI angol marad (C-5). Ezért a `i18n/required/CFA4-CINECERT-001.keys` fájl és a 32 katalógus bővítése **nem indul**, amíg az első `cinema.*` felületi szöveg (`tl!`/`tr`) meg nem jelenik; a CC-L1 többi része ekkor az adott PR-ral együtt készül (18.7: „a felületi szövegek megjelenésével együtt”).
- Ez a szószedet a kód nélküli rész, amelyet a terv előre kér. A hu.tsv mai szóhasználatához igazodik (`Archívum`, `Csomag`, `Ellenőrzés`, `Sáv`).

## 2. Változatlan szabványnevek (C-4, a `NAMES` lista, CC-L0 #2669)

`DCP`, `CPL`, `PKL`, `KDM`, `IMF`, `MXF`, `ASSETMAP`, `VOLINDEX`, `DCNC`, `ISDCF`, `SMPTE`, `VTFP` minden nyelven változatlan.

## 3. Szakszavak

| English | Magyar | Megjegyzés |
|---|---|---|
| reel | tekercs | Q-C2; közszó, nem kerül a `NAMES` listára |
| package (DCP/IMF) | csomag | a meglévő „Csomag” |
| delivery | átadás | a kész csomag másolása meghajtóra, ellenőrzéssel |
| deliver | átad | |
| verify / verification | ellenőrzés / ellenőriz | a meglévő „Ellenőrzés”; az átadás után a másolat bitenkénti összevetése |
| checksum | ellenőrző összeg | SHA-256 |
| digest (MXF-DIGEST) | kivonat | a sávfájl azonosítója; a `MXF-DIGEST` név marad |
| fingerprint (VTFP) | ujjlenyomat | az IMF virtuális sáv ujjlenyomata; a `VTFP` rövidítés marad |
| track file | sávfájl | |
| virtual track | virtuális sáv | IMF |
| archive / archiving | archívum / archiválás | a meglévő „Archívum” |
| bag (BagIt) | BagIt-csomag | az angol „bag” nem fordítandó külön; a BagIt név marad |
| provenance | eredetnyilvántartás | a `cfa4-provenance.json` tartalma: ki, mivel, mikor készítette |
| naming convention | névadási szabály | ISDCF-névgenerátor |
| content type | tartalomtípus | |
| drive check | meghajtó-ellenőrzés | csak ellenőrzés és útmutató, formázás nincs (WP13) |
| incomplete (`.INCOMPLETE`) | befejezetlen | az átadás átmeneti állapota; a fájlnév angol marad |
| PASS / WARN / FAIL | Megfelelt / Figyelmeztetés / Elbukott | a `tv-glossary.md` 2. szakasza szerint, ugyanazon gépi azonosítókkal |

A gépi azonosítók (szabálykód, hibakód, súlyosság, a `bag-info` és a manifest mezői) angolok és stabilak, csak a megjelenítés fordít (C-5, L-11).

## 4. Döntési pontok

| # | Kérdés | Javaslat |
|---|---|---|
| D-CS1 | „kivonat” a digestre és „ujjlenyomat” a VTFP-re | **Igen** |
| D-CS2 | „eredetnyilvántartás” a provenance-re | **Igen** (rövidebb: „eredet”, ha a felület szűk) |
| D-CS3 | A `.keys` fájl és a katalógusbővítés az első felületi szöveggel együtt készül | **Igen** (üres kulcsfájlt nem hozok létre) |

## Változásnapló

| Dátum | Változás |
|---|---|
| 2027-01-02 | Első változat, jóváhagyásra. |
| 2027-01-02 | Jóváhagyva (István); a dokumentum a `docs/cinema-glossary.md`-be került. |
