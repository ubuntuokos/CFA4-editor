# CFA4 Television Editing Studio – az előző és az új terv összevetése, egyesített javaslat

**Dokumentum címe (hivatkozási név):** `CFA4-TV-EDITING-STUDIO-001-OSSZEVETES-ES-JAVASLAT`
**Állapot:** Q1–Q11 ELFOGADVA a javaslatok szerint (István, 2026-11-27); a részletes tervek jóváhagyására vár, implementáció nincs (md-fájl, nem PR)
**Kiegészítő döntések (István, 2026-11-27):** a `cfa4-ingest` létrehozandó; a DeckLink/Broadcast külön szálon indul, **nem ebből a tervből**; a rundown/story modul létrehozandó. Részletek: `CFA4-TV-INGEST-RUNDOWN-001-RESZLETES-TERV`.
**Dokumentumszabály (István döntése, 2026-11-27):** a terv és az összevetés önálló, címmel azonosítható md-dokumentum; a hivatkozás a dokumentum címe, nem PR-szám. Jóváhagyatlan terv nem lehet végleges.
**Dátum:** 2026-11-27 · **Kérte:** István (ubuntuokos)
**Összevetett tervek:**
- **A (előző):** `CFA4-DEV-TV-EDITING-STUDIO-001` 0.1 – előzetes architekturális és funkcionális terv (a „főalkalmazás” terv)
- **B (új):** `CFA4-TV-EDITING-STUDIO-001` – *Broadcast Workflow & Integrity Extension* (TV-01…TV-05, kutatási javaslat)

**A CFA4 állapota, amelyhez igazítok:** `CinemaFundArchitecture4` `main` @ `ba83d2fa` (2026-11-27). Olvasott források: `VISION.md`, `AGENTS.md`, `docs/coordination.md`, `docs/media-qc.md`, `docs/gaps.md`, a LIVE-STUDIO-, DECKLINK-, DECKLINK-READY-, EVENT-FABRIC-, MEDIA-INTELLIGENCE-, FILE-SERVICES-, MEDIA-QC-, BacklotHub-G2-tervek, ADR-0006/0014/0016, valamint a `crates/qc`, `mxf`, `tasks`, `cinema-pkg`, `dcp-validate`, `engine/media_watch.rs` forrásai. A CFA4-AI_modules és a CFA4-sdk repót átnéztem; TV-specifikus elem nincs bennük, a Media Intelligence és a Model Manager terv a fő repóban van, a végrehajtás-infrastruktúra (ACS) a `cfa4-tasks`-ban.

---

## 0. Röviden (a javaslat lényege)

1. **A B terv a helyes irány, az A terv főalkalmazás-része nem külön termék.** A B terv szerkezete (négy hiányzó képesség, „semmi párhuzamos”) összhangban van a `VISION.md` 7. alapelvével és az A terv 19. pontjának saját integrációs szabályával. Az A terv széles funkciólistája (Project, Media Browser, Timeline, Inspector, multicam, audio, grafika, szín, MI) a CFA4-ben **már másik elfogadott tervhez vagy kész Qt6/Rust képességhez tartozik**; ezt nem szabad újra tervezni. Az A tervből a B terv **hat dolgot nem hoz át, amit át kellene**: munkaprofilok (workspace-ek), felülbírálási (override) folyamat a QC-n, gazdaadat-lánc (workflow), kamera-/multicam-terhelési benchmark, kollaborációs lock, és a GUI két kapuja (lásd 3. fejezet).
2. **Négy B-pont „létező CFA4-elemre” hivatkozik, ami ma csak terv, nem kód:** a *CFA4 Recording* (a közös rögzítési szerződés vázlat, a `cfa4-ingest` nem létezik), az *Event Fabric* (jóváhagyott terv, nincs kód, nincs NATS-függőség a `Cargo.toml`-okban), a *DeckLink/Broadcast I/O* (jóváhagyott terv, fejlesztés nem indult, a referenciagépben nincs kártya) és a *BacklotHub* műhelyi/rundown oldala (a G2-tervek dokumentáció-szintűek, rundown/story modul **nincs**). A B terv fázisait ennek megfelelően kell sorrendezni (6. fejezet).
3. **A TV-02 (QC) a legtöbbet már megkapta:** a `cfa4-qc` (profilok, determinisztikus jelentés, PASS/WARN/FAIL/INCOMPLETE, hangosság, true peak, fekete kép, jogos tartomány, CLI + `qc.*` parancsok + Qt6 ablak) kész. A hiány szűk és konkrét: **egy broadcast profil, fagyott kép, villogás/PSE-előszűrés, időkód-folytonosság, felirat-ellenőrzés, nem-MP4 konténerek (MXF!) mintaszintű elemzése**. Új QC-motor nem kell.
4. **A TV-05 (csomag-validátor) mintája már megvan** (`cfa4-dcp-validate`: stabil szabályazonosítók, profilok, „Unchecked sosem PASS”, csak olvasó, útvonal-zár; `cinema-pkg`: ellenőrzött átadás `.INCOMPLETE` + manifest). Ezt kell kiterjeszteni, nem új validátort írni. A **BacklotHub G2-25 (Delivery Management)** ugyanezt a területet érinti követés oldalról: a két tervet egy határvonallal kell összekötni (5.5).
5. **Két szabályütközést a tulajdonosnak kell eldöntenie** (7. fejezet): (a) a `coordination.md` §2.11 (repó + PR) – ELDÖNTVE: md-dokumentum, a címe a hivatkozás, jóváhagyásig nem végleges (Q1); (b) a három QC-állapotú (PASS/WARNING/FAIL) B-terv a CFA4 négyállapotú (PASS/WARN/FAIL/INCOMPLETE + NOT_RUN) biztonsági modelljével – javaslat: a CFA4 modell marad, a felület három fő színre képezi le.
6. **Javasolt egyesített terv: 6 fázis (TV-F0…TV-F5)**, a függőségek szerint (nem a B terv sorrendje szerint): F0 igazítás és szerződések → F1 QC-bővítés (TV-02, azonnal indítható, nincs hardverfüggés) → F2 csomag-validátor (TV-05) → F3 growing media + integritás a rögzítővel együtt (TV-01 + TV-04, a rögzítő S5/ingest után) → F4 Event Fabric-bekötés → F5 Newsroom híd (TV-03). Részletek: 6. fejezet.

---

## 1. Mit tartalmaz a két terv (rövid jellemzés)

