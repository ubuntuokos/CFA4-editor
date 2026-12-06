# F2i – Ritka formátumok az FFmpeg 9.1-háttéren át (VÉGLEGES terv)

**Állapot:** VÉGLEGES, JÓVÁHAGYVA (István, 2026-11-29 06:28 UTC: „javaslatait elfogadom … a terv ezek után jóváhagyva véglegesítsd majd mehet a fejlesztése”). A sorrend szerint az F2h (F2h-1, F2h-2) után fejlesztem. A sorrend szerint az F2h után jön (…→F2g→F2h→**F2i**→F2e→F2a). Az F2h terve ([f2h-dvda-dsd-terv.md](f2h-dvda-dsd-terv.md)) szintén végleges (2026-11-29).
**Terv-sor:** `docs/plans/CFA4-FFMPEG-9.1-001.md`, F2i: „Rhetorex ADPCM, ADPCM IMA Citrix, Infinity IMM6, MVR demuxer – ritka formátumok megnyitása az FFmpeg-háttéren át; bekerülnek a kodek-hátralékba a szokásos döntéshez (saját kód vagy csak FFmpeg).”

## Mit ad az FFmpeg 9.1 (a `-codecs` és `-formats` kimenetből)
| Formátum | FFmpeg 9.1 | Kódoló |
|---|---|---|
| Rhetorex ADPCM (telefonos hangrögzítők) | `adpcm_rhetorex` dekóder | nincs |
| ADPCM IMA Citrix (Citrix-felvételek hangja) | `adpcm_ima_citrix` dekóder | nincs |
| Infinity IMM6 (CCTV-videó) | `imm6` dekóder (mellette a régebbi `imm5`) | nincs |
| MVR (CCTV-konténer) | `mvr` demuxer | nincs |

## Mit csinál ma a CFA4
- A `cfa4-ffmpeg` már most is általános tartalék. Amit a saját megnyitók elutasítanak, azt az FFmpeg-háttér nyitja meg (`register()`, ADR 0005). Ezek a formátumok tehát valószínűleg kódváltoztatás nélkül is megnyílnak, ha az FFmpeg-háttér be van kapcsolva. Ezt azonban semmi nem ellenőrzi.
- A kodek-katalógusban (`codecs_cmd.rs`, `docs/codec-parity.md`) egyik sincs benne, tehát a „saját kód vagy csak FFmpeg” döntés sem született meg róluk.

## Javasolt lépések (egy PR)
1. **Katalógus:** négy új sor a kodek-katalógusban, „FFmpeg-háttéren át” jelöléssel, saját dekóder nélkül, és ennek megfelelően a `codec-parity.md` és a `file-format-parity.md` frissítése.
2. **Ellenőrzés:** teszt a `crates/ffmpeg` alatt. A CFA4 FFmpeg-háttere megnyitja a mintákat, és a hang mintára, a kép bitre egyezik az `ffmpeg` parancssori dekódolással. A saját megnyitók érthetően utasítják el őket, nem omlanak össze.
3. **Hibakezelés:** ha az FFmpeg-háttér ki van kapcsolva vagy hiányzik, az üzenet megnevezi a formátumot, és megmondja, hogy az FFmpeg-háttér kell hozzá. A Media Backends panelen (Settings ▸ Media & Playback) ez látszik.
4. **Hátralék:** a négy formátum bekerül a kodek-hátralékba a saját kód kérdésével. A javaslatom: „csak FFmpeg”, mert ritkák, és szerkesztésben alig fordulnak elő.

## Jóváhagyásra
- **A – kód.** A1 (javasolt): nincs saját dekóder, csak az FFmpeg-háttér, katalógussor és teszt. A2: saját Rust dekóder a két ADPCM-hez (kicsik, 2–4 óra darabonként), az IMM6 és az MVR csak FFmpeg.
- **B – tesztminták.** Az FFmpeg egyikhez sem tud kódolni, ezért nem tudunk mintát előállítani vele.
  - **B1 (javasolt):** az ADPCM-ekhez saját, szintetikus minták: WAV-tároló a formátum kódjával és tetszőleges ADPCM-adattal. Az ADPCM-dekóderek minden bitmintát elfogadnak, így a mintára egyezés értelmes ellenőrzés. Az IMM6-hoz és az MVR-hez nincs nyilvános formátumleírás. Az FFmpeg forrását a clean-room szabály miatt nem olvasom, ezért ezekhez nem gyártok mintát: náluk a teszt csak az elutasítást és a hibaüzenetet nézi.
  - **B2:** nyilvános minták az FFmpeg FATE-gyűjteményéből (samples.ffmpeg.org), rögzített SHA-256-tal, a `target/fixtures/`-be töltve, mint az F2d-ben. Ehhez fájlonként ellenőrizni kell a licencet, ami a CCTV-felvételeknél bizonytalan. Ha nem tiszta, a minta kimarad.
- **C – hátralék-döntés.** C1 (javasolt): mind a négy „csak FFmpeg”. C2: a két ADPCM saját kódként kerül a hátralékba (lásd A2).

## Elfogadás
- A négy formátum benne van a kodek-katalógusban és a paritásdokumentumokban.
- A szintetikus ADPCM-minták mintára egyeznek az `ffmpeg` dekódolásával a CFA4 FFmpeg-hátterén át (`CFA4_REQUIRE_ORACLES=1` mellett, kihagyás nélkül).
- Kikapcsolt FFmpeg-háttérnél érthető hibaüzenet jön, összeomlás nélkül. A kapuk és a teljes CI zöld.

## Becslés
3–5 óra (B1-gyel). B2-vel +2 óra a licencellenőrzés miatt.

## Véglegesítés (2026-11-29)
István a javaslatokat elfogadta, és a tervet véglegesnek jóváhagyta (2026-11-29 06:28 UTC). Elfogadott döntések:
- **A1:** nincs saját dekóder. A négy formátum az FFmpeg-háttéren át nyílik meg, katalógussorral és teszttel.
- **B1:** az ADPCM-ekhez saját szintetikus WAV-minták. Az IMM6-hoz és az MVR-hez nem gyártok mintát (nincs nyilvános leírás, clean-room), náluk a teszt csak az elutasítást és a hibaüzenetet nézi.
- **C1:** mind a négy formátum „csak FFmpeg” jelöléssel kerül a kodek-hátralékba.

Fejlesztés: egy PR, az F2h-2 után.

## Megállapítás a fejlesztés közben (2026-11-29)
- A formátumkódokat a nyilvános `ffprobe` kimenetből határoztam meg (minden WAV-kódot végigpróbáltam, forrást nem olvastam): a Rhetorex ADPCM a 0x0100, az ADPCM IMA Citrix a 0x0400.
- A Citrix-mintát az FFmpeg 9.1 maga sem dekódolja WAV-ban („Decoder requires channel layout to be set”). Ugyanez a hiba jön a parancssori `ffmpeg`-ből is, bármilyen csatornaszámmal, blokkmérettel vagy WAVE_FORMAT_EXTENSIBLE fejléccel. A Citrixnél ezért nincs mivel összevetni a dekódolást. A teszt annyit ellenőriz, hogy a CFA4 megnevezi a formátumot, és az FFmpeg-háttér hibával, összeomlás nélkül áll le. A terv lépései (katalógussor, hibaüzenet, hátralék) nem változnak, csak a Citrix mintára egyezése marad el.
