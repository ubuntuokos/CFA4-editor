# BacklotHub 5. lépcső – Task Management: G1 forrásvizsgálat

**Dátum:** 2026-11-06 · **Terv:** CFA4-BACKLOTHUB-001 1.1, 4.3 · **Állapot:** G1-jelentés; a csatolmányok a
#43-tól függnek · implementáció nincs

## 1. Mit kell tudnia (4.3)

- feladat létrehozása;
- felelősök és közreműködők;
- státuszok;
- prioritások;
- határidők;
- függőségek;
- alfeladatok;
- ismétlődő munkafolyamatok;
- feladat-előzmények;
- megjegyzések és csatolmányok.

Ráépül:
- a Structure-re (a feladat egy produkciós entitáshoz tartozik);
- a Workflow Engine magjára (a státusz a feladat folyamatának állapota);
- az Auditra (az előzmények forrása).

## 2. CFA4

Commit: `cinemafundarchitecture4` `7e7b31c9`.

| Forrás | Eredmény |
|---|---|
| Feladatkezelési terv vagy kód | **Nincs** |
| **File Services** (a csatolmányokhoz) | **Nincs terve és nincs implementációja** (keresés a `docs/`-ban: file services, fájlszolgáltatás; nincs találat) |
| Motor `jobs.list` / `jobs.cancel` | Gépi háttérfeladat (export, proxy), nem produkciós feladat. Névütközés: a BacklotHubban „Task”, a motorban „Job” |

## 3. CFA3/FA3

Feladatkezelési terv nincs: CFA3 `a021ef36`, FA3 `a9c724da`. Az FA3 „task” fogalmai ügynöki feladatokra
vonatkoznak.

## 4. Külső donorok

| Donor | Pontos forrás | Licenc | Mit ad | Értékelés |
|---|---|---|---|---|
| **Stalker** | `eoyilmaz/stalker` @ `7de585b8`, `models/task.py` | LGPL-3.0 | Feladat-DAG (szülő / alfeladat), függőségek típussal (`OnEnd` / `OnStart`) és csúszással (gap), ütemezési modell (effort / duration / length), erőforrások, TaskJuggler-alapú ütemező | **Szerkezeti referencia, adaptálható.** A függőségtípusok és az alfeladat-DAG átvehető minta. Az ütemezés a Resource Planning (15.) lépcsőhöz tartozik |
| **Kitsu / Zou** | `cgwire/zou` @ `6204a805`, `models/task.py`, `comment.py` | AGPL-3.0 | Feladatmezők (prioritás, nehézség, becslés, készültség, retake-szám, határidő, tényleges kezdés és befejezés), megjegyzés objektumhoz kötve, státuszváltás a megjegyzéssel együtt | Csak referencia. A „megjegyzés + státuszváltás egy lépésben” minta jól illik a review-hoz is |
| **python-dateutil** (`rrule`) | `dateutil/dateutil` @ `a78cbd81` | Apache-2.0 / BSD | RFC 5545 ismétlődési szabályok | **Jelölt függőség** az ismétlődő feladatokhoz. Széles körben használt, Ubuntu-csomagként is elérhető (`python3-dateutil`; a 26.04-es elérhetőség a G3-on ellenőrizendő) |
| ShotGrid, ftrack | Nyilvános dokumentáció | – | Feladatfüggőség, pipeline step | Funkcionális referencia |

## 5. Javasolt modell (G2-re előkészítve)

- **`Task`**:
  - UUIDv7, produkció, entitás (Structure), típus (pl. animáció, kompozitálás), cím, leírás;
  - prioritás, becslés, határidő, tényleges kezdés és befejezés;
  - folyamatpéldány (Workflow Engine);
  - szülő feladat (alfeladat).
- **`TaskAssignment`**: szereplő + szerep (felelős / közreműködő / ellenőrző). M1-ben a szereplő az
  OS-felhasználó vagy egy név szerint felvett stábtag. A Crew (18. lépcső) később kapcsolja össze a kettőt.
- **`TaskDependency`**: előd → utód, típus (befejezés → kezdés, kezdés → kezdés), csúszás. Körfüggőség
  tiltva, ellenőrzése a beíráskor.
- **`RecurrenceRule`**: RFC 5545 RRULE; a következő példány létrehozása lekérdezéskor vagy indításkor
  történik (M1-ben nincs háttérszolgáltatás). Eseményvezérelt indítás a 12. lépcsőtől.
- **`Comment`**: objektumhoz kötött megjegyzés, opcionális státuszváltással egy tranzakcióban.
- **Előzmények**: nem külön tábla, hanem az auditnapló objektumszűrt nézete (CFA4-AUDIT-001). Így nincs két
  igazságforrás.
- **Csatolmányok**: lásd a 6. pontot.

## 6. Döntést igénylő kérdés

**#43 – Csatolmányok File Services nélkül.** A terv szerint a fájlokat a CFA4 File Services kezeli (4.20, 11.).
Ilyen szolgáltatásnak nincs terve. A szabály szerint nem létező szolgáltatásra nem lehet építeni.

**Javaslat:**
- Az 5. lépcső csatolmányok nélkül indul. A megjegyzés tartalmazhat hivatkozást, de fájl nem töltődik fel.
- **A File Services tervét most kell elkezdeni** (`CFA4-FILE-SERVICES-001`), mert a 8. lépcső (Asset
  Management) eleve előfeltételként igényli, ahogy a 14. (Document) és a 26. (Archive) is.
- A csatolmány a File Services elkészültével kapcsol be. Ideiglenes tárolás a PostgreSQL-ben nem lesz, mert
  az később migrációs terhet és kettős tárolást hozna.

## 7. G1-eredmény

**Feltételes PASS.** A feladat, a függőség, az ismétlődés és a megjegyzés forrásai rendben vannak. A
csatolmány a #43-tól függ.

**Fontos következmény a lépcsősorra:** a File Services terve és megvalósítása a 8. lépcső előtti kötelező
előfeltétel. Ez eddig is így szerepelt a lépcsősorban, de most derült ki, hogy a terve sincs meg.
