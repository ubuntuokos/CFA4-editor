# F2n – az FFmpeg 9.1 megújult AAC-kódolója mint orákulum és összevetési alap (terv jóváhagyásra)

**Dátum:** 2026-11-28 · **Állapot:** JÓVÁHAGYVA (István, 2026-11-28 07:10: A igen, B2 – csak táblázat, küszöb nélkül, C igen)
**Alap:** `docs/plans/CFA4-FFMPEG-9.1-001.md` F2n sora (R6, R10), [kovetkezo-lepesek.md](kovetkezo-lepesek.md) (JÓVÁHAGYVA, 3. sor)

## Mit változtatott a 9.1
A Changelog szerint „extensively improved AAC encoder”. Az `ffmpeg -h encoder=aac` kimenete alapján (fekete dobozként nézve, a forrását nem olvastam, lásd lent) ezek az újdonságok:
- új, **alapértelmezett** `nmr` kódoló (noise-to-mask ratio scalefactor trellis), a `twoloop` és a `fast` mellett,
- rate control: `-aac_rc cbr` (corridor és leaky bucket) vagy `abr`,
- sebességfokozatok: `-aac_nmr_speed 0–4`,
- `-aac_allow_71wide`.

## Mit tud ma a CFA4, és mi hiányzik
Helyben megnéztem a forrásból épített FFmpeg 9.1-gyel, `CFA4_REQUIRE_ORACLES=1` mellett:
- `crates/aac/tests/decoder_oracle.rs`: **zöld**. A saját dekóderünk az FFmpeg által kódolt 13 folyamon legfeljebb 2,2·10⁻⁷ eltéréssel egyezik az FFmpeg dekóderével. Mivel az `nmr` lett az alapértelmezett, ez már részben az új kódolót teszteli.
- `crates/aac/tests/encoder_oracle.rs`: **zöld** (6 teszt, a bitráta-eltérés legfeljebb 0,1%).

