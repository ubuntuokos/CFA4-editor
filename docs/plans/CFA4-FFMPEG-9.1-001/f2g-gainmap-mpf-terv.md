# F2g – HDR gain map képek (Ultra HDR / ISO 21496-1) és JPEG MPF (VÉGLEGES terv)

**Dátum:** 2026-11-28 · **Állapot:** VÉGLEGES, JÓVÁHAGYVA (véglegesítve: István, 2026-11-29 06:22 UTC; korábban 2026-11-28 20:26 UTC: A1, B1, C1, D1, E1; 20:31 UTC: E1 helyett E3, az ISO blokk libultrahdr-portból, lásd lent)
**Alap:** `docs/plans/CFA4-FFMPEG-9.1-001.md` F2g sora (R10): „gainmap szűrő, JPEG MPF muxer/demuxer – HDR gain map képek (Ultra HDR / MPF) be- és kivitele”. F2-sorrend: F2b → F2c → F2n → F2m → F2d → **F2g** → F2h → F2i → F2e → F2a. Az F2m továbbra is vár (nincs H.264 data partitioning tétel a kodek-hátralékban), az F2d kész (#1968).

## Mi ez, röviden
A mai telefonok (Android Ultra HDR, iPhone, Samsung) és több fényképezőgép olyan JPEG-et ír, amelyben két kép van: egy normál SDR-kép és egy kis felbontású **gain map**. Egy SDR-kijelző az elsőt mutatja. Egy HDR-kijelző a gain map-pel felszorozza, és visszakapja a világosabb HDR-képet. A két képet a **JPEG MPF** (Multi-Picture Format, CIPA DC-007) tartja egy fájlban, a szorzás paraméterei pedig XMP-ben (Adobe `hdrgm`) és/vagy **ISO 21496-1** bináris blokkban vannak. Ugyanez a szerkezet adja a régi 3D-fényképezőgépek `.mpo` fájljait is (bal és jobb kép).

## Mit ad az FFmpeg 9.1 (nyilvános fejlécekből és a `-h` kimenetből)
- **`gainmap` szűrő:** egy SDR (base) és egy HDR (alternate) képből gain map-et készít; módok: `rgb`, `luma`, `maxrgb`; a paramétereket (min/max gain, gamma, offsetek, headroom) méri vagy felülírhatók.
- **`jpeg_mpf` muxer és demuxer:** több képet ír egy JPEG-be MPF-fel; olvasáskor az `.mpo`/MPF képeit külön képkockaként adja.
- **`libavutil/gain_map.h`:** `AVGainMapParams` (ISO 21496-1:2025), `AV_FRAME_DATA_GAIN_MAP_PARAMS` és `AV_PKT_DATA_GAIN_MAP_PARAMS` mellékadat, ISO 21496-1 blokk olvasása és írása.
- Első próbám (helyben, FFmpeg 9.1): a `gainmap` szűrő pontos színjelölést kér (base: sRGB, alternate: lineáris vagy PQ, plusz csúcsfényerő), és a `gainmap → jpeg_mpf` CLI-lánc nem állt össze elsőre. A működő orákulum-receptet az 1. lépés rögzíti.

## Mit csinál ma a CFA4
- A JPEG-et az `image` crate olvassa: **csak az SDR alapképet** látjuk, a gain map-et és a paramétereket eldobjuk. Ultra HDR fotóból így SDR-kép lesz.
- MPF-et / `.mpo`-t nem ismer (a `.mpo` nincs a `STILL_EXTENSIONS`-ben).
- A JPEG XL-ben a gain map dobozt (`jhgm`) csak felismerjük.
- Állókép-exportban a JPEG 8 bites SDR. HDR (PQ/HLG) kivitel csak videóra van (HEVC, AV1).

## Javasolt lépések (két PR)
**F2g-1: behozatal**
| # | Mit | Hol |
|---|---|---|
| 1 | Orákulum-recept: FFmpeg 9.1-gyel Ultra HDR / ISO 21496-1 JPEG előállítása (`gainmap` + `jpeg_mpf`) a tesztekhez, `target/fixtures/`-be, nem commitolva | `crates/media/tests` |
| 2 | Saját MPF-olvasó (CIPA DC-007, nyilvános): az MP Index IFD, a képek helye és típusa | `crates/media/src/still/` (új modul) |
| 3 | Saját gain map metaadat-olvasó: XMP `hdrgm` (Adobe Gain Map Specification, nyilvános) és ISO 21496-1 blokk (lásd **E**) | ugyanott |
| 4 | Alkalmazás: alapkép lineárisra, gain map felskálázva és visszakódolva, szorzás a megadott headroomig; az eredmény lineáris Rec. 709 / Rec. 2020 float (a CFA4 HDR-útja ezt már kezeli). A klip leírása: „Ultra HDR, headroom X stop” | `crates/media` |
| 5 | `.mpo`: az első kép nyílik meg (a második a sztereó pár jobb képe; ezt a leírás jelzi) | `crates/media` |
| 6 | Tesztek: az FFmpeg 9.1 `jpeg_mpf` demuxerével bitre egyező képrészek; a gain map-alkalmazás összevetése egy független float-számítással (ΔE00 táblázat); sérült MPF/XMP pánik nélkül | `crates/media/tests` |

**F2g-2: kivitel**
| # | Mit | Hol |
|---|---|---|
| 7 | Új állókép-formátum: „JPEG + gain map (Ultra HDR)” HDR-szekvenciából: SDR alapkép (a meglévő tone mapping), gain map saját számítással, MPF + XMP + ISO 21496-1 írás | `crates/export/src/still.rs` és új modul |
| 8 | Visszaolvasási teszt a saját olvasóval és az FFmpeg 9.1 `jpeg_mpf` demuxerével (orákulum) | `crates/export/tests` |
| 9 | Qt6 export-párbeszéd: az új formátum a menüből elérhető (szabály: minden menüs funkció elérhető legyen a menüből) | `python/cfa4_qt` |
| 10 | Dokumentáció: `file-format-parity.md`, `codec-parity.md`, a terv F2g-sora | `docs/` |

Ami kimarad: HEIF/AVIF gain map (külön tétel, ha kell), JPEG XL `jhgm` alkalmazása (a JXL-terv része), sztereó 3D-szerkesztés az `.mpo` két képével.

## Jóváhagyásra
- **A) Saját kód vagy FFmpeg-háttér?**
  - **A1 (javaslat):** saját Rust-kód nyilvános specifikációkból (Rust first), az FFmpeg 9.1 csak orákulum. Az MPF és a gain map-szorzás egyszerű, nem éri meg az FFmpeg-hátteret kötelezővé tenni egy JPEG megnyitásához.
  - **A2:** az FFmpeg-háttéren át (mint az RW2-nél). Gyorsabb, de FFmpeg nélkül az Ultra HDR fotó SDR maradna.
