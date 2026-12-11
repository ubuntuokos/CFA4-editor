# BacklotHub 1. lépcső – Audit Trail: G1 forrásvizsgálat

**Dátum:** 2026-11-06 · **Terv:** CFA4-BACKLOTHUB-001 1.1, 4.25 (Audit Trail), 3. pont (forrásvizsgálati sorrend),
13. pont (G1 kapu) · **Állapot:** G1-jelentés, a tulajdonos döntésére vár (#40, #41) · implementáció nincs

A G1 kapu feltétele: az adott funkció CFA4-, CFA3- és donorforrásai dokumentáltan ellenőrzöttek.
A vizsgálat a terv 3.6 döntési sorrendjét követi: CFA4-terv → CFA4-implementáció → CFA3-terv →
külső donor → saját implementáció.

## 1. Mit kell tudnia az Audit Trailnek

A terv 4.25 pontja és az elfogadott NFR-ek alapján:

| Követelmény | Forrás |
|---|---|
| Módosítások, státuszváltások, jóváhagyások, publikálások, jogosultsági változások, felhasználói műveletek, rendszeresemények naplózása | Terv 4.25 |
| Auditadat normál felhasználói művelettel nem törölhető | Terv 4.25 |
| Minden produkciós változás visszakövethető | Terv 2/11, 16/12 |
| Csak hozzáfűzhető, hash-lánccal védett napló; a manipuláció kimutatható | NFR SEC-04 |
| ≥ 50 millió esemény szerverenként, törlés nélkül, lekérdezhetően | NFR SC-03 |
| A mentés része, visszaállítás után is láncban ellenőrizhető | NFR BCK-07 |
| GDPR-törlés/anonimizálás úgy, hogy a lánc ép marad | NFR SEC-06 |
| PostgreSQL minden módban | ADR 0006 |
| Angol hibakód, magyar/angol felület; napló angolul | Döntés #16 |
| Never crash, adatvesztés nincs | `AGENTS.md` §0 |

## 2. CFA4-tervek (3.1)

| Forrás | Mit tartalmaz | Megfelel? |
|---|---|---|
| `docs/plans/CFA4-EVENT-FABRIC-001-1.0.md` 12.4, 16.3 | Az Event Fabric saját műveleteinek auditkövetelménye; auditkapcsolat kiesésekor fail-closed. Az auditot egy „Security Governance / Evidence Registry” felülethez köti, ami a CFA4-ben **nem létezik** (illesztési melléklet, Q1 döntés: Evidence → CFA4 napló) | **Nem.** Fogyasztóként igényli az auditot, de nem tervezi meg |
| `docs/adr/ADR-0006-backlothub-postgresql.md` | Az adattároló PostgreSQL, WAL-alapú helyreállítás | Részben: a tárolót adja, az auditmodellt nem |
| CFA4-AI_modules `ADR-0006` 8. sor | „Evidence (egyszerűsítve)” = a CFA4 meglévő naplója | Nem: csak diagnosztikai napló |
| CFA4 `docs/` egésze (keresés: audit trail, audit log, hash chain, append-only) | Nincs találat | – |

**Megállapítás:** a terv 5.4 pontjában „Logging és Audit” közös CFA4-szolgáltatásként szerepel, de **a CFA4-ben
ilyen szolgáltatásnak nincs terve.**

## 3. CFA4-implementációk (3.2)

Commit: `cinemafundarchitecture4` `7e7b31c9`.

| Komponens | Hol | Mi ez | Használható auditként? |
|---|---|---|---|
| Parancsnapló (`Session::journal`) | `crates/engine/src/lib.rs` (`journal: Vec<(String, Value)>`), `CommandSpec::journal` | Egy munkamenet végrehajtott parancsai (id + paraméter), visszajátszáshoz és naplóexporthoz | **Nem:** memóriában él, munkamenetenként, szereplő és lánc nélkül. **Minta igen:** „minden egy parancs”, és a parancsokat már jelölik, hogy naplózandók-e (`journal: true/false`) |
| Eseménynapló (`EventLog`) | `crates/engine/src/panels.rs` | A felület Events panelje, legfeljebb 1000 bejegyzés | Nem: diagnosztikai, gyűrűpuffer |
| Helyreállítási napló | `crates/engine/src/autosave.rs` (`JournalMeta`) | Mentetlen változások összeomlás utáni visszaállításához | Nem: törlődik normál bezáráskor |
| Ügynöki vezérlés | `docs/control-protocol.md`, MCP | Minden művelet parancs-id-val fut | Minta: az auditesemény a parancs-id-hoz köthető |

**Megállapítás:** a CFA4-ben nincs tartós, szereplőhöz kötött, törlés ellen védett auditnapló. A meglévő elemek
mintát adnak (parancsalapú műveletek, naplózandó parancsok jelölése), de nem emelhetők át változtatás nélkül.

## 4. CFA3/FA3-tervek (3.3)

| Forrás | Commit | Tartalom | Értékelés |
|---|---|---|---|
| FA3 `docs/FA3-JOURNAL-ARCHIVE-001.md` (Unified Journal és Journal Archive) | `Final-Architecture-v3.0` `a9c724da` | Csak hozzáfűzhető JSONL-napló; törlés helyett `TOMBSTONE` esemény; archívum SHA-256 kivonattal; visszaállítás csak érvényes kivonattal, `original_event_id` + `restored_from` eredetjelöléssel; a fizikai törlés nem normál felhasználói művelet; Qt-felület (áttekintés, szűrés, export) | **Jól átvehető tervként, CFA4-hez igazítva.** Megtartható: csak hozzáfűzés, tombstone, archív kivonat, ellenőrzött visszaállítás, eredetjelölés, a törlés tilalma. Módosítandó: JSONL helyett PostgreSQL-tábla; egész archívum kivonata helyett eseményenkénti hash-lánc (SEC-04); 5000 eseményes / 30 napos rotáció helyett a felhasználó által beállított megőrzés (#18) és ≥ 50 M esemény (SC-03). Elhagyandó: FA3 „current-host” evidence-folyamat, Canonical Registry-, HRB- és MCP-hivatkozások (CFA3-elem, a CFA4 nem függhet tőlük) |
| FA3 `src/fa3_os_runtime.py` (`append_journal_event`, `stable_digest`) | `a9c724da` | Kanonikus JSON + SHA-256 kivonat, `APPEND_ONLY` ellenőrzés | Minta a kanonikus szerializációhoz és kivonathoz. Kódátvétel nem kell (néhány sor); Apache-2.0, saját projekt |
| CFA3 (`CFA3-CinenemFoundArchitecture3` `a021ef36`) | – | Auditnapló-terv nincs; csak governance-szabályzatok és donorregiszterek említik | Nem releváns |

## 5. Külső donorok (3.4)

| Donor | Pontos forrás | Licenc | Mire jó | Átvételi mód |
|---|---|---|---|---|
| **pgaudit** | `github.com/pgaudit/pgaudit` @ `2a732200` | PostgreSQL License (GPL-3-kompatibilis) | Adatbázisszintű naplózás (ki, milyen SQL-t futtatott). Kiegészítő védelem a megkerülő (közvetlen SQL) módosítások ellen | **Opcionális kiegészítés**, a G2-n dönthető el. Nem helyettesíti az üzleti auditot: a szerver naplójába ír, a produkcióhoz nem köthető, és nem hash-láncolt |
| **Kitsu / Zou** | `github.com/cgwire/zou` @ `6204a805`, `zou/app/models/event.py` (`ApiEvent`: név, felhasználó, projekt, JSONB-adat) | AGPL-3.0 | Produkciókövető auditeseményének mezőkészlete | **Csak referencia** (István döntése 2026-11-02: AGPL donor irányelvként használható, kód nem vehető át) |
| ShotGrid `EventLogEntry`, ftrack eseménynapló | – (zárt szolgáltatás, nyilvános API-dokumentáció) | – | Eseménytípus-készlet (entitás, attribútum, régi/új érték, szereplő, idő) | Csak funkcionális referencia. Szolgáltatásfüggőség nem lehet (terv 6.1–6.2) |
| Hash-lánc minta (pl. Certificate Transparency, RFC 6962) | Nyílt szabvány | – | A manipuláció kimutatása láncolt kivonattal | Saját implementáció a szabvány elvei alapján. Egyszerű lineáris lánc elég, Merkle-fa nem kell |

## 6. Hiánylista (15.4) és javasolt besorolás

| Képesség | Állapot (15.4) | Javaslat |
|---|---|---|
| Közös CFA4 auditszolgáltatás | **Own Implementation Required** (CFA4-terv nincs; FA3-terv igazítva) | **Előbb CFA4-közös terv: `CFA4-AUDIT-001`** (#40) |
| Eseménymodell (ki, mit, min, mikor, régi/új érték, parancs-id, korreláció) | CFA3 Plan – Adaptation Required | FA3 Journal + ShotGrid/Kitsu mezőkészlet referenciaként |
| Csak hozzáfűzés + hash-lánc | CFA3 Plan – Adaptation Required | PostgreSQL-tábla, `UPDATE/DELETE` tiltva (jogosultság + trigger), eseményenkénti `prev_hash` → `hash` |
| Szereplő (actor) M1-ben | **Blocked – Verification Required** | CFA4 Identity nincs (#41) |
| Tombstone / GDPR-anonimizálás | CFA3 Plan – Adaptation Required | A személyes adat külön, törölhető táblában; a láncban csak kivonat vagy álnév |
| Archiválás, ellenőrzött visszaállítás | CFA3 Plan – Adaptation Required | FA3 archívum-minta; a felhasználói megőrzési döntés (#18) szerint |
| Felület (lista, szűrés, export) | CFA3 Plan – Adaptation Required | Qt6/PySide6, CFA4 Blue |
| Adatbázisszintű kiegészítő napló | Donor Candidate (pgaudit) | G2-döntés |

## 7. Ütközések és döntést igénylő kérdések

1. **Közös szolgáltatás vagy BacklotHub-modul (#40).** A terv 5.4 és 11. pontja szerint az audit a CFA4 közös
   „Logging és Audit” szolgáltatásához kapcsolódik, nem a BacklotHub dolga. Ilyen szolgáltatás nincs, és terve
   sincs. Az Event Fabric (12.4) is auditot vár, és a többi CFA4-alkalmazásnak is kellhet.
   **Javaslat:** előbb egy rövid CFA4-közös terv (`CFA4-AUDIT-001`): eseménymodell, hash-lánc, tárolás,
   megőrzés, lekérdezés. Az első megvalósítás PostgreSQL-ben, közös Python/Rust könyvtárként. A BacklotHub
   Audit Trail lépcsője ennek első fogyasztója és felülete lesz. Így az Event Fabric és a többi alkalmazás
   ugyanazt használja, nem készül két auditnapló.
2. **Ki a szereplő egygépes módban (#41).** CFA4 Identity szolgáltatás nincs (sem terv, sem kód). Az auditnak
   viszont kell a „ki”. **Javaslat:** M1-ben a szereplő a helyi operációs rendszer felhasználója (uid +
   login név), és ezt kifejezetten így jelöljük az eseményben (`actor_kind: os_user`). Az Identity
   szolgáltatás az M2 előfeltétele marad; akkor az esemény a hitelesített identitást kapja. Ez nem stub: az OS
   felhasználó valós, ellenőrzött identitás egy gépen.
3. **A Production Management (2. lépcső) is Identityt vár** („produkciós jogosultságok”). Ez a #41 döntésétől
   függ, és a 2. lépcső G1-jén kerül elő újra.

## 8. G1-eredmény

| Feltétel | Állapot |
|---|---|
| CFA4-tervek ellenőrizve | PASS: nincs auditterv; az Event Fabric fogyasztóként igényli |
| CFA4-implementációk ellenőrizve | PASS: nincs tartós audit; a parancsnapló minta |
| CFA3/FA3-tervek ellenőrizve | PASS: FA3 Unified Journal igazítva átvehető |
| Külső donorok ellenőrizve, pontos commit | PASS: pgaudit (opcionális), Kitsu (csak referencia), ShotGrid/ftrack (funkcionális referencia) |
| **G1 kapu** | **Feltételes PASS.** Továbblépés a G2-re a #40 és #41 döntése után |

Következő lépés a döntések után: ha a #40 „közös terv”, akkor a `CFA4-AUDIT-001` tervvázlata a G2
(architektúra-kapu) anyagaként.