| | **A: 0.1 előterv (főalkalmazás)** | **B: Broadcast Workflow & Integrity Extension** |
|---|---|---|
| Cél | Új „főalkalmazás” a TV-vágóknak, 27 fejezet, 22 pontos funkciólista | Négy-öt **hiányzó** képesség pótlása a meglévő CFA4-en |
| Jelleg | Átfogó termékterv, donoradatbázis-gate előtt | Kutatási javaslat, donorok szerint (Cinegy, Avid MediaCentral, Avid Stream IO, EBU/BBC bmx) |
| Kulcsmondat | „nem külön videóvágó, a CFA4 része” (1., 2.1) | „ne készüljön párhuzamos editor/timeline/recorder/media manager/newsroom/control surface/codec/AI/event” (1., 4., 10.) |
| Tartalom | Workspace-ek (News, Multicam, Sports, Documentary, Live-to-Tape), multicam 1–100 kamera benchmark, audio, grafika, szín, MI, kollaboráció, QC+Delivery, kontroll-felületek, Event Fabric, hardverszintek, GUI-kapuk, fázisok F0–F9 | TV-01 Edit-While-Ingest (P0), TV-02 Broadcast QC (P0), TV-03 Newsroom Bridge (P2), TV-04 Ingest Resilience (P1), TV-05 Package Validator (P1) |
| Elfogadás | F0 donor-gate; részletes tesztlista (editorial, multicam, A/V, storage, broadcast, AI, GUI, hardver) | Képesség-szintű elfogadás TV-01…05; érvényesítési kapu; PASS/FAIL/BLOCKED/NOT TESTED |
| Engedély | Nincs implementációs engedély | Nincs implementációs engedély |

**Viszonyuk:** a B terv az A terv 5.5 (Live-to-Tape), 7.3 (élő média biztonság), 14 (collaboration/approval), 15 (QC és delivery), 17 (Event Fabric workflow) pontjainak **részletes, szűkített kifejtése**, kiegészítve a donorokból jövő új elemekkel (Edit-While-Record, karantén, csomagvalidálás, newsroom-híd). Az A terv többi része a B tervben nem szerepel, mert a CFA4 már fedi.

---

## 2. Összevetés-táblázat: átfedés, hiány, ellentmondás

Jelölés: **Átfedés** = a két terv ugyanazt mondja; **Hiány-B** = az A-ban van, a B-ből hiányzik; **Hiány-A** = a B új, az A-ban nem volt; **Ellentmondás** = a két terv (vagy egy terv és a CFA4-szabály) eltér.

