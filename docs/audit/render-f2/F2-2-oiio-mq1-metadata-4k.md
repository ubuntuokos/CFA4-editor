# F2-2: OpenImageIO MQ-1, metaadat-megőrzés és 4K-méretű EXR-olvasás (H-OIIO-1 folytatása)

**Dátum:** 2026-12-12 · **Állapot:** JÓVÁHAGYVA (István, 2026-12-12), változatlan tartalommal. A 2. szakasz OCIO-azonosítós kérdése (az előregisztráció módosítása) külön, kifejezett döntésre vár.
**Jelleg:** az F2-preregistration.md 1. szakaszának (OpenImageIO) kiegészítő mérései; az előregisztrációt nem módosítja. Az F2-1 jelentés (beolvasztva, #505) javítása: az OpenImageIO verziója **3.2.3.0** volt, nem 3.2.2.

## 1. MQ-1 (≥ 16 bit lebegő köztes pontosság) az OIIO-val
**Módszer:** ugyanaz a három rétegű, tartományon kívüli értékeket (−0,2 … 4,0) tartalmazó fixture és ugyanaz a küszöb, mint az F2-0 mérőnél (`cfa4_golden::range_meter`): premultiplikált lineáris RGBA, Normal over, `f64` igazság, tűrés = 8 ulp `max(1, |igazság|)`-ra. A fixture 256×128-as, a képleteket Pythonban újraírtam (nem a Rust mérő futott), ezért az eredmény az OIIO oldalon érvényes, a CFA4 alapvonalával (F2-0) számszerűen nem azonos mintán készült. A kompozit az `ImageBufAlgo.over` hívás.

| Eset | Legnagyobb hiba | Tűrés | Tartományon kívüli minta | MQ-1 |
|---|---|---|---|---|
| `over`, f32 memóriában | 4,6e-7 | 1,9e-6 | 61 726 | **PASS** |
| `over`, minden réteg f32 EXR round-trippel | 4,6e-7 | 1,9e-6 | 61 726 | **PASS** |
| minden réteg f16 EXR round-trippel (tájékoztató) | 2,5e-3 | 1,9e-6 | 61 726 | FAIL (várható, f16) |
| önteszt: 8 bites kvantálás | 1,64 | 1,9e-6 | – | FAIL (a mérő érzékeny) |
| önteszt: 16 bites egész kvantálás | 1,64 | 1,9e-6 | – | FAIL (a mérő érzékeny) |

**Értelmezés:** az OIIO f32 úton nem vág és nem kvantál: a tartományon kívüli értékek megmaradnak, a hiba az f32-kerekítési határon belül van. Az MQ-1 az OIIO EXR-útjára és kompozitjára **teljesül f32 munkaformátummal**. Az f16 EXR köztes tárolás nem teljesíti (ezt a CFA4-nek sem szabad köztes formátumként használnia). Ez nem azt mondja ki, hogy az OIIO kompozitja minden módban helyes: csak a Normal over-t mértem.

## 2. Metaadat-megőrzés (EXR írás, majd olvasás, OIIO 3.2.3.0)
Egy 5 csatornás (R, G, B, A, `depth.Z`) PIZ fájl, eltolt adatablakkal, külön megjelenítési ablakkal és attribútumokkal:

| Elem | Megmaradt |
|---|---|
| csatornanevek (`depth.Z` is) | igen |
| adatablak (eltolás, méret) | igen |
| megjelenítési ablak | igen |
| `chromaticities` | igen |
| `smpte:TimeCode` | igen |
| egyedi szöveges attribútum (`Artist`) | igen |
| OCIO-azonosító (`oiio:ColorSpace`) | **névben nem, értelemben igen:** az `ACEScg` név az OIIO 3.2-ben a `colorInteropID` szerint `lin_ap1_scene` azonosítóként tárolódik és olvasódik vissza |

Az előregisztrált küszöb (100%, kulcsok egyezése) szó szerint **nem teljesül** az OCIO-azonosítóra: a kulcs és az érték átíródik az interop-azonosítóra. Ez döntést kér: elfogadható-e, hogy az OCIO-nevet a CFA4 az interop-azonosítóból képezi vissza (ADR 0003 A2 színkezelés), vagy a kulcsegyezés a mérce. Javaslatom az előbbi, de ez az előregisztráció módosítása lenne, ezért a tiéd (új, jelölt verziójú melléklettel, a mérés előtt).

## 3. 4K-méretű (4096×2160, 3 csatorna, f32) EXR-olvasás
Ugyanaz a módszer, mint az F2-1-ben (medián, 12 futás, bootstrap CI), kép: ramp + 4× csúcsfény + zaj (a 640×360-as fixture nagyított változata). Nem a `dci_4k24_12bit_p3` videófixture, hanem külön EXR.

| Tömörítés | CFA4 ms | OIIO ms | OIIO gyorsulás | CI95 | Pixelhiba | Küszöb (≥ 1,2×, CI ≥ 1,0×) |
|---|---|---|---|---|---|---|
| none | 39,6 | 44,0 | 0,90× | 0,79–0,93 | 0 | nem teljesül |
| rle | 39,2 | 51,0 | 0,77× | 0,76–0,78 | 0 | nem teljesül |
| zips | 171,0 | 123,3 | 1,39× | 1,37–1,43 | 0 | **teljesül** |
| zip | 187,4 | 141,1 | 1,33× | 1,27–1,37 | 0 | **teljesül** |
| piz | 423,9 | 185,1 | 2,29× | 2,25–2,33 | 0 | **teljesül** |
| pxr24 | 146,2 | 86,5 | 1,69× | 1,67–1,73 | 0 | **teljesül** |
| b44 | elutasítja | 47,9 | – | – | – | lefedettségi előny |
| dwaa | elutasítja | 86,2 | – | – | – | lefedettségi előny |

**Értelmezés:** nagy képen a tömörített formák mindegyikén (ZIPS, ZIP, PIZ, PXR24) teljesül a sebességküszöb (1,33–2,29×); a tömörítetlen és az RLE a CFA4 olvasóján nem lassabb, ott nincs előny. Az arányok kisebbek, mint a kis képen (ZIP 2,05× → 1,33×), mert 4K-n a memóriamásolás aránya nő; a nagyságrend (≥ 1,3×) a PIZ-en és PXR24-en stabil.

## 4. Összegzés a H-OIIO-1-hez (nem D1-döntés)
- Lefedettség: B44, B44A, DWAA, DWAB csak az OIIO-val olvasható (F2-1, megerősítve 4K-n b44 és dwaa).
- Pixelhűség: 0 eltérés a közös formátumokon, 640×360-on és 4K-n.
- Sebesség: küszöb teljesül ZIP, PIZ, PXR24 (és 4K-n ZIPS) tömörítésen.
- MQ-1: teljesül f32 úton.
- Metaadat: 6/7 elem kulcs- és értékazonos, az OCIO-azonosító interop-azonosítóként marad meg (döntés kell, lásd 2.).
- **Hátra van:** MQ-3 (DCI-P3/X'Y'Z' konverzió), MQ-4 (alfa), MQ-8 (lineáris fényű blend) az OIIO-ra; a veszteséges tömörítések tűrésének rögzítése és a B44/DWA pixelhűsége; multi-part/tiled; referenciagépes futás (AC-16, PENDING). Utána a VapourSynth (H-VS-1…4).

## 5. Korlátok
4 magos felhő-konténer, nem referenciagép; az OIIO Python-kötésen át fut; a CFA4 `decode` színkezelést is végez, az OIIO nyers pixelt ad (itt Rec.709 lineáris fájlok, ezért 0 eltérés); az MQ-1 fixture kisebb, mint az F2-0-é; a 4K kép szintetikus.

## Reprodukálás
POC-kód nem kerül a repóba. Projektmappa: `render-f2/f2_oiio_mq1_meta.py` (MQ-1 és metaadat), `render-f2/f2_oiio_bench.py` (sebesség, a 4K-hoz 12 futásra állítva), `render-f2/f2_2_result_4k.tsv`.