- **B) Terjedelem:** **B1 (javaslat):** mindkét PR (behozatal, majd kivitel), egymás után. **B2:** most csak a behozatal.
- **C) Behozatalkor melyik változat?** **C1 (javaslat):** a HDR (alternate) változat, teljes headroommal, lineáris floatként; SDR-szekvenciában a meglévő HDR→SDR kezelés dönt. **C2:** az SDR alapkép marad, a gain map csak forrásbeállítással kapcsolható be.
- **D) Tesztanyag:** **D1 (javaslat):** csak FFmpeg 9.1-gyel CI-ben előállított minták, plusz a saját író visszaolvasása; letöltés nincs. **D2:** emellett nyilvános (CC0) Ultra HDR telefonos minták rögzített SHA-256-tal.
- **E) Az ISO 21496-1 szövege:** az ISO-szabvány fizetős. Az Adobe Gain Map Specification és a Google Ultra HDR v1.1 leírás nyilvános, és az XMP-utat teljesen leírja. **E1 (javaslat):** az XMP-utat az első körben saját kóddal, az ISO bináris blokkot akkor, ha a szabvány szövege rendelkezésre áll (a te privát tárhelyedről, a szabályok szerint nem commitolva); addig a csak ISO-blokkos fájl SDR-ként nyílik meg, figyelmeztetéssel. **E2:** az ISO blokkot az FFmpeg nyilvános fejlécének mezőleírásából olvassuk (clean-room szempontból vitatható, ezért nem javaslom).

## Ütközés
Indulás előtt megnézem a nyitott PR-okat a `crates/media/src/still*`, `crates/export/src/still.rs`, a Qt export-párbeszéd és a `docs/file-format-parity.md` fájlokra; ha van, a sorbanállási szabály szerint várok vagy a gazdával egyeztetek.

## Elfogadás
- `cargo xtask ci` és a workspace-tesztek zöldek, az FFmpeg-orákulumos tesztek `CFA4_REQUIRE_ORACLES=1` mellett is.
- Egy Ultra HDR JPEG a CFA4-ben HDR-ként nyílik meg (C1 esetén), és a saját exportunk visszaolvasva ugyanazt adja.
- Nincs új termékfüggőség; a rétegszabály nem sérül.

