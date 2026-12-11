# BacklotHub – SQL- és offline döntések, konfliktuskezelés (elemzés)

**Dátum:** 2026-11-02 · **Kérte:** István · **Állapot:** csak elemzés, implementáció és PR nincs

Vizsgált források (a `main` aktuális állapota, 2026-11-02):
`ubuntuokos/CinemaFundArchitecture4` (VISION.md, AGENTS.md, docs/coordination.md, CLAUDE.md, docs/*),
`ubuntuokos/CFA3-CinenemFoundArchitecture3`, `ubuntuokos/Final-Architecture-v3.0` (FA3),
`ubuntuokos/CFA4-sdk`, `ubuntuokos/CFA4-AI_modules`. A `CFA4-private` repó üres.
A BacklotHub terv maga egyik repóban sincs benne, csak a projektchatben.

---

## 1. Összefoglaló

- **A CFA4-ben nincs PostgreSQL-döntés.** Az egyetlen rögzített adatbázis-döntés a **K17: helyi SQLite
  (`rusqlite`)**, másodlagos nyilvántartásként; az igazság a projektfájl (`.fcproj`) marad, az adatbázis
  abból újraépíthető.
- **A CFA4-ben nincs többfelhasználós, szinkronizációs, replikációs vagy konfliktuskezelési terv.**
  Ami van: atomikus mentés, helyreállítási napló, folyamatonkénti OS-zár, és tervezett (még nem kész)
  **revízióhoz kötött commit** (E1) és **ág + összefésülés** (E2) az MI-ügynököknek.
- A BacklotHub tervének „elsődleges adatbázis: PostgreSQL” pontja **új döntés**, amely a CFA4 eddigi
  irányától (helyi, fájlalapú, egyfelhasználós) eltér. VISION.md szerint ezt a tulajdonosnak kell jóváhagynia,
  nem csendben feloldani.
- **Ajánlás:** „B” irány – egy hiteles PostgreSQL-szerver a hálózaton, minden kliensen helyi SQLite
  másolat és kimenő műveletnapló; a konfliktuskezelés **revízióalapú optimista zárolás** (az E1 elve
  kiterjesztve), mezőszintű automatikus összefésüléssel, ahol biztonságos, és kötelező emberi döntéssel
  a jóváhagyás/publikálás/státusz típusú rekordoknál. Részletek az 5. pontban.

---

## 2. Mi van már eldöntve a CFA4-ben

| # | Döntés | Forrás |
|---|---|---|
| D1 | **Helyi SQLite (`rusqlite`)** a felhasználói adatkönyvtárban, projektnyilvántartás: sorozatok, epizódok, feliratsablonok, presetek, proxyk, modellek. „A projekt igazsága a `.fcproj` marad; az adatbázis a projektfájlokból újraépíthető.” | `docs/kdenlive-parity.md` K17 (táblázat ~228. sor, részletek ~262. sor) |
| D2 | A K17 státusza: **„kell”** (tulajdonosi döntés), P2, 30–50 óra, előfeltétel az ADR F8 3. lépése. **Még nincs megvalósítva:** a `Cargo.lock`-ban nincs `rusqlite`/`sqlx`/`postgres` crate. | `docs/kdenlive-parity.md` ~405. sor; `Cargo.lock` |
| D3 | SQLite-séma mintaként: a Gausian Native Editor (Apache-2.0) sémája. | `VISION.md` 4. pont; `docs/open-editors-parity.md` |
| D4 | **Az MI és az adat alapvetően helyi**, a felhasználó adatai nem hagyják el a gépet. | `VISION.md` 2.3 |
| D5 | **Atomikus mentés** minden projekt-, autosave-, recovery- és beállításfájlra (temp → fsync → rename → dir fsync). | `docs/project-files.md` „Saving is atomic” |
| D6 | **Helyreállítási napló** és **folyamatonkénti OS-fájlzár** (`<session>/lock`); összeomlás után helyreállítási ajánlat. | `docs/project-files.md` „Crash recovery” |
| D7 | Hálózati megosztás csak fájlszinten: tárolt médiaútvonal akkor nyílik meg, ha a gépen vagy **ugyanazon a hálózati megosztáson** van, ahol a dokumentum. Közös szerkesztésre nincs zár vagy egyeztetés. | `docs/project-files.md` „Stored paths”; `crates/engine/src/doc_path.rs` |
| D8 | A dokumentumnak van **`revision` számlálója** (`revision`, `saved_revision`), és az undo másolás-írásos pillanatképekkel (`Arc<Project>`) működik. | `crates/engine/src/lib.rs`; `docs/architecture.md` „Undo” |
| D9 | **E1 (tervezett, P1):** atomikus, `baseRevision`-höz kötött szerkesztési terv; elavult revíziónál `staleRevision` hiba, semmi nem változik. | `docs/open-editors-parity.md` E1 |
| D10 | **E2 (tervezett, P2):** ügynökönkénti ág, `branch.create/merge/cherryPick/discard`, elavult alapból nem ír felül. | `docs/open-editors-parity.md` E2 |
| D11 | **K14 hálózati render** (tervezett): helyi hálózat, párosítás, titkosított kapcsolat, ujjlenyomattal ellenőrzött média. Ez az egyetlen CFA4-terv, amely gépek közti kapcsolatot ír le. | `docs/kdenlive-parity.md` K14 |
| D12 | **K18:** „Hálózat nélkül minden más működik.” – az offline működés általános elv. | `docs/kdenlive-parity.md` K18 |
| D13 | **A CFA4 nem függhet a CFA3 SDK-tól, adatbázisától, Temporal-, HRB- vagy más platformelemétől**; a CFA3 „forrásrevízió, nyugta, idempotens ismétlés” elve mérnöki referencia. | `docs/plans/SUBTITLE-STUDIO-PLAN-001-FINAL-1.2.md` ~197–199. sor |

**Nincs a CFA4-ben** (keresés: postgres, sqlite, crdt, sync, replication, conflict, offline-first,
multi-user, többfelhasználós): PostgreSQL, szerver–kliens adatbázis, replikáció, szinkronizáció,
konfliktuskezelés, többfelhasználós jogosultság. Az Identity, Event Fabric, File Services,
Universal Search szolgáltatásoknak sincs terve a CFA4 `main`-ben (ez a BacklotHub 5.4 pontját érinti,
lásd a tegnapi 2. pontot: ezeket előbb meg kell tervezni és létrehozni).

---

## 3. CFA3 / FA3 előzmények

| Megállapítás | Forrás |
|---|---|
| Az FA3 egyes szerződéseiben a **PostgreSQL a hiteles rekordtár**, a helyi UI-állapot nem hiteles („POSTGRESQL_CANONICAL_RECORDS_LOCAL_UI_STATE_NON_CANONICAL”). | `Final-Architecture-v3.0/canonical/contracts/FA3-LOCAL-GENERATIVE-MEDIA-LIFECYCLE-CONTRACTS-001.json` |
| A Presenton-integráció PostgreSQL-t követel, **SQLite-tartalékot tilt**. | `Final-Architecture-v3.0/canonical/enforcement-policy.json` |
| Ugyanakkor az FA3 Unified Action Fabric döntése a **„PostgreSQL requirement”-et elutasítja** (nem lehet kötelező függőség). | `Final-Architecture-v3.0/canonical/decisions/FA3-DEC-UNIFIED-ACTION-FABRIC-2026-09-21.json` |
| Ütközés kezelésének mintája: **„ATOMIC_BASE_HASH_CONFLICT_FAIL_CLOSED”** – a módosítás az alap hash-éhez kötött, eltérésnél elutasul; ágens csak „staging”-be ír, emberi jóváhagyás és nyugta kell. | `Final-Architecture-v3.0/canonical/decisions/FA3-DEC-OBSIDIAN-KNOWLEDGE-WORKSPACE-2026-09-07.json` |
| A CFA3 SQLite-ot használ fejlesztői nyilvántartásokhoz (donor-index, jóváhagyás-visszaolvasás, „no status is overwritten” teszt). Termékadatbázis-terv nincs. | `CFA3-CinenemFoundArchitecture3/scripts/donor_l1.py`, `tests/test_donor_owner_approval_19_26.py` |
| Általános CFA3-elv: ütközés, bizonytalan állapot → **STOP, fail-closed**, nincs csendes választás. | CFA3 governance dokumentumok |

Következtetés: a CFA3/FA3 **nem ad átvehető offline-szinkron vagy replikációs tervet**. Az átvehető elvek:
revízió/hash-alapú fail-closed commit, staging + emberi jóváhagyás, nyugta és idempotens ismétlés.
A D13 miatt ezek csak elvként, CFA4-dokumentumba átírva használhatók.

---

## 4. Ellentmondások és hiányok a BacklotHub tervhez képest

1. **PostgreSQL vs. CFA4-irány.** A BacklotHub 5.3 PostgreSQL-t ír elő; a CFA4-ben csak helyi SQLite
   (K17) van, és az „adat helyben marad” elv (VISION 2.3). Ez nem kizáró, de **tulajdonosi döntést és ADR-t
   igényel** (VISION.md fejléce szerint az ellentmondást jelezni kell).
2. **Offline-first + PostgreSQL feloldatlan.** Egy központi PG önmagában nem offline-first. Kell egy
   helyi tároló és szinkronmodell; a terv ezt nem nevezi meg (csak „külön tesztelni kell”, 5.3, 12.4).
3. **Konfliktuskezelés hiányzik** teljesen: nincs leírva, mi történik, ha két felhasználó (vagy egy
   offline kliens) ugyanazt a feladatot, státuszt, jóváhagyást módosítja.
4. **CPU-only, egygépes mód:** PostgreSQL-szerver futtatása minden laptopon nehéz telepítési teher
   (csomagolás .deb/AppImage/Flatpak, VISION 3.). Ez a lépcsőzetes bevezetésnél az F1-et is érinti.
5. **Audit és verziózott rekordok** (4.25, 9.) jól illeszkednek egy eseménynapló-alapú megoldáshoz,
   de a terv nem köti össze őket a szinkronnal.
6. **Azonosítók:** a „stabil egyedi azonosító” offline létrehozásnál csak kliensoldalon generált
   azonosítóval (UUIDv7/ULID) működik; ez nincs kimondva.
7. **Közös szolgáltatások** (Identity, Event Fabric, File Services) a CFA4-ben nem léteznek; a
   jogosultság-ellenőrzés offline kliensen külön kérdés (lásd 6. pont).

---

## 5. Konfliktuskezelési irányok

### A) Egyetlen hiteles PostgreSQL, offline csak olvasás + sorba állított írás
- Online: minden írás közvetlenül a szerverre, `row_version` alapú optimista zárolással.
- Offline: helyi gyorsítótár (SQLite) csak olvasásra; az írások egy kimenő sorba kerülnek, és
  visszakapcsoláskor egyenként, a látott `row_version`-höz kötve futnak le. Eltérésnél elutasítás,
  a felhasználó újra dönt.
- **Előny:** egyszerű, auditálható, a PostgreSQL tranzakciós garanciái teljesen érvényesek.
- **Hátrány:** offline sok elutasítás, gyenge offline élmény; egygépes módban is kell PG-szerver.

### B) Hiteles PostgreSQL + helyi SQLite replika + műveletnapló (ajánlott)
- **Topológia:** egygépes módban **csak SQLite** (a K17-tel egy tárolóban vagy mellette); hálózati módban
  egy PostgreSQL-szerver a hiteles forrás, minden kliens helyi SQLite-replikával.
- **Írás:** minden változás egy **műveletként** (parancs) kerül a helyi naplóba: `op_id` (UUIDv7),
  `entity_id`, `base_version`, mezőszintű diff, szerző, idő. Ez egyben az Audit Trail (4.25) forrása.
- **Szinkron:** kliens → szerver: a napló feltöltése idempotensen (`op_id` alapján, CFA3 nyugta-elv);
  szerver → kliens: változásfolyam szervertől kapott monoton sorszámmal (`server_seq`).
- **Konfliktus-szabályok rekordtípus szerint:**
  - *Automatikus mezőszintű összefésülés:* ha két művelet ugyanazon rekord **különböző mezőit** érinti
    (pl. leírás és határidő), mindkettő érvényes.
  - *Ugyanaz a mező, „puha” adat* (megjegyzés-szöveg, címkék, leírás): utolsó szerver-sorrend nyer,
    a vesztes érték megmarad az előzményben, a felhasználó értesítést kap. Halmazjellegű adatnál
    (címkék, hozzárendelt személyek) halmaz-összefésülés.
  - *„Kemény” adat* (státuszváltás, jóváhagyás, publikálás, költség, foglalás): **fail-closed** – ha a
    `base_version` elavult, a művelet **„Ütközik”** állapotba kerül, semmi nem íródik felül, a
    felhasználó egy összehasonlító nézetben dönt (E1/E2 elv, FA3 „base hash conflict fail closed”).
  - *Jóváhagyás és publikálás* (4.5, 4.8): csak online, szerveroldali tranzakcióban; offline
    „kérelemként” rögzíthető, de érvénybe csak a szerver ellenőrzése után lép.
  - *Törlés:* csak logikai törlés (tombstone); törlés és módosítás ütközése mindig kézi döntés.
  - *Erőforrás-foglalás* (eszköz, helyszín, személy): szerveroldali egyediségi szabály, offline csak
    „ideiglenes foglalás”.
- **Előny:** valódi offline-first, egygépes módban nincs szerver, a jóváhagyások szigorúan
  ellenőrzöttek, a műveletnapló adja az auditot és a visszakövethetőséget.
- **Hátrány:** két adatbázis-dialektus (SQLite és PostgreSQL) – a sémát és a migrációkat mindkettőre
  tesztelni kell; saját szinkronréteg kell.

### C) CRDT-alapú teljes elosztás (pl. Automerge/Yjs-szerű adatszerkezetek)
- Minden kliens egyenrangú, a konfliktusok matematikailag automatikusan összefésülődnek.
- **Előny:** a legjobb offline és együttszerkesztési élmény (pl. közös megjegyzések, forgatókönyv-bontás).
- **Hátrány:** a jóváhagyás, státuszgép, költség és foglalás nem „összefésülhető” adat – ezeknél
  a CRDT rossz eredményt adhat csendben; nehéz a referenciális integritás és a jogosultság-ellenőrzés;
  a PostgreSQL csak tároló lenne. Licenc és donorvizsgálat kell (G3).
- Javaslat: **nem fő irány**, legfeljebb később, szűk területen (közös szövegszerkesztés a Script
  Breakdownban vagy a review-megjegyzésekben).

### Ajánlás

A **B** irány, a következő indoklással:
1. Megtartja a BacklotHub PostgreSQL-követelményét hálózati módra, és összhangban van a CFA4 K17
   (helyi SQLite) döntésével egygépes módra.
2. A konfliktusmodell a CFA4 meglévő E1/E2 tervének (revízióhoz kötött, fail-closed commit) és az
   FA3 „base hash” elvének kiterjesztése, nem új, idegen koncepció.
3. A „minden produkciós változás visszakövethető” (2.11) és az Audit Trail (4.25) a műveletnaplóból
   közvetlenül teljesül.
4. Lépcsőzetes bevezetéssel kompatibilis: az első lépcsőkön (Production Management, Structure)
   elég az egygépes SQLite + műveletnapló; a szerver és a szinkron külön lépcső lehet, mielőtt
   többfelhasználós modul (Review, Resource Planning) jön.

---

## 6. Tulajdonosi döntést igénylő kérdések

1. **Jóváhagyod-e a PostgreSQL-t a CFA4-ben** (a VISION.md-ben ma nem szerepel), és csak hálózati
   módra, vagy egygépes módra is?
2. **Egygépes módban elég-e SQLite** (B irány), vagy PostgreSQL mindenhol kötelező (A irány)?
3. **Mely műveletek mehetnek offline?** Javaslat: minden szerkesztés igen; jóváhagyás, publikálás,
   átadás (Delivery) csak online.
4. **A BacklotHub-adatbázis és a K17 nyilvántartás** közös tároló legyen-e, vagy külön?
5. **Jogosultság offline:** a kliens a legutóbb szinkronizált jogosultságokkal dolgozzon, és a szerver
   visszakapcsoláskor újraellenőrizzen (javaslat), vagy offline csak olvasás?

**Javasolt következő lépés (ha kéred):** egy `CFA4-BACKLOTHUB-ADR-DATA-SYNC-001` ADR-tervezet a
választott irányról, a műveletnapló sémájával és a rekordtípusonkénti konfliktustáblázattal, a
`main`-be szánt PR-ként (a beolvasztás a gazda dolga).
