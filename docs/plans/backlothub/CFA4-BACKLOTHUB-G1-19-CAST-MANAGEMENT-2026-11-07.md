# BacklotHub 19. lépcső – Cast Management: G1 forrásvizsgálat

**Dátum:** 2026-11-07 · **Terv:** CFA4-BACKLOTHUB-001 1.1, 4.16 · **Előfeltétel:** 3. lépcső · **NFR:** SEC-06
(GDPR) · **Állapot:** G1-jelentés · implementáció nincs

## 1. Mit kell tudnia (4.16)

- szereplők;
- karakterek;
- szerepkörök;
- elérhetőség;
- forgatási napok;
- jelenetkapcsolatok;
- szerződéses és produkciós metaadatok.

**Két külön fogalom:**
- a **karakter** a történet része (pl. „Anna”), produkciós objektum, jelenetekhez kötve;
- a **szereplő** valós személy (színész, statiszta, kaszkadőr, szinkronhang), aki egy vagy több karaktert
  játszik.

## 2. CFA4

Commit: `cinemafundarchitecture4` `7e7b31c9`.

| Forrás | Eredmény |
|---|---|
| Szereplőkezelési terv vagy kód | **Nincs** |
| Structure G1 (`EntityType` konfigurálható, `EntityLink`) | A karakter `character` típusú `ProductionEntity`, jelenetekhez `EntityLink`-kel („szerepel benne”) kötve. Animációban és VFX-ben a karakter assetje (modell, rig) ugyanehhez a karakterhez kapcsolódik |
| Crew G1 (`CrewMember` + külön `CrewPersonalDetail`) | **Ugyanez a minta** a szereplő személyes adataira |
| Resource Planning G1 (`Resource`, `Availability`) | A szereplő elérhetősége erőforrásként |
| Calendar G1 (`ShootingDay`) | A szereplő forgatási napjai |
| Document G1 (szerződés mint dokumentumtípus, #47) | A szerződés maga dokumentum; itt csak a hivatkozás és a fő metaadat |

## 3. CFA3/FA3

Szereplőkezelési terv nincs: CFA3 `a021ef36`, FA3 `a9c724da`.

## 4. Külső donorok

| Donor | Pontos forrás | Licenc | Mit ad | Értékelés |
|---|---|---|---|---|
| **Kitsu / Zou** | `cgwire/zou` @ `6204a805`: `blueprints/breakdown/`, `models/entity.py` (`EntityLink`) | AGPL-3.0 | „Casting”: assetek (köztük karakterek) jelenetekhez és snittekhez kötése, darabszámmal | Csak referencia. A karakter–jelenet kapcsolat mintája |
| StudioBinder, Celtx, Movie Magic | Nyilvános dokumentáció | – | Szereposztás, „cast ID” (szereplők sorszáma a diszpozícióban), elérhetőség, szerződéses napok | Funkcionális referencia |

Nyílt forrású, átvehető szereplőkezelő modult nem találtam.

## 5. Javasolt modell (G2-re előkészítve)

- **Karakter:** `ProductionEntity` `character` típussal (Structure), mezői: név, leírás, fő- vagy
  mellékszerep, **cast ID** (a diszpozícióban és a forgatási tervben használt sorszám).
- **`CastMember`**: UUIDv7 (egyben `Resource`), megjelenített név vagy álnév, típus (színész, statiszta,
  kaszkadőr, dublőr, szinkronhang, gyerekszereplő).
- **`CastPersonalDetail`** (külön, szűkített elérésű tábla, a Crew-mintával): teljes név, elérhetőség,
  ügynök, születési dátum (gyerekszereplőnél munkaidő-korlátok miatt kell), egyéb szerződéses adatok.
  Törlési kérésnél ez törlődik vagy anonimizálódik (SEC-06).
- **`CastAssignment`**: szereplő ↔ karakter, szerepkörrel (főszereplő, dublőr, kaszkadőr-dublőr), időszakkal.
  Egy karakternek több szereplője lehet (pl. gyerek- és felnőttkori változat, dublőr).
- **Jelenetkapcsolat:** a karakter `EntityLink`-jei adják, mely jelenetekben szerepel; ebből számolható, mely
  forgatási napokon kell a szereplő (a Script Breakdown, 22., tölti fel, kézzel is felvehető).
- **Szerződéses metaadat:** szerződés-hivatkozás (Document), szerződött napok száma, opciós napok, díjazás
  pénzneme (#15). Az összegek a Budget Trackinghez (24.) kapcsolódnak, szűkített eléréssel.
- **Elérhetőség:** a `Availability` (15.); ütközés a forgatási napokkal jelzés.
- **Parancsok:** `cast.member.*`, `cast.assign`, `cast.export` (szereposztási lista).

## 6. Hiánylista (15.4)

| Képesség | Állapot |
|---|---|
| Karakter, jelenetkapcsolat | Existing Plan (Structure G1) |
| Szereplő, szereposztás, szerződéses metaadat | Own Implementation Required |
| Személyes adatok elkülönítése | Existing Plan (Crew G1 mintája, CFA4-AUDIT-001 7. pont) |
| Elérhetőség, forgatási nap | Existing Plan (15. és 17. lépcső) |

## 7. G1-eredmény

**PASS.** Új döntési kérdés nincs.