## Becslés
F2g-1: kb. 8–12 óra. F2g-2: kb. 8–12 óra (a Qt-párbeszéddel).

## Munkanapló (F2g-1)
- **2026-11-28, orákulum-recept megvan** (a teljes FFmpeg 9.1 build kell; a minimál buildben nincs `split`/`geq`/`gainmap`/`jpeg_mpf`):
  `ffmpeg -f lavfi -i testsrc2=s=320x240:d=1 -/filter_complex graph.txt -map "[o]" -map "[g]" -stream_group type=gain_map:st=1:st=0 -frames:v 1 -c:v mjpeg -f jpeg_mpf out.jpg`,
  ahol a gráf: base = sRGB-jelölt `gbrpf32le`, alternate = base×3 `geq`-gel és `color_trc=linear`, `gainmap=alt_nits=1000`, mindkét kimenet `yuvj444p`. A csoportban a gain map stream az első (`st=1:st=0`).
- **A kimenet szerkezete:** két JPEG (MPF APP2 az elsőben), mindkettőben ISO 21496-1 APP2 (`urn:iso:std:iso:ts:21496:-1`); a paraméterek a gain map képében. **XMP `hdrgm` nincs benne.** Az `ffprobe -show_frames` kiírja a gain map paramétereit (racionális számként).
- **ISO 21496-1 szöveg:** István 2026-11-28-án feltöltött egy PDF-et, de az csak a 4 oldalas nyilvános előnézet (borító, tartalomjegyzék, előszó); az 5. fejezet (metaadat) és a C melléklet (tárolás) nincs benne. Az E1 így marad: a csak ISO-blokkos fájl SDR-ként nyílik, figyelmeztetéssel. Az előszó szerint az ISO-hoz szabadalmi bejelentés érkezett a szabvánnyal kapcsolatban.
- **Következmény a tesztekre (D1-en belül):** az XMP-út orákulum-mintáját úgy készítem, hogy az FFmpeg által írt fájlba saját kóddal XMP `hdrgm` APP1-et teszek az `ffprobe` által kiírt paraméterekkel (fekete dobozként használt orákulum, letöltés nincs). Az alkalmazás eredményét az FFmpeg által kiírt paraméterekből számolt független float-képpel vetem össze.