| # | Téma | A (0.1) | B (új) | Besorolás | Javaslat |
|---|---|---|---|---|---|
| 1 | Alapelv: nincs párhuzamos infrastruktúra | 2.1, 19 | 1., 4., 10. | **Átfedés** | Marad; a B szövege szigorúbb, ez az irányadó |
| 2 | Alkalmazás-forma | 2.2: „saját GUI, saját CFA4-identitás”; 21: `STANDALONE_GUI_PASS` + `PARENT_INTEGRATION_GUI_PASS` | 5.: „Do not introduce a separate application” | **Ellentmondás (A↔B)** | `VISION.md` 2.7: egy CFA4, külön is indítható rész. Javaslat: a TV a CFA4 **munkaterülete (workspace-profil)**, külön indító-bejegyzéssel (CFA4-APP-LAUNCHER, ADR-0014) csak ha a tulajdonos kéri; a két GUI-kapu közül a „parent integration” kötelező, a „standalone” csak ha lesz külön indító. Nyitott kérdés Q2 |
| 3 | Munkaprofilok (News, Studio Multicam, Sports, Documentary, Live-to-Tape) | 5.1–5.5, 21 | nincs | **Hiány-B** | Átveendő mint **mentett workspace-sablonok** a meglévő Qt6 dokkolórendszerre (`dock_commands`, `dock_gutters`); nincs új motor. A „News” a legfontosabb (B P0 forgatókönyve), a többi a meglévő multicam/MI-tervekre épül |
| 4 | Multicam, 1–100 kamera benchmark | 6 (benchmark-profil, nem limit) | kizárva (10.) | **Hiány-B, de szándékos** | A multicam a meglévő szerkesztőben van (`cfa4-project::multicam`, audio sync, Multi-Camera nézet; a `gaps.md` szerint 16 szögön túl lapozás hiányzik). A TV-tervből kimarad; a benchmark-profil külön kérés lehet |
| 5 | Edit-While-Ingest / Edit-While-Record | 5.5 („growing-file workflow”), 7 | **TV-01 (P0)** | **Átfedés, B részletesebb** | Lásd 5.1. A CFA4-ben **van** growing-file frissítés (`media_watch.rs`), de ez csak méret+mtime alapú újraolvasás, nem „csak a már kiírt kockák elérhetők” garancia |
| 6 | Élő forrás, ingest, broadcast I/O | 7 (adapterek, SDI/DeckLink/ST 2110/NMOS/SRT/RIST) | TV-04 (recording resilience), „DeckLink plans” hivatkozás | **Átfedés** | Mindkettő a DECKLINK/ST 2110/LIVE-STUDIO tervekre mutat; ezek külön, elfogadott projektek. A TV nem vihet bele eszközkódot |
| 7 | Broadcast QC | 15.1 (20 elem), 23 | **TV-02 (P0)**, 6 mód, 3 állapot, mezőlista | **Átfedés, B részletesebb** | Lásd 5.2; a `cfa4-qc` kész része lefedi a lista kb. felét |
| 8 | QC eredményállapotok | 15.3: „csak QC PASS esetén adásra kész, kivéve dokumentált felülbírálás” | PASS / WARNING / FAIL | **Ellentmondás (B↔CFA4), Hiány-B (override)** | CFA4: PASS/WARN/FAIL/INCOMPLETE + NOT_RUN, „kihagyott kötelező ellenőrzés sosem PASS” (`docs/media-qc.md`, Verdict). Ez **szigorúbb** és a `VISION.md` 2.5-nek („bizonyíték, nem állítás”) megfelel; megtartandó. A felülbírálás (A 15.3) a B-ből hiányzik: kell egy naplózott, jóváhagyásos override |
| 9 | Delivery-csomag validálás | 15.3 („package”, QC-PASS-kapu) | **TV-05 (P1)** | **Átfedés, B részletesebb** | Lásd 5.5; minta: `dcp-validate`, `cinema-pkg::delivery` |
| 10 | Newsroom / rundown / story | 5.1 (híradó workflow), 17 | **TV-03 (P2)** | **Átfedés, de a CFA4-ben nincs alap** | A BacklotHub-ban story/rundown modul nincs (lásd 5.4); „nem hozhatunk új rundown-motort” és „nincs rundown a BacklotHubban” **együtt** nem teljesíthető külön döntés nélkül (Q4) |
| 11 | Ingest-ellenállóképesség, karantén | 7.3 (frame loss, reconnect, validation), 23 storage-tesztek | **TV-04 (P1)** | **Átfedés, B új: karantén, helyreállítás, auditálható recovery** | Lásd 5.3 |
| 12 | Event Fabric | 17 | 6. (17 eseménytípus) | **Átfedés, B konkrétabb** | Az EF jóváhagyott terv, **kód nincs** (5.6). A 17 típust subject-katalógus-bejegyzésként kell felvenni, nem külön buszként |
| 13 | Erőforrás-kormányzás | 2.5, 6.2, 20 | 7. | **Átfedés** | Mindkettő a CFA4 adaptív képességrendszerre (`cfa4-tasks`) épül; a B által kért „ingest-éhezés megelőzése” a `cfa4-tasks` queue starvation-védelmének és foglalási rendszerének felel meg (5.7) |
| 14 | Hang (audio editing, mixer, loudness) | 8 | kizárva (csak QC-hangosság) | **Hiány-B, szándékos** | A hang a CFA4 Audio Studio/Shared Audio terve; a loudness-mérő (`cfa4-audio-dsp`, BS.1770-4, EBU R128/Tech 3341/3342) kész és a QC használja |
| 15 | Grafika, felirat (title, credits, subtitle) | 9 | „Existing Subtitle Editor / Titles & Credits” | **Átfedés** | Felirat-QC (TV-02) a `cfa4-captions`-ra épül; a SUBTITLE-STUDIO-PLAN-001 külön projekt |
| 16 | Szín, effekt, MI-asszisztens, Media Intelligence | 10–12 | kizárva / „Existing Media Intelligence” | **Hiány-B, szándékos** | Külön elfogadott tervek (MEDIA-INTELLIGENCE-001, AI-modulok); nincs duplikáció |
| 17 | Media identity, proxy, cache, storage | 13 | TV-01 (proxy/preview-kompat., cache-érvénytelenítés), TV-04 (checksum) | **Átfedés** | A stabil azonosító és a rögzítés-véglegesítés a File Services (ADR 0009) dolga |
| 18 | Kollaboráció, lock, lease, jóváhagyás | 14 | TV-03 „review/approval status” | **Hiány-B** | Lásd 5.4: konfliktuskezelés ADR-0016, review/approval G2-13 kész terv; nem TV-feladat |
| 19 | Kontroll-felületek | 16 | „Existing Unified Control Surface Engine” (kizárva) | **Átfedés** | ADR-0012 + vezérlőfelület-tervek; a TV csak billentyűkiosztás-profilt adhat |
| 20 | Donor-gate | 18, 22 F0, 26: donoradatbázis kell a motorválasztás előtt | 2.: donorok csak referencia | **Ellentmondás (A↔B, szigorúság)** | A repóban nincs egységes „donoradatbázis”; projektenként van donorleltár (pl. `CFA4-VFX-001-VFX-0B-DONOR-LICENCE-AUDIT`). Javaslat: egy TV-donorjegyzék a tervben (licenc, forrás, mit veszünk át: csak funkció/elv), a B szabálya szerint kód nélkül |
| 21 | Zárt donorok (Avid, Cinegy) | 18: nem automatikus kódátvétel | 2.: nincs donorkód | **Átfedés** | AGENTS §2 clean-room; csak nyilvános dokumentáció, leírások |
| 22 | Platform | 3, 24 (Ubuntu/Kubuntu/Ubuntu Studio 26.04, amd64, deb/Flatpak/AppImage/tar) | 4. (Ubuntu 26.04 amd64) | **Átfedés** | A `VISION.md` 3. pont szerint minden grafikus Ubuntu-változat; a TV a már meglévő csomagformátumokat használja |
| 23 | Adatbázis | 3: „PostgreSQL a fő adatbázis”, „nincs második motor” | 4.: „Existing PostgreSQL database” | **Ellentmondás (mindkét terv ↔ CFA4 ténylegesen)** | A szerkesztőben **nincs adatbázis**: a projekt `.fcproj`, a QC-jelentés JSON-oldalfájl + index; PostgreSQL csak a BacklotHub / File Services / TaskStore alatt van (ADR-0006, DATA-PG, TASKSTORE-PG). Lásd 5.8 |
| 24 | Teszt-/kapuegyértelműség | 23: PASS csak lefutott tesztre | 9.: PASS/FAIL/BLOCKED/NOT TESTED | **Átfedés** | Megegyezik a CFA4 `VISION.md` 2.5 elvvel és a `coordination.md` §2.14 (kihagyott fizikai teszt feljegyzése) gyakorlatával |
| 25 | Hardver-referencia | 20: RTX 3060 12 GB minimum, 12 GB AMD/Intel | 7. CPU-only ahol lehet | **Átfedés** | A VISION 5. pontja: MI-hez legalább 12 GB GPU; a QC és a média CPU-n fut (nincs MI a TV-01…05-ben) |
| 26 | Kiadásgate (Linux/amd64, GPU, CPU-only, GUI, packaging) | 24 | 9. | **Átfedés** | Egyesített kapulista a 8. fejezetben |

---

## 3. Mit hoz át az egyesített javaslat az A tervből (hiányok a B-ben)

Ezek a B tervből kimaradtak, de a TV-munkafolyamathoz tartoznak; egyiket sem kell új motorral megoldani:

1. **Munkaprofilok** (News, Studio Multicam, Sports & Events, Documentary & Longform, Live-to-Tape): mentett workspace-sablonok a meglévő Qt6 dokkolórendszeren. Hely: `python/cfa4_qt` (a Qt6-felület fájljai: a LIVE-terv D7a szerint nem kerülnek a Qt6 befejezése előtt, ha új felületi fájlt érintenek).
2. **QC-felülbírálás (override)**: A 15.3 szerint csak dokumentált folyamatban lehet QC FAIL mellett átadni. Javaslat: a felülbírálás **külön naplózott művelet** (kinek, mikor, mely szabályra, mi az indok), a közös audit láncba (`cfa4-audit`, ADR-0008), és a csomagban látszik („PASS override-dal”). A jelentés érvényességét nem módosítja, az eredeti FAIL megmarad a jelentésben.
3. **Gazdaadat-lánc** (Ingest → Metadata → Proxy → … → Delivery, A 17.): a B 6. fejezetének eseményei ezt valósítják meg; az orchestration a BacklotHub Workflow Engine (G2-04), nem új réteg.
4. **Kamera-/multicam-terhelési benchmark** (A 6.3): nem része a B-nek; javaslat: külön, később nyitható mérési feladat (referenciagép + `cfa4-tasks`), nincs a TV-01…05 útvonalán.
5. **Kollaboráció (lock/lease/conflict)**: ADR-0016 és G2-13 már leírja; a TV-nek csak a státusz-megfeleltetést kell adnia.
6. **GUI-kapuk (A 21)**: lásd 2. táblázat 2. sor; a „parent integration” kapu kötelező.

