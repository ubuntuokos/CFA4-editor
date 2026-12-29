# TV magyar szószedet és kulcs-névtér (CFA4-TV-LOK-L0-SZOSZEDET-001, TV-L0)

> **Állapot: JÓVÁHAGYVA (István, 2026-12-24).** Ez a TV-fejezete a közös L-13 szószedetnek. Új TV-szöveg a `i18n/hu.tsv`-be csak ide felvett szóval kerülhet (FINAL-PLAN L-13); a D-SZ1…D-SZ4 javaslatok elfogadva.
> **Dátum:** 2026-12-20 · **Forrás:** a `hu.tsv` mai szóhasználata (`awk` a katalógus `source` oszlopára), a `cfa4-qc`, `cfa4-dcp-validate` és `cfa4-ingest` crate-ek tényleges állapotnevei (`Status`, `Verdict`, `Severity`, `State`, `Event`). Clean-room: a szavak a kifejezések plain jelentéséből és a meglévő magyar katalógusból készültek, idegen szószedetet nem vettem át.

## 1. Mit találtam a meglévő katalógusban (döntést igénylő pontok)

| # | Megfigyelés | Javaslat |
|---|---|---|
| S1 | `Fail` és `Error` is „Hiba” a `hu.tsv`-ben; a QC `Status::Fail` / `Verdict::Fail` ettől megkülönböztetendő | QC-ben **„Elbukott”** (FAIL), a gépi hiba marad „Hiba”. Új `tv.qc.status.fail` kulcs, a meglévő `Fail` sort nem módosítom |
| S2 | `Job` és `Task` is „Feladat” | TV-ben a rögzítési `RecordJob` = **„Rögzítési feladat”**, a `cfa4-tasks` feladat marad „Feladat” |
| S3 | `Ingest` kétféleképp szerepel: „Betöltés” és „Behúzási beállítások” | TV-ben **„Betöltés”** (egyezik a `Ingest` sorral); a „Behúzás” nem terjed tovább; a meglévő sorokhoz nem nyúlok (R1.10) |
| S4 | `Capture` = „Rögzítés”, `Record` = „Felvétel” | TV: a *folyamat* „rögzítés”, az *eredmény* „felvétel” |
| S5 | `Growing Files` = „Növekvő fájlok” | TV: **„növekvő média”** (growing media), ugyanaz a szótő |

## 2. Állapotok és eredmények (gépi azonosító angol, stabil; a magyar csak megjelenítés, FINAL-PLAN L-11)

| Gépi azonosító | Magyar megjelenítés | Hol |
|---|---|---|
| `PASS` | Megfelelt | QC, validátor (`Pass` = „Megfelelt”, meglévő) |
| `WARN` / `WARNING` | Figyelmeztetés | QC, validátor (meglévő) |
| `FAIL` | Elbukott | QC, validátor (S1) |
| `NOT_RUN` | Nem futott le | QC `Status::NotRun`; sosem számít megfelelésnek |
| `INCOMPLETE` | Hiányos | QC `Verdict::Incomplete`: kötelező eredmény hiányzik |
| `UNCHECKED` | Nincs ellenőrizve | validátor (meglévő „Nincs ellenőrizve”); sosem PASS |
| `SKIPPED` | Kihagyva | validátor (meglévő) |
| `NOT_APPLICABLE` | Nem alkalmazható | validátor |
| `INTERRUPTED` | Megszakítva | validátor |
| Súlyosság `Info/Minor/Major/Critical` | Információ / Kisebb / Jelentős / Kritikus | QC `Severity` (`Info` meglévő) |

Ingest állapotgép (`cfa4_ingest::State`) és események (`ingest.*`):

| Gépi | Magyar | Megjegyzés |
|---|---|---|
| `Idle` | Üresjárat | |
| `Starting` | Indul | |
| `Recording` | Rögzít | |
| `Stopping` | Leáll | |
| `Finalized` | Lezárva | sikeres vég |
| `Interrupted` | Megszakadt | |
| `Recoverable` | Helyreállítható | |
| `Recovered` | Helyreállítva | |
| `Quarantined` | Karanténban | a karantén csak a rögzítő/integritás döntése, felhasználó nem „töröl” általa |
| `SourceLost` / `SourceRecovered` | Forrás elveszett / Forrás visszatért | |
| `GrowingMediaUpdated` | Növekvő média frissült | |
| `MediaFinalized` | Média lezárva | |
| `MediaIntegrityChecked` | Média épsége ellenőrizve | |

## 3. Szakszavak

