# CFA4-TV-INGEST-RUNDOWN-001 – a `cfa4-ingest` és a rundown/story modul részletes terve

**Dokumentum címe (hivatkozási név):** `CFA4-TV-INGEST-RUNDOWN-001-RESZLETES-TERV`
**Állapot:** JÓVÁHAGYVA (István, 2026-11-27, kifejezetten a részletes tervre); implementáció még nem indult; az IN-1 kódolása az IN-0 (birtoklás) rögzítése után kezdhető (md-dokumentum, nem PR)
**Dátum:** 2026-11-27 · **Kérte:** István (ubuntuokos)
**Szülő-dokumentum:** `CFA4-TV-EDITING-STUDIO-001-OSSZEVETES-ES-JAVASLAT` (a továbbiakban: összevetés). Ez a terv az összevetés TV-F3 (rögzítő rész) és TV-F5 (story/rundown) fázisát bontja ki, István 2026-11-27-i döntései szerint.

## 0. István döntései (2026-11-27), amelyekre ez a terv épül

1. Az összevetés javaslatai (Q1–Q11) **elfogadva** a javaslat szerint.
2. A **`cfa4-ingest` létrehozandó.**
3. A **DeckLink/Broadcast külön szálon indul**, hamarosan; **nem ebből a tervből indul**. Ez a terv DeckLink-kódot, -SDK-t, -eszközkezelést, SDI/ST 2110 capture-t nem tartalmaz.
4. A **rundown/story modul létrehozandó** (BacklotHub).

Ezek a döntések az összevetés 7. fejezetét lezárják; a tervmódosítás (coordination §2.10) jóváhagyása ezzel megvan a **dokumentum szintjén**. A kód indulásához ez a részletes terv külön jóváhagyása kell, mert új crate-et, új BacklotHub-lépcsőt és File Services-bővítést tartalmaz.

## 1. Határok: mi tartozik ide, és mi nem

| Terület | Ez a terv | Más szál / projekt |
|---|---|---|
| Rögzítési szerződés (`RecordJob`, `Recorder`, `RecordReport`) | **megvalósítja** a `cfa4-ingest`-ben, a LIVE-STUDIO X. melléklet vázlata szerint | a LIVE-STUDIO S5 (libobs-háttér) a szerződés egyik háttere; az ő szála |
| DeckLink-háttér, `cfa4-io-host`, HAL, SDI/RP188, ST 2110 | **nem** | DeckLink/Broadcast szál (DECKLINK-001, DECKLINK-READY-001, LIVE ST 2110) |
| Growing media olvasás a szerkesztőben | az elérhető időtartam-modell és a védett seek **terve** és motoroldala | a szerkesztő meglévő `media_watch`-ának kiterjesztése |
| File Services (`recoverable`, `quarantined`, `stage_abort` megőrzés) | **tervmódosítás-javaslat** (4.4) | FILE-SERVICES-001 / ADR-0009 gazdája dönt és valósít |
| Event Fabric | eseménynevek a katalógusba; nincs saját busz | EF projekt |
| Rundown/story | **BacklotHub új lépcső** (5. fejezet) | BacklotHub projekt |
| QC, csomag-validátor | nem itt | összevetés TV-F1, TV-F2 |

**Projekthatár (coordination §2.8):** a `cfa4-ingest` a DECKLINK-001 D5 döntése („egy közös rögzítő”) és a LIVE-STUDIO R2 szerződés közös terméke. Mielőtt kód készül, a koordinátor és István rögzítse, **melyik szál birtokolja a crate-et**. Javaslat: a `cfa4-ingest` **magja** (szerződés, állapotgép, monitor, helyreállítás) ennek a szálnak a tulajdona; a DeckLink szál **háttérként csatlakozik** (`Recorder` implementáció), a libobs-háttér ugyanígy. Így a DeckLink szál nem várakozik ránk, mert a szerződés a LIVE-terv mellékletében már most rögzített.

## 2. `cfa4-ingest` – cél és szerkezet

**Cél:** egyetlen, háttér-független rögzítő mag, amely a szerkesztőnek, a QC-nek és a File Servicesnek ugyanazt az állapotot és eseményt adja, bármelyik háttér (libobs, DeckLink, később GStreamer/hálózati forrás) ír.

### 2.1 Rétegezés és szabályok