---

## 4. A CFA4 mai állapota a TV-képességek szempontjából (igazolt tények)

| Terület | Mi van a `main`-ben | Forrás | Következmény |
|---|---|---|---|
| Growing file | Beállítás: *Automatically refresh growing files*; méret+módosítási idő összevetés, a fájl újranyitása, új `MediaInfo`, a médiapool kicseréli a forrást; olyan fájlt, ami még nem nyitható, a következő változáskor próbálja újra; **nincs** garancia arra, hogy a lejátszó csak a már kiírt kockákat éri el | `crates/engine/src/media_watch.rs` (fejkommentár), ROADMAP 2026-10-10 | TV-01 alapja megvan, de a „védelem a kiíratlan média ellen” és a folytonos időtartam-modell **új** |
| MXF csonkolt/nyitott fájl | A demuxer tűri a csonkolt KLV-t (`file truncated` figyelmeztetés), a partíciós állapotbájt (nyitott/lezárt, kész/nem kész) feldolgozva | `crates/mxf/src/file.rs` | A growing MXF olvasás részben megalapozott, de ezt **tesztelni kell** valódi írás közben |
| MXF/AS-10/AS-11 | Tisztán Rust demuxer + író; AS-02/03/07/10/11 modulok; AS-11 keretrendszerek (Core, Segmentation, UK DPP) adatmodellje, AS-10 shim-ellenőrzés | `crates/mxf/src/as10.rs`, `as11.rs` | A TV-02/05 MXF-metaadat-validálása részben **megvan** (írás/modell oldal), olvasó-oldali teljes validáció nincs ellenőrizve |
| QC | `cfa4-qc`: profil (`cfa4-qc-profile/1`, TOML), jelentés (`cfa4-qc-report/1`), ítélet PASS/WARN/FAIL/INCOMPLETE, NOT_RUN; hangosság/LRA/true peak/némaság/vágás/csatornakiosztás; fekete kép, EBU R103 jogos tartomány; integritás, A/V eltolás, kocka- és időtartamszám; kontaktlap; emberi felülvizsgálat; CLI (`cfa4-cli qc`), `qc.*` parancsok, exportsor QC-állapot, Qt6 QC-ablak; ugyanaz a bemenet+profil → ugyanaz a jelentésbájt (a `run` rész kivételével) | `docs/media-qc.md`, `crates/qc/src/*` | TV-02 kb. fele kész |
| QC-hiányok (katalógus) | Nincs ellenőrzési azonosító: fagyott kép, villogás/PSE, időkód-folytonosság, felirat-integritás; beépített profil csak `delivery-web`; mintaszintű elemzés csak MP4/MOV, más konténerre `NOT_RUN`; „interlaced/progressive” ellenőrzést a katalógus nem nevez meg | `crates/qc/src/catalog.rs` (keresés: freeze/flash/pse/timecode nincs), `docs/media-qc.md` | Konkrét TV-02 feladatok |
| Csomag-validálás | `cfa4-dcp-validate`: stabil szabályazonosítók, profilok, 7 eredményállapot, „nem implementált szabály = `Unchecked`, sosem PASS”, csak olvasó, útvonal-zár; `cinema-pkg::delivery`: ellenőrzött másolás `NAME.INCOMPLETE` → manifest (`sha256sum`) → egylépéses átnevezés, folytatható | `crates/dcp-validate/src/lib.rs`, `crates/cinema-pkg/src/delivery.rs` | TV-05 sablonja |
| Rögzítő | **Nincs.** A *közös rögzítési szerződés* (`RecordJob`, `Recorder`, `RecordReport` `dropped`, `lost`, BLAKE3-írás) vázlat a LIVE-STUDIO-terv X. mellékletében; a kód az S5-ben készül; a DECKLINK-terv D5: egy közös `cfa4-ingest`. Az első S5 körben az `Mxf` konténer nem kötelező (István, 2026-11-21) | `docs/plans/CFA4-LIVE-STUDIO-001.md` X., `CFA4-DECKLINK-001-FINAL-1.0.md` D5 | A B terv „Existing CFA4 Recording”-ja jelenleg csak szerződés |
| DeckLink/ST 2110 | `cfa4-st2110` (L0) T0 kész; DeckLink-fejlesztés nem indult; a referenciagépben nincs DeckLink-kártya | `crates/st2110`, DECKLINK-terv §2, D8 | Hardveres TV-04/TV-01 elfogadás későbbi, kihagyott fizikai tesztként jegyzendő (`coordination.md` §2.14) |
| File Services | Terv jóváhagyva (ADR-0009): `stage_begin/commit/abort`, `fsync`, BLAKE3 (`digestSource: "writer"`), `files.verify`, `files.seal`; „helyben véglegesítés” (V9) a nagy felvételekhez; **karantén-állapot nincs** | `CFA4-FILE-SERVICES-001-1.0.md`, DECKLINK-READY V9 | TV-04 karanténja File Services katalógus-állapot kell legyen |
| Event Fabric | Terv jóváhagyva (2026-11-02), minden kérdés eldöntve; **nincs kód, nincs NATS/JetStream függőség** a `Cargo.toml`-okban; folyamaton belüli események vannak a motorban (`events.list`) | `CFA4-EVENT-FABRIC-001-1.0*.md`, keresés a `Cargo.toml`-okban | A B terv 6. fejezete csak az EF megvalósulása után teljesülhet; addig motoresemény |
| BacklotHub | 26 modul G2-terve; Python-kód a produkció- és struktúra-modulokra (`production`, `structure`, `db`, `migrations`); G2-25 Delivery Management (követés, nem csomagolás, feltöltés nincs); G2-13 review/approval; G2-04 workflow engine; **rundown/story modul nincs** | `python/cfa4_backlothub`, `docs/plans/backlothub/` | TV-03-hoz új BacklotHub-lépcső kell (Q4) |
| Erőforrás-kezelés | `cfa4-tasks`: ACS-1…4 kész (hardvermonitor, foglalás-kezelő, végrehajtás-tervező időbecsléssel tartománnyal, queue: osztály/felhasználói prioritás/életkor, éhezésvédelem, bérlet = nem indul újra elölről) | `crates/tasks/src/lib.rs` | TV „Resource Governance” (7.) megfelel; HRB a CFA4-ben **nincs**, az ACS az erőforrás-hatóság (EF-illesztési melléklet E1) |
| Időkezelés | `cfa4_time::Tick` (254 016 000 000/s), NDF/DF; `cfa4-tcsync` (LTC/MTC); MXF kezdő időkód | `VISION`, `CLAUDE.md`, `crates/tcsync*` | TV-01 „időkód-folytonosság” a Tick-modellre épül, f64 másodperc tiltott |

