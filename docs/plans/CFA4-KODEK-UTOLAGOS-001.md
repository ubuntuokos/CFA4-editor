# CFA4-KODEK-UTOLAGOS-001 — Utólagos tervek a már megvalósított kodekekhez (nyolc fejezet, 1.1)

Állapot: **jóváhagyva** (István, 2026-12-12). Egyetlen projekt, nyolc fejezettel (R1.14b); a kodekcsaládonként külön terv nem készül. A felsorolt kodekek kódja már a `main`-ben van, a hozzájuk tartozó terv a régi tárolóval együtt megszűnt, ezért pótoljuk (CFA4-HIANYAUDIT-001, 2. pont). Kódot nem érint. Jóváhagyás után változatlanul kerül a `docs/plans/` mappába külön docs-only PR-ban.

Rövidítések: L0 = a legalsó rétegű crate, csak `cfa4-bitstream`-től vagy `thiserror`-tól függ; orákulum = külső ellenőrző program (az ffmpeg 9.1, csak tesztben fut, sosem szerkesztő-kódban); portolt = más projekt forrásából Rustra átírt kód, a licenc-nyilvántartás (`docs/licensing.md` §5) soraival. A „Licenc / forrás jelölések” oszlop a README-ben talált szavak keresése, nem ellenőrzött licenc.

## Fejezetek
1. ADPCM hangkodekek (`CFA4-KODEK-HANG-ADPCM-001`)
2. Veszteségmentes és mozihang-kodekek (`CFA4-KODEK-HANG-VESZTESEGMENTES-001`)
3. Veszteséges hangkodekek (`CFA4-KODEK-HANG-VESZTESES-001`)
4. Immerzív hang (`CFA4-KODEK-IMMERZIV-001`)
5. Modern videokodekek (`CFA4-KODEK-VIDEO-MODERN-001`)
6. Szakmai (gyártási) videokodekek (`CFA4-KODEK-VIDEO-PROFI-001`)
7. Retró videokodekek (Indeo, SVQ, Cinepak és társai) (`CFA4-KODEK-VIDEO-RETRO-001`)
8. Veszteségmentes videokodekek (`CFA4-KODEK-VIDEO-VESZTESEGMENTES-001`)

## Fejezet 1 — ADPCM hangkodekek

### 1. Hatókör és szabályok
- Csak ami a `main`-ben van; új kodek nem része.
- Minden kodek `unsafe` és `unwrap` nélküli Rust (R2.2, R2.3), az L0-rétegben (R5.9), ffmpeg csak orákulum (AGENTS.md, R5.2).
- A licenc forrásonként a crate README „Sources” táblájában és a `docs/licensing.md` §5-ben; AGPL/GPL-2.0-only kód nincs.
- A nyilvános specifikáció hiánya ott, ahol a forrás portolt kód, a README-ben ki van mondva.

### 2. Kodekek és állapotuk

| Crate | Mi (a Cargo.toml leírása szerint) | Licenc / forrás jelölések (README) | Teszt | Ellenőrzés | README |
|---|---|---|---|---|---|
| `cfa4-adpcm` | Clean-room pure-Rust G.711 (mu-law, A-law), G.722, IMA ADPCM and Microsoft ADPCM decoders | lásd README | van | ffmpeg-orákulum | van |
| `cfa4-acm` | Pure-Rust Interplay ACM audio decoder | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later, public specification | van | ffmpeg-orákulum | van |
| `cfa4-yamaha-oki` | Pure-Rust Yamaha ADPCM and Dialogic OKI ADPCM sound decoders | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later | van | ffmpeg-orákulum | van |

### 3. Átvételi feltétel (ami minden kodekre teljesül kell legyen)
1. A crate README-je megnevezi a forrást és a licencet, és `docs/licensing.md` §5 tartalmaz sort a portolt részekről.
2. Van tesztje; ahol ffmpeg-orákulum van, az az ffmpeg 9.1-gyel fut (CI), és a tesztek kihagyják magukat, ha az ffmpeg nincs.
3. `cargo clippy -D warnings`, `cargo xtask layers`, `cargo xtask assets` zöld.
4. Rossz bemenetre `Result` hiba, nem összeomlás (R2.1, R2.4): minden kodekhez van fuzz-/hibás-bemenet teszt vagy az indoklás, miért nincs.

### 4. Eltérések és hiányok (a tábla alapján, a felelős munkamenet ellenőrizze a kódban)
- Ahol a README oszlop „hiányzik”, a README pótlása külön, kicsi docs-feladat.
- Ahol a Teszt oszlop „nincs külön”, a tesztek a `src/` fájlokban lehetnek: a pontos lefedettséget a jóváhagyás után mérjük.
- Az ffmpeg-orákulum nélküli kodekeknél (–) nincs külső bizonyíték; ezt a jóváhagyás után külön issue-ban rögzítjük, nem találgatunk.