| English | Magyar | Meglévő `hu.tsv`? | Megjegyzés |
|---|---|---|---|
| rundown | rundown (adásrend) | nincs | első előfordulás: „adásrend (rundown)”; a felületen **„Rundown”** is elfogadott, mert az iparági szó |
| story | story (hír) | nincs | felületen **„Story”**; magyarázatban „hír” |
| script | forgatókönyv / szöveg | részben | hírnél **„Szöveg”**, forgatókönyvnél a meglévő |
| segment | szegmens | igen | |
| newsroom | hírszerkesztőség | nincs | |
| ingest | betöltés | igen | S3 |
| recording | felvétel | igen | |
| capture | rögzítés | igen | S4 |
| recorder | rögzítő | nincs | |
| record job | rögzítési feladat | nincs | S2 |
| source (signal) | forrás | igen | |
| growing media | növekvő média | részben | S5 |
| quarantine | karantén | nincs | |
| fallback | tartalék | nincs | „tartalék útvonal / háttér” |
| master | master (főanyag) | nincs | felületen **„Master”** |
| delivery | átadás | nincs | |
| package | csomag | igen | |
| delivery package | átadási csomag | nincs | |
| profile | profil | igen | |
| rule | szabály | igen | |
| rule catalog | szabálykatalógus | nincs | |
| report | jelentés | igen | |
| verdict | ítélet | nincs | a teljes QC-/csomageredmény |
| finding | észrevétel | nincs | időkódhoz kötött megállapítás |
| severity | súlyosság | igen | |
| threshold | küszöbszint | igen | |
| mandatory check | kötelező ellenőrzés | nincs | |
| override | felülbírálás | nincs | naplózott művelet (TV plan Q-javaslat) |
| approval | jóváhagyás | igen | `human_only` (R5.12) |
| integrity | épség | nincs | |
| checksum / hash | ellenőrző összeg / hash | nincs | felületen **„SHA-256”** névvel |
| manifest | jegyzék | nincs | |
| frozen frame | fagyott kép | nincs | |
| black frame | fekete kép | részben („Fekete”) | |
| silence | csend | igen | |
| loudness | hangosság | igen | EBU/ITU mérésnél „hangosság (LUFS)” |
| true peak | valódi csúcs | nincs | |
| interlaced / progressive | váltottsoros / progresszív | igen | |
| field order | mezősorrend | igen | |
| timecode | időkód | igen | |
| gap | rés | igen | |
| dropped frame | kihagyott képkocka | nincs | |
| flash (PSE) | villanás | igen | |
| captions / subtitle | feliratok / felirat | igen | |
| channel / track | csatorna / sáv | igen | |
| event | esemény | igen | |
| audit log | audit napló | részben | |
| storage / free space | tárhely / szabad hely | részben | |
| watch folder | figyelt mappa | nincs | |
| status | állapot | igen | |

(48 sor. A terv 60–80 kifejezést jelölt; a maradékot a TV-F1…F5 lépések szövegei hozzák, mindig előbb ide, FINAL-PLAN L-13.)

## 4. Kulcs-névtér (FINAL-PLAN L-10)

| Névtér | Tartalom | Példa |
|---|---|---|
| `tv.qc.status.*` | eredmény- és ítélet-nevek | `tv.qc.status.fail` → „Elbukott” |
| `tv.qc.severity.*` | súlyosság | `tv.qc.severity.major` → „Jelentős” |
| `tv.qc.rule.<RULE-ID>.title` / `.help` / `.action` | szabály címe, magyarázata, javasolt teendő; a `<RULE-ID>` a stabil angol szabályazonosító | |
| `tv.ingest.state.*`, `tv.ingest.event.*` | állapot- és eseménynevek | |
| `tv.package.rule.<RULE-ID>.*` | csomag-validátor szabályai | |
| `tv.rundown.*` | rundown/story felület (BacklotHub, Qt6 panel fordít) | |

Szabályok: a szabályazonosító, a hibakód és a séma-kulcs **angol és nem fordítható** (L-11); a jelentésfájl az azonosítót és az angol szöveget tárolja; egy PR csak a saját `tv.*` sorait adja hozzá (R1.10); minden kulcsnak `hu` és `es` fordítása van (L-2, L-12).

## 5. Döntések

| # | Kérdés | Javaslat |
|---|---|---|
| D-SZ1 | S1: a QC `FAIL` megjelenítése | **„Elbukott”** |
| D-SZ2 | „Rundown”, „Story”, „Master” a felületen angolul maradjon-e (iparági szó) | **Igen**, magyarázattal a súgóban |
| D-SZ3 | „Betöltés” az ingest szó (S3) | **Igen** |
| D-SZ4 | A szószedet helye jóváhagyás után | `docs/tv-glossary.md` (egy kis dokumentum-PR), a közös L-13 szószedet TV-fejezete |

## Változásnapló

| Dátum | Változás |
|---|---|
| 2026-12-20 | Első változat, jóváhagyásra (nem végleges). |
| 2026-12-24 | Jóváhagyva (István); a dokumentum a `docs/tv-glossary.md`-be került. |