---

## 5. A TV-01…TV-05 CFA4-illesztési térképe

### 5.1 TV-01 – Edit-While-Ingest / Edit-While-Record (B: P0)

**Meglévő alap:** `media_watch.rs` (növekvő fájl újraolvasása), a médiapool/`MediaSource` húzó modellje (`video_frame(time)`), a proxy/előnézet/render gyorsítótár tartalom-hash alapú render preview-val (ROADMAP M4), MXF-csonkolás-tűrés, `cfa4-tcsync` időkód, a LIVE-STUDIO S5 felvétel + közös rögzítési szerződés.

**Hiány (valóban új):**
- **Elérhető időtartomány-modell:** a forrás „eddig ennyi kocka érvényes” állapota (nem csak méret+mtime); egy dinamikus időtartam, amely a szerkesztő idővonalán csak az elérhető tartományt engedi (seek a kiíratlan médiába = vezérelt hiba/üres kocka, nem összeomlás és nem hamis kép).
- **Író-olvasó protokoll:** a rögzítő és a szerkesztő közös jelzése a „biztonságosan olvasható hossz”-ról. Javaslat: a közös rögzítési szerződés (`Recorder`) kapjon egy *csak olvasható* `available_extent` / `state` nézetet (nem új rögzítő; a szerződés vázlat, az S5 előtt módosítható „nem tervváltozás” szabály szerint, a X. melléklet 2. bekezdése alapján).
- **Konténerválasztás:** growing-olvasásra alkalmas formátum kell (fragmentált MP4/MKV, nyitott MXF OP1a). Mivel az első S5-kör nem kötelezően MXF, a TV-01 első elfogadása MKV/fMP4 legyen; MXF growing a natív (DeckLink) háttérrel jön.
- **Cache-érvénytelenítés:** a `media_watch` ma új `MediaInfo`-t és médiapoolt cserél; a render/proxy/előnézet-gyorsítótár érvénytelenítési szabályát (mely kockák maradnak érvényesek növekedéskor) külön rögzíteni és tesztelni kell.
- **Állapotok a felületen:** *Active recording / Growing / Finalized / Recoverable / Quarantined* – a File Services katalógus állapotaival közös szótár.
- **Lezárás:** a rögzítés végén a `stage_commit` (vagy „helyben véglegesítés”, V9) után a médiaelem **azonos identitással** véglegessé válik (nem másolat, nem új elem az idővonalon).

**Tilos:** új lejátszó/idővonal/recorder; a `media_watch` kicserélése helyett kiterjesztés.
**Függés:** LIVE-STUDIO S5 vagy `cfa4-ingest` – ezek nélkül a TV-01 valódi forrással nem tesztelhető; szintetikus (CFA4 által írt, folyamatosan növő) fixtúrával viszont igen (az egységteszt-szint hardver nélkül is lehetséges).

### 5.2 TV-02 – Broadcast Technical QC & Delivery Compliance (B: P0)

**Döntés (István, 2026-11-27): az alábbi táblázat minden „új” / „hiány” sora kötelezően pótolandó a TV-F1-ben.** Ez érvényes a PSE-/villogásmérésre is Q6 szerint (nyilvános ajánláson alapuló előszűrés, nem tanúsítás), a felirat-QC-re, az időkód-folytonosságra, az interlaced/progressive ellenőrzésre, a fagyott kocka mérésére, az MXF/MKV mintaszintű elemzésre (ma `NOT_RUN`), az olvasó-oldali AS-11/DPP-validációra, az MXF/MCA-csatornacímkékre, az eseményenkénti severity/track/channel mezőkre és a folytatható (chunkolt) QC-re. Amíg egy kötelező hiány nincs pótolva és tesztelve, a TV-F1 nem zárható le, és a TV-02 nem jelölhető késznek.

**Besorolás a B terv ellenőrzési kategóriáira:**

| B kategória | CFA4 ma | Hiány |
|---|---|---|
| Felbontás, frame rate | `probe.video` (a tervhez képest) | – (profilból) |
| Progressive/interlaced | nem találtam katalógus-azonosítót | **új** (a kép `ColorInfo`/mezőrend modelljére építhető) |
| Szint/jogos tartomány | `video.clipBlack`, `video.clipWhite` (EBU R 103: −1 %…103 %) | szélesebb mérési profilok (R103 mellett a broadcaster-profil határai) |
| Fekete kocka | `video.black` | – (profil-küszöbök) |
| Fagyott kocka | **nincs** (a `integrity.frames` a megismétlődő azonos képet *számolja*, nem ítéli) | **új** |
| Villogás / PSE | **nincs** | **új, licenckockázat**: lásd 7. fejezet Q6 |
| Audio peak/true peak | `audio.truePeak`, `audio.clipping` | – |
| Program loudness, LRA | `audio.loudness`, `audio.loudnessRange` (BS.1770-4, R128, Tech 3342) | profil-célok (pl. −23 LUFS ±) |
| Csend, csatorna-kiosztás, mapping | `audio.silence`, `audio.layout` | MXF/MCA-címkék leképezése (ST 377-4) – nincs |
| A/V szinkron | `integrity.avOffset` | – |
| Időkód-folytonosság | **nincs** (a `probe.consistency` törött időbélyegeket néz, nem TC-sávot) | **új** |
| Metaadat | `probe.*`; MXF AS-11 modell (író oldal) | olvasó-oldali AS-11/DPP-validáció |
| Felirat időzítés/integritás | **nincs QC-azonosító**; `cfa4-captions` formátumok (SRT, WebVTT, TTML, CEA-608, MCC, SCC, STL) | **új** QC-szabályok a captions crate-re támaszkodva |
| Műsorhossz | `integrity.duration` (terv szerint) | profilból elvárt hossz |
| Fájl/konténer épség | `integrity.decode`, `integrity.streams`, `probe.open` | **mintaszintű elemzés csak MP4/MOV**; MXF/MKV `NOT_RUN` – ez a valódi akadály a TV-02 számára |
| Kodek-/profil-ellenőrzés | `probe.video/audio` | profilból |

**A hat QC-mód leképezése (nincs új motor, a mód = profil + indítási pont):**

