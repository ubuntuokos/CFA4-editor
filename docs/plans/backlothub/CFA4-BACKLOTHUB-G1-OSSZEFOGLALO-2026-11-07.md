# BacklotHub – G1-forrásvizsgálatok összefoglalója

**Dátum:** 2026-11-07 · **Terv:** CFA4-BACKLOTHUB-001 · **Állapot:** mind a 27 lépcső (1–26 és 11a) G1-je kész.
A 16. lépcső jóváhagyva (István, 2026-11-07). **A G1-jelentésekben rögzített funkcionális követelményeket
(lépcsőnként az 1. pont és a javasolt modell) István jóváhagyta, 2026-11-10.** Implementáció nincs.

## 1. Eredmény lépcsőnként

| Lépcső | G1 | Függ |
|---|---|---|
| [1. Audit Trail](CFA4-BACKLOTHUB-G1-01-AUDIT-TRAIL-2026-11-06.md) | Feltételes PASS | #40, #41 ([CFA4-AUDIT-001 vázlat](https://github.com/ubuntuokos/CFA4-AI_modules/blob/main/docs/plans/CFA4-AUDIT-001-1.0.md)) |
| [2. Production Management](CFA4-BACKLOTHUB-G1-02-PRODUCTION-MANAGEMENT-2026-11-06.md) | Feltételes PASS | #42 |
| [3. Production Structure](CFA4-BACKLOTHUB-G1-03-PRODUCTION-STRUCTURE-2026-11-06.md) | PASS | – |
| [4. Workflow Engine (mag)](CFA4-BACKLOTHUB-G1-04-WORKFLOW-ENGINE-MAG-2026-11-06.md) | PASS | – |
| [5. Task Management](CFA4-BACKLOTHUB-G1-05-TASK-MANAGEMENT-2026-11-06.md) | Feltételes PASS | #43 |
| [6. Production Dashboard](CFA4-BACKLOTHUB-G1-06-PRODUCTION-DASHBOARD-2026-11-06.md) | PASS | – |
| [7. Search](CFA4-BACKLOTHUB-G1-07-SEARCH-2026-11-06.md) | Feltételes PASS | #44 |
| [8. Asset Management](CFA4-BACKLOTHUB-G1-08-ASSET-MANAGEMENT-2026-11-06.md) | Feltételes PASS | #43, #45 ([File Services vázlat](../CFA4-FILE-SERVICES-001-1.0.md)), V1 mérés a G2 előtt |
| [9. Workfiles](CFA4-BACKLOTHUB-G1-09-WORKFILES-2026-11-06.md) | Feltételes PASS | #46 |
| [10. Publisher](CFA4-BACKLOTHUB-G1-10-PUBLISHER-2026-11-06.md) | PASS | – |
| [11. Loader](CFA4-BACKLOTHUB-G1-11-LOADER-2026-11-06.md) | PASS | – |
| [11a. DCC Integration Host](CFA4-BACKLOTHUB-G1-11A-DCC-INTEGRATION-HOST-2026-11-06.md) | Feltételes PASS | #46 (Application Launcher) |
| [12. Notification Center](CFA4-BACKLOTHUB-G1-12-NOTIFICATION-CENTER-2026-11-06.md) | PASS | Event Fabric EF-R1, #36–#39 |
| [13. Review és Approval](CFA4-BACKLOTHUB-G1-13-REVIEW-APPROVAL-2026-11-06.md) | PASS | Media Services MS-2 (G5: MS-3, V2) |
| [14. Document Management](CFA4-BACKLOTHUB-G1-14-DOCUMENT-MANAGEMENT-2026-11-06.md) | Feltételes PASS | #47 |
| [15. Resource Planning](CFA4-BACKLOTHUB-G1-15-RESOURCE-PLANNING-2026-11-06.md) | PASS | – |
| [16. TimeTracker](CFA4-BACKLOTHUB-G1-16-TIMETRACKER-2026-11-07.md) | PASS, **jóváhagyva** | – |
| [17. Production Calendar](CFA4-BACKLOTHUB-G1-17-PRODUCTION-CALENDAR-2026-11-07.md) | PASS | – |
| [18. Crew Management](CFA4-BACKLOTHUB-G1-18-CREW-MANAGEMENT-2026-11-07.md) | PASS | – |
| [19. Cast Management](CFA4-BACKLOTHUB-G1-19-CAST-MANAGEMENT-2026-11-07.md) | PASS | – |
| [20. Location Management](CFA4-BACKLOTHUB-G1-20-LOCATION-MANAGEMENT-2026-11-07.md) | PASS | File Services (fotók) |
| [21. Equipment Management](CFA4-BACKLOTHUB-G1-21-EQUIPMENT-MANAGEMENT-2026-11-07.md) | PASS | – |
| [22. Script Breakdown](CFA4-BACKLOTHUB-G1-22-SCRIPT-BREAKDOWN-2026-11-07.md) | PASS | – |
| [23. Shooting Schedule](CFA4-BACKLOTHUB-G1-23-SHOOTING-SCHEDULE-2026-11-07.md) | PASS | – |
| [24. Budget Tracking](CFA4-BACKLOTHUB-G1-24-BUDGET-TRACKING-2026-11-07.md) | PASS | – |
| [25. Delivery Management](CFA4-BACKLOTHUB-G1-25-DELIVERY-MANAGEMENT-2026-11-07.md) | Feltételes PASS | `cfa4-qc` megvalósítása (másik projekt) |
| [26. Archive](CFA4-BACKLOTHUB-G2-26-ARCHIVE-2026-11-21.md) | Jóváhagyva (2026-11-21) | `bagit-python` csak tesztorákulum-jelölt (saját BagIt-író/ellenőrző) · új File Services kiterjesztések: `extra_hashes`, `restore` (FS-3), később `files.relocate` · aktív fájl felszabadítása és újraimportálás = 26-2 |
| [26. Archive](CFA4-BACKLOTHUB-G1-26-ARCHIVE-2026-11-07.md) | PASS | File Services FS-3 |