- Javasolt réteg: **L3** (a LIVE-terv X. melléklete is L3-at ír; `cargo xtask layers` dönt). Nem függhet egui/winit/cpal-tól; nincs `unsafe`; no `unwrap/panic` (AGENTS §0). Függőségek: `cfa4-time` (Tick), `cfa4-frame`, `cfa4-io-core` (L1, ha a közös rétegből kell), File Services kliens-felület, `cfa4-audit` (eseményírás). A háttérkód **nem** kerül ide: trait mögött, külön folyamatban (`cfa4-sandbox` `IoHost` profil, DECKLINK-READY V7).
- Idő: `cfa4_time::Tick`, soha f64 másodperc. Naptár: `chrono`.
- Minden képesség **parancs** (engine): `ingest.start`, `ingest.stop`, `ingest.status`, `ingest.recover`, `ingest.quarantine`, `ingest.release`, `ingest.verify`. Ügynökkel, CLI-vel, MCP-vel is hívható.

### 2.2 Modulok

| Modul | Feladat |
|---|---|
| `contract` | `RecordJob`, `Recorder`, `RecordHandle`, `RecordReport` a LIVE X. melléklet szerint, plusz a **csak olvasható** `ExtentView { available: Tick-tartomány, frames, state }` (összevetés Q7) |
| `session` | rögzítési munkamenet állapotgép: `Idle → Starting → Recording → Stopping → Finalized`; hibaágak: `Interrupted → Recoverable → (Recovered \| Quarantined)`; minden átmenet naplózott és eseményt ad |
| `extent` | az „eddig biztonságosan olvasható” hossz nyilvántartása; a rögzítő frissíti, a szerkesztő olvassa; monoton nő, csak a kiírt és `fsync`-elt határig |
| `monitor` | forráskiesés, hibaszámláló, elejtett kockák (`dropped`), időbélyeg-szakadás (ahol a háttér jelzi), tárolási átfutás, cél-állapot; `cfa4-tasks` erőforrás-monitorral együtt |
| `recover` | félbeszakadt felvétel vizsgálata és mentése: érvényes kockák határa, konténer-zárás (fMP4/MKV: utolsó ép fragment/cluster; MXF: lásd 2.4), eredeti fájl **soha nem íródik felül**, a javított változat új fájl |
| `integrity` | írás közbeni BLAKE3 (`digestSource: "writer"`) átadása a File Servicesnek; `ingest.verify` újraszámol |
| `events` | az összevetés 5.6 szerinti eseménytípusok (4.2) |
| `testsrc` | **szintetikus háttér** (generált kép+hang folyamatos írása, hibainjektálással): ez teszi a magot hardver nélkül tesztelhetővé |

### 2.3 Írás- és olvasás-protokoll (TV-01 magja)

1. A rögzítő a File Services által adott `StagedFile`-ba ír (V9). Az `ExtentView.available` csak a **tartósan kiírt** határig nő (fragment/cluster zárása + `fsync` után).
2. A szerkesztő idővonala a forráson `available`-t kap; `video_frame(t)` `t >= available` esetén **vezérelt „még nincs” eredményt** ad (nem hamis kép, nem összeomlás, nem blokkoló várakozás).
3. A `media_watch` méret+mtime alapú frissítése **megmarad tartaléknak**; az `ExtentView` pontosabb jelzés, ha van. Nincs új lejátszó vagy idővonal.
4. Lezárás után (`stop` → `stage_commit` vagy helyben véglegesítés) a médiaelem **azonos azonosítóval** véglegessé válik; a cache-érvénytelenítés szabályai külön tesztelve (mely kockák maradnak érvényesek növekedéskor).
5. Időkód: a felvétel `start_timecode` + Tick; folytonosság-szakadás eseményt és `lost`/megjegyzés bejegyzést ad, nem csendes korrekciót.

### 2.4 Konténerek (összevetés Q8)

Első kör: **MKV és fragmentált MP4** (növekedéskor olvasható, megszakítás után mentés egyszerű). **MXF OP1a growing**: **nem** része ennek a tervnek, mert a natív háttérhez (DeckLink) kötött; a `cfa4-mxf` csonkolás-tűrése (`file.rs`) megvan, de a nyitott partíciós írás és olvasás külön, a DeckLink szál után vagy azzal együtt tervezendő.

### 2.5 Mit **nem** csinál

Nem kódol (a kódolás a háttér/`cfa4-export` dolga), nem kapcsol programkimenetet, nem keres/szűr médiát, nem tárol adatbázisban (a szerkesztőben nincs DB; a BacklotHub csak eseményt és hivatkozást kap).

## 3. Fázisok (`cfa4-ingest`)

