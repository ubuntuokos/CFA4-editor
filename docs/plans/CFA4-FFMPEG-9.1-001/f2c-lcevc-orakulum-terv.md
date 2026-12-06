# F2c – LCEVC külön sávon: FFmpeg 9.1 mint orákulum (VÉGLEGES terv)

**Dátum:** 2026-11-28 · **Állapot:** VÉGLEGES, JÓVÁHAGYVA (István, 2026-11-28 06:13: A, B1, C; véglegesítve 2026-11-29 06:19 UTC)
**Alap:** `docs/plans/CFA4-FFMPEG-9.1-001.md` F2c sora (R6), [kovetkezo-lepesek.md](kovetkezo-lepesek.md) (JÓVÁHAGYVA, 2. sor), `docs/codec-parity.md` LCEVC-sora

## Cél
A `crates/lcevc` ma az LCEVC-t csak akkor dekódolja, ha a H.264 / HEVC képekben T.35 SEI-ként jön. Ha az LCEVC külön sávban van (MP4-ben `lvc1` sáv, MPEG-TS-ben 0x36 stream type), akkor a CFA4 csak felismeri, és az alapképet játssza le. A kodek-hátralékban ez 10–20 óra (`codec-parity.md`).

Az F2c nem ezt a dekódolást csinálja meg. Az F2c **tesztanyagot és orákulumot** ad hozzá: az FFmpeg 9.1-gyel hiteles, kétsávos LCEVC-fájlokat állít elő, és ellenőrzi rajtuk, amit a CFA4 ma tud. A termékbe nem kerül semmi.

## Mit tud az FFmpeg 9.1 (a forrásból ellenőrizve)
| Képesség | Melyik verzió | Szerep az F2c-ben |
|---|---|---|
| `lvc1` sáv beolvasása és írása MP4-ben | 9.0 | MP4-tesztanyag |
| LCEVC sáv írása MPEG-TS-be (0x36, LCEVC video és linkage descriptor) | **9.1** | TS-tesztanyag (ilyen ma nincs) |
| `lcevc_merge` BSF és kétsávos LCEVC kezelése az `ffmpeg` CLI-ben | **9.1** | Az FFmpeg a két sávot párosítja, így látszik, hogy a fájl helyes |
| `-stream_group type=lcevc:st=…:st=…` | 9.0 | A két sáv összekötése íráskor |

**Fontos korlát:** az FFmpeg nem tud LCEVC-t kódolni. LCEVC-sávot csak MP4-ből vagy TS-ből olvas be, nyers LCEVC-folyamot nem. Ezért az első kétsávos fájlt nekünk kell előállítanunk, és az FFmpeg ebből ír tovább MP4-et és TS-t.

A CI FFmpeg-buildje teljes (`--disable-everything` nélkül), így a `lcevc_merge` és a TS-író benne van. A CI-ben viszont nincs libx264 / libx265 (#1125). Ezért az alapképet a saját `crates/h264enc` kódolónk készíti, így a teszt a CI-ben is fut.

## A teszt menete (új fájl: `crates/codecs/tests/lcevc_dual_track_oracle.rs`)
1. Alapkép: néhány képkocka a saját H.264-kódolóval (`crates/h264enc`).
2. LCEVC-hozzáférési egységek: ugyanazzal a módszerrel, mint a meglévő `lcevc_detect.rs` (kétszeres felskálázás, maradék nélkül).
3. **Kétsávos kiinduló MP4:** egy kis, csak a tesztben élő író rakja össze (`avc1` + `lvc1` sáv, `lvcC` konfigurációval). Lásd a **B** pontot.
4. Az FFmpeg 9.1 ebből `-c copy` és `-stream_group type=lcevc` paranccsal ír egy MP4-et (`lvc1`) és egy **MPEG-TS-t (0x36)**.
5. Ellenőrzés az FFmpeg oldalán: az `ffprobe` mindhárom fájlban LCEVC stream groupot lát, és az LCEVC-csomagok bájtra egyeznek azzal, amit beírtunk.
6. Ellenőrzés a CFA4 oldalán, a mai állapot szerint: az MP4-ben és a TS-ben is felismeri az LCEVC-sávot, és az alapkép bitre ugyanaz, mint az LCEVC nélküli fájlban.
7. A dekódolásra egy előre megírt, `#[ignore]` jelölésű teszt kerül: a kétsávos fájl dekódolt képe bitre egyezzen ugyanannak a tartalomnak a SEI-s változatával. Ez utóbbi már ma is bitre egyezik az LCEVCdec 4.3.1-gyel. Ez a teszt akkor kapcsolódik be, amikor a hátralékból a kétsávos dekódolás elkészül.
8. Kihagyás a `cfa4_testkit` szokásos mintájával, ha nincs meg az ffmpeg ≥ `CFA4_FFMPEG_MIN_VERSION` (a `packaging/ffmpeg-version.env`-ből) vagy a `lcevc_merge`. `CFA4_REQUIRE_ORACLES=1` mellett ez hiba.

## Érintett fájlok
- új: `crates/codecs/tests/lcevc_dual_track_oracle.rs`, benne a tesztben élő MP4-író (vagy egy kis `tests/common` modul)
- ha kell: `crates/testkit` (egy `bsfs_or_skip`-szerű segéd a `lcevc_merge` ellenőrzéséhez), és akkor a `render-f0a` leltár frissítése
- a terv F2c-sora: „kész” és a PR száma
- a CI-hez **nem** nyúl: a #1914 utáni FFmpeg-build már mindent tud, ami kell

Más szál fájljaihoz nem nyúl. Mivel az alapkép a saját kódolóval készül, és a CI-hez nem kell nyúlni, az F2c közvetlenül a `main`-ről indul (nem a #1914-re épül).

## Elfogadás
- A teszt zöld a 9.1-gyel, a CI-ben is, `CFA4_REQUIRE_ORACLES=1` mellett.
- Az R1 verzióellenőrzés zöld, és nincs új termékfüggőség.
- Ha a CFA4 felismerése a 9.1 által írt TS-ben vagy MP4-ben hibázik, a tesztet nem lazítom. A hibát külön jelentem, és javítási javaslatot írok (md-ben).

## Jóváhagyásra
- **A)** Az F2c ebben a formában: csak teszt és tesztanyag, a kétsávos dekódolás nélkül. Az a kodek-hátralékban marad, a szokásos döntéssel. **Javaslat: igen.**
- **B)** Ki írja a kiinduló kétsávos MP4-et?
  - **B1 (javaslat):** egy kis, csak a tesztben élő író. Gyors, és a terméket nem érinti.
  - **B2:** a `crates/isobmff` írója kapjon `lvc1`-támogatást. Ez már termékfunkció (LCEVC-export), ezért külön terv kellene hozzá.