### 5. Döntés, amit kérek
1. **Jóváhagyva: ez a fejezet utólagos tervként** a felsorolt kodekekre?
2. A hiányzó crate-nevekről (ha van) mondd meg, hogy mi legyen: a `main`-ben máshol vannak, vagy nincsenek meg.

## Fejezet 2 — Veszteségmentes és mozihang-kodekek

### 1. Hatókör és szabályok
- Csak ami a `main`-ben van; új kodek nem része.
- Minden kodek `unsafe` és `unwrap` nélküli Rust (R2.2, R2.3), az L0-rétegben (R5.9), ffmpeg csak orákulum (AGENTS.md, R5.2).
- A licenc forrásonként a crate README „Sources” táblájában és a `docs/licensing.md` §5-ben; AGPL/GPL-2.0-only kód nincs.
- A nyilvános specifikáció hiánya ott, ahol a forrás portolt kód, a README-ben ki van mondva.

### 2. Kodekek és állapotuk

| Crate | Mi (a Cargo.toml leírása szerint) | Licenc / forrás jelölések (README) | Teszt | Ellenőrzés | README |
|---|---|---|---|---|---|
| `cfa4-flac` | Clean-room FLAC encoder (RFC 9639) | clean-room | van | ffmpeg-orákulum | van |
| `cfa4-tak` | Pure-Rust TAK (Tom's lossless Audio Kompressor) decoder | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later, public specification | van | ffmpeg-orákulum | van |
| `cfa4-tta` | Pure-Rust TTA (True Audio) lossless audio decoder, ported from the LGPL libtta library | GPL-3.0, GPL-3.0-or-later | van | ffmpeg-orákulum | van |
| `cfa4-shorten` | Pure-Rust Shorten (.shn) lossless audio decoder | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later | van | ffmpeg-orákulum | van |
| `cfa4-truehd` | Dolby TrueHD / MLP audio decoder, ported from the Apache-2.0 truehd crate, with a Dolby Atmos object renderer | Apache-2.0, GPL-3.0-or-later, clean-room, public specification | van | ffmpeg-orákulum | van |
| `cfa4-dts` | DTS Coherent Acoustics, DTS-HD Master Audio and DTS:X decoder, ported from FFmpeg's dca decoder via the harletty-bridge dca crate | Apache-2.0, GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later | van | ffmpeg-orákulum | van |

### 3. Átvételi feltétel (ami minden kodekre teljesül kell legyen)
1. A crate README-je megnevezi a forrást és a licencet, és `docs/licensing.md` §5 tartalmaz sort a portolt részekről.
2. Van tesztje; ahol ffmpeg-orákulum van, az az ffmpeg 9.1-gyel fut (CI), és a tesztek kihagyják magukat, ha az ffmpeg nincs.
3. `cargo clippy -D warnings`, `cargo xtask layers`, `cargo xtask assets` zöld.
4. Rossz bemenetre `Result` hiba, nem összeomlás (R2.1, R2.4): minden kodekhez van fuzz-/hibás-bemenet teszt vagy az indoklás, miért nincs.

### 4. Eltérések és hiányok (a tábla alapján, a felelős munkamenet ellenőrizze a kódban)
- Ahol a README oszlop „hiányzik”, a README pótlása külön, kicsi docs-feladat.
- Ahol a Teszt oszlop „nincs külön”, a tesztek a `src/` fájlokban lehetnek: a pontos lefedettséget a jóváhagyás után mérjük.
- Az ffmpeg-orákulum nélküli kodekeknél (–) nincs külső bizonyíték; ezt a jóváhagyás után külön issue-ban rögzítjük, nem találgatunk.

### 5. Döntés, amit kérek
1. **Jóváhagyva: ez a fejezet utólagos tervként** a felsorolt kodekekre?
2. A hiányzó crate-nevekről (ha van) mondd meg, hogy mi legyen: a `main`-ben máshol vannak, vagy nincsenek meg.

## Fejezet 3 — Veszteséges hangkodekek

### 1. Hatókör és szabályok
- Csak ami a `main`-ben van; új kodek nem része.
- Minden kodek `unsafe` és `unwrap` nélküli Rust (R2.2, R2.3), az L0-rétegben (R5.9), ffmpeg csak orákulum (AGENTS.md, R5.2).
- A licenc forrásonként a crate README „Sources” táblájában és a `docs/licensing.md` §5-ben; AGPL/GPL-2.0-only kód nincs.
- A nyilvános specifikáció hiánya ott, ahol a forrás portolt kód, a README-ben ki van mondva.

### 2. Kodekek és állapotuk

| Crate | Mi (a Cargo.toml leírása szerint) | Licenc / forrás jelölések (README) | Teszt | Ellenőrzés | README |
|---|---|---|---|---|---|
| `cfa4-aac` | Clean-room AAC-LC encoder and decoder (ISO/IEC 14496-3) | Apache-2.0, clean-room | van | ffmpeg-orákulum | van |
| `cfa4-ac3` | Clean-room AC-3 and E-AC-3 (Dolby Digital / Dolby Digital Plus, ATSC A/52) audio decoder and encoder | lásd README | van | ffmpeg-orákulum | van |
| `cfa4-mpa` | Clean-room MPEG-1/2 Audio Layer I and Layer II (MP1 / MP2) decoder and Layer II encoder | lásd README | van | ffmpeg-orákulum | van |
| `cfa4-opus` | Clean-room pure-Rust Opus decoder (RFC 6716 / RFC 8251; OpusHead, multistream surround) and CELT encoder | lásd README | van | ffmpeg-orákulum | hiányzik |
| `cfa4-speex` | Pure-Rust Speex decoder (narrowband, wideband, ultra-wideband, stereo), ported from libspeex 1.2.1 | BSD-3-Clause, GPL-3.0-or-later | van | ffmpeg-orákulum | van |
| `cfa4-amr` | Pure-Rust AMR speech decoders (AMR-NB, AMR-WB), bit-exact with opencore-amr | Apache-2.0 | van | ffmpeg-orákulum | van |
| `cfa4-g729` | Pure-Rust ITU-T G.729 / Annex B speech decoder, ported from bcg729 | GPL-3.0-or-later | van | ffmpeg-orákulum | van |
| `cfa4-ilbc` | Pure-Rust iLBC (RFC 3951) speech decoder, ported from WebRTC's fixed-point libilbc | BSD-3-Clause | nincs külön | ffmpeg-orákulum | van |
| `cfa4-qcelp` | Pure-Rust QCELP (QCELP-13K, IS-733) speech decoder and QCP file reader, ported from FFmpeg | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later | nincs külön | ffmpeg-orákulum | van |
| `cfa4-qdm2` | Pure-Rust QDesign Music Codec 2 (QDM2) audio decoder (ported from FFmpeg) | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later | van | ffmpeg-orákulum | van |
| `cfa4-twinvq` | Pure-Rust NTT TwinVQ (VQF) demuxer and audio decoder | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later | van | ffmpeg-orákulum | van |
| `cfa4-musepack` | Pure-Rust Musepack (SV7/SV8) audio decoder, ported from the BSD-licensed libmpcdec | BSD-3-Clause, GPL-3.0-or-later | van | ffmpeg-orákulum | van |
| `cfa4-truespeech` | Pure-Rust DSP Group TrueSpeech decoder (ported from FFmpeg) | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later | van | ffmpeg-orákulum | van |
| `cfa4-realaudio` | Pure-Rust RealAudio decoders (Cook, SIPR, 14.4, 28.8, Lossless), ATRAC1, ATRAC3, ATRAC3plus and ATRAC9 | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later | van | ffmpeg-orákulum | van |
| `cfa4-atracenc` | Pure-Rust ATRAC3 and ATRAC3plus encoders and the AT3 (RIFF WAVE) writer | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later | van | – | van |
| `cfa4-hca` | Pure-Rust CRI HCA (High Compression Audio) decoder | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later | van | ffmpeg-orákulum | van |
| `cfa4-adx` | Pure-Rust CRI ADX (SEGA/CRIWARE ADPCM) audio decoder | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later, public specification | van | ffmpeg-orákulum | van |
| `cfa4-mace` | Pure-Rust Apple MACE 3:1 and 6:1 audio decoders (ported from FFmpeg) | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later | van | ffmpeg-orákulum | van |

### 3. Átvételi feltétel (ami minden kodekre teljesül kell legyen)
1. A crate README-je megnevezi a forrást és a licencet, és `docs/licensing.md` §5 tartalmaz sort a portolt részekről.
2. Van tesztje; ahol ffmpeg-orákulum van, az az ffmpeg 9.1-gyel fut (CI), és a tesztek kihagyják magukat, ha az ffmpeg nincs.
3. `cargo clippy -D warnings`, `cargo xtask layers`, `cargo xtask assets` zöld.
4. Rossz bemenetre `Result` hiba, nem összeomlás (R2.1, R2.4): minden kodekhez van fuzz-/hibás-bemenet teszt vagy az indoklás, miért nincs.

### 4. Eltérések és hiányok (a tábla alapján, a felelős munkamenet ellenőrizze a kódban)
- Ahol a README oszlop „hiányzik”, a README pótlása külön, kicsi docs-feladat.
- Ahol a Teszt oszlop „nincs külön”, a tesztek a `src/` fájlokban lehetnek: a pontos lefedettséget a jóváhagyás után mérjük.
- Az ffmpeg-orákulum nélküli kodekeknél (–) nincs külső bizonyíték; ezt a jóváhagyás után külön issue-ban rögzítjük, nem találgatunk.

### 5. Döntés, amit kérek
1. **Jóváhagyva: ez a fejezet utólagos tervként** a felsorolt kodekekre?
2. A hiányzó crate-nevekről (ha van) mondd meg, hogy mi legyen: a `main`-ben máshol vannak, vagy nincsenek meg.

## Fejezet 4 — Immerzív hang

### 1. Hatókör és szabályok
- Csak ami a `main`-ben van; új kodek nem része.
- Minden kodek `unsafe` és `unwrap` nélküli Rust (R2.2, R2.3), az L0-rétegben (R5.9), ffmpeg csak orákulum (AGENTS.md, R5.2).
- A licenc forrásonként a crate README „Sources” táblájában és a `docs/licensing.md` §5-ben; AGPL/GPL-2.0-only kód nincs.
- A nyilvános specifikáció hiánya ott, ahol a forrás portolt kód, a README-ben ki van mondva.

### 2. Kodekek és állapotuk

| Crate | Mi (a Cargo.toml leírása szerint) | Licenc / forrás jelölések (README) | Teszt | Ellenőrzés | README |
|---|---|---|---|---|---|
| `cfa4-auro` | Auro-3D (Auro-Codec) detector and height-channel decoder for 24-bit PCM carriers, from the harletty-bridge auro crate | Apache-2.0, GPL-3.0-or-later, MIT, public specification | van | ffmpeg-orákulum | van |
| `cfa4-iab` | Clean-room Immersive Audio Bitstream (SMPTE ST 2098-2) decoder, renderer and writer | lásd README | van | – | van |

### 3. Átvételi feltétel (ami minden kodekre teljesül kell legyen)
1. A crate README-je megnevezi a forrást és a licencet, és `docs/licensing.md` §5 tartalmaz sort a portolt részekről.
2. Van tesztje; ahol ffmpeg-orákulum van, az az ffmpeg 9.1-gyel fut (CI), és a tesztek kihagyják magukat, ha az ffmpeg nincs.
3. `cargo clippy -D warnings`, `cargo xtask layers`, `cargo xtask assets` zöld.
4. Rossz bemenetre `Result` hiba, nem összeomlás (R2.1, R2.4): minden kodekhez van fuzz-/hibás-bemenet teszt vagy az indoklás, miért nincs.

### 4. Eltérések és hiányok (a tábla alapján, a felelős munkamenet ellenőrizze a kódban)
- Ahol a README oszlop „hiányzik”, a README pótlása külön, kicsi docs-feladat.
- Ahol a Teszt oszlop „nincs külön”, a tesztek a `src/` fájlokban lehetnek: a pontos lefedettséget a jóváhagyás után mérjük.
- Az ffmpeg-orákulum nélküli kodekeknél (–) nincs külső bizonyíték; ezt a jóváhagyás után külön issue-ban rögzítjük, nem találgatunk.

### 5. Döntés, amit kérek
1. **Jóváhagyva: ez a fejezet utólagos tervként** a felsorolt kodekekre?
2. A hiányzó crate-nevekről (ha van) mondd meg, hogy mi legyen: a `main`-ben máshol vannak, vagy nincsenek meg.

## Fejezet 5 — Modern videokodekek

### 1. Hatókör és szabályok
- Csak ami a `main`-ben van; új kodek nem része.
- Minden kodek `unsafe` és `unwrap` nélküli Rust (R2.2, R2.3), az L0-rétegben (R5.9), ffmpeg csak orákulum (AGENTS.md, R5.2).
- A licenc forrásonként a crate README „Sources” táblájában és a `docs/licensing.md` §5-ben; AGPL/GPL-2.0-only kód nincs.
- A nyilvános specifikáció hiánya ott, ahol a forrás portolt kód, a README-ben ki van mondva.

### 2. Kodekek és állapotuk

| Crate | Mi (a Cargo.toml leírása szerint) | Licenc / forrás jelölések (README) | Teszt | Ellenőrzés | README |
|---|---|---|---|---|---|
| `cfa4-h264` | Clean-room pure-Rust H.264/AVC decoder (ITU-T H.264) | lásd README | van | ffmpeg-orákulum | van |
| `cfa4-h264enc` | Clean-room pure-Rust H.264/AVC encoder (High/Main/Baseline, CABAC/CAVLC, B-frames, rate control) | clean-room | van | ffmpeg-orákulum | van |
| `cfa4-hevc` | Clean-room pure-Rust H.265/HEVC decoder (ITU-T H.265) | lásd README | van | ffmpeg-orákulum | van |
| `cfa4-av1` | Clean-room AV1 decoder (AV1 Bitstream & Decoding Process Specification v1.0.0 with Errata 1) | lásd README | van | ffmpeg-orákulum | van |
| `cfa4-vp8` | Clean-room pure-Rust VP8 decoder (RFC 6386) | lásd README | van | ffmpeg-orákulum | van |
| `cfa4-vp9` | Clean-room pure-Rust VP9 decoder and encoder (VP9 Bitstream & Decoding Process Specification) | lásd README | van | ffmpeg-orákulum | van |
| `cfa4-avs2` | Pure-Rust AVS2-P2 (IEEE 1857.4, GB/T 33475.2) video decoder: Main and Main 10 profiles | GPL-3.0-or-later | van | davs2-orákulum (nem ffmpeg: az ffmpeg-nek nincs saját AVS2 dekódere) | van |
| `cfa4-avs3` | Pure-Rust AVS3-P2 (IEEE 1857.10, GB/T 33475.2) video decoder: baseline profile, 8 and 10 bit | BSD-3-Clause, GPL-3.0 | van | uavs3d-orákulum (nem ffmpeg: az ffmpeg-nek nincs saját AVS3 dekódere); a több-patch-os kép nincs orákulummal tesztelve | van |
| `cfa4-cavs` | Pure-Rust AVS1-P2 (Chinese AVS, Jizhun profile) video decoder | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later | van | ffmpeg-orákulum | van |
| `cfa4-evc` | Pure-Rust MPEG-5 EVC (ISO/IEC 23094-1) Baseline profile decoder | BSD-3-Clause, GPL-3.0-or-later | van | ffmpeg-orákulum | van |
| `cfa4-lcevc` | MPEG-5 Part 2 LCEVC: detection of enhancement data and an own enhancement decoder (LCEVCdec 4.3.1 port) | BSD-3-Clause, GPL-3.0-or-later | van | LCEVCdec 4.3.1-orákulum (bit-azonos); ffmpeg csak a felismerési tesztben | van |
| `cfa4-dirac` | Pure-Rust Dirac and SMPTE VC-2 (ST 2042-1) decoder | GPL-3.0, GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later | van | ffmpeg-orákulum | van |
| `cfa4-theora` | Pure-Rust Theora (VP3 family) video decoder | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later | van | ffmpeg-orákulum | van |
| `cfa4-jxl` | JPEG XL still-image decoder, ported from jxl-oxide (MIT OR Apache-2.0) | Apache-2.0, GPL-3.0-or-later, MIT | van | djxl-orákulum (`libjxl-tools`) | van |
| `cfa4-heif` | Clean-room HEIF / HEIC still-image container reader (ISO/IEC 23008-12 items on ISO BMFF) | lásd README | van | libheif-orákulum (`crates/media/tests/heic_native_oracle.rs`) | van |

### 3. Átvételi feltétel (ami minden kodekre teljesül kell legyen)
1. A crate README-je megnevezi a forrást és a licencet, és `docs/licensing.md` §5 tartalmaz sort a portolt részekről.
2. Van tesztje; ahol ffmpeg-orákulum van, az az ffmpeg 9.1-gyel fut (CI), és a tesztek kihagyják magukat, ha az ffmpeg nincs.
3. `cargo clippy -D warnings`, `cargo xtask layers`, `cargo xtask assets` zöld.
4. Rossz bemenetre `Result` hiba, nem összeomlás (R2.1, R2.4): minden kodekhez van fuzz-/hibás-bemenet teszt vagy az indoklás, miért nincs.

### 4. Eltérések és hiányok (a tábla alapján, a felelős munkamenet ellenőrizze a kódban)
- Ahol a README oszlop „hiányzik”, a README pótlása külön, kicsi docs-feladat.
- Ahol a Teszt oszlop „nincs külön”, a tesztek a `src/` fájlokban lehetnek: a pontos lefedettséget a jóváhagyás után mérjük.
- Az ffmpeg-orákulum nélküli kodekeknél (–) nincs külső bizonyíték; ezt a jóváhagyás után külön issue-ban rögzítjük, nem találgatunk.

### 5. Döntés, amit kérek
1. **Jóváhagyva: ez a fejezet utólagos tervként** a felsorolt kodekekre?
2. A hiányzó crate-nevekről (ha van) mondd meg, hogy mi legyen: a `main`-ben máshol vannak, vagy nincsenek meg.

## Fejezet 6 — Szakmai (gyártási) videokodekek

### 1. Hatókör és szabályok
- Csak ami a `main`-ben van; új kodek nem része.
- Minden kodek `unsafe` és `unwrap` nélküli Rust (R2.2, R2.3), az L0-rétegben (R5.9), ffmpeg csak orákulum (AGENTS.md, R5.2).
- A licenc forrásonként a crate README „Sources” táblájában és a `docs/licensing.md` §5-ben; AGPL/GPL-2.0-only kód nincs.
- A nyilvános specifikáció hiánya ott, ahol a forrás portolt kód, a README-ben ki van mondva.

### 2. Kodekek és állapotuk

| Crate | Mi (a Cargo.toml leírása szerint) | Licenc / forrás jelölések (README) | Teszt | Ellenőrzés | README |
|---|---|---|---|---|---|
| `cfa4-prores` | Clean-room Apple ProRes (SMPTE RDD 36) decoder and encoder | lásd README | van | ffmpeg-orákulum | van |
| `cfa4-dnx` | Clean-room Avid DNxHD / DNxHR (SMPTE ST 2019-1 VC-3) decoder and encoder | lásd README | van | ffmpeg-orákulum | van |
| `cfa4-cineform` | Pure-Rust GoPro CineForm (CFHD) decoder and encoder, ported from the Apache-2.0/MIT CineForm SDK | Apache-2.0, MIT | van | ffmpeg-orákulum | van |
| `cfa4-dv` | DV video decoder and 25 Mbit/s encoder (IEC 61834-2 DV25, SMPTE 314M DVCPRO 25): DIF frames, 8-8 / 2-4-8 DCT, 4:1:1 and 4:2:0; tables ported from libdv | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later | van | ffmpeg-orákulum | van |
| `cfa4-canopus` | Pure-Rust Canopus HQ, HQA and HQX decoder | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later, public specification | van | ffmpeg-orákulum | van |
| `cfa4-hap` | Clean-room pure-Rust Hap video decoder | lásd README | van (`crates/codecs/tests/hap_oracle.rs`) | ffmpeg-orákulum | van |
| `cfa4-apv` | Clean-room Advanced Professional Video (APV, IETF RFC 9924) decoder and encoder | lásd README | van | ffmpeg-orákulum | van |

### 3. Átvételi feltétel (ami minden kodekre teljesül kell legyen)
1. A crate README-je megnevezi a forrást és a licencet, és `docs/licensing.md` §5 tartalmaz sort a portolt részekről.
2. Van tesztje; ahol ffmpeg-orákulum van, az az ffmpeg 9.1-gyel fut (CI), és a tesztek kihagyják magukat, ha az ffmpeg nincs.
3. `cargo clippy -D warnings`, `cargo xtask layers`, `cargo xtask assets` zöld.
4. Rossz bemenetre `Result` hiba, nem összeomlás (R2.1, R2.4): minden kodekhez van fuzz-/hibás-bemenet teszt vagy az indoklás, miért nincs.

### 4. Eltérések és hiányok (a tábla alapján, a felelős munkamenet ellenőrizze a kódban)
- Ahol a README oszlop „hiányzik”, a README pótlása külön, kicsi docs-feladat.
- Ahol a Teszt oszlop „nincs külön”, a tesztek a `src/` fájlokban lehetnek: a pontos lefedettséget a jóváhagyás után mérjük.
- Az ffmpeg-orákulum nélküli kodekeknél (–) nincs külső bizonyíték; ezt a jóváhagyás után külön issue-ban rögzítjük, nem találgatunk.

### 5. Döntés, amit kérek
1. **Jóváhagyva: ez a fejezet utólagos tervként** a felsorolt kodekekre?
2. A hiányzó crate-nevekről (ha van) mondd meg, hogy mi legyen: a `main`-ben máshol vannak, vagy nincsenek meg.

## Fejezet 7 — Retró videokodekek (Indeo, SVQ, Cinepak és társai)

### 1. Hatókör és szabályok
- Csak ami a `main`-ben van; új kodek nem része.
- Minden kodek `unsafe` és `unwrap` nélküli Rust (R2.2, R2.3), az L0-rétegben (R5.9), ffmpeg csak orákulum (AGENTS.md, R5.2).
- A licenc forrásonként a crate README „Sources” táblájában és a `docs/licensing.md` §5-ben; AGPL/GPL-2.0-only kód nincs.
- A nyilvános specifikáció hiánya ott, ahol a forrás portolt kód, a README-ben ki van mondva.

### 2. Kodekek és állapotuk

| Crate | Mi (a Cargo.toml leírása szerint) | Licenc / forrás jelölések (README) | Teszt | Ellenőrzés | README |
|---|---|---|---|---|---|
| `cfa4-indeo` | Pure-Rust Intel Indeo 2, 3, 4 and 5 video decoders (ported from FFmpeg) | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later, public specification | van | ffmpeg-orákulum | van |
| `cfa4-indeo3` | Pure-Rust Intel Indeo 3 (IV31, IV32) video decoder (ported from FFmpeg) | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later, public specification | van | ffmpeg-orákulum | van |
| `cfa4-indeo45` | Pure-Rust Intel Indeo Video Interactive 4 and 5 (IV41, IV50) video decoders (ported from FFmpeg) | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later, public specification | van | ffmpeg-orákulum | van |
| `cfa4-svq1` | Pure-Rust Sorenson Video 1 (SVQ1) video decoder (ported from FFmpeg) | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later, public specification | van | ffmpeg-orákulum | van |
| `cfa4-svq3` | Pure-Rust Sorenson Video 3 (SVQ3) video decoder (ported from FFmpeg) | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later, public specification | van | ffmpeg-orákulum | van |
| `cfa4-cinepak` | Pure-Rust Cinepak (cvid) video decoder (ported from FFmpeg) | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later, public specification | van | ffmpeg-orákulum | van |
| `cfa4-msvideo` | Pure-Rust Microsoft Video 1 and Microsoft RLE decoders (ported from FFmpeg) | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later | van | ffmpeg-orákulum | van |
| `cfa4-roq` | Pure-Rust id RoQ video, DPCM audio and file demuxer | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later, public specification | van | ffmpeg-orákulum | van |
| `cfa4-smacker` | Pure-Rust Smacker (SMK2 / SMK4) demuxer, video and audio decoder | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later | van | ffmpeg-orákulum | van |
| `cfa4-bink` | Pure-Rust Bink 1 video and audio decoders and .bik demuxer (ported from FFmpeg) | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later, public specification | van | ffmpeg-orákulum | van |
| `cfa4-mve` | Pure-Rust Interplay MVE video, DPCM audio and file demuxer | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later, public specification | van | ffmpeg-orákulum | van |
| `cfa4-flic` | Pure-Rust Autodesk Animator FLI/FLC video decoder (ported from FFmpeg) | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later | van | ffmpeg-orákulum | van |
| `cfa4-thp` | Pure-Rust Nintendo THP movie demuxer, its JPEG video decoder and THP ADPCM audio decoder | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later, public specification | van | ffmpeg-orákulum | van |
| `cfa4-mobiclip` | Pure-Rust Nintendo MobiClip (.moflex) demuxer, MobiClip video decoder and FastAudio / IMA MOFLEX audio decoders | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later, public specification | van | ffmpeg-orákulum | van |
| `cfa4-amv` | Pure-Rust AMV video (JPEG variant), IMA ADPCM audio and container decoder (ported from FFmpeg) | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later, public specification | van | ffmpeg-orákulum | van |
| `cfa4-realvideo` | Pure-Rust RealVideo 1.0/2.0/3.0/4.0 (RV10/RV20/RV30/RV40) decoder | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later | van | ffmpeg-orákulum | van |

### 3. Átvételi feltétel (ami minden kodekre teljesül kell legyen)
1. A crate README-je megnevezi a forrást és a licencet, és `docs/licensing.md` §5 tartalmaz sort a portolt részekről.
2. Van tesztje; ahol ffmpeg-orákulum van, az az ffmpeg 9.1-gyel fut (CI), és a tesztek kihagyják magukat, ha az ffmpeg nincs.
3. `cargo clippy -D warnings`, `cargo xtask layers`, `cargo xtask assets` zöld.
4. Rossz bemenetre `Result` hiba, nem összeomlás (R2.1, R2.4): minden kodekhez van fuzz-/hibás-bemenet teszt vagy az indoklás, miért nincs.

### 4. Eltérések és hiányok (a tábla alapján, a felelős munkamenet ellenőrizze a kódban)
- Ahol a README oszlop „hiányzik”, a README pótlása külön, kicsi docs-feladat.
- Ahol a Teszt oszlop „nincs külön”, a tesztek a `src/` fájlokban lehetnek: a pontos lefedettséget a jóváhagyás után mérjük.
- Az ffmpeg-orákulum nélküli kodekeknél (–) nincs külső bizonyíték; ezt a jóváhagyás után külön issue-ban rögzítjük, nem találgatunk.

### 5. Döntés, amit kérek
1. **Jóváhagyva: ez a fejezet utólagos tervként** a felsorolt kodekekre?
2. A hiányzó crate-nevekről (ha van) mondd meg, hogy mi legyen: a `main`-ben máshol vannak, vagy nincsenek meg.

## Fejezet 8 — Veszteségmentes videokodekek

### 1. Hatókör és szabályok
- Csak ami a `main`-ben van; új kodek nem része.
- Minden kodek `unsafe` és `unwrap` nélküli Rust (R2.2, R2.3), az L0-rétegben (R5.9), ffmpeg csak orákulum (AGENTS.md, R5.2).
- A licenc forrásonként a crate README „Sources” táblájában és a `docs/licensing.md` §5-ben; AGPL/GPL-2.0-only kód nincs.
- A nyilvános specifikáció hiánya ott, ahol a forrás portolt kód, a README-ben ki van mondva.

### 2. Kodekek és állapotuk

| Crate | Mi (a Cargo.toml leírása szerint) | Licenc / forrás jelölések (README) | Teszt | Ellenőrzés | README |
|---|---|---|---|---|---|
| `cfa4-huffyuv` | Pure-Rust Huffyuv (HFYU) decoder, clean-room except the Huffyuv MT (HYMT) slices, the 1.x classic tables and 4:2:0 (ported from FFmpeg) | LGPL-2.1, LGPL-2.1-or-later, clean-room | van | ffmpeg-orákulum | van |
| `cfa4-lagarith` | Pure-Rust Lagarith lossless video decoder (ported from FFmpeg) | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later, public specification | van | ffmpeg-orákulum | van |
| `cfa4-magicyuv` | Pure-Rust MagicYUV lossless video decoder (ported from FFmpeg) | GPL-3.0-or-later, LGPL-2.1, LGPL-2.1-or-later, public specification | van | ffmpeg-orákulum | van |
| `cfa4-utvideo` | Clean-room pure-Rust Ut Video decoder | lásd README | van | ffmpeg-orákulum | van |
| `cfa4-ffv1` | Clean-room pure-Rust FFV1 decoder (RFC 9043) | lásd README | van | ffmpeg-orákulum | van |

### 3. Átvételi feltétel (ami minden kodekre teljesül kell legyen)
1. A crate README-je megnevezi a forrást és a licencet, és `docs/licensing.md` §5 tartalmaz sort a portolt részekről.
2. Van tesztje; ahol ffmpeg-orákulum van, az az ffmpeg 9.1-gyel fut (CI), és a tesztek kihagyják magukat, ha az ffmpeg nincs.
3. `cargo clippy -D warnings`, `cargo xtask layers`, `cargo xtask assets` zöld.
4. Rossz bemenetre `Result` hiba, nem összeomlás (R2.1, R2.4): minden kodekhez van fuzz-/hibás-bemenet teszt vagy az indoklás, miért nincs.

### 4. Eltérések és hiányok (a tábla alapján, a felelős munkamenet ellenőrizze a kódban)
- Ahol a README oszlop „hiányzik”, a README pótlása külön, kicsi docs-feladat.
- Ahol a Teszt oszlop „nincs külön”, a tesztek a `src/` fájlokban lehetnek: a pontos lefedettséget a jóváhagyás után mérjük.
- Az ffmpeg-orákulum nélküli kodekeknél (–) nincs külső bizonyíték; ezt a jóváhagyás után külön issue-ban rögzítjük, nem találgatunk.

### 5. Döntés, amit kérek
1. **Jóváhagyva: ez a fejezet utólagos tervként** a felsorolt kodekekre?
2. A hiányzó crate-nevekről (ha van) mondd meg, hogy mi legyen: a `main`-ben máshol vannak, vagy nincsenek meg.

## Változásnapló

| Dátum | Változás |
|---|---|
| 2026-12-12 | A nyolc családi terv egyetlen projektté (CFA4-KODEK-UTOLAGOS-001) vonva, István döntése szerint; jóváhagyva. |
| 2026-12-12 | 1.1: a 5–8. fejezet tábláiban a félrevezető „ffmpeg-orákulum” bejegyzések javítva (avs2: davs2, avs3: uavs3d, lcevc: LCEVCdec, jxl: djxl, heif: libheif), a hap „nincs külön” teszt-bejegyzése pontosítva (`crates/codecs/tests/hap_oracle.rs`). Kódellenőrzés alapján; István jóváhagyta. A többi szöveg változatlan. |
