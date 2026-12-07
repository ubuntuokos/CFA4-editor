# FFmpeg 9.0.2 → 9.1 átállás – figyelési jelentés (2. változat)

**Dátum:** 2026-11-27 · **Állapot:** friss, a teljes 9.1 bekerülése után · az 1. (előzetes, 2026-11-24-i) változatot ez váltja ki

## 1. Összefoglaló
**Az átállás megtörtént.** A `main` FFmpeg 9.1-et használ (`packaging/ffmpeg-version.env`: `CFA4_FFMPEG_VERSION=9.1`, minimum 9.1, előre fordított kiadás `ffmpeg-9.1-cfa4-1`, AMF-fejlécek `v1.5.3`).

| Lépés | PR | Állapot |
|---|---|---|
| Terv (FINAL 1.4) | #1810 → a #1818-cal került be | kész |
| F0 – egyetlen verzióforrás | #1818 | beolvasztva 2026-11-24 18:22 UTC |
| F1 – váltás 9.1-re | #1826 | **beolvasztva 2026-11-25 00:18 UTC** (teljes validációval) |
| Utómunka: DNx a SMPTE ST 2019-1 szerint, FFmpeg-mód kapcsolóval | #1837 | nyitott |
| P3 – hardveres mérés (R9) | – | még nem indult |
| F2 – új 9.1-es képességek | – | még nem indult (mindegyik külön jóváhagyással) |

## 2. CI és orákulumok
- A #1826 a teljes validációval ment be, tehát a 9.1-es orákulumok a végső fejen zöldek voltak.
- **DNxHR HQX (cid 1271):** a 11-24-i piros futás korai volt, mert az FFmpeg 9.1 még fordult (István pontosítása). A végső PR viszont egy valódi 9.1-es változást is rögzít: a DNxHR HQX kvantálási súlyait a 9.1-hez igazították. A régebbi FFmpeg-gel készült fájlok dekódolása ezért eltérhet. Ebből nőtt ki a #1837 (CFA4-DNX-SPEC-001): alapból a szabvány szerint dekódol, és az FFmpeg által írt fájlokat automatikusan FFmpeg-módban kezeli.
- Kikapcsolt vagy kihagyott orákulumtesztről nem tudok.

## 3. A korábbi észrevételek állapota
| # | Észrevétel | Állapot |
|---|---|---|
| 3.1 | A kötések (rsmpeg/rsmedia) törhetnek az ABI-ugrásnál | **lezárva**: a `cfa4-ffmpeg` a 9.1-gyel fordul és zöld |
| 3.2 | R9 GPU | **lezárva** (István, 11-25): a fő mérés a gyengébb **RTX A1000**-en (alsó korlát), mellé kiegészítő mérés az **RTX A4000**-en. Javaslat: a P3 leírásába mindkettő kerüljön be. Ha valamelyik kimarad, egy sor kell a `docs/development/deferred-physical-tests.md` listába |
| 3.3 | Az F0 után az R1 verzióellenőrzésen elbukó nyitott PR-ok | **nyitott**, lásd 4. |
| D10 | NVDEC CUARRAY: legalább 610-es NVIDIA-meghajtó kell hozzá | **nyitott tulajdonosi döntés**; a terv javaslata: „később”, addig az Ubuntu 12.1.14-es fejlécei, CUARRAY nélkül |

## 4. Az F0/F1 után igazítandó nyitott PR-ok
A 11-24 óta egyik sem frissült, ezért a következő CI-futásukon elbuknak:

| PR | Utolsó frissítés | Gond | Javaslat |
|---|---|---|---|
| #1125 CI FFmpeg 9.0.2 oracle without x264/x265 | 11-15 | a régi `install-ffmpeg-9.0.2.sh`-t és a workflowkat módosítja: merge-konfliktus, és 9.0.2-re szól | lezárni, vagy újraírni a `scripts/ci/install-ffmpeg.sh`-ra és a 9.1-re |
| #1778 VVC-02 G2 | 11-23 | `crates/codecs/tests/vvc_perf.rs`-ben `9.0.2` | a verziót a `ffmpeg-version.env`-ből olvasni, vagy kivétellistára tenni, ha mérési forrás |
| #1093 Add CFA4 development rules | 11-12 | `CLAUDE.md`-ben `9.0.2` | a verziószám helyett a verziófájlra hivatkozni |

## 5. Fizikai teszt
A P3 (R9) referenciagépes mérése még nem indult el, tehát nincs kihagyott mérés, amit fel kellene venni a listába.

## Jóváhagyásra / döntésre
- **A)** D10: maradjon-e a „később” (CUARRAY csak 610-es meghajtóminimum után)?
- **B)** A 4. pont három PR-jának igazítása (vagy a #1125 lezárása) a saját szálaikban.
- **C)** A P3 mérés leírása: A1000 a fő mérés, A4000 a kiegészítő.
