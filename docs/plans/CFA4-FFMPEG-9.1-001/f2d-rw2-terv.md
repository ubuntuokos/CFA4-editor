# F2d – Panasonic RW2 megnyitása az FFmpeg 9.1-háttéren át (VÉGLEGES terv)

**Dátum:** 2026-11-28 · **Állapot:** VÉGLEGES, JÓVÁHAGYVA (István, 2026-11-28 07:51 UTC: A, B1, C1 a javaslat szerint; véglegesítve 2026-11-29 06:20 UTC: „javaslatai elfogadva … a tervet jóváhagyom véglegesítsd és mehet a fejlesztése”)
**Alap:** `docs/plans/CFA4-FFMPEG-9.1-001.md` F2d sora (R10) és D3 döntése: „Előbb FFmpeg-háttér (F2d); saját dekóder a kamera-RAW hátralékkal együtt, külön tervben”. Lásd még: [kovetkezo-lepesek.md](kovetkezo-lepesek.md), F2-sorrend.

**Miért az F2d jön, és nem az F2m:** az F2m (H.264 data partitioning) feltétele, hogy a dekódertámogatás bekerüljön a kodek-hátralékba. A `docs/codec-parity.md` ma nem tartalmaz ilyen tételt, ezért az F2m vár, és a sorrendben a következő rész az F2d.

## Mit ad az FFmpeg 9.1 (a nyilvános API-ból és a Changelogból)
- Új `rw2` dekóder („Panasonic RW2”, LGPL) és `image_rw2_pipe` demuxer. Egy `.rw2` fájl egy képkockás videóként nyílik meg.
- A kimenet **nyers Bayer-mozaik**, 16 bites (`bayer_rggb16` / `grbg16` / `gbrg16` / `bggr16`). Ez még nem kész kép.
- Képkockánként új mellékadat, `AV_FRAME_DATA_RAW_COLOR_PARAMS` (`libavutil/raw_color_params.h`): a fekete- és a fehérszint, a felvételkori fehéregyensúly (`wb_red`, `wb_blue`), és a színhőmérséklet, ha a fájl megadja.
- Ezen felül EXIF-mellékadat (kameratípus) és elforgatási mátrix (álló kép).
- **Fontos korlát:** az API leírása szerint az RW2-fájlban **nincs kameramátrix**. A fehéregyensúly és a debayer után a kamera RGB-jéhez kameratípusonként külön színprofil kellene. Lásd a **B** pontot.

A dekóder forrását nem olvasom. Ha egyszer saját RW2-dekóder készül (D3), annak tisztán kell maradnia (`AGENTS.md` §2). Ezért csak a nyilvános fejlécfájlokat és a Changelogot használom.

## Mit csinálna ma a CFA4 egy RW2-vel
- A `.rw2` nincs benne a `STILL_EXTENSIONS` listában (`crates/media/src/lib.rs`), ezért az importálás fájlszűrője nem kínálja fel.
- Ha mégis eljut az FFmpeg-háttérhez, akkor a `crates/ffmpeg` minden nem Y'CbCr formátumot 8 bites RGBA-ra alakít (`source.rs`). A Bayer-mozaikot így az swscale egyszerű debayere bontaná ki, fehéregyensúly és színkezelés nélkül, ráadásul 8 bitre csonkolva. Ez zöldes, hamis színű, sávos kép lenne.

## Cél
A CFA4 egy RW2-fotót **helyes színekkel, lineáris float képként** nyisson meg az FFmpeg-háttéren át. A debayer és a színkezelés a már meglévő, saját `crates/dng` csővezetékével történjen (Malvar–He–Cutler, fehéregyensúly, színmodell). Így ugyanaz a minőség jut az RW2-nek, mint a DNG-nek, és a nyers adatot csak az FFmpeg olvassa.

