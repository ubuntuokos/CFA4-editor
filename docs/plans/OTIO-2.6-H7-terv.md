# OTIO-2.6 / H7 — idegen átmenetek megőrzése (terv jóváhagyásra)

Állapot: **végrehajtva, a tulajdonos jóváhagyta (2026-12-12).**
A tulajdonos 2026-11-28-án az A) utat választotta (`Transition.interchange`, sémaszám-emelés nélkül,
két PR). Megvalósítás a `main`-ben: H6 effektek (#1870), `Transition.interchange` előkészítő (#1942),
H7 idegen átmenetek (újraépítve: #53), OTIO-3.1 mutációs fuzz (#54). A terv eredeti szövege a
korábbi tároló megszűnése miatt innen pótolva. Összefüggés: ez a terv csak a H7-et fedi le;
a fő terv: `docs/plans/OTIO-INTEGRATION-2026-10-24.md`.

## Probléma

Az OTIO `Transition` bármilyen `transition_type`-ot és `metadata`-t hordozhat. A CFA4 importja
ma az ismeretlen típust áttűnéssé alakítja jelentéssel, az eredeti adat elvész, és exportnál sem
jön vissza. Az elfogadási feltétel (OTIO-2.6): „ismeretlenek metaadatban maradnak".
A `cfa4_project::Transition` struktúrának nincs `interchange` mezője (a Sequence, Track és
TrackItem már rendelkezik vele, OTIO-2.1).

## A) út (ajánlott): `interchange` mező a `Transition`-ön

- `Transition.interchange: BTreeMap<String, serde_json::Value>`, `#[serde(default,
  skip_serializing_if = "BTreeMap::is_empty")]`, ugyanúgy, mint a TrackItem-en.
- Projektfájl: a mező opcionális és üres esetben nem íródik, tehát a régi fájlok változatlanul
  betöltődnek, és a CFA4 saját munkája ugyanazt a fájlt írja, mint ma. Ezért **nincs kötelező
  sémaszám-emelés**, csak a séma-változásnaplóba kerül egy sor („v?: Transition.interchange").
  Ha a projekt szabálya mégis új verziót kér minden új mezőre, azt ott kell eldönteni.
- Import: a `Transition.1` többi `metadata` kulcsa (a `cfa4` és a régi upstream kulcs nélkül) a
  meglévő 16 MB-os kereten belül ide kerül. Az ismeretlen `transition_type` és az eredeti név
  `interchange["cfa4"]["transition"] = {"transition_type": …, "name": …}` alatt marad.
  Az átmenet a megfelelő CFA4-áttűnésként él tovább, a jelentés ugyanaz marad.
- Export: a megőrzött kulcsok visszaíródnak a `metadata`-ba, az ismeretlen `transition_type` és
  név az eredeti értékkel, ha az átmenet effektje nem változott. Ha a felhasználó az effektet
  közben átállította, a CFA4 saját leképezése él, és a megőrzött típus törlődik.
- Leképezési tábla (README, „Effects and transitions" szakasz): kiegészül a megőrzési sorral.
- Teszt: `foreign_transitions_are_mapped_or_kept` (import → export → újra import → export,
  duplikáció és veszteség nélkül), plusz az `own_work_writes_only_cfa4_metadata` változatlanul zöld.

**Hatás a literálokra.** A `Transition { … }` literál ~54 helyen épül, 20 fájlban
(kb.: `crates/edit/src/tests.rs` 10, `render/src/plan.rs` 6, `render/src/tests.rs` 4,
`interchange/src/comp.rs` 4, `gpu` 6, `engine` 5, a többi 1–2 darab: format, tasks, omf, fcpxml,
fcp7, edl, otio, interchange tesztek). Mindegyikhez egy `interchange: Default::default(),` sor
kell. Két mérséklési lehetőség:
1. mechanikus, egy menetben (`rg`-vel megtalálható minden literál), külön commit, semmi logikai
   változás;
2. vagy `Transition::new(id, effect, start, duration)` konstruktor, és a literálok fokozatos
   átállítása. A konstruktor nem kötelező a H7-hez, csak a következő hasonló mezőt olcsóbbá teszi.

Kockázat: a közös fájlok szabálya (`docs/coordination.md` 5) a `crates/project/src/lib.rs`-re
nem vonatkozik, de a 54 helyen más munkamenetek PR-jaival ütközhet. Ezt egy kis, gyorsan
beolvasztott „előkészítő" PR enyhíti (csak a mező és a literálok, viselkedésváltozás nélkül), és
erre épül a tényleges H7 PR.

Becslés: előkészítő PR (mechanikus) + H7 PR (import, export, README, teszt), két PR, egy fejlesztési
pont az István szabálya szerint két PR-re bontva indokolt: az első csak modellváltozás.

## B) út: sávszintű megőrzés (`Track.interchange["cfa4"]["transitions"]`)

- Nincs modellváltozás, nincs literál-módosítás.
- Az ismeretlen átmenet nyers JSON-ja a sáv `interchange["cfa4"]["transitions"]` listájába kerül,
  a helyzetével együtt (a megelőző elem sorszáma a sávban).
- Export: a lista elemei a megfelelő hely után kerülnek vissza a `children`-be.
- Hátrányok: a helyzet (sorszám) törékeny, ha a felhasználó közben vág, mozgat vagy töröl, mert
  az átmenet kötődik a szomszéd klipekhez (`from`/`to`), a sávlista viszont nem. Mozgatás után
  rossz helyre vagy árván íródna vissza. A kezelés (újraindexelés minden szerkesztő parancsban)
  messze túlmutat az interchange crate-en, tehát rejtett kapcsolódást hoz be az edit rétegbe.
- Az átmenet saját `metadata`-ja (pl. `Resolve_OTIO`) sem a saját objektumán él, ellentétben a
  többi OTIO-objektummal, így a README szabálya („a metaadat az objektumán marad") sérül.

## Összehasonlítás

| | A) Transition.interchange | B) sávszintű |
|---|---|---|
| Modellváltozás | 1 mező, ~54 literál | nincs |
| Szerkesztés utáni helyesség | az átmenettel együtt mozog | törékeny |
| Következetes a többi objektummal | igen (OTIO-2.1) | nem |
| Munka | 2 PR | 1 PR, de szerkesztő-oldali kockázat |
| Ajánlás | **igen** | nem |

## Döntések (A) út választva, 2026-11-28)

1. A) vagy B)?
2. A) esetén: két PR (előkészítő literál-PR, majd H7), vagy egy PR?
3. Kell-e `Transition::new` konstruktor, vagy maradjon a literál?
4. Új séma-verziószám, vagy a hiányzó mező elég (ajánlott: elég)?

Jóváhagyás után a H7 külön ágon készül, a #1870-et nem érinti.
