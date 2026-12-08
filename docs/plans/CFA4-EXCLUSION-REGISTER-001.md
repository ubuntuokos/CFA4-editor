# CFA4-EXCLUSION-REGISTER-001 — a kizárt technológiák nyilvántartása, ellenőrzője és terve

**Állapot:** JÓVÁHAGYVA (István, 2026-12-07; a váz elég), REKONSTRUKCIÓ, ellenőrizendő. Az eredeti tartalom (régi #2010) nem maradt meg; csak a címe és két mellékes adat ismert: „a kizárt technológiák nyilvántartása, ellenőrzője és terve", és hogy a PR a `scripts/ci/check-linux-amd64.sh`-t is érintette (a mainnel ütközött). Kód nincs a mainen. Ez a szöveg ezért **vázlat**: csak a tény-alapú részek (§1–§2) biztosak, a többi `ELLENŐRIZENDŐ`, tartalmat nem találtam ki. Kiindulási szabály: `CFA4-RULE-PERF-GATE-001` (FINAL 1.0, 2026-11-28) és AGENTS.md R5.5.

## 1. Miért kell

A CFA4-ben több technológia, platform és licenc kizárt vagy nem preferált, de az indok eltérő, és a kizárás feloldhatósága is más:

- **Teljesítmény miatt kizárt / nem preferált:** a PERF-GATE-001 szerint mért bizonyítékkal feloldható (R5.5).
- **Licenc, biztonság, gyártósemlegesség, szabadalom miatt kizárt:** a teljesítménykapu nem oldja fel (PERF-GATE-001 §, R5.5 „Ez NEM jelenti").
- **Platform miatt kizárt** (R5.1): Windows, macOS, FreeBSD, Android, ARM64, RISC-V, WASM.

A kizárások ma szétszórtan vannak (AGENTS.md, `docs/rules/*.md`, `docs/licensing.md`, tervek „kizárt" sorai, `deny.toml`, `check-linux-amd64.sh`). Egy hely kell, ahol minden kizárás indokkal, feloldási móddal és ellenőrzéssel szerepel.

## 2. Ismert kizárások (kiindulási jelöltek, forrásból)

Csak a repo szabályaiból; teljesség nem állítható.

| Kizárt | Indok-típus | Forrás |
|---|---|---|
| Windows, macOS, FreeBSD, Android, ARM64, RISC-V, WASM cél | platform | AGENTS.md R5.1 |
| Conda és rokonai | eszköz | R5.6 |
| GPL-2.0-only, AGPL (a folyamaton belül), licenc nélküli vagy zárt kód | licenc | R3.2; AGPL csak külön folyamatú, opcionális worker (`docs/licensing.md` §3) |
| Fizetős vagy kereskedelmi rész, licenckulcs, vízjel | termékszabály | R3.4 |
| Adobe-asset | jogi | R4.1 |
| Új betűtípus-fájl a repóban | repo-szabály | R4.5 |
| Csak egy GPU-gyártóhoz kötött funkció | gyártósemlegesség | R5.3 |
| Új kód az egui felülethez | architektúra | R5.7 |
| FFmpeg `--enable-nonfree` (pl. DeckLink-út) | licenc | `CFA4-DECKLINK-001-FINAL-1.0.md` |
| FLTK GUI | architektúra | `CFA4-CINECERT-001-v2.3.md` |

## 3. Terv (váz)

1. **Nyilvántartás:** gépileg olvasható fájl (formátum: ELLENŐRIZENDŐ; javaslat: TOML a `docs/` alatt), soronként azonosító, megnevezés, indok-típus, feloldható-e a teljesítménykapuval, hivatkozás a döntésre (dátum), a kizárást őrző ellenőrzés.
2. **Ellenőrző:** egy gyors, nem fordító szkript, amely a `check-linux-amd64.sh`-hoz kapcsolódik (az eredeti PR ezt érintette; a pontos kapcsolódási pont ELLENŐRIZENDŐ, mert a szkript azóta változott), és hibát jelez, ha a repóban kizárt cél, függőség vagy fájl jelenik meg a nyilvántartás szerint.
3. **Összhang:** a nyilvántartás nem ismétli meg a szabályszöveget, csak hivatkozik rá (R0.5); ütközésnél AGENTS.md nyer (R0.2).
4. **Teljesítménykapu-kapcsolat:** egy sor akkor kerülhet át „feltételesen kizárt" állapotba, ha a PERF-GATE-001 szerinti mérési bizonyíték hivatkozva van.

## 4. Nyitott kérdések (István döntésére / ellenőrzésre)

- Az eredeti terv tartalma, elfogadási feltételei és fázisai: ELLENŐRIZENDŐ, nincs forrás.
- Hová kerüljön a nyilvántartás és ki karbantartja.
- Mennyire legyen szigorú az ellenőrző (hiba vagy figyelmeztetés), hogy a gyors, nem fordító CI-kaput (R6.2) ne lassítsa.
- Mivel a #2010 tartalmát nem ismerjük, érdemes a fejlesztő szálnál megkérdezni, megvan-e a régi ág helyi másolata.