| Fázis | Tartalom | Elfogadás (bizonyíték) | Hardver |
|---|---|---|---|
| **IN-0** | Projekthatár és birtoklás rögzítése (koordinátor + István); a szerződés és az `ExtentView` bővítésének jelzése a LIVE-STUDIO és DECKLINK szálnak; EF eseménynevek javaslata | írásos döntés, `coordination-log.md` sor | nem |
| **IN-1** | `cfa4-ingest` váz: `contract`, `session` állapotgép, `events`, `testsrc`; `ingest.*` parancsok csak a szintetikus háttérrel; layers/clippy kapuk | állapotgép-tesztek (minden átmenet, érvénytelen átmenet elutasítva), `cargo xtask ci` zöld | nem |
| **IN-2** | `extent` + a szerkesztő bekötése: védett seek, növekvő idővonal, cache-érvénytelenítés; szintetikus növő MKV/fMP4 | seek a kiíratlanba vezérelt eredményt ad; időkód- és kockapozíció-pontosság; egyidejű olvasás-írás sérülésmentes (bájtazonos a lezárt fájllal) | nem |
| **IN-3** | `monitor` + `recover` + `integrity`: megszakítás-injektálás, részleges felvétel megőrzése, helyreállítás új fájlba, BLAKE3-átadás, `ingest.verify` | megszakított felvétel minden ép kockája megvan; eredeti fájl bájtazonos érintetlen; hibás/csonka bemenet nem omlaszt (fuzz a konténer-záró logikára) | nem |
| **IN-4** | File Services összekötés: `recoverable`/`quarantined` állapot, `stage_abort` megőrzés (**csak a 4.4 tervmódosítás jóváhagyása után**) | karanténos média nem kerül idővonalra felülbírálás nélkül; recovery-műveletek az auditláncban | nem |
| **IN-5** | libobs-háttér (S5) és DeckLink-háttér csatlakozása a szerződéshez | **nem ennek a szálnak a feladata**; a háttér-szálak elfogadási tesztje | igen (DeckLink: kihagyott fizikai teszt, `deferred-physical-tests.md`) |

Minden fázis külön PR-ban/ágon fut a `coordination.md` szerint (a **kód** PR; a tervek nem). Kockázatos PR (CodeRabbit, §2.9): a `crates/ingest` nem kodek/konténer, de a File Services- és sandbox-profil módosítás igen lehet; fájllista szerint dől el.

## 4. Kapcsolódó módosítások

### 4.1 LIVE-STUDIO X. melléklet (R2)
Az `ExtentView` (csak olvasható) kiegészítés a szerződéshez. Az X. melléklet szerint ha a jelentés marad, nem tervváltozás; jelezni kell a LIVE-STUDIO szálnak.

### 4.2 Event Fabric eseménynevek
Az összevetés 17 eseménye közül a rögzítő termeli: *Recording started/stopped/interrupted, Ingest source lost/recovered, Growing media updated, Media finalized, Media integrity check completed, Media quarantined*. Névjavaslat az EF 7.1 konvenció szerint (a végleges nevet az EF katalógus gazdája hagyja jóvá). Az EF megvalósulásáig motoresemény.

### 4.3 Sandbox
Az `ioHost` profil és `recording_dir` a DECKLINK-READY V7 része (nem ez a szál); a `cfa4-ingest` mag **a szerkesztő folyamatában vagy felügyelt workerben** fut, a háttér külön folyamat.

### 4.4 File Services tervmódosítás-javaslat (jóváhagyandó)
- Új katalógusállapotok: `recoverable`, `quarantined`.
- `stage_abort`: félbeszakadt felvételnél **megőriz** (átnevezi `*.partial`-ra a staging alatt, katalógusrekorddal), nem töröl.
- `release` (karanténból): csak naplózott, indokolt művelet.
A FILE-SERVICES-001 / ADR-0009 gazdája dönt; addig az IN-4 áll.

## 5. Rundown/story modul (BacklotHub új lépcső)

### 5.1 Besorolás
A BacklotHub-nak ma nincs story/rundown modulja (26 lépcső; G2-02 Production Management, G2-03 Production Structure, G2-13 Review/Approval, G2-25 Delivery). A döntés szerint **létrejön**. Javaslat: **új, 27. lépcső „Rundown & Story”**, a BacklotHub-szabályok szerint (G1 funkcionális követelmény → G2 architektúra → G4 megvalósítás; Python, PostgreSQL, UUIDv7, optimista zárolás ADR-0016, audit egy tranzakcióban, események outbox-szal). A **G1 és G2 dokumentumot a BacklotHub projekt készíti**; ez a terv csak a TV-oldali követelményt rögzíti, hogy ne kerüljön oda párhuzamos tervezés.