| B mód | Megvalósítás |
|---|---|
| 1. Quick QC | meglévő `--no-decode` (csak amit a fájl magáról mond) |
| 2. Full QC | meglévő teljes futás |
| 3. Broadcast Profile QC | **új, adat:** `cfa4-qc-profile/1` TOML (pl. `broadcast-ebu-r128`, `master-archive`, ahogy a `MEDIA-QC` terv és a G2-25 is említi) |
| 4. Preflight QC | **új indítási pont:** az exportsor `export.queue.add … qc` előtt a **terv és a profil** egyezése (a `--expect` render plan már a bemenet); *időzítési* előellenőrzés a projekt szintjén (pl. műsorhossz, sávkiosztás) |
| 5. Post-render QC | meglévő (`export.queue.add` `qc: "<profile>"`) |
| 6. Delivery Package QC | → TV-05 |

**A kötelező eredménymezők** (B: rule id, severity, timecode, tartomány, sáv/csatorna, mért érték, várt érték, profil, magyarázat, reprodukálható diagnosztika) a `cfa4-qc-report/1` mezőivel nagyrészt lefedettek (stabil check id, érték + `pass`/`accept` határok, események kocka/Tick/időkóddal, `NOT_RUN` ok, mérési részlet, profilhivatkozás + SHA-256). **Pontosítandó:** eseményenkénti *severity* és strukturált *track/channel* mező (ma csak az emberi megállapításnak van súlyossága, a hang ellenőrzések sávonként részletezve vannak). A jelentésformátum változása verziólépés (`/2`), az azonosítók nem nevezhetők át.

**„QC nem módosít csendben”:** a `cfa4-qc` már így működik (olvas, csak saját jelentést ír, a projektet nem). Javítási lépés külön, felhasználói műveletként marad.

### 5.3 TV-04 – Ingest Resilience & Media Integrity (B: P1)

**Meglévő/tervezett alap:** `RecordReport { frames, dropped, preserved, lost }` a közös szerződésben; BLAKE3-írás közben + `files.verify`; `StagedFile` + `.INCOMPLETE` mintázat (`cinema-pkg`); `cfa4-sandbox` `IoHost` profil (DECKLINK-READY V7); `cfa4-tasks` jobok; auditlánc.

**Döntés (István, 2026-11-27): az alábbi hiányok mindegyike kötelezően pótolandó a TV-F3-ban (ingest-oldalon: `CFA4-TV-INGEST-RUNDOWN-001-RESZLETES-TERV` IN-1…IN-4).** A TV-04 nem jelölhető késznek, amíg bármelyik hiányzik és nincs tesztelve. A File Services-bővítés (karantén, megőrző `stage_abort`) tervmódosítás, ezért a FILE-SERVICES gazdájának jóváhagyása kell hozzá; addig az az egy pont BLOCKED, nem kihagyott.

**Hiány:**
- **Munkamenet-monitor** (forrás-kiesés, hiba, tárolási átfutás, cél-állapot): a rögzítő `RecordHandle` fölött; a DeckLink-oldali jelzések (frame loss, signal) a közös HAL-ból jönnek – nincs külön capture-motor.
- **Részleges felvétel megőrzése és helyreállítás:** a File Services `stage_abort` ma a félig írt fájlt *elveti*; TV-04 szerint **megőrzés kell**. Ez **File Services-módosítás** (új „recoverable” katalógusállapot): ez tervváltozás a FILE-SERVICES/ADR-0009-ben (coordination §2.10: tulajdonosi jóváhagyás kell).
- **Karantén:** új katalógus-állapot, amelyet a szerkesztő és a QC tiszteletben tart (a karanténos médiát az idővonalra tenni csak kifejezett felülbírálással lehet).
- **Auditált recovery:** minden művelet a közös auditlánc eseménye (`cfa4-audit`).

**Fontos eltérés:** a File Services terve szerint a felvételt írás közben kell elfogadni, nem utólag másolni; a „helyben véglegesítés” (V9) a TV-04 helyreállítás alapja is.

### 5.4 TV-03 – Newsroom Production Bridge (B: P2)

**Meglévő/tervezett alap (a BacklotHub G2-tervei):**
- G2-02 Production Management: *konfigurálható státuszlista* (`backlot.status_list`, `backlot.status`) és státuszváltás-parancs; ide képezhető le a TV „PLANNED → INGESTING → EDITING → REVIEW → APPROVED → DELIVERED” sora **konfigurációként**, nem új kódként.
- G2-13 Review/Approval (verzió-státusz, jegyzetek időponttal), G2-25 Delivery Management (átadás követése), G2-04 Workflow Engine, G2-12 Notification Center (EF-függő), ADR-0016 (konfliktuskezelés).
- G2-11A DCC Integration Host – **ellenőrizendő**, hogy a külső hírszerkesztőségi adapterek (MOS-szerű protokoll) ilyen külső-adapter mintát kapnak-e; ezt nem vizsgáltam részletesen.

**Hiány:** *story/rundown/segment* entitás és a hozzá kapcsolt tervezett/tényleges időtartam – **nincs BacklotHub-modul**, és a B terv szerint „új rundown-motor nem készül”. A kettő együtt azt jelenti: a story/segment legyen a **meglévő produkció-struktúra új típusa** (G2-03 Production Structure), nem új motor. Ennek a döntése a tulajdonosé (Q4).
**Adapter-alapú külső integráció** (import/export): új, opcionális BacklotHub-adapter; nincs kötelező felhő.

### 5.5 TV-05 – Broadcast Master & Delivery Package Validator (B: P1)

**Minta:** `cfa4-dcp-validate` (szabályok `DCP.PKL.003`-szerű azonosítóval, profil, `Unchecked` ≠ PASS, csak olvasó, útvonal-zár) és `cinema-pkg::delivery` (ellenőrzött átadás, manifest).
**Javaslat:** broadcast-csomag **profil** (TOML) + szabálykatalógus ugyanezzel a mintával; extensible profilok (B: „nincs beégetett egy-broadcasterű szabvány”) – a profil adat, nem kód. A csomag-ítélet a QC-jelentés kapcsolatát is ellenőrzi (jelentés ↔ master hash/azonosító).
**Határ a BacklotHub G2-25-tel:** a G2-25 azt írja, hogy a modul az átadás *követése, ellenőrzése és naplózása*, a profilt „a leírás generálja” és csomagot nem készít. Javasolt vonal: **TV-05 = műszaki csomagszabályok és ítélet (CFA4 motor, Rust, csak olvasó); G2-25 = az átadás üzleti követése és státusza (BacklotHub, Python)**; a G2-25 a TV-05 ítéletét használja, a csomagolás/átadás-másolás a `cinema-pkg` mintája szerint marad. A kettő határát a koordinátor és a tulajdonos együtt rögzítse (coordination §2.8).

### 5.6 Event Fabric – a B terv 6. fejezete

