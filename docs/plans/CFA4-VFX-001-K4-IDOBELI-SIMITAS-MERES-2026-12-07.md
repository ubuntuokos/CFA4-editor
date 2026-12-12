# K-4 (időbeli simítás a matte-on): mérés és javaslat – jóváhagyásra

**Dátum:** 2026-12-07 · **Állapot:** JAVASLAT (nem jóváhagyott; PR-ban nem szerepel, R1.14a) · **Alap:** kulcsoló-hiánylista K-4 („csak ha a Z0 `motion` jelenet mért villogása indokolja”), a K-1 (#249) és a K-3 (#303) a `main`-en.

## Mérés
Az alfa kockák közti átlagos változása (24 kocka, Z0 szintetikus jelenet, `mean |Δalfa|`), összevetve a valós alfa változásával:

| Jelenet | Kulcsoló | mean \|Δalfa\| | mean \|Δvalós\| |
|---|---|---|---|
| motion | Color Key (tol. 40, feather 10) | 0,1027 | 0,1079 |
| motion | Translucent Screen Key | 0,1005 | 0,1079 |
| noisy (álló) | Color Key | 0,0024 | 0,0000 |
| noisy (álló) | Translucent Screen Key | 0,0035 | 0,0000 |

## Értelmezés
- A mozgó jelenetben a kulcsolók alfa-változása **a valós mozgást követi** (0,100 a 0,108-ra), nem villog: a matte nem „remeg” a valóshoz képest.
- Az álló, zajos jelenetben a felesleges változás (a villogás) 0,0024–0,0035, vagyis az alfa 0,3%-a; ez nem látható.
- **Következtetés:** a szintetikus anyagon **nincs mért villogás**, amely a K-4-et indokolná. Időbeli simítás mozgásnál ráadásul a valós mozgást is elkenné (késleltetné), tehát a mérés alapján nem érdemes elkészíteni.

## Javaslat
A K-4-et **nem kezdem el**; a hiánylistán „mérés után” sor marad, és csak valós felvételen mért villogás esetén nyitható újra. (Valós felvételem nincs; a „nincs licenc → saját kód” szabály szerint a szintetikus anyag a mérce.)

## Mit nem ellenőriztem
A mérés szintetikus; a zaj 2% egyenletes, kamerazaj-modell nincs; a mérést nem commitoltam (egyszeri szonda), a számok reprodukálásához egy 24 kockás ciklus kell a `key_synth::frame` fölött. A K-5 és K-7 a render F3/F4-re vár, ezek mérése nem készült el.