## Módosítás: az ISO 21496-1 blokk forrása (E3) – JÓVÁHAGYVA (István, 2026-11-28 20:31 UTC: „F2g … javaslataid jóváhagyom”, a javasolt E3 = libultrahdr-port)
István két linket küldött (Greg Benz cikke, mpv #18072). Egyik sem tartalmazza az ISO blokk bájt-felépítését. A cikk szerint a mai fájlok (Lightroom, Web Sharp Pro, Apple, Chrome) nagy része ISO-blokkos, sokszor XMP nélkül, tehát E1 mellett ezek SDR-ként nyílnának. Az mpv-jegy két nyílt forrású referencia-implementációt nevez meg.

Az AGENTS.md §2 megengedi a portolást, ha a licenc a `docs/licensing.md` §3 szerint engedett, és a port bekerül az átvett kód nyilvántartásába:
- **E3 (javaslat):** az ISO 21496-1 blokk olvasását (és az F2g-2-ben az írását) a Google **libultrahdr** (Apache-2.0, a JPEG Ultra HDR referencia-implementációja) megfelelő részéből portoljuk Rustra. Az Apache-2.0 GPL-3-mal kompatibilis, a §3 táblázatban engedett. A NOTICE szövegét megtartjuk, és a portot bejegyezzük az átvett kód nyilvántartásába. Az FFmpeg 9.1 marad az orákulum: a saját olvasónk paramétereinek egyezniük kell az `ffprobe` kiírásával.
- **E3b:** ugyanez a libavif-ből (BSD-2-Clause). Ott a blokk az AVIF `tmap` dobozban van, de a mezők ugyanazok.
- **E1 marad:** megvárjuk a teljes ISO-szöveget. Addig a csak ISO-blokkos fájl SDR + figyelmeztetés.

Nem javaslom az `imazen/ultrahdr` Rust-portot: a licencét nem ellenőriztem, és az imazen több projektje AGPL/kereskedelmi kettős licencű. Az ISO előszava szerint a szabványhoz szabadalmi bejelentés érkezett. Ez minden úton ugyanúgy érint, a forrás megválasztása nem változtat rajta.

Amíg döntesz, az ISO-tól független részeken (MPF-olvasó, XMP `hdrgm`, gain map-alkalmazás) dolgozom.

## Eredmény (F2g-1)
- **PR #1992** (a main-ből), **Ready for review**, felírva a Gazda-jegyre (#1910). Teljes CI zöld (dispatch 46190758533, head 80db5c8; csak a nem blokkoló Qt GUI jobok pirosak).
- Új modul: `crates/media/src/still/gainmap.rs` + `gainmap/{jpeg,iso,xmp,tests}.rs`, orákulumteszt: `crates/media/tests/gainmap_oracle.rs`.
- Orákulum-eredmény: az MPF-képek bitre egyeznek az FFmpeg `jpeg_mpf` demuxerével, a paraméterek egyeznek az `ffprobe`-bal. A HDR-kép az FFmpeg dekódolásához képest: átlagos relatív hiba 0,00058, ΔE00 átlag 0,022, a képpontok 0,7%-a 1 fölött (a két JPEG-dekóder éleknél legfeljebb 3 kódértékkel tér el). Azonos dekóderrel ΔE00 = 0. Az XMP-út ugyanazt adja, mint az ISO-út.
- Ami kimaradt (és a PR-ban is jelezve): az alternate színtérben alkalmazandó gain map most a base színterében fut, ICC-profil és az Apple régi gain map formája nincs.

## Eredmény (F2g-2, kivitel)
- Új állókép-formátum: File ▸ Export ▸ Frame ▸ „JPEG + gain map (Ultra HDR)” (Qt6 és egui, azonosító `ultrahdr`, kiterjesztés `.jpg`, csak 8 bit).
- Számítás (`crates/export/src/still_gainmap.rs`): headroom = log2(csúcs), legfeljebb 6 stop; SDR alap BT.2390 tónusleképezéssel, sRGB-ben, q95 JPEG; 3 csatornás gain map (a visszafejtett alapból számolva, csatornánkénti min/max). Az egycsatornás változat túl pontatlan volt (átlagos relatív hiba 0,013), ezért 3 csatorna.
- Író (`crates/media/src/still/gainmap/write.rs`, `iso::write`): a gain map képben XMP `hdrgm` + teljes ISO 21496-1 blokk, az elsődleges képben MPF-index, XMP GContainer-könyvtár és csak verziós ISO blokk, az FFmpeg `jpeg_mpf` és az Ultra HDR v1.1 elrendezése szerint.
- Ellenőrzés: visszaolvasás a saját olvasóval (átlagos relatív hiba 0,0071, legrosszabb 0,058); FFmpeg stream copy bitre egyezik a mi MPF-bejegyzéseinkkel, az FFmpeg mindkét képet dekódolja, az `ffprobe` „Gain Map” csoportot lát, a headroom és a min/max egyezik (`crates/export/tests/ultrahdr_oracle.rs`). Qt-teszt: a formátum elérhető a menüből.
- Nincs benne: képsorozat-export gain mappal, 10 bites alap, ICC-profil.
- **PR #2055** (a #1992-re épül, a #1992 után olvasztandó), **Ready for review**, felírva a Gazda-jegyre (#1910). Teljes CI zöld (dispatch 46207486021, head fc21876; csak a nem blokkoló Qt GUI jobok pirosak).

## Véglegesítés (2026-11-29)
A javaslatokat István elfogadta, és a tervet véglegesnek jóváhagyta (2026-11-29 06:22 UTC). Ami a jóváhagyással rögzített:
- **A1:** saját Rust kód, az FFmpeg csak orákulum.
- **B1:** két PR. F2g-1 (behozatal): #1992. F2g-2 (kivitel): #2055, amely a #1992-re épül, ezért azt kell előbb olvasztani.
- **C1:** behozatalkor a HDR-változat nyílik meg, lineáris floatként.
- **D1:** csak FFmpeg-gel előállított tesztminták, letöltés nélkül.
- **E3 (E1 helyett):** az ISO 21496-1 blokk olvasása és írása a libultrahdr-ből portolva (MIT vagy Apache-2.0), bejegyezve az átvett kód nyilvántartásába.
- **A „Nincs benne” pontok** a hátralékba kerülnek, külön döntéssel: az alternate színtérben alkalmazott gain map, ICC-profil, az Apple régi gain map formája, képsorozat-export gain mappal, 10 bites alap.

Fejlesztés: mindkét PR kész. A main változásai miatt 2026-11-29-én ütközés volt bennük (csak a generált `call-graph.md`). Újragenerálással feloldottam, a teljes CI újrafut.