## 2. Hiányzó CFA4 közös szolgáltatások (a lépcsősor előfeltételei)

| Szolgáltatás | Állapot | Kell ehhez |
|---|---|---|
| Audit (CFA4-AUDIT-001) | Tervvázlat kész, jóváhagyásra vár (#40, #41) | 1. lépcső, és minden későbbi |
| Identity/Permissions | Nincs terve; M1-ben OS-felhasználó (#41, #42) | M2 |
| File Services (CFA4-FILE-SERVICES-001) | Tervvázlat kész, jóváhagyásra vár (#43, #45) | 5. (csatolmány), 8., 14., 20., 26. |
| Universal Search | Nincs terve; a BacklotHub saját PostgreSQL-keresése (#44) | – |
| Application Launcher | [Terv](../CFA4-APP-LAUNCHER-001-1.0.md) jóváhagyva (2026-11-14, #55, #56); AL-0 a `main`-ben (#1275, ADR 0014, 2026-11-15) | 9. (megnyitás), 11a. |
| Media Services | ADR 0007 beolvasztva; megvalósítás MS-1…MS-3 | 8., 10., 13. |
| Event Fabric | Terv jóváhagyva, melléklet beolvasztva (#669); EF-R1 megvalósítás | 12. |
| Media QC (`cfa4-qc`) | Terv jóváhagyva (2026-10-27), megvalósítás egy másik projektben | 25. |

## 3. Nyitott döntések

A #36–#47 mind „Megbeszélés alatt”: a javaslat szerint haladtam, de megerősítés kell. Részletek a
[közös listában](CFA4-BACKLOTHUB-NYITOTT-KERDESEK.md).

## 4. Következő logikus lépés

1. **A #40, #41 (Audit) és a #42 megerősítése**: ezek nélkül az 1. és a 2. lépcső G2-je nem indulhat.
2. Ezután a **CFA4-AUDIT-001** terv és ADR PR-ként a `main`-be (AU-0, G2), majd az 1. lépcső G2.
3. Párhuzamosan a **#43, #45** megerősítésével a File Services terve is PR-be kerülhet, mert a 8. lépcső
   előtt kész kell legyen.
4. A V1 proxymérés az Asset lépcső G2-je előtt (István döntése, 2026-11-06).

## 5. G2 állapota

| Lépcső | G2 | Döntések |
|---|---|---|
| [1. Audit Trail](CFA4-BACKLOTHUB-G2-01-AUDIT-TRAIL-2026-11-10.md) | **Jóváhagyva** (2026-11-11) | #48–#51 |
| [2. Production Management](CFA4-BACKLOTHUB-G2-02-PRODUCTION-MANAGEMENT-2026-11-11.md) | **Jóváhagyva** (2026-11-11); a BacklotHub-szolgáltatás váza is | #48, #49, #51, #52 |
| [3. Production Structure](CFA4-BACKLOTHUB-G2-03-PRODUCTION-STRUCTURE-2026-11-11.md) | **Jóváhagyva** (2026-11-11) | – (`ltree`) |
| [4. Workflow Engine (mag)](CFA4-BACKLOTHUB-G2-04-WORKFLOW-ENGINE-MAG-2026-11-11.md) | **Jóváhagyva** (2026-11-11) | – (saját futtató, könyvtár nélkül) |
| [5. Task Management](CFA4-BACKLOTHUB-G2-05-TASK-MANAGEMENT-2026-11-11.md) | **Jóváhagyva** (2026-11-11) | #53 |
| [6. Production Dashboard](CFA4-BACKLOTHUB-G2-06-PRODUCTION-DASHBOARD-2026-11-11.md) | **Jóváhagyva** (2026-11-11) | #54 |
| [7. Search](CFA4-BACKLOTHUB-G2-07-SEARCH-2026-11-11.md) | **Jóváhagyva** (2026-11-11) | – |
| [8. Asset Management](CFA4-BACKLOTHUB-G2-08-ASSET-MANAGEMENT-2026-11-11.md) | **Jóváhagyva** (2026-11-11), a proxyformátum a V1 mérésig nyitva | – |
| [9. Workfiles](CFA4-BACKLOTHUB-G2-09-WORKFILES-2026-11-11.md) | **Jóváhagyva** (2026-11-11) | – |
| [10. Publisher](CFA4-BACKLOTHUB-G2-10-PUBLISHER-2026-11-13.md) | **Jóváhagyva** (2026-11-14) | – (G2-08 pontosítás: `representation_file`) |
| [11. Loader](CFA4-BACKLOTHUB-G2-11-LOADER-2026-11-13.md) | **Jóváhagyva** (2026-11-14) | – |
| [11a. DCC Integration Host](CFA4-BACKLOTHUB-G2-11A-DCC-INTEGRATION-HOST-2026-11-14.md) | **Jóváhagyva** (2026-11-21) | #57 |
| [12. Notification Center](CFA4-BACKLOTHUB-G2-12-NOTIFICATION-CENTER-2026-11-14.md) | **Jóváhagyva** (2026-11-21); megvalósítás az EF-R1 után | #58 |
| [13. Review és Approval](CFA4-BACKLOTHUB-G2-13-REVIEW-APPROVAL-2026-11-21.md) | Jóváhagyva (2026-11-21); elfogadás (V2) az MS-3 és a V1 mérés után | – (G2-08 pontosítás: `changes_requested`) |
| [14. Document Management](CFA4-BACKLOTHUB-G2-14-DOCUMENT-MANAGEMENT-2026-11-21.md) | Jóváhagyva (2026-11-21); aláírás-ellenőrzés (14-2) a G3 után | – (#47 eldöntve) |
| [15. Resource Planning](CFA4-BACKLOTHUB-G2-15-RESOURCE-PLANNING-2026-11-21.md) | Jóváhagyva (2026-11-21); új függőség: `holidays` (G3) | – |
| [16. TimeTracker](CFA4-BACKLOTHUB-G2-16-TIMETRACKER-2026-11-21.md) | Jóváhagyva (2026-11-21) | – (G2-15 kiegészítés: `task_remaining_minutes` nézet) |
| [17. Production Calendar](CFA4-BACKLOTHUB-G2-17-PRODUCTION-CALENDAR-2026-11-21.md) | Jóváhagyva (2026-11-21); `.ics` (17-2) a G3 után | – |
| [18. Crew Management](CFA4-BACKLOTHUB-G2-18-CREW-MANAGEMENT-2026-11-21.md) | Jóváhagyva (2026-11-21); **előfeltétele a G2-01 sózott-kivonat pontosítása** | – (G2-01, G2-05, G2-15 pontosítás átvezetve) |
| [19. Cast Management](CFA4-BACKLOTHUB-G2-19-CAST-MANAGEMENT-2026-11-21.md) | Jóváhagyva (2026-11-21) | – (G2-03 pontosítás: `casting` irány; G2-18 kiegészítés átvezetve) |
| [20. Location Management](CFA4-BACKLOTHUB-G2-20-LOCATION-MANAGEMENT-2026-11-21.md) | Jóváhagyva (2026-11-21) | – (G1-től eltérés: a `location` nem `resource`; M1-ben nincs térkép) |
| [21. Equipment Management](CFA4-BACKLOTHUB-G2-21-EQUIPMENT-MANAGEMENT-2026-11-21.md) | Jóváhagyva (2026-11-21) | – (G1-től eltérés: az eszköz nem `resource`, a tárolási hely saját tábla; a 15. lépcső nélkül is indítható) |
| [22. Script Breakdown](CFA4-BACKLOTHUB-G2-22-SCRIPT-BREAKDOWN-2026-11-21.md) | Jóváhagyva (2026-11-21) | – (saját Fountain/FDX-elemző, nincs új függőség; INT/EXT és napszak a jelenet tulajdonsága: **G2-20 3.1 javítva**; gépi javaslat nincs) |
| [23. Shooting Schedule](CFA4-BACKLOTHUB-G2-23-SHOOTING-SCHEDULE-2026-11-21.md) | Jóváhagyva (2026-11-21) | – (nincs új függőség M1-ben; automatikus javaslat és hipotetikus változat = 23-2, OR-Tools; munkajogi szabályokat nem értékel; a G2-17/19 bővítve) |
| [24. Budget Tracking](CFA4-BACKLOTHUB-G2-24-BUDGET-TRACKING-2026-11-21.md) | Jóváhagyva (2026-11-21) | – (a pénznemlista és az árfolyam-szolgáltatás (#15, #29) hivatkozott, de nem tervezett volt: itt definiálva, a pénznemlista a G2-02 migrációjába; nincs új függőség; `.xlsx` nincs M1-ben) |
| [25. Delivery Management](CFA4-BACKLOTHUB-G2-25-DELIVERY-MANAGEMENT-2026-11-21.md) | Jóváhagyva (2026-11-21) | `cfa4-qc` a `main`-ben (feltétel teljesült fájlalapú ellenőrzésre; MP4/MOV mintaszint) · új File Services parancs: `files.export` (FS-2) · DCP/IMF = 25-2 · kérések a QC/DCP projekt felé a koordinátoron át |
