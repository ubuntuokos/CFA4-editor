# BacklotHub 18. lépcső – Crew Management: G1 forrásvizsgálat

**Dátum:** 2026-11-07 · **Terv:** CFA4-BACKLOTHUB-001 1.1, 4.17 · **Előfeltétel:** 2. lépcső · **NFR:** SEC-06
(GDPR) · **Állapot:** G1-jelentés · implementáció nincs

## 1. Mit kell tudnia (4.17)

- stábtagok;
- részlegek;
- munkakörök;
- felelősségi körök;
- elérhetőség;
- beosztás;
- produkciós kapcsolatok.

**Kapcsolat a korábbi lépcsőkkel:**
- a G1-05 (Task) és a G1-15 (Resource) név szerint felvett stábtagja és `Resource`-a itt kap teljes adatot,
  ugyanazzal az azonosítóval (nincs migráció);
- a G1-02 `ProductionMember` (tagság + szerep) a **jogosultsági** tagság; a stábtag a **munkaügyi** adat. A
  kettő külön marad: egy stábtagnak nem kell bejelentkeznie, és egy felhasználó nem feltétlenül stábtag.

## 2. CFA4

Commit: `cinemafundarchitecture4` `7e7b31c9`.

| Forrás | Eredmény |
|---|---|
| Stábkezelési terv vagy kód | **Nincs** |
| CFA4 Identity | **Nincs** (#41, #42). A stábtag nem Identity-objektum; M2-ben a stábtag opcionálisan összeköthető egy Identityvel |
| CFA4-AUDIT-001 vázlat 7. pont (személyes adat nem kerül a láncba, külön `personal_detail` tábla, `TOMBSTONE`) | **Átvehető elv:** a stábtag személyes adatai ugyanígy külön kezelendők |
| Resource Planning G1 (`Resource`, `Availability`) | Elérhetőség és beosztás itt már megvan; a Crew a személyt és a munkakört adja hozzá |

## 3. CFA3/FA3

Stábkezelési terv nincs: CFA3 `a021ef36`, FA3 `a9c724da`.

## 4. Külső donorok

| Donor | Pontos forrás | Licenc | Mit ad | Értékelés |
|---|---|---|---|---|
| **Kitsu / Zou** | `cgwire/zou` @ `6204a805`: `models/person.py`, `department.py`, `organisation.py` | AGPL-3.0 | Személy, részleg, szerződéstípus, időzóna | Csak referencia. **Ellenpélda is:** a `Person` táblában együtt van a munkaügyi adat és a bejelentkezés (jelszó, kétlépcsős azonosítás). A BacklotHubban ezt szét kell választani |
| **Stalker** | `eoyilmaz/stalker` @ `7de585b8`: `models/department.py`, `auth.py` (`User`), `models/client.py` | LGPL-3.0 | Részleg, felhasználó részlegtagsággal | Minta a részleghez; a felhasználó-modell itt is összemossa a kettőt |
| ShotGrid (`HumanUser`, `Department`), ftrack (`User`, `Resource`) | Nyilvános dokumentáció | – | Személy, részleg, erőforrás | Funkcionális referencia |

## 5. Javasolt modell (G2-re előkészítve)

- **`CrewMember`**: UUIDv7 (a már meglévő `Resource` azonosítója), megjelenített név, alapértelmezett
  részleg és munkakör, aktív-e. Ez a láncolt és naplózott adatokban használt álneves hivatkozás.
- **`CrewPersonalDetail`** (külön tábla, szűkített elérés): teljes név, elérhetőség (telefon, e-mail),
  cím, adószám, bankszámla, vészhelyzeti kapcsolattartó. Törlési kérésnél ez a tábla törlődik vagy
  anonimizálódik, a `CrewMember` és az audit ép marad (SEC-06, CFA4-AUDIT-001 7. pont). Kötelező mező
  csak a megjelenített név; minden más opcionális (adatminimalizálás).
- **`Department`** és **`JobTitle`** (konfigurálható katalógus): alapkészlet a szokásos filmes részlegekkel
  (rendezés, gyártás, operatőr, világítás, grip, hang, díszlet, jelmez, smink, vágás, VFX, animáció), saját
  felvehető.
- **`CrewAssignment`**: stábtag + produkció + munkakör + időszak + felelősségi kör (pl. „2. egység
  operatőre”). Egy stábtag több produkcióban, több munkakörben is lehet.
- **Elérhetőség és beosztás:** a Resource Planning `Availability`-je és a feladatkiosztás (5.); itt csak a
  felület kapcsolja össze őket a stábtaggal.
- **Hozzáférés:** a személyes részletek csak a gyártási szerepű felhasználóknak (M2); M1-ben a helyi
  felhasználó látja (#42), de a felület alapból rejti és kattintásra mutatja.
- **Export:** stáblista (név, részleg, munkakör) CSV-be és PDF-be; a személyes részletek csak kifejezett
  kiválasztással.
- **Parancsok:** `crew.member.*`, `crew.assign`, `crew.export`.

## 6. Hiánylista (15.4)

| Képesség | Állapot |
|---|---|
| Stábtag, részleg, munkakör, beosztás | Own Implementation Required (Kitsu, Stalker mint referencia) |
| Személyes adatok elkülönítése, törlés | Existing Plan (CFA4-AUDIT-001 7. pont elve) |
| Elérhetőség | Existing Plan (15. lépcső) |
| Kapcsolat az Identityvel | M2 (Identity terve kell, #42) |

## 7. G1-eredmény

**PASS.** Új döntési kérdés nincs. Ugyanez a személyesadat-minta kell a Cast Managementben (19.) is.
