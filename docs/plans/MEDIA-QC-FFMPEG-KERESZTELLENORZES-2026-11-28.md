# Media QC – FFmpeg-keresztellenőrzés bekötési terve

**Dátum:** 2026-11-28 · **Alap:** `main@ab6343f` · **Státusz:** a tulajdonos jóváhagyta (2026-11-28): 1. a terv X1–X4 szakaszokkal, 2. a keresztellenőrzés **kötelező**, 3. a tűréshatárok megfelelnek
**Előzmény:** a `docs/plans/MEDIA-QC-2026-10-27.md` 4.1 döntése („FFmpeg-keresztellenőrzés `NOT_RUN` a `cfa4-ffmpeg` elkészültéig”); a feltétel teljesült (ADR 0005, 1. és 2. lépés kész).

## 1. Cél

A QC saját dekóderekkel mér. Egy **független második vélemény** az FFmpeg dekódolásából azt a hibát fogja meg, amelyet a CFA4 saját dekódere és a QC közösen elnéz (például mindkettő ugyanúgy hibásan olvassa a fájlt). A jelentésben ma a `tools.ffmpeg` mindig `null`.

Nem cél: az FFmpeg lenne a QC mérőmotorja (a mérés marad a saját `cfa4-audio-dsp` és `picture`), CLI-hívás (ADR 0005 2. pont tiltja), új külső függőség.

## 2. Tervezett működés

Az FFmpeg a már meglévő, folyamaton belüli `cfa4-ffmpeg` crate-en át fut (`discover()`, `open()`), a `Settings ▸ Média-hátterek` kapcsolóját tiszteletben tartva.

| Új ellenőrzés | Mit hasonlít össze | Ítélet |
|---|---|---|
| `crosscheck.streams` | CFA4-probe és FFmpeg-`discover` streamjei: darabszám, fajta, kodek (névleképezéssel: `H.264` ↔ `h264`), méret, hangcsatornák, mintavétel | eltérés → FAIL |
| `crosscheck.duration` | a két motor időtartama, ms | ≤ 1 képkocka PASS, ≤ 2 WARN, fölötte FAIL |
| `crosscheck.frameCount` | az FFmpeg által dekódolt és a saját dekódolt képek száma | eltérés → FAIL |
| `crosscheck.loudness` | az FFmpeg által dekódolt hang integrált hangossága (a saját mérővel mérve) a QC mérésével szemben, LU | ≤ 0,1 PASS, ≤ 0,5 WARN, fölötte FAIL |

A négy azonosító a `catalog.rs`-be kerül (stabil, sosem átnevezett), a profil `[checks."crosscheck.*"]` soraival kapcsolható. A mérés itt is csak a dekódolt mintákon fut a CFA4 saját mérőjével; az FFmpeg csak mintát ad, ezért a két motor különbsége a dekóderek különbsége.

**NOT_RUN esetek (soha nem PASS):** az FFmpeg nincs a buildben (`ffmpeg` feature nélkül), ki van kapcsolva, a linkelt verzió elutasított (`Status::refusal`), a fájlt az FFmpeg nem nyitja meg (ez maga is eltérés-jelzés, a részletben), vagy megszakított futás.

## 3. Rétegek és hozzáférés (ADR 0005 szerint)

- `cfa4-qc` (L3) nem függhet az `cfa4-ffmpeg`-től (L5), a `cfa4-engine` (L4) sem. Az L5 viszont függhet az L3-tól.
- Megoldás, a meglévő `cfa4_ffmpeg::register()` mintájára: a `cfa4-qc` egy **`CrossCheck` tulajdonságot** (trait) és egy regisztrációs pontot ad (`register_crosscheck`, `Options`-ből is megadható). A `cfa4-ffmpeg` valósítja meg és regisztrálja, az alkalmazások ugyanott hívják meg, ahol ma a `cfa4_ffmpeg::register()`-t. A QC és az engine kódja nem említ FFmpeg-et, csak a tulajdonságot; a hívó nem hív háttérmotort közvetlenül.
- Az útválasztó (`cfa4-route`, `routing.toml`) kap egy `qc.crosscheck` feladatsort: sorrend `ffmpeg`, a felhasználói tábla felülírhatja.
- A jelentés `tools.ffmpeg` mezője a használt FFmpeg verzióját tölti ki, ha a keresztellenőrzés ténylegesen futott; egyébként `null`.

