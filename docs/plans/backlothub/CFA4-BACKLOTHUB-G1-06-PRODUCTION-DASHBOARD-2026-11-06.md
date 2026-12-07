# BacklotHub 6. lépcső – Production Dashboard (alap): G1 forrásvizsgálat

**Dátum:** 2026-11-06 · **Terv:** CFA4-BACKLOTHUB-001 1.1, 4.11 · **NFR:** PERF-05 (frissítés ≤ 2 s) ·
**Állapot:** G1-jelentés · implementáció nincs

## 1. Mit kell tudnia (4.11)

- produkciós állapot;
- feladatok állapota;
- határidők;
- késedelmek;
- kapacitás;
- review-folyamatok;
- publikálási állapot;
- mérföldkövek;
- testreszabható nézetek.

**Mi fér bele az alap lépcsőbe.** A lépcsősor szerint a Dashboard az 5. lépcső után jön, ezért csak a már
meglévő adatokra épülhet. A többi elem akkor kapcsol be, amikor az adatforrása elkészül. Ez nem stub: az
adott csempe addig egyszerűen nem jelenik meg.

| Elem | Adatforrás | Mikor |
|---|---|---|
| Produkciós állapot, mérföldkövek | 2. lépcső (Production Management) | 6. lépcső |
| Feladatok állapota, határidők, késedelmek | 4–5. lépcső (Workflow, Task) | 6. lépcső |
| Legutóbbi változások | 1. lépcső (Audit) | 6. lépcső |
| Publikálási állapot | 10. lépcső (Publisher) | a 10. lépcsővel |
| Review-folyamatok | 13. lépcső (Review) | a 13. lépcsővel |
| Kapacitás | 15. lépcső (Resource Planning) | a 15. lépcsővel |

## 2. CFA4

Commit: `cinemafundarchitecture4` `7e7b31c9`.

| Forrás | Eredmény |
|---|---|
| Dashboard-terv vagy -kód | **Nincs** |
| `python/cfa4_qt` (Qt6/PySide6 felület) | **Meglévő keret:** panelek, parancsok, téma (CFA4 Blue), i18n. A Dashboard ide illeszkedik panelként. Diagramkomponenst most nem használ (csak QtCore, QtGui, QtWidgets) |
| `pyproject.toml`: `PySide6>=6.10,<7` | A teljes PySide6 csomag tartalmazza a **QtGraphs** és **QtCharts** modult. Nem kell új függőség. A Qt 6.10-ben a QtGraphs az ajánlott; a választás a G2-n dől el |
| Parancsrendszer („minden egy parancs”) | Az adat `dashboard.summary` parancsként is elérhető legyen (JSON), így a CLI, az MCP és az ügynökök is olvassák, nem csak a felület |

## 3. CFA3/FA3

Dashboard-terv nincs: CFA3 `a021ef36`, FA3 `a9c724da`.

## 4. Külső donorok

| Donor | Pontos forrás | Licenc | Mit ad | Értékelés |
|---|---|---|---|---|
| **Kitsu / Zou** | `cgwire/zou` @ `6204a805`: `services/stats_service.py`, `schedule_service.py`, `models/milestone.py`, `schedule_item.py` | AGPL-3.0 | Státusz szerinti darabszám epizódonként és feladattípusonként; retake-statisztika; mérföldkő és ütemtervelem | **Csak referencia.** A „státusz × feladattípus × szint” mátrix a feladatállapot-csempe jó mintája |
| **Stalker** | `eoyilmaz/stalker` @ `7de585b8` | LGPL-3.0 | Feladat-készültség (`percent_complete`) szülőre összesítve | Minta az alfeladatok összesítéséhez |
| ShotGrid, ftrack | Nyilvános dokumentáció | – | Testreszabható oldalak, widgetek, mentett szűrők | Funkcionális referencia |

Külső dashboard-motort (pl. Grafana, Metabase) nem javaslok: szerver- és böngészőfüggőséget hozna az
egygépes asztali alkalmazásba, és a jogosultság- és auditmodellt megkerülné.

## 5. Javasolt modell (G2-re előkészítve)

- **Nincs külön dashboard-adat.** Minden szám lekérdezéssel jön az élő táblákból (feladat, folyamatpéldány,
  mérföldkő, audit). Így nincs második igazságforrás.
- **Összesítő lekérdezések** produkcióra szűrve, a meglévő indexekre építve. Évi 52 produkcióhoz ez elég.
  Ha az L mérési profilon a PERF-05 (≤ 2 s) nem teljesül, akkor jön materializált nézet, mérés alapján.
- **„Késedelmes”** = a határidő elmúlt, és a feladat nincs végállapotban. A szabályt a Workflow Engine
  határidőszabálya adja (4. lépcső), nem a Dashboard számolja külön.
- **`DashboardLayout`** (UUIDv7, szereplő, produkció vagy globális, név, csempék listája JSON-ban, szűrők):
  ez a testreszabható nézet. Csak a megjelenítést tárolja, adatot nem.
- **Frissítés:** megnyitáskor, kézzel és időzítve (alapérték 60 s). Az eseményvezérelt frissítés a 12.
  lépcsőtől (Event Fabric) jön.
- **Kattintható számok:** minden csempe a szűrt feladatlistára vagy objektumra visz.
- **Több produkció:** áttekintő nézet az összes aktív produkcióról (#9: legfeljebb 52), és produkciónkénti
  részletes nézet.

## 6. Hiánylista (15.4)

| Képesség | Állapot |
|---|---|
| Összesítő lekérdezések, késedelem-szabály | Own Implementation Required (Kitsu-minta, saját kód) |
| Testreszabható nézet (`DashboardLayout`) | Own Implementation Required |
| Diagramok | Existing Dependency (PySide6 QtGraphs/QtCharts, már a függőségek között) |
| Felületi keret | Existing CFA4 Implementation (`cfa4_qt` panelek, téma, i18n) |
| Eseményvezérelt frissítés | 12. lépcső |
| Kapacitás, review, publikálás csempe | 15., 13., 10. lépcső |

## 7. G1-eredmény

**PASS.** Új döntési kérdés nincs. Ellenőrizendő a G3-on: a QtGraphs licence a PySide6 csomagban (LGPL-3.0
vagy kereskedelmi; a Qt egyes add-on moduljai GPL-3.0 alatt vannak, ezt a CFA4 GPL-3.0-or-later licence
mellett meg kell erősíteni).