Az EF terve jóváhagyott, de **kód nincs**; a B terv 17 eseménye a következők szerint kezelendő:
1. Az eseményeket az EF **subject-katalógusában** kell felvenni (EF 7.1 névkonvenció), nem külön buszon; a `backlot` domain felvétele előzőleg ugyanígy ment (G2-12, „#58”).
2. Az EF **megvalósulásáig** a motor folyamaton belüli eseményeit (`events.list`) és a `cfa4-tasks` journalját használja a TV; az eseménytípus-nevek legyenek az EF subject-katalógussal kompatibilisek, hogy a későbbi átállás ne változtasson szerződést (EF E10 értelmezés: a folyamatok közti pont-pont protokoll nem busz).
3. Az „Events must be typed, traceable and recoverable” teljesülése: boríték (EF 5.1), idempotencia, replay – ez az EF dolga, a TV csak termelő/fogyasztó.

### 5.7 Erőforrás-kormányzás (B 7. fejezet)

A `cfa4-tasks` queue/foglalás/időbecslés az „aktív felvétel és szerkesztés elsőbbsége”, „ingest-éhezés megelőzése”, „várható idő” és „lemondás/folytatás” igényének fő alapja. **Hiány:** a QC lemondás **folytatása** (resume): a mintaszintű dekódolás ma egy menetben olvas; folytatáshoz ellenőrzőpontok kellenek (chunkolt QC). Ezt a TV-02 F1-ben külön feladatként kell rögzíteni; a „bérlet = soha nem indul elölről” szabály a queue szintjén megvan.

### 5.8 Adatbázis és állapotok (A 3., B 4.)

Mindkét terv „meglévő PostgreSQL”-ről beszél. A CFA4-ben a szerkesztő és a QC **fájlalapú és offline-first** (`.fcproj`, `<export>.cfa4qc.json`, `<project>.cfa4qc/index.json`); PostgreSQL csak a BacklotHub / File Services katalógus / TaskStore alatt él (ADR-0006, DATA-PG, TASKSTORE-PG). Javaslat: **a QC- és TV-állapot ne kerüljön adatbázisba a szerkesztőben**; a BacklotHub csak hivatkozik a jelentésre (azonosító + hash). Ez megfelel az A 2.3 „offline-first” elvnek és a DECKLINK-terv D9 döntésének („a szerkesztőben nincs adatbázis; a BacklotHub csak eseményt kap”).

---

## 6. Javasolt egyesített terv: fázisok és függőségek

A sorrend a függőségeket követi (a B terv TV-01 → TV-02 → TV-04 → TV-05 → TV-03 sorrendjétől eltér, mert a TV-02 hardver és rögzítő nélkül azonnal indítható, a TV-01/TV-04 a rögzítőtől függ).

| Fázis | Tartalom | Függés | Elfogadás (bizonyíték) | Hardver kell? |
|---|---|---|---|---|
| **TV-F0** Igazítás és szerződések | Donorjegyzék (nyilvános források, licenc), terv-jóváhagyás, a projekthatár-táblázat (7. fejezet Q-k), a rögzítési szerződés `available_extent` bővítésének jóváhagyása, EF-subject-javaslat, QC-jelentés `/2` mezőlista, `docs/coordination-log.md` bejegyzés | tulajdonosi döntések | írásos döntések, nincs kód | nem |
| **TV-F1** QC-bővítés (TV-02) | `broadcast-*` profil(ok); fagyott kép; interlaced/progressive; időkód-folytonosság; felirat-QC; PSE-előszűrés (ha Q6 jóváhagyja); MXF mintaszintű elemzés (az MXF demuxerre); eseményenkénti severity/track/channel; chunkolt/folytatható QC | `cfa4-qc`, `cfa4-mxf`, `cfa4-captions` | BT-szerű teszt-vektorok **saját, szintetikus** mintákkal (a MEDIA-QC terv szerint harmadik féltől nem csomagolunk); EBU Tech 3341/3342 mérés összevetése az ismert oracle-lel (ffmpeg ebur128 mint külső oracle); negatív esetek | nem |
| **TV-F2** Csomag-validátor (TV-05) | Broadcast-csomag profil + szabálykatalógus (dcp-validate-minta), master↔metaadat↔QC-jelentés↔felirat kapcsolatok, hiányzó/fölös fájl, névkonvenció, verzió- és profil-eltérés | TV-F1 QC-jelentés, G2-25 határ | csomag-fixtúrák (generált), PASS/WARN/FAIL a csomagra, „sikert nem állít sikertelen validáció esetén” teszt | nem |
| **TV-F3** Growing media + integritás (TV-01 + TV-04) | elérhető időtartam-modell, védett seek, cache-érvénytelenítés, rögzítés-lezárás, részleges megőrzés, karantén, auditált recovery, rögzítés-monitor | LIVE-STUDIO S5 / `cfa4-ingest`; File Services FS-1 + `recoverable`/`quarantined` állapot (tervmódosítás!) | szintetikus növő fájllal: növő/megszakított/helyreállított teszt, időkód- és kockapozíció-pontosság, egyidejű olvasás-írás sérülésmentes; **valódi kamera/DeckLink: későbbi, kihagyott fizikai teszt** (`deferred-physical-tests.md`) | részben (valódi rögzítő) |
| **TV-F4** Event Fabric-bekötés | a 17 eseménytípus a subject-katalógusba; termelés a QC/rögzítő/csomag műveletekből; felület-állapotok az eseményekből | EF-R1 megvalósulása | boríték, idempotencia, replay-teszt az EF kapuival | nem |
| **TV-F5** Newsroom híd (TV-03) | story/segment a produkció-struktúrában; státuszlista-konfiguráció; tervezett/tényleges hossz; story→master nyomonkövethetőség; adapter-felület (MOS-szerű, opcionális) | BacklotHub G2-02/03/13/25 megvalósítása, TV-F2/F4 | story-azonosító a projekthez, státusz-nyomon követés, nincs felhő | nem |

**Felületi lépések:** a Qt6-felület új részei (workspace-sablonok, QC- és csomag-nézetek, állapotjelzők) a Qt6 befejezése utáni sorba állnak (LIVE-terv D7a: motor/parancs/host a Qt6-tól függetlenül haladhat; **Qt6-fájl nem**). A QC-ablak már létezik, annak bővítése külön, kicsi PR-témaként jóváhagyandó.

**Közös rész, amit minden fázis betart:** `cfa4_time::Tick` az időhöz; `chrono` a naptárhoz; minden képesség **parancs** (`qc.*`, új `media.growing.*`, `ingest.*`, `delivery.*`), ügynökkel is vezérelhető; no `unwrap/panic/unsafe` (AGENTS §0); a sérült vagy félig írt média **ellenséges bemenet**; clean-room (AGENTS §2).

---

## 7. Kérdések és döntések (Q1–Q11 elfogadva a javaslat szerint, 2026-11-27)

| # | Kérdés | Javaslat |
|---|---|---|
| **Q1** | ELDÖNTVE (István, 2026-11-27) | A terv md-dokumentum, a címe a hivatkozás (későbbi összevetések is erre épülnek). Jóváhagyás nélkül nem végleges. A `coordination.md` §2.11 (repó + PR) ellentétét István utasítása felülírja; a szabály szövegének igazítása külön tulajdonosi lépés, ezt én nem végzem el |
| **Q2** | A TV külön indítható alkalmazás is legyen, vagy csak workspace? (A 0.1 szerint önálló GUI-kapu; a B szerint nincs külön alkalmazás) | Workspace-profil. Külön indító-bejegyzés (ADR-0014) csak később, külön döntéssel |
| **Q3** | QC-állapotok: marad a CFA4 négy állapot + NOT_RUN a PASS/WARNING/FAIL helyett? | Igen; a felület három fő színnel mutatja, de az INCOMPLETE/NOT_RUN látszik („kihagyott kötelező ellenőrzés sosem PASS”) |
| **Q4** | A TV-03 story/rundown a BacklotHub-ban hol éljen? (nincs modul; a B szerint új motor tilos) | A produkció-struktúra (G2-03) új típusa + státuszlista-konfiguráció; új G2-lépcső csak ha ez nem elég. A koordinátorral rögzítendő |
| **Q5** | File Services módosítás: új `recoverable` és `quarantined` állapot, és a `stage_abort` ne dobja el a részleges felvételt. Jóváhagyod a FILE-SERVICES-terv bővítését? | Igen, de külön, kis tervmódosításként (§2.10: addig a TV-F3 ezen része megáll) |
| **Q6** | Villogás/PSE: szabadalmi és licenckockázat. A „PSE workflow integration” csak előszűrés legyen, vagy tanúsított (pl. Harding) ellenőrzésre adapter? | Előszűrés nyilvános ajánlás szerint (ITU-R BT.1702-szerű kockavillogás-/vörös-villogás mérés), tisztán tájékoztató jelleggel, **nem** tanúsítás; tanúsított külső eszközre csak opcionális, külön engedélyezett adapter, licencvizsgálat után. A szabadalmi és licenckérdést a TV-F0-ban ellenőrizni kell, ezt itt nem vizsgáltam |
| **Q7** | A közös rögzítési szerződés bővítése `available_extent` nézettel (rögzítő → szerkesztő). Az X. melléklet szerint „ha a szerződés jelentése marad, a módosítás nem tervváltozás”. Elfogadod ezt a besorolást? | Igen; a LIVE-STUDIO és DECKLINK projekt koordinátorának jelezve (§2.8) |
| **Q8** | Első growing-formátum: MKV/fMP4 (S5 első kör), MXF később (natív háttér). Elfogadod? | Igen; az MXF OP1a growing a DeckLink/natív rögzítővel, a TV-F3 második lépésében |
| **Q9** | A QC mintaszintű elemzése csak MP4/MOV. Az MXF-bővítés (TV-F1) a `cfa4-qc` saját bővítése vagy külön projekt? | A `cfa4-qc` bővítése (MEDIA-QC projekt tulajdona); a koordinátor egyeztet |
| **Q10** | Override a QC FAIL fölött (A 15.3): ki jogosult, hol naplózódik? | Naplózott művelet az auditláncban (`cfa4-audit`), indokkal; jogosultság a BacklotHub szerepköréből, ha az elérhető; egygépes módban a felhasználó neve + kötelező indok |
| **Q11** | Donor-szabály: nyilvános forrásra korlátozom-e a Cinegy/Avid „donorokat” (marketing, kézikönyv, szabvány), kód és bináris vizsgálat nélkül? | Igen (AGENTS §2 clean-room; az A 18. szerint zárt technológia nem donor-kód) |

---

## 8. Egyesített elfogadási kapuk

A B terv 9. fejezete és az A terv 23.–24. pontja közös listája; mindegyik tétel eredménye **PASS / FAIL / BLOCKED / NOT TESTED** (csak ténylegesen lefutott, dokumentált teszt lehet PASS):

1. Ubuntu 26.04 amd64 (a VISION 3. pontja szerinti változatok közül legalább az elsődleges: Kubuntu, Ubuntu Studio); Wayland és X11.
2. Qt6 UI-ellenőrzés (parent integration; standalone csak ha Q2 szerint van külön indító).
3. Valódi médiával való teszt, szintetikus + (ahol van) valós fixtúrák; harmadik fél tesztanyaga nem kerül a repóba.
4. Growing-file, megszakított rögzítés, helyreállítás, időkód-tesztek (szintetikus; valódi hardver: kihagyott fizikai teszt jegyzéke).
5. QC-tesztvektorok (hangosság/csúcs, fekete/fagyott/villogás, jogos tartomány), felirat- és MXF-metaadat-validálás.
6. Csomag-fixtúrák (hiányzó, fölös, névhiba, verzió- és profileltérés).
7. Erőforrás-versengés (QC vs. ingest/szerkesztés), CPU-only, GPU-tartalék ahol van.
8. Regresszió a normál CFA4-szerkesztésre és a meglévő `qc.*` parancsokra/jelentés `/1` olvasására.
9. CFA4 kapuk: `cargo xtask ci`, tesztek, `cargo xtask layers`/`assets`; kockázatos PR esetén a CodeRabbit-szabály (coordination §2.9).

---

## 9. Mit nem javaslok

- Új szerkesztő, idővonal, lejátszó, rögzítő, médiakezelő, kodek-motor, MI-rendszer, eseménybusz, vezérlőfelület-motor, hírszerkesztőségi motor, adatbázis (a B 10. pontja szerint is).
- Az A terv 22 pontos funkciólistájának újratervezése; ezek a CFA4 meglévő képességei vagy más elfogadott tervei.
- Hardvergaranciát ígérő kamera-számot (A 6.3: csak benchmark-profil).
- PSE-tanúsítás állítását (Q6).

---

## 10. Következő lépés jóváhagyás után

1. A tulajdonos válaszol Q1–Q11-re (a javasolt válasz elég: „javaslat szerint”).
2. A jóváhagyott terv a Q1 szerinti helyre kerül; `coordination-log.md` bejegyzés a koordinátorral (átfedések: LIVE-STUDIO, DECKLINK, EVENT-FABRIC, MEDIA-QC, BACKLOTHUB G2-25, FILE-SERVICES).
3. Csak ezután indulhat a TV-F0, majd a TV-F1; implementáció a jóváhagyás előtt nincs.

*Ez a dokumentum elemzés és javaslat. Repót nem módosítottam, PR-t nem nyitottam, kódot és függőséget nem telepítettem.*