## 4. Profilok és verdikt

- A `crosscheck.*` ellenőrzések a beépített profilokban **kötelezőek** (a tulajdonos döntése, 2026-11-28; a javaslat opcionális volt). Következmény: FFmpeg nélküli build (a fejlesztői build alapból ilyen) minden QC-t INCOMPLETE-nek ítél, mert a kötelező ellenőrzés `NOT_RUN` (media-qc.md, Verdict 2. pont). A kiadott csomagok az FFmpeg-et tartalmazzák (ADR 0005, 4. lépés).
- Ezért a `delivery-web` és a `broadcast-ebu-r128` `version` értéke 2-re nő (új ellenőrzések; „emeld a verziót, ha határ változik”), a jelentés az új verziót és fájl-SHA-256-ot rögzíti.
- A jelentésséma `cfa4-qc-report/1` marad (csak új ellenőrzés-azonosítók és kitöltött `tools.ffmpeg`); a régi jelentések olvashatók maradnak.

## 5. Szakaszok (egymás után, egy PR-ban egy téma, nincs egymásra épülő nyitott PR)

| Szakasz | Tartalom | Kilépési feltétel |
|---|---|---|
| X1 | `cfa4-qc`: `CrossCheck` trait + regisztráció, négy új azonosító a katalógusban, ítéletlogika és `NOT_RUN`-okok, profilok v2. Hamis (teszt-) megvalósítással tesztelve, FFmpeg nélkül | eltérő hamis motor FAIL/WARN, hiányzó motor `NOT_RUN`, soha téves PASS |
| X2 | `cfa4-ffmpeg`: a trait megvalósítása; **a beépített profilok v2-re lépnek, a négy ellenőrzés kötelezően bekerül** (az X2 előtt a tulajdonos megerősíti a következményt), (`discover`, dekódolás, névleképezés), `route`-sor, alkalmazások regisztrálják, `tools.ffmpeg` kitöltés | valódi FFmpeg-gel (`--features ffmpeg`) az MP4/MOV minták egyeznek; sérült fájlnál az eltérés látszik |
| X3 | E2E (`qc_e2e.rs`) és csomagolási ellenőrzés (`f5_staged_runtime.py`): a csomagolt FFmpeg-gel a keresztellenőrzés lefut, nélküle `NOT_RUN` | minden csomagformátumon a várt eredmény |
| X4 | Dokumentáció: `media-qc.md`, `qt-gui.md` (az ablak a jelentés új sorait mutatja, kódváltozás nélkül), a terv 8. pontja | – |

Az X2 és X3 teszt az FFmpeg-gel épített jobokban fut (`cfa4-full-validation`); az alap-tesztek FFmpeg nélkül is zöldek.

## 6. Kockázatok

- **Dekóder-eltérés ≠ hiba:** két helyes dekóder is eltérhet (például lossy hang). Ezért a loudness-küszöb tágabb a mérőorákulum 0,1 LU-jánál, és a keresztellenőrzés opcionális.
- **FFmpeg-összeomlás:** a `cfa4-ffmpeg` hívásai `catch_unwind` alatt futnak; hiba esetén `NOT_RUN` és ok, nem összeomlás (AGENTS.md §0).
- **Teljesítmény:** a második dekódolás megduplázza a QC idejét, ezért opcionális, a profilban kikapcsolható, és a QC háttérfeladat marad.
- **Licenc:** nincs új kód vagy függőség; az FFmpeg GPL-3-as build, `nonfree` nélkül (ADR 0005).

## 7. Döntések (2026-11-28)

1. A terv jóváhagyva X1–X4 szakaszokkal, sorban.
2. A `crosscheck.*` kötelező a profilokban.
3. A tűréshatárok jóváhagyva (képkocka ±1/±2, loudness 0,1/0,5 LU).