## Lépések (egy PR)
| # | Mit | Hol |
|---|---|---|
| 1 | **Közös előhívó a `cfa4-dng`-ben:** egy nyilvános `develop_cfa(mosaic, pattern, black, white, wb, profile)` függvény a meglévő csővezetékből. A DNG-útvonal ezt hívja, és bitre ugyanazt adja, mint eddig (a meglévő tesztek változatlanul zöldek) | `crates/dng` |
| 2 | **Bayer-kimenet az FFmpeg-forrásban:** a `bayer_*16` formátumot a forrás natívan, 16 biten kéri, nem RGBA-ként. A `RAW_COLOR_PARAMS` mellékadatot beolvassa, majd az 1. lépés függvényével lineáris Rec. 709 floatot ad az engine-nek. Az elforgatási mátrixot alkalmazza, a kameratípust az EXIF-ből veszi | `crates/ffmpeg/src/source.rs` (a kötésekben a 9.1-es fejlécekből generált `ffi`) |
| 3 | **Színprofil:** lásd a **B** pontot | `crates/dng`, `crates/ffmpeg` |
| 4 | **Beépítés:** az `rw2` bekerül a `STILL_EXTENSIONS`-be. A natív állókép-nyitók elutasítják, így az FFmpeg-tartalékhoz kerül. FFmpeg nélkül érthető hibaüzenet jön: „Az RW2-höz az FFmpeg-háttér kell”, összeomlás nélkül. Új sor a kodekkatalógusban (`cfa4-cli codecs`: „Panasonic RW2”, FFmpeg) és a `docs/camera-raw.md`-ben | `crates/media`, `apps/cfa4-cli/src/codecs_cmd.rs`, `docs/` |
| 5 | **Tesztek:** lásd a **C** pontot. A mozaik bitre egyezik a `ffmpeg -f rawvideo -pix_fmt bayer_*16le` kimenetével. A fehér- és feketeszint, valamint a fehéregyensúly egyezik az `ffprobe -show_frames` mellékadatával. Az előhívott képet összevetjük a fájlba ágyazott JPEG-előnézettel (CIEDE2000 ΔE a `cfa4-metrics`-szel), az eredmény táblázatba kerül, küszöb nélkül. Sérült és csonka RW2-n nincs pánik | `crates/ffmpeg/tests` |
| 6 | Dokumentáció: a terv F2d-sora („kész”), a `crates/ffmpeg` és a `crates/dng` README-je, `codec-parity.md` / `camera-raw.md` | `docs/` |

Ami kimarad:
- **Saját RW2-dekóder** (D3, külön terv a kamera-RAW hátralékkal).
- **RW2-írás:** a CFA4 nem ír kamera-RAW-t.
- **Állítható RAW-beállítások** a klipen (fehéregyensúly, expozíció, debayer-minőség). Ez a `camera-raw.md` közös követelménye, és a Source Settings paranccsal jön, ha több RAW-formátum is lesz. Most a felvételkori értékek érvényesek.

## Ütközés
Indulás előtt megnézem, van-e nyitott PR a `crates/ffmpeg/src/source.rs`, a `crates/dng`, a `crates/media/src/lib.rs`, a `codecs_cmd.rs` vagy a `docs/camera-raw.md` fájlra. Ha van, a sorbanállási szabály szerint megvárom, vagy a gazdával egyeztetek (`docs/coordination.md` §2.8).

## Elfogadás
- `cargo xtask ci` és a workspace-tesztek zöldek. Az FFmpeg-es tesztek zöldek a 9.1-gyel, `CFA4_REQUIRE_ORACLES=1` mellett.
- A DNG-kimenet bájtra változatlan.
- Nincs új termékfüggőség, a rétegszabály nem sérül: a `cfa4-dng` L0 marad, a `cfa4-ffmpeg` (L5) hívja.
- Az RW2-kép a Qt6 GUI-ban is megnyílik. Ezt a `--smoke --screenshot` paranccsal nézem meg.

## Becslés
Kb. 6–9 óra: előhívó-API 1–2 óra, FFmpeg-forrás 2–3 óra, profil 1–2 óra, tesztek és dokumentáció 2 óra.

## Jóváhagyásra
- **A)** Az F2d ebben a formában (1–6. lépés, saját dekóder és RAW-beállítások nélkül). **Javaslat: igen.**
- **B)** Honnan jöjjön a színprofil, mivel az RW2-ben nincs kameramátrix?
  - **B1 (javaslat):** a felhasználó által telepített **DCP-profil**. Ez az Adobe ingyenes DNG Converterével jár. Ugyanazokat a ColorMatrix- és ForwardMatrix-mezőket tartalmazza, amelyeket a `crates/dng` már ért, így olcsó. A profilt nem tesszük a repóba, és nem töltjük le automatikusan. Ha a profil nincs meg, a kép fehéregyensúllyal és debayerrel jön, a kamera RGB-jét közelítően Rec. 709-ként kezeljük, és a klip „közelítő színek” figyelmeztetést kap.
  - **B2:** csak fehéregyensúly és debayer, profil nélkül. Egyszerűbb, de a színek kameránként eltérnek.
  - **B3:** kameramátrix-táblázat a repóban. Nem javaslom: nincs olyan nyilvános forrás, amelynek a licence és az eredete (clean-room) tiszta. A dcraw és a LibRaw táblái az Adobe adataiból származnak.
