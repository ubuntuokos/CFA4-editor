# OBJECT-MASK-PLAN-001: tervmódosítás, OM-A6b (objektumdoboz-maszk a renderben)

| Adat | Érték |
|---|---|
| Állapot | **Jóváhagyva** 2026-12-08, ubuntuokos (István): „mindkét dokumentumot jóváhagyom, véglegesítsd őket, és utána indulhat a fejlesztés”. A fejlesztés indulhat. |
| Dátum | 2026-12-07 (javaslat), 2026-12-08 (döntés) |
| Érintett terv | `docs/plans/OBJECT-MASK-PLAN-001-2026-11-03.md`, A szakasz (OM-A1 … OM-A7) |
| Jóváhagyó | ubuntuokos (István) |
| Bevitel | változatlan tartalommal a `docs/plans/` alá (R1.14a), az eredeti terv frissített változatával együtt |

## 1. Miért kell a módosítás

Az A szakasz mostani állapota a `main`-en:

- kész: OM-A1 (adatmodell, RLE), OM-A1b (`Project.objects`), OM-A2 (`Mask.source`), OM-A3 (raszteres lefedés, CPU), OM-A4 (`cfa4-objtrack`), OM-A5a (`objects.createFromBox`, `list`, `remove`), OM-A5b (`objects.track`);
- OM-A6 GPU-fele a #314 PR-ban (`GpuObjectMask`, a CPU-úttal bitre azonos paritás szoftveres Vulkanon; a valódi GPU-mérés a halasztott fizikai tesztek között).

Ami hiányzik: **semmi nem használja a `MaskSource::Object` maszkot.** A `Mask.source` mező létezik, de a renderelő (`cfa4_render::mask::prepare`) az útvonalat (`path_at`) rajzolja, az objektum dobozát nem veszi figyelembe. Így a felhasználó létrehozhat és követhet egy objektumot, de nem tudja effekt maszkjaként használni. Ez az A szakasz célja („Effect Binding”, plan 1. szakasz), és a terv A szakaszának feladatlistájában nincs rá külön lépés.

A raszteres (modell által adott) objektummaszk ehhez nem kell: fázis A-ban nincs szegmentáló modell és nincs `MaskRef` gyorsítótár, a követett objektumnak csak doboza van. A doboz viszont téglalap-útvonalként már most maszkká tehető.

Az R1.2 szerint ez tervmódosítás volt: új lépés, ezért jóváhagyást kértem; a jóváhagyás 2026-12-08-án megtörtént.

## 2. A javasolt változtatás

A terv A szakaszának feladatlistájába új lépés kerül az OM-A6 után:

> 6b. **OM-A6b** `cfa4-render` és `crates/engine`: a `MaskSource::Object(id)` maszk a renderben az objektum követett dobozát használja téglalap-maszkként; `masks.setSource` parancs a maszk forrásának beállítására; előnézet és export azonos eredménnyel.

Az OM-A6 és az OM-A7 sora változatlan. Az OM-A7 (G12 frissítés) az OM-A6b után kerül lezárásra.

### 2.1 Működés

1. **Feloldás a renderelés előtt.** A maszkok előkészítése (`prepare`) előtt egy feloldó lépés minden `MaskSource::Object(id)` maszkot a klip adott idejére (klipidő → médiaidő a klip `source_time_at` függvényével, ahogy a követés is a médiaidőt használja) téglalap-útvonallá alakít: a doboz `ObjectTrack::bbox_at(médiaidő)` lineáris interpolációval. A doboz forráspixelben van, a maszkok klippixel-térben (teljes felbontású forráspixel), így nincs átváltás.
2. **Téglalap-útvonal.** Az eredmény `MaskPath::rect(x0, y0, x1, y1)`, a maszk többi tulajdonsága (toll, tágítás, átlátszatlanság, invertálás, mód) változatlanul érvényes.
3. **Nincs doboz az adott időben** (a követett tartományon kívül, törölt objektum, üres objektum): az objektumot hiányzónak tekintjük, a maszk lefedése 0 (invertált maszknál 1). Ez a viselkedés kiszámítható és nem omlik össze; a felhasználó látja, hogy az effekt eltűnik, ahol az objektum nincs. Törölt objektumra hivatkozó maszk (lógó azonosító) is így viselkedik, nem hiba.
4. **GPU-út változatlan.** A feloldás után a maszk sokszög, amit a meglévő `GpuMask` már kezel; ehhez nem kell új GPU-kód. A raszteres út (`ObjectRaster`, `GpuObjectMask`) a C szakasz modelljeinek marad.
5. **Parancs:** `masks.setSource` (`clip`, `effect`, `mask`, `source`: `"path"` vagy `{"object": id}`), egy undo-lépéssel. Ellenséges paraméterek: nem létező klip, effekt, maszk vagy objektum; az objektum más médiaelemhez tartozik, mint a klip; nem szám azonosító. Az objektumnak ugyanahhoz a médiaelemhez kell tartoznia, mint a klip (különben a doboz koordinátái értelmetlenek lennének).
6. **Animáció:** objektumforrású maszknál a maszk útvonal-kulcskockái nem hatnak (az objektum doboza adja a formát); a toll, tágítás, átlátszatlanság és invertálás kulcskockái igen.