Hiányok:
1. A dekóder-orákulum minden esete `-aac_pns 0`-val fut, így a PNS-t, vagyis az FFmpeg alapbeállítását, csak egy kézzel írt folyam teszteli. Az új kódoló PNS-szel, intenzitás-sztereóval és `abr` rate controllal készült kimenetét nem teszteli semmi.
2. A saját kódolónkat ma csak abszolút küszöbökhöz mérjük (SNR, bitráta). Az FFmpeg kódolójához mint összevetési alaphoz nem.
3. A terv F2n-sora FFmpeg-tartalékot is említ az „AAC-only” exporthoz a routerben. Ezt viszont a saját kódolónk már tudja: az AAC Audio export (`.m4a` és ADTS `.aac`, #814, `crates/export/src/aac_out.rs`). A `target-app-parity.md` „Missing: AAC-only audio” sora ezért elavult.

## Lépések (egy PR, csak teszt és dokumentáció)
| # | Mit | Hol |
|---|---|---|
| 1 | **Dekóder-orákulum az új kódolóra:** új esetek PNS-szel (az alapbeállítással), `nmr` / `twoloop` / `fast` kódolóval, `abr` rate controllal és `aac_nmr_speed 0` és `4` értékkel, 1–8 csatornán és több mintavételi frekvencián. A PNS-es sávok zaja véletlen, ezért ott a mérce a meglévő kézzel írt PNS-teszt módszere: képkockánkénti és sávonkénti energia. A többi sávban marad a mintánkénti egyezés | `crates/aac/tests/decoder_oracle.rs` |
| 2 | **Kódoló-összevetés:** ugyanazok a jelek (sweep, zaj, beszéd, akkordok, kattanások) a saját kódolónkkal és az FFmpeg 9.1 `aac`-ével, azonos bitrátán. Mindkettőt ugyanaz a dekóder bontja ki, és táblázat készül: bitráta, sávszélesség, SNR, szegmentális SNR, tranziens-előzaj (pre-echo) a kattanásoknál. Lásd a **B** pontot | új: `crates/aac/tests/ffmpeg_encoder_compare.rs` |
| 3 | A verzió a `packaging/ffmpeg-version.env`-ből jön. Régebbi FFmpeggel a 9.1-es esetek kihagynak (`CFA4_REQUIRE_ORACLES=1` mellett hibával) | a két tesztfájl |
| 4 | Dokumentáció: a terv F2n-sora („kész”, és hogy az FFmpeg-tartalék a routerben elmarad, lásd **C**), a `target-app-parity.md` elavult „AAC-only audio” sorának javítása, a `crates/aac/README.md` tesztlistája | `docs/` |

**Clean-room:** a `crates/aac` README-je szerint FFmpeg-kódot nem olvastunk és nem portoltunk. Ez így is marad. Az FFmpeg kódolóját csak fekete dobozként használom (parancssor, kimeneti fájl), az `aacenc*.c` forrást nem nyitom meg.

## Ütközés
A `crates/aac` és a `docs/target-app-parity.md` fájlhoz nyitott PR-t ellenőrzök indulás előtt. Ha van ilyen, a sorbanállási szabály szerint megvárom.

## Elfogadás
- A tesztek zöldek a 9.1-gyel, a CI-ben is, `CFA4_REQUIRE_ORACLES=1` mellett.
- Ha a saját dekóder valamelyik új esetnél eltér, a tesztet nem lazítom. A hibát külön jelentem, és javítási javaslatot írok md-ben.

## Becslés
Kb. 3–5 óra.

## Jóváhagyásra
- **A)** Az F2n ebben a formában (1–4. lépés, csak teszt és dokumentáció). **Javaslat: igen.**
- **B)** A kódoló-összevetés legyen
  - **B1 (javaslat):** táblázat és egy durva küszöb: a saját kódolónk szegmentális SNR-je ugyanazon a bitrátán legfeljebb 3 dB-lel maradhat el az FFmpeg-étől. Az SNR nem hallásalapú mérce, ezért szigorúbb küszöb hamis hibát adna.
  - **B2:** csak táblázat, küszöb nélkül.
- **C)** Az FFmpeg-tartalék az „AAC-only” exporthoz a routerben **maradjon el**, mert a saját kódoló ezt már tudja (#814, Rust first). A terv F2n-sora ezt rögzíti. **Javaslat: igen.**

## Eredmény (2026-11-28)
PR: [#1941](https://github.com/ubuntuokos/CinemaFundArchitecture4/pull/1941), **Ready for review**, a Gazda-listán (#1910). Helyben és a CI teljes validációjában ([46115801590](https://github.com/ubuntuokos/CinemaFundArchitecture4/actions/runs/46115801590)) is zöld, `CFA4_REQUIRE_ORACLES=1` mellett; az új tesztek lefutottak, nem hagyták ki őket. Csak a nem blokkoló Qt 6 GUI jobok pirosak, ezek függetlenek.
- **Dekóder:** az új kódolómódokon (NMR, two-loop, ABR, speed 4, IS+M/S, 5.1, 7.1) PNS nélkül mintánként egyezik, a legnagyobb eltérés 1,7·10⁻⁷. Az alapbeállítással, PNS-szel a terc-sávonkénti teljesítmény legfeljebb 0,81 dB-lel tér el. **Dekóderhibát nem találtam.**
- **Kódoló-összevetés** (táblázat, küszöb nélkül): az FFmpeg 9.1 kódolója tonális jelen (akkordok) azonos bitrátán 13–20 dB-lel nagyobb SNR-t ér el, beszédszerű jelen 3–7 dB-lel, és közben a bitráta jóval a megadott alatt marad (128k helyett 83k). A kattanásoknál, vagyis a tranzienseknél a saját kódolónk jobb. Az SNR nem hallásalapú mérce, de a különbség nagy. Ezért javasolnék később egy külön tervet a saját AAC-kódoló minőségéről (pszichoakusztikus modell, tonális sávok kvantálása). Ez nem része az F2n-nek.