- **C)** Tesztanyag. Az FFmpeg nem tud RW2-t írni, szintetikus RW2-t pedig csak a formátum visszafejtett leírásából lehetne készíteni, ami a későbbi saját dekódert (D3) beszennyezné.
  - **C1 (javaslat):** nyilvános, CC0 licencű RW2-minták a raw.pixls.us archívumból, 2–3 kameratípus. Egy szkript rögzített SHA-256-tal letölti őket a `target/fixtures/`-be, és nem kerülnek a repóba. A CI letölti őket. Helyben, ha nincsenek meg, a teszt kihagy, `CFA4_REQUIRE_ORACLES=1` mellett hibával. A licencet indulás előtt fájlonként ellenőrzöm.
  - **C2:** a saját fényképezőgéped RW2-fájljai, csak helyben. Ez fizikai teszt lenne, és bekerülne a `deferred-physical-tests.md`-be. A CI-ben nem futna.

## Megjegyzés
A terv F2d-sora a #345-re és a #383-ra hivatkozik. Ezek mást tárgyalnak: a #345 a `cfa4-metrics` PR, a #383 egy Gazda-issue. Az F2d lezárásakor a sort javítom.

## Eredmény (2026-11-28)
- PR: [#1968](https://github.com/ubuntuokos/CinemaFundArchitecture4/pull/1968), **Ready for review**, felvéve a #1910-es Gazda-listára (2026-11-28 10:56 UTC). Teljes CI: [run 46128033387](https://github.com/ubuntuokos/CinemaFundArchitecture4/actions/runs/46128033387) (head a2c71cd); minden blokkoló job zöld, az új `ffmpeg-backend` is, csak a két nem blokkoló Qt GUI job piros.
- Az új CI-jobban a régi `source.rs`-tesztek közül kettő libx264 / libx265 kódolót kér, amely a base buildben nincs meg (csak a restricted buildben). Ezek ott kihagyással futnak; az RW2- és az egységtesztek kihagyás nélkül.
- Eltérés a tervtől: az RW2 külön modulba került (`crates/ffmpeg/src/rw2.rs`), nem a `source.rs`-be, mert az állóképet a mozgóképforrás nem tudja megnyitni. Az 1. lépés függvénye `develop_mosaic` néven készült; a DNG-út változatlan, és a teszt bitre egyezést mutat vele.
- A fekete- és fehérszintet, valamint a fehéregyensúlyt a fájl saját címkéivel vetem össze, mert az `ffprobe -show_frames` nem írja ki a mellékadat értékeit.
- Új CI-job: `ffmpeg-backend`. Eddig egyik CI-job sem fordította a `cfa4-ffmpeg`-et az `ffmpeg` funkcióval.
- Korlát: az FFmpeg 9.1 nem dekódolja a régebbi gépek RawFormat 4-es RW2-jét (GH2, GF2, GX9, LX7). A CFA4 érthető hibát ad.
- A Qt6 `--smoke --screenshot` próba nem futott, mert ebben a konténerben nincs Qt-környezet. A `cfa4-cli probe` megnyitja a GH6-mintát.

## Véglegesítés (2026-11-29)
A javaslatokat István elfogadta, és a tervet véglegesnek jóváhagyta (2026-11-29 06:20 UTC). Ami a jóváhagyással rögzített:
- **A:** az F2d ebben a formában, saját RW2-dekóder és RAW-beállítások nélkül. A saját dekóder a kamera-RAW hátralékkal együtt, külön tervben jön (D3).
- **B1:** a színhez a felhasználó által telepített DCP (DNG-kamera-) profil kell. A repóba nem kerül profil, és automatikusan nem töltünk le.
- **C1:** a tesztminták CC0 licencű RW2-fájlok a raw.pixls.us archívumból, rögzített SHA-256-tal, a `target/fixtures/`-be töltve. A repóba nem kerülnek.
- **A korábban nyitott pontok lezárva:** a terv F2d-sorának hibás hivatkozásait (#345, #383) a PR kijavította (`camera-raw.md`). A RawFormat 4-es RW2 (GH2, GF2, GX9, LX7) a kamera-RAW hátralékba kerül; addig a CFA4 érthető hibaüzenetet ad.

Fejlesztés: a PR (#1968) kész. A main változásait 2026-11-29-én beolvasztottam az ágba, a teljes CI újrafut. A Qt6 `--smoke` nem tud médiafájlt megnyitni, ezért az RW2-próba a `cfa4-cli probe` és a CI `ffmpeg-backend` jobja marad.
