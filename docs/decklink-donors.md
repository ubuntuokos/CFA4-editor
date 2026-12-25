# DeckLink donortriázs (F0.3)

**Terv:** [CFA4-DECKLINK-001 FINAL 1.0](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-DECKLINK-001-FINAL-1.0.md) 7. fejezet. **Döntés dátuma:** 2026-12-07. **Állapot:** a 26 sor kész; kódátvételről az F0.3-ban egy sem döntött.

## Eredmény

- **A CFA4-be ebből a triázsból kód nem kerül át.** A négy kódjelölt (decklink-rs, rust-broadcast, libklvanc, Deckboy) mind referencia (3. kategória) maradt, az okokat a táblázat adja. Ha később mégis kód kell, az átvétel előtt: rögzített commit, fájlonkénti fejléc, sor az átvett-kód nyilvántartásban ([`licensing.md`](licensing.md) §5) ugyanabban a commitban (R3.1).
- **Rögzített commit** csak ott van, ahol a nyilvános oldalról le tudtam olvasni (decklink-rs, libklvanc). A többi sor „nem rögzítve": ahol kódot nem veszünk át, a commit nem szükséges, és a licencadat a tárolószintű leírásból való (2026-11-14-i lekérdezés, 2026-12-07-én a négy jelöltnél újra átnézve).
- **Fájlonkénti fejlécellenőrzés nem történt meg**: a weboldalakról a fájlfejlécek nem olvashatók. Ez csak az átvétel előtt kötelező (R3.1), ezért nem blokkol.
- **Szabályok** (terv 7.1): SDK-másolatot tartalmazó tárolóból SDK-fájlt nem veszünk át; GPL-2.0-only, AGPL és licenc nélküli kód csak külső programként vagy egyáltalán nem; Windows-központú részek kizárva; a tesztdonor külső folyamat, nem kerül a csomagba.

Kategóriák: 1 alap, 2 kód- vagy komponensdonor, 3 algoritmus- és protokollreferencia, 4 tesztdonor, 5 kizárva.

