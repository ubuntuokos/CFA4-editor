# BacklotHub 12. lépcső – Notification Center: G1 forrásvizsgálat

**Dátum:** 2026-11-06 · **Terv:** CFA4-BACKLOTHUB-001 1.1, 4.23 · **Előfeltétel:** CFA4 Event Fabric, legalább
az EF-R1 részkiadás (#25: F1–F5 + Rust és Python SDK); itt kapcsol be a Workflow Engine eseményvezérelt része
(#19) · **Állapot:** G1-jelentés · implementáció nincs

## 1. Mit kell tudnia (4.23)

- feladatértesítések;
- határidő-figyelmeztetések;
- review-értesítések;
- jóváhagyási értesítések;
- publikálási események;
- rendszerüzenetek;
- felhasználói értesítési beállítások.

A #19 szerint ugyanebben a lépcsőben kapcsol be a Workflow Engine eseményvezérelt része is: automatikus
feladatkiosztás eseményre és határidő-figyelmeztetés eseményként.

## 2. CFA4

Commit: `cinemafundarchitecture4` `7e7b31c9`.

| Forrás | Eredmény |
|---|---|
| `docs/plans/CFA4-EVENT-FABRIC-001-1.0.md` (jóváhagyva) | NATS Core az élő értesítésekhez (3.1: „valós idejű komponensértesítések”, „GUI-frissítési események”), JetStream a tartós eseményekhez. **10.3:** replay nem küldhet újra felhasználói értesítést. Ezt a Notification Centernek kell garantálnia |
| EF-melléklet döntései (CFA4 #669, nyitott PR; lista #36–#39) | Az eseménytípusok kanonikus neve (#39) és a kibocsátó azonosítása (#36) a feliratkozás alapja |
| Event Fabric megvalósítás | **Nincs még.** Ez a lépcső az EF-R1 elkészültéig nem indulhat (a lépcsősor szerint így tervezett) |
| CFA4-AUDIT-001 vázlat (`action` kanonikus nevei, pl. `task.status.changed`, `publish.committed`) | Az auditművelet és az eseménytípus neve egyezzen. Így egy változásból egy név szerint kereshető auditbejegyzés és esemény lesz |

## 3. CFA3/FA3

Értesítési terv nincs: CFA3 `a021ef36`, FA3 `a9c724da`.

## 4. Külső donorok és szabványok

| Forrás | Pontos forrás | Licenc | Mit ad | Értékelés |
|---|---|---|---|---|
| **Kitsu / Zou** | `cgwire/zou` @ `6204a805`: `models/notification.py`, `subscription.py` | AGPL-3.0 | Értesítés címzettel, olvasott állapottal, típussal, a kiváltó megjegyzéshez és feladathoz kötve; feliratkozás feladatra | Csak referencia. A „feliratkozás objektumra” minta jó |
| **freedesktop Desktop Notifications** | `org.freedesktop.Notifications` D-Bus-specifikáció | nyílt szabvány | Asztali értesítés KDE Plasmán és más asztali környezetben | **Javasolt csatorna.** PySide6 `QtDBus`-szal elérhető, új függőség nélkül (G3-on ellenőrizendő) |
| Apprise | `caronc/apprise` | BSD-2 | Sok külső csatorna (e-mail, chat) | **Elvetve M1-re:** külső szolgáltatások, ellentétes a SEC-02-vel. E-mail M2-ben, kifejezett beállítással |

## 5. Javasolt modell (G2-re előkészítve)

- **Forrás:** az Event Fabric eseményei, a Python SDK-n keresztül. A Notification Center fogyasztó, nem
  kibocsátó. Kivétel a határidő-figyelmeztetés: ezt a Workflow Engine határidőszabálya bocsátja ki
  eseményként (`deadline.approaching`, `deadline.missed`), mert ebben a lépcsőben kap időzítőt.
- **`NotificationRule`**: eseménytípus → címzettek (felelős, közreműködő, ellenőrző, feliratkozó) → csatorna.
- **`Subscription`**: szereplő feliratkozása objektumra (feladat, asset, snitt).
- **`Notification`**: UUIDv7, címzett, kiváltó esemény azonosítója, típus, objektum, olvasott állapot, idő.
  **Egyediség: (címzett, esemény) pár.** Így replay vagy ismételt kézbesítés nem hoz létre második
  értesítést (EF 10.3).
- **Csatornák M1-ben:**
  - beérkező lista a BacklotHubban (olvasott / olvasatlan, szűrés, ugrás az objektumra);
  - asztali értesítés D-Buson.
- **Felhasználói beállítások:** eseménytípusonként csatorna (lista, asztali, kikapcsolva), csendes órák,
  napi összesítő.
- **Rendszerüzenetek:** például „sérült auditlánc”, „nem elérhető tárolási gyökér”, „mentés sikertelen”,
  „proxy kész”. Ezek nem kapcsolhatók ki teljesen, csak az asztali csatornájuk.
- **M1-ben egy felhasználó** van, ezért itt főleg emlékeztető és rendszerértesítés jelenik meg. A
  többfelhasználós érték M2-ben jön, ugyanezzel a modellel.
- **Parancsok:** `notify.list`, `notify.markRead`, `notify.settings.*`.

## 6. Hiánylista (15.4)

| Képesség | Állapot |
|---|---|
| Eseményforrás | Existing CFA4 Plan (Event Fabric, EF-R1), még nincs megvalósítva |
| Szabályok, feliratkozás, beérkező lista | Own Implementation Required (Kitsu mint referencia) |
| Asztali értesítés | Existing Dependency (PySide6 QtDBus, freedesktop-szabvány) |
| Replay-biztos kézbesítés | Own Implementation Required (egyediség eseményazonosítóra) |
| Eseményvezérelt munkafolyamat | Workflow Engine 2. része, ugyanebben a lépcsőben (#19) |

## 7. G1-eredmény

**PASS.** Új döntési kérdés nincs. A megvalósítás az Event Fabric EF-R1 elkészültére vár. A CFA4 #669 (EF-melléklet
döntései) és a #36–#39 lezárása ennek a lépcsőnek a G2-jéhez kell.