### 2.2 Nem cél

- Raszteres (modell által adott) objektummaszk renderelése, `MaskRef` gyorsítótár, szegmentálás, felismerés: C szakasz, az ADR 0008 F0 kapu mögött.
- Qt6 objektumpanel és maszkforrás-választó a felületen: külön terv kell hozzá; ebben a lépésben a használat parancson át (CLI, vezérlőcsatorna, MCP) történik.
- Új AI-crate vagy `ai.*` parancs.

## 3. Átvételi feltételek

1. Egy mozgó objektum követett dobozával maszkolt effekt a renderben csak a doboz belsejében hat, a doboz mozgását követi; arany képes teszt (a `tracking_session` mozgó korongjával).
2. Előnézet és export ugyanazt a képet adja (a feloldás közös kódon fut).
3. A feloldás nem omlik össze hostile bemenetre: lógó azonosító, üres objektum, egy mintás objektum, rendkívül nagy vagy negatív koordináták, nem véges szám a mintában; mindegyikre teszt.
4. `masks.setSource`: ellenséges paraméteres tesztek, undo/redo, a projekt mentése és betöltése megtartja a forrást (a régi projektek változatlanul betöltődnek, ezt az OM-A2 tesztje már fedi).
5. A GPU-úton futó maszkos effekt és a CPU-út eredménye egyezik az objektumforrású maszknál is (a meglévő paritásteszt mintájára).
6. Kapuk: `cargo xtask ci`, a érintett crate-ek tesztjei, render-leltár ellenőrzése; a teljes validáció a `cfa4-full-validation` címkével.

## 4. Felbontás PR-okra

Két kis PR, az R1.6 szerint egy téma egy PR-ban:

1. **OM-A6b-1:** a feloldás a `cfa4-render`-ben (tiszta függvény: maszkok + objektumok + médiaidő → maszkok), tesztekkel. Felület és parancs nélkül.
2. **OM-A6b-2:** a `masks.setSource` parancs, a render bekötése a motorban, arany képes és előnézet/export teszt.

Mindkét PR friss `main`-ből indul (R1.5; a #314 beolvasztva), beolvasztást nem végzek (R1.7), a kész PR „Ready for review”, és a „Gazda: …” issue-ban szerepel.

## 5. Kockázatok és nyitott pontok

- A feloldás a renderelő bemenetét bővíti az objektumlistával; a `cfa4-render` a `cfa4-project` típusait már használja, új crate-függés nem kell (ellenőrzés: `cargo xtask layers`).
- A doboz a követő eredménye, nem pontos kontúr: a maszk téglalap marad. Pontos alakot a C szakasz szegmentálása ad; a téglalap-maszk ezért elsődlegesen „doboz-maszk”, a felületen így kell nevezni.
- Több szál a médiaidő-leképezésnél (sebességváltoztatás, visszafelé játszás): a feloldás a meglévő `source_time_at`-ot használja, ahogy a követés is; sebességváltoztatott klipre külön teszt kerül.
- Becslés, mérés nélkül: az OM-A6b-1 kb. 6–10 óra, az OM-A6b-2 kb. 8–14 óra.

## 6. Döntés (2026-12-08, ubuntuokos: jóváhagyva)

Az OM-A6b lépés felkerül a tervbe a fenti hatókörrel: doboz-maszk a renderben (a követett objektumdoboz téglalap-maszkként), `masks.setSource` parancs, felület nélkül. A 2.1 működés, a 2.2 nem-célok, a 3. átvételi feltételek és a 4. PR-felbontás **jóváhagyottak**; eltérés csak újabb tervmódosítással és jóváhagyással lehet (R1.2). A munka az OM-A6b-1-gyel indul. Az eredeti terv „Változások” táblájába került sor:

> | 2026-12-08 | OM-A6b felvéve az A szakaszba (jóváhagyva): a `MaskSource::Object` maszk a renderben a követett objektumdobozt használja téglalap-maszkként, `masks.setSource` paranccsal; felület, raszteres maszk és modell nélkül. Két PR: OM-A6b-1 (feloldás a `cfa4-render`-ben), OM-A6b-2 (parancs és motor-bekötés). Részletek: `OBJECT-MASK-PLAN-001-OM-A6b-valtozas-2026-12-07.md`. |