| # | Donor | Licenc (tárolószint) | Vizsgált commit | Kat. | Döntés (2026-12-07) |
| --- | --- | --- | --- | --- | --- |
| 1 | Blackmagic DeckLink SDK | fejléc: megengedő, EULA-hoz kötve; futtatókönyvtár zárt | – | 1 | Kötés alapja; fejléc nem kerül a repóba az EULA-átnézésig (`docs/decklink.md` 1.2) |
| 2 | DeckLinkCapture (soramimi) | licencfájl nincs a gyökérben | nem rögzítve | 3 | Csak leírás; licenc nélkül kód nem vehető át, a forrását kódátvétel céljából nem olvassuk |
| 3 | decklink-rs (Julusian) | MIT OR Apache-2.0 (README) | `10352896` (2023-09-27, „fix: durability”) | 3 | Nem vesszük át: „very incomplete”, 2023 óta nem változott, a `decklink-c` burkoló licence külön tárolóban van és nem ellenőrzött. A C-burkoló szerkezete mintának (D2) |
| 4 | hhool SDK-másolat | nem ellenőrizhető | nem rögzítve | 3 (csak dok.) | Fájlt nem veszünk át (SDK-másolatot tartalmazó tároló) |
| 5 | manoreken2/projects | MIT | nem rögzítve | 3 | Pixelformátum- és PQ-minta; saját bitazonos tesztekkel, kód nincs átvéve |
| 6 | bmdtools (lu-zero) | licencfájl nincs | nem rögzítve | 3 (csak dok.) | Csak leírás; a Libav elavult |
| 7 | GStreamer DeckLink-plugin | LGPL-2.1-or-later | nem rögzítve | 3, 4 | Referencia és tesztorákulum; rendszer-GStreamer, kód nincs átvéve |
| 8 | blackmagic-io (nick-shaw) | MIT | nem rögzítve | 3 | HDR-metaadat és tartománykezelés mintája (F2) |
| 9 | OBS DeckLink-plugin | GPL-2.0-or-later | nem rögzítve | 3 | Hibakezelési minta; GPL-2.0-or-later, a kódot nem másoljuk, mert a minta elég |
| 10 | pydecklink (Fuse) | BSD-3-Clause | nem rögzítve | 3 | IP-kártya API az F5.3-hoz; a 16.0-s SDK-cél megerősítése |
| 11 | pi-nmos-st2110 (Atoll) | Apache-2.0 | nem rögzítve | 3, 4 | Referencia és tesztpartner (közös réteg, LIVE T-fázisok) |
| 12 | Deckboy | GPL-3.0 (a README szerint „or later”; a gyökér LICENSE-ből igazolandó) | nem rögzítve (a weboldalról nem olvasható) | 3 | Alkalmazásszintű cue-vezérlő, a DeckLink és NDI SDK-t futásidőben tölti be; nem kódforrás, csak az F7.7 és S4a mintája. NDI-rész kizárva (D4) |
| 13 | Frame Ferret | MIT | nem rögzítve | 3 | DeckLink-kimenet mintája; az NDI-rész kizárva (D4) |
| 14 | libklvanc | LGPL-2.1 (a gyökér szövege nem mondja: „or later”) | `8fa916b6` (2026-11-30, PR #90 merge) | 3 | Nem vesszük át: a saját `cfa4-anc` készül Rustban; az LGPL-2.1-only és a GPL-3 viszonya (LGPL §3 szerinti GPL-átalakítás) nem tisztázott. Fájlonkénti fejlécellenőrzés csak akkor, ha mégis portolás kell (regiszter, `licensing.md` §5) |
| 15 | rust-broadcast (fishloa) | MIT OR Apache-2.0 (gyökér) | nem rögzítve (a weboldalról nem olvasható) | 3 (crate-szint később) | Kódot most nem veszünk át. Az `st291`, `scte104`, `cc-data`, `timed-metadata` crate-ek az F0.5-ben összevetendők a `cfa4-anc`-kal. **Eredetkockázat:** a tároló egy `private` almodult használ („spec transcriptions” egy másik tárolóban); szabványszöveg-átiratot a CFA4 nem vesz át. Átvétel előtt rögzített commit és crate-enkénti fejléc |
| 16 | EBU LIST (pi-list) | GPL-3.0 | nem rögzítve | 4 | Teszteszköz a T3/T4 és F5 méréseihez, külső folyamat, nem kerül a csomagba |
| 17 | statime | Apache-2.0 OR MIT | nem rögzítve | 3 | A rendszer linuxptp-je fut (D9), a CFA4 csak olvas |
| 18 | linuxptp | GPL-2 (COPYING; az „or later” a fejlécekből igazolandó) | nem rögzítve | rendszerkomponens | Külső folyamat, nem kerül a csomagba (LIVE D9) |
| 19 | nmos-cpp (Sony) | Apache-2.0 | nem rögzítve | 2 vagy 3 | A LIVE T7 dönti el |
| 20 | AMWA nmos-testing | Apache-2.0 | nem rögzítve | 4 | F6.3 |
| 21 | tslumd (nocarryr) | MIT | nem rögzítve | 3 | Protokollreferencia az F7.2-höz |
| 22 | tsl-umd-protocol (bitaffair) | MIT | nem rögzítve | 3 | Protokollreferencia |
| 23 | TSL-UMD-Tester (videojedi) | MIT | nem rögzítve | 4 | F7.2 elfogadás |
| 24 | SDPoker (Streampunk) | Apache-2.0 | nem rögzítve | 4 | `cfa4-st2110` SDP-tesztjei |
| 25 | smpte2110-tester (necat101) | MIT (a leírás szerint, ellenőrizendő) | nem rögzítve | 4 | Kiegészítő teszt a T-fázisokhoz |
| 26 | klvanc-tools | LGPL-2.1 | nem rögzítve | 4 | ANC-tesztvektorok összevetésre (F3.7), külső eszköz |
