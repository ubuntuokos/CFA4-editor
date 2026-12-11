# FFmpeg 9.1 F2 pontok: jóváhagyást kérő eldöntve (2026-12-08)

**Állapot: ELDÖNTVE** (István 2026-12-08 06:11Z: „f2 mehet" = a „most" csomag). Nem PR, csak ez a fájl (R1.14a).
**Forrás:** `docs/plans/CFA4-FFMPEG-9.1-001.md` F2 táblázata (minden pont külön PR, külön tulajdonosi jóváhagyással). F0 és F1 (a 9.1-es átállás) a mainben van: `packaging/ffmpeg-version.env` 9.1-re pinelve, `glslc` és `--enable-amf` a build-szkriptben.

## 1. Ellenőrzött állapot a kódban (2026-12-08)

| Pont | Állapot a mainben |
|---|---|
| F2b APV `apv_vulkan` orákulum | **Nyitott PR: F2b (piszkozat!)**; a `crates/apv` megvan |
| F2c LCEVC BSF / TS | `crates/lcevc` megvan; a tesztanyag-előállítás nincs |
| F2d RW2 | `crates/ffmpeg/src/rw2.rs` **megvan** (kész, nem kér döntést) |
| F2e AMF | nincs `*_amf` sor a routerben |
| F2f NVDEC CUDA Array | a **tartott** NVDEC-CUARRAY tervhez tartozik (leltár D szakasz), nem érintem |
| F2g gainmap / MPF | `crates/export/src/still_gainmap.rs` **megvan**; az FFmpeg-oldali MPF be/ki-vitel nincs ellenőrizve |
| F2h DSD kódolás | `crates/dsd`, `dsd_out.rs` **megvan**; a DVD-Audio LPCM dekódolás nincs |
| F2i ritka formátumok | nincs |
| F2j ASTC | nincs (hátralék, D7) |
| F2k NVIDIA optikai folyam | nincs (D6 feltétellel) |
| F2l `trim`/`side_data` BSF | vár a Qt6 befejezéséig (2026-10-27-i döntés) |
| F2m H.264 data partitioning | nincs |
| F2n javított natív AAC | nincs |

## 2. Javaslat pontonként (a döntés tőled kell: igen / nem / később)

| Pont | Javaslat | Indoklás | Becsült méret | Kockázat |
|---|---|---|---|---|
| **F2b** APV orákulum | **IGEN** | Csak teszt-orákulum, nincs termékhatás. A nyitott PR piszkozat: István kérésére lehet piszkozat, különben a gazda kérje a fejlesztőtől a „kész” jelölést | kicsi | alacsony |
| **F2c** LCEVC tesztanyag | **IGEN** | Csak orákulum, a dekódolás saját marad; kiváltja a `crates/lcevc` 10–20 órás hátralékát | közepes | alacsony |
| **F2g** gainmap / MPF | **IGEN, előbb felmérés** | A saját gainmap kód megvan; az MPF be/ki-vitel az FFmpeg-háttéren olcsó, ha a still-export amúgy is használja | kicsi | alacsony |
| **F2h** DVD-Audio LPCM | **IGEN** | Hiányzó hi-fi útvonal; a DSD-kódolás már kész, a LPCM dekódolás kicsi és izolált | kicsi–közepes | alacsony |
| **F2n** natív AAC orákulum + tartalék | **IGEN** | Az „AAC-only audio” export tartaléka és összevetési alap a saját kódolóhoz | közepes | alacsony |
| **F2m** H.264 data partitioning | **KÉSŐBB** | Csak akkor kell, ha a saját H.264-dekóder támogatása a kodek-hátralékba kerül | kicsi | alacsony |
| **F2i** ritka formátumok | **KÉSŐBB** (hátralék) | Ritka használat; a szokásos „saját kód vagy csak FFmpeg” döntéssel együtt | kicsi/formátum | alacsony |
| **F2e** AMF (AMD) | **KÉSŐBB, AMD gépes mérés után** | Hardveres út: R9/R10 mérés kell AMD gépen; a VA-API és a Vulkan út egyenrangú marad (D2, D8); jelenleg nincs AMD mérőgép a jelentésekben | nagy | közepes (GPU-gyártó semlegesség R5.3) |
| **F2j** ASTC | **NEM MOST** | Új build-függőség (libastcenc ≥ 5.4), 3D/animációs terv hátraléka (D7) | közepes | közepes |
| **F2k** NVIDIA optikai folyam | **NEM** | D6: csak gyártófüggetlen párral együtt; ilyen pár nincs tervben | nagy | magas (gyártóhoz kötés) |
| **F2l** `trim`/`side_data` BSF | **VÁR** | Smart Cut: a Qt6 befejezéséig áll (tulajdonosi döntés) | — | — |
| **F2f** NVDEC CUDA Array | **NEM ÉN** | Tartott projekt, külön szál/jóváhagyás | — | — |

## 3. Eldöntve

Egyben jóváhagyható a **„most” csomag**: F2b, F2c, F2g, F2h, F2n (mind alacsony kockázatú, orákulum vagy izolált). Sorrend: F2b → F2c → F2g → F2h → F2n, időrendben, egyszerre legfeljebb 2 nyitott PR, a gazda címkéz és olvaszt.

- A „most” csomag jóváhagyva.

Az F2e, F2i, F2m a hátralékban marad; az F2j, F2k nem indul; F2f és F2l más tulajdonosé / vár.