### 5.2 TV-oldali követelmények (G1 bemenet)
- **Entitások:** *Story* (hír/anyag), *Rundown* (adás menetrendje), *Segment/Rundown-elem* (a story helye a rundownban), *Script*-hivatkozás, kapcsolat a *produkcióval* (G2-03 szerkezeti elem új típusa vagy hivatkozás), *médiaelem*-hivatkozás (File Services azonosító), *vágóprojekt/szekvencia*-hivatkozás (csak UUID, #4 szabály: a `cfa4-project` szekvencia más fogalom), *QC-jelentés*-hivatkozás (azonosító + SHA-256), *csomag/átadás*-hivatkozás (G2-25).
- **Időtartam:** tervezett és tényleges, a rundown összidő-számítása (Tick, nem f64).
- **Státuszok:** konfigurálható státuszlista (G2-02 minta); alapérték: `PLANNED, INGESTING, EDITING, REVIEW, APPROVED, DELIVERED`. Review/jóváhagyás a G2-13 mechanizmusán át, nem új.
- **Verzió és változás-hatás:** story-verzió, értesítés a rundown változásáról (G2-12 értesítési központ, EF-függő).
- **Nyomonkövethetőség:** story → médiaelem → projekt → master → QC-jelentés → csomag → átadás.
- **Külső hírszerkesztőségi adapter:** opcionális, adapteres import/export (MOS-szerű protokoll **nem vizsgált**; a G2-11A DCC integration host mintája használható-e, a G1/G2 dönti el). Nincs kötelező felhő, nincs automatikus külső függőség.
- **Nem:** nincs új rundown-/eseménymotor, nincs playout automatika, nincs külön adatbázis.

### 5.3 Fázisok (BacklotHub)
| Fázis | Tartalom |
|---|---|
| **RS-G1** | Funkcionális követelmények (a 5.2 alapján), nyitott kérdések, jóváhagyás |
| **RS-G2** | Architektúra: adatmodell (SQL), parancsok (`backlot.rundown.*`, `backlot.story.*`), hibakódok, események, licenc |
| **RS-G3** | Függőség- és licencjegyzék (új függőség nincs a cél) |
| **RS-G4** | Megvalósítás: séma+migráció, szolgáltatás, parancsok, audit, tesztek |
| **RS-G5** | TV-bekötés: story↔médiaelem↔QC-jelentés↔csomag hivatkozások (a TV-F1/F2 után) |

A felület (Qt6) a Qt6 befejezése után (LIVE D7a-elv: motor/szolgáltatás előbb, Qt6-fájl később).

## 6. Sorrend az összevetés fázisaihoz képest

| Összevetés fázis | Állapot ezzel a tervvel |
|---|---|
| TV-F0 Igazítás | IN-0 és az 1. fejezet projekthatára; a Q1–Q11 elfogadva |
| TV-F1 QC-bővítés | változatlan, **azonnal indítható**, független ettől a tervtől |
| TV-F2 Csomag-validátor | változatlan |
| TV-F3 Growing + integritás | IN-1…IN-4 (DeckLink nélkül); IN-5 a háttér-szálaké |
| TV-F4 Event Fabric | az EF megvalósulása után |
| TV-F5 Newsroom híd | RS-G1…G5 |

## 7. Nyitott kérdések (kevés, javaslattal)

| # | Kérdés | Javaslat |
|---|---|---|
| **N1** | Melyik szál birtokolja a `cfa4-ingest` crate-et? | Ez a szál a magot; a DeckLink és a libobs háttérként csatlakozik (1. fejezet) |
| **N2** | `cfa4-ingest` rétege: L3 (X. melléklet) vagy L1/L2 (ha a mag a File Servicest és a monitort nem érinti)? | L3 az X. melléklet szerint; a `xtask layers` dönt az IN-1-ben |
| **N3** | A rundown/story a 27. BacklotHub-lépcső legyen, vagy a G2-03 kiterjesztése? | 27. lépcső, de a szerkezeti elemmel (G2-03) hivatkozásban kapcsolva; a BacklotHub G1 dönt |
| **N4** | File Services módosítás (4.4) jóváhagyása | jóváhagyom javaslatként; a gazdája dönt |
| **N5** | Indulhat-e az IN-0 azonnal (csak dokumentáció és egyeztetés), és az IN-1 a terv jóváhagyása után? | Igen |

*Ez a dokumentum terv. Repót nem módosítottam, PR-t nem nyitottam, kódot nem írtam.*
