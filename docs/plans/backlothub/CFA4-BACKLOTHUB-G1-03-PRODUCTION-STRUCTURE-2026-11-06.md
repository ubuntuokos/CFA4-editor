# BacklotHub 3. lépcső – Production Structure: G1 forrásvizsgálat

**Dátum:** 2026-11-06 · **Terv:** CFA4-BACKLOTHUB-001 1.1, 4.2, 9. · **Állapot:** G1-jelentés · implementáció nincs

## 1. Mit kell tudnia

A terv 4.2 pontja szerint a produkciós hierarchia **konfigurálható**, mert a film, a sorozat, a reklám, az
animáció és a VFX szerkezete eltér. Elemei:

- produkció, évad, egység, epizód;
- szekvencia, jelenet, snitt;
- asset;
- egyedi produkciós objektumok.

További követelmények (9. pont):

- stabil azonosítók (UUIDv7);
- egyértelmű kapcsolatok;
- jogosultságfüggő elérés;
- minden változás auditált (1. lépcső).

## 2. CFA4-tervek és -implementációk

Commit: `cinemafundarchitecture4` `7e7b31c9`.

| Forrás | Tartalom | Kapcsolat a Structure-rel |
|---|---|---|
| `docs/plans/OTIO-INTEGRATION-2026-10-24.md` (jóváhagyva) + `crates/interchange/src/otio.rs` | Saját Rust OTIO olvasó/író, `Tick`-pontos idővel | **Későbbi kapcsolódás:** szekvenciák és snittek létrehozása vagy egyeztetése egy vágott idővonalból (conform). A Structure-modell ne ütközzön vele: a snitt időadatai `Tick`-ben és képkockában, az OTIO-azonosító külön mezőben |
| `cfa4-project` (vágóprojekt: szekvenciák, klipek, markerek) | A „sequence” itt **idővonal**, nem produkciós szekvencia | Névütközés. A BacklotHubban a produkciós szinteket típusnév különbözteti meg, és a vágóprojekt-szekvenciára csak UUID-hivatkozás mutat |
| Jelenetvágás-felismerés (`scene_detect`, motor) | Vágáspontok felismerése felvételen | Későbbi segédfunkció (snittlista javaslata), nem adatmodell |
| Hierarchiaterv | **Nincs** | – |

## 3. CFA3/FA3-tervek

| Forrás | Commit | Tartalom | Értékelés |
|---|---|---|---|
| FA3 `FA3-CREATIVE-PROJECT-WORKFLOW-FLOVA-PATTERNS-2026-09-26.md` | `a9c724da` | `CreativeProjectGraph`: történet / snitt / storyboard / média **kapcsolati gráf**; függőségtudatos revízió (egy elem módosítása csak az érintett csomópontokat érinti) | **Részben átvehető, CFA4-hez igazítva.** Megtartható: a gráfszemlélet (hierarchia + keresztkapcsolatok) és a függőségtudatos változás. Elhagyandó: a Skill Fabric-, UAF-, HRB-, AUTH-HUMAN- és Evidence-hivatkozások (CFA3-elemek) |

## 4. Külső donorok

| Donor | Pontos forrás | Licenc | Minta | Értékelés |
|---|---|---|---|---|
| **Kitsu / Zou** | `cgwire/zou` @ `6204a805`, `zou/app/models/entity.py`, `entity_type.py` | AGPL-3.0 | **Egyetlen polimorf entitástábla:** az asset, a snitt, a szekvencia, az epizód és a jelenet ugyanaz a tábla, `entity_type_id`-vel megkülönböztetve. Szülő: `parent_id` (snitt → szekvencia → epizód). Keresztkapcsolat: `EntityLink` (pl. assetek egy snittben, „casting”) | **Csak referencia** (AGPL), de a minta a konfigurálható hierarchiához a legjobb |
| **Stalker** | `eoyilmaz/stalker` @ `7de585b8` | LGPL-3.0 | Típusonként **külön osztály** (`Sequence`, `Scene`, `Shot`, `Asset`, mind a `Task` leszármazottja), DAG-szülőkapcsolattal. A `Structure` itt mappaszerkezet-sablon, nem produkciós hierarchia | A külön táblák kevésbé konfigurálhatók. A mappasablon-minta a **Workfiles** lépcsőhöz (9.) hasznos |
| ShotGrid (`Episode`/`Sequence`/`Shot`/`Asset` + custom entity), ftrack (`TypedContext`, konfigurálható objektumtípusok) | Nyilvános dokumentáció | – | Konfigurálható objektumtípusok | Funkcionális referencia. Az ftrack „objektumtípus + séma” megközelítése a Kitsuéhoz hasonló |

## 5. Javasolt modell (G2-re előkészítve)

- **`EntityType`** (konfigurálható): név, kód, ikon, és hogy lehet-e szülő/gyerek. Alapkészlet: évad,
  egység, epizód, szekvencia, jelenet, snitt, asset. Saját típus felvehető.
- **`StructureTemplate`** produkciótípusonként: mely típus mely típus alá kerülhet. Alapsablonok:
  - film: szekvencia → jelenet → snitt;
  - sorozat: évad → epizód → szekvencia → snitt;
  - reklám: spot → snitt;
  - animáció és VFX: ugyanez, a produkció beállíthatja.
- **`ProductionEntity`** (egy polimorf tábla, a Kitsu-minta saját megvalósításban): UUIDv7, `production_id`,
  `entity_type_id`, `parent_id`, név, kód, sorrend, jsonb-metaadat. Részfa-lekérdezéshez a PostgreSQL
  `ltree` kiterjesztése vagy lezárótábla (closure table); a választás a G2-n dől el.
- **`EntityLink`**: nem hierarchikus kapcsolatok (asset ↔ snitt „casting”, jelenet ↔ helyszín később).
- **Az asset nem a fa része.** Az asset a produkcióhoz tartozik, és linkkel kapcsolódik snittekhez és
  jelenetekhez. Így egy asset több helyen is szerepelhet.
- **Snitt időadatai:** kezdő és záró képkocka, valamint `Tick`; fps a produkcióból; opcionális OTIO-hivatkozás.
- **Átstrukturálás** (áthelyezés, összevonás, törlés): csak auditáltan. Törlés helyett archiválás, ha már
  van rá hivatkozás.

## 6. Hiánylista (15.4)

| Képesség | Állapot | Megjegyzés |
|---|---|---|
| Konfigurálható típusok és sablonok | Own Implementation Required (Kitsu/ftrack mint referencia) | – |
| Polimorf hierarchia + linkek | Own Implementation Required (Kitsu-minta, saját kód) | AGPL miatt kódátvétel nincs |
| Gráfszemlélet, függőségtudatos változás | CFA3 Plan – Adaptation Required (FA3 CreativeProjectGraph) | – |
| Conform vágott idővonalból (OTIO) | Existing CFA4 Plan (OTIO-terv), későbbi kapcsolat | Nem a 3. lépcső része, de a modell felkészül rá |
| Mappaszerkezet-sablon | Donor Candidate (Stalker `Structure`) | A Workfiles (9.) lépcsőhöz |

## 7. G1-eredmény

**PASS.** Új döntési kérdés nincs. Az `ltree` vagy lezárótábla választása G2-szintű technikai döntés.
Előfeltétel: az 1. és a 2. lépcső. A Structure minden változása auditált, és produkcióhoz kötött.
