# F2-1: OpenImageIO EXR-olvasás a CFA4 saját olvasójához képest (H-OIIO-1, sebesség és lefedettség)

**Dátum:** 2026-12-11 · **Állapot:** JÓVÁHAGYVA (István, 2026-12-11), változatlan tartalommal a `docs/audit/render-f2/` alatt (R1.14a).
**Jelleg:** az F2-preregistration.md 1. szakaszának (OpenImageIO) első mérése. A küszöböket az előregisztráció rögzíti (2026-11-23 20:14), ez a dokumentum azokat nem módosítja.

## Mit mértem
- **Fixture:** `render_f2_exr_fixtures.py` (640×360, 32 bit float RGBA, fix mag, 10 tömörítés), a `target/fixtures/render-f2/` alatt.
- **CFA4:** `cfa4_media::still::exr::decode` (release), 30 futás tömörítésenként, a lebegőpontos kocka visszaadásáig (a `to_linear_f32` konverzió a pixelhűség-ellenőrzéshez külön, az időmérésen kívül).
- **OpenImageIO 3.2.2** (Python, külön venv, Python 3.13): `ImageInput.open` + `read_image("float")`, 30 futás tömörítésenként. Az FFmpeg-plugin nincs használatban (A7).
- **Statisztika:** a gyorsulás a mediánok hányadosa (CFA4 idő / OIIO idő), 95%-os bootstrap konfidenciaintervallum (5000 újramintavétel, fix mag).
- **Küszöb (előregisztrált):** gyorsulás ≥ 1,2×, a CI alsó határa ≥ 1,0×.

## Eredmény
| Tömörítés | CFA4 ms | OIIO ms | OIIO gyorsulás | CI95 | Pixelhiba CFA4 vs OIIO (RGB) | Küszöb |
|---|---|---|---|---|---|---|
| none | 1,20 | 1,26 | 0,95× | 0,89–1,00 | 0 | nem teljesül |
| rle | 1,11 | 1,29 | 0,86× | 0,81–0,91 | 0 | nem teljesül |
| zips | 1,58 | 1,66 | 0,95× | 0,89–1,00 | 0 | nem teljesül |
| zip | 5,34 | 2,61 | 2,05× | 2,00–2,10 | 0 | **teljesül** |
| piz | 15,69 | 6,10 | 2,57× | 2,46–2,62 | 0 | **teljesül** |
| pxr24 | 4,20 | 1,80 | 2,33× | 2,27–2,44 | 0 | **teljesül** |
| b44 | elutasítja | 0,70 | – | – | – | lefedettségi előny |
| b44a | elutasítja | 0,64 | – | – | – | lefedettségi előny |
| dwaa | elutasítja | 1,76 | – | – | – | lefedettségi előny |
| dwab | elutasítja | 4,10 | – | – | – | lefedettségi előny |

## Értelmezés
1. **Lefedettség (H-OIIO-1 első fele): igazolva.** A CFA4 EXR-olvasója a B44, B44A, DWAA és DWAB tömörítést „nem támogatott” hibával elutasítja (ezt a modul dokumentációja is kimondja), az OIIO mind a négyet olvassa.
2. **Pixelhűség: a CFA4 és az OIIO által is olvasott formátumokon 0 eltérés (bitazonos).** A veszteséges tömörítések tűrése a veszteségmentes baseline-ból még rögzítendő (az előregisztráció 3. pontja szerint, a mérés előtt); a B44/DWA pixelhűsége ebben a körben nem mérhető, mert nincs CFA4-oldali összehasonlítandó kép.
3. **Sebesség:** a három nagyobb számításigényű tömörítésen (ZIP, PIZ, PXR24) az OIIO ≥ 2× gyorsabb, a küszöb teljesül. A tömörítetlen, RLE és ZIPS esetben nincs előny (a CI-k alatta vannak az 1,0×-nak), ami várható: ott a fájl-I/O és a másolás dominál.
4. **Következtetés (nem D1-döntés):** a H-OIIO-1 lefedettségi és sebességi előnye ebben a mérésben megvan, az MQ-1 és a metaadat-megőrzés (csatornanevek, adatablak, OCIO-azonosító) viszont még nincs mérve; kilépési feltételhez mindkettő kell.

## Korlátok (őszintén)
- **Nem referenciagép:** a mérés 4 magos felhő-konténeren futott, a gépközi zaj és az AC-16 küszöb PENDING a referenciagépig (az előregisztráció szerint). Az arányok irányadók, a milliszekundumos értékek nem.
- **Egy kis kép** (640×360), ezért a fájl-I/O és az indítási költség aránya nagy; 4K DCI-képen az arány eltérhet. A `dci_4k24_12bit_p3` mérése következik.
- **Python-hívás:** az OIIO oldal Python-kötésen át fut (a hívási többlet az OIIO ellen szól); a CFA4 oldal Rust-hívás. Natív C++ vagy worker-folyamatos hívás költsége külön mérendő (C0 Frame ABI).
- A CFA4 `decode` a színkezelést is elvégzi (kromaticitás-átalakítás, premultiplikált alfa), az OIIO nyers pixelt ad; a pixelhiba 0 ezen a fixture-ön, de ez nem bizonyítja ugyanezt más kromaticitású fájlon.
- Írási oldal, multi-part és tiles nincs mérve.

## Reprodukálás
POC-kód nem került a repóba. A mérőeszközök a projektmappában: `render-f2/f2_oiio_bench.py` (OIIO oldal, bootstrap, pixelhiba), a CFA4 oldal egy 30 soros, eldobható Rust-példa volt (`cfa4_media::still::exr::decode` időzítése); a nyers CFA4 idők: `f2_1_cfa4_raw_ms.tsv`, összesítés: `f2_1_result.tsv`.

## Következő lépések (javaslat)
1. MQ-1, metaadat-megőrzés (kulcsok egyezése) és 4K DCI-fixture mérése OIIO-val.
2. A veszteséges tolerancia rögzítése a baseline-ból, utána a B44/DWA pixelhűség mérése (OIIO-n belüli round-trip).
3. Utána a VapourSynth (H-VS-1…4) következik.