- **C)** Az alapkép a saját `crates/h264enc` kódolóval készüljön, hogy a teszt a CI-ben libx264 nélkül is fusson. **Javaslat: igen.**

## Eredmény (2026-11-28)
PR: [#1929](https://github.com/ubuntuokos/CinemaFundArchitecture4/pull/1929), **Ready for review**, a Gazda-listán (#1910). Helyben és a CI teljes validációjában ([46112681508](https://github.com/ubuntuokos/CinemaFundArchitecture4/actions/runs/46112681508)) is zöld, `CFA4_REQUIRE_ORACLES=1` mellett: a teszt lefutott, nem hagyta ki. Csak a nem blokkoló Qt 6 GUI jobok pirosak, ezek a változtatástól függetlenek.

- Az FFmpeg a mi `lvc1` MP4-ünkből MP4-et és TS-t (0x36) ír, mindhárom fájlban LCEVC stream groupot lát, és az LCEVC NAL-ok bájtra változatlanok.
- A CFA4 mindhárom fájlban felismeri az LCEVC-t, és az alapkép bitre egyezik. **A CFA4-ben nem jött elő hiba.**
- A CLI-n az `-stream_group map=0=0` nem viszi át a csoport sávjait, ezért a parancs `type=lcevc:st=0:st=1:el_index=1:video_size=…` alakú.

**Két FFmpeg 9.1-hiba** (nem a CFA4-é, a tesztanyag megkerüli):
1. A `libavcodec/lcevc_parser.c` és a `libavformat/lcevc.c` minden nem nulla `upsample_type`-nál átlép 64 bitet (adaptive-cubic együtthatók), pedig ez csak a 4-es típusnál jár. Ezt mondja a szabvány és az FFmpeg saját CBS-olvasója is. Egyedi felbontásnál ezért rossz méretet olvasnak: a TS-ből 33536×0 jött 256×192 helyett. A valódi LCEVC-folyamok jellemzően cubic upsamplingot használnak, ezért ez a gyakorlatban is előjöhet.
2. A CBS-olvasó (amelyet a TS-író futtat) elutasítja az encoded-data blokkot, ha a jelzőbitek után nincs felületadat.

Ha szeretnéd, a két hibát jelenthetem az FFmpeg felé. Ez külső lépés, ezért csak a jóváhagyásoddal teszem meg.

## Véglegesítés (2026-11-29)
István a tervet véglegesnek jóváhagyta (2026-11-29 06:19 UTC). A rögzített döntések: A, B1, C a javaslat szerint. A két FFmpeg 9.1-hibát István döntése szerint nem jelentjük (#1931 lezárva). Fejlesztés: a #1929 kész. A main változásait 2026-11-29-én ütközés nélkül beolvasztottam az ágba, a teljes CI újrafut.
