# Kulcsoló-hiánylista (VFX-katalógus, VFX-5) – jóváhagyásra

**Dátum:** 2026-12-07 · **Állapot:** VÉGLEGES, JÓVÁHAGYVA (István, 2026-12-07); a megvalósítást külön munkamenet végzi · **Alap:** zöldháttér/AI-mattolás terv S4 és Z2 (a hiánylista-sor szabálya), `CFA4-VFX-001` VFX-1 besorolás és VFX-5 sorrend (István, 2026-11-27), Z2-0 mérés (referencia), a `main` effektregisztere.

## 1. Mi van ma a CFA4-ben (kulcsolás)
| Effekt | Állapot |
|---|---|
| Ultra Key, Color Key, Luma Key, Track Matte Key | a `main`-en, régi |
| Edge Thin (Color Key paramétere, Z1a) | a `main`-en |
| **P0-1 Spill Suppress** | a `main`-en (saját kód, szintetikus mérés) |
| **P0-2 Difference Matte** (clean plate) | PR #198, Ready for review, nincs beolvasztva |
| **P0-3 Inner/Outer Matte** (garbage matte, élbecslés) | PR #236, Ready for review, nincs beolvasztva |

## 2. A hiánylista (csak forrásolt hiányok; a forrás a Z0/Z2-0 mérés vagy a terv sora)
| # | Hiány | Forrás | Mért állapot / cél | Sorrend | Függés |
|---|---|---|---|---|---|
| K-1 | **Áttetszést (translucency) becslő képernyőszín-kulcsoló** | Z2-0: a smoke jelenetben a referencia MAE 0,010 a CFA4 0,11 ellenében | cél: smoke MAE ≤ a Color Key felére, a szilárd előtér hibája nem romlik (lásd 3. pont) | P1 | K-2 előnyös |
| K-2 | **Spill-tudatos matte-becslés** (a spill ne okozzon lyukat a becslőben) | a 3. pont előzetes mérése | cél: hole (a szilárd előtéren) ≤ a Color Key értékének kétszerese a Z0 disc/uneven/noisy jeleneteken | K-1 előtt vagy vele együtt | P0-1 |
| K-3 | **Matte-tisztítás**: choker, simító/éles finomítás (vezetett szűrő) | terv S4/Z2, VFX-5 P2 | cél: az él-MAE csökken a Color Key + Edge Thin-hez képest, alfa csak finomodik | P2 | K-1 |
| K-4 | Opcionális **időbeli simítás** a matte-on (villogás ellen) | terv Z2 („mérés alapján”) | csak ha a Z0 `motion` jelenet mért villogása indokolja | mérés után | K-1, K-3 |
| K-5 | **Alfa-export QC** bővítés (alfa-megőrzési jelentés) | terv S14, Z2 | jelentés a render-exportban | P2-vel párhuzamos | render F3/F4 |
| K-6 | **Ultra-ág törlése** az `effects.rs`-ből | terv 6. pont (Z1a, külön PR) | hostile-teszttel | külön PR | – |
| K-7 | WGSL kulcsoló | terv Z2 | csak mért igényre, F4 után, CPU-referenciával | F4 után | render F4 |

**Nem hiány:** a despill (P0-1), clean plate (P0-2) és garbage matte (P0-3) elkészült; a hajra az AI-matte (Z3) az indok, nem új kulcsoló.

## 3. Előzetes mérés a K-1-hez (kód nélküli döntéshez; a prototípus nincs commitolva, nincs PR-ban)
Egy kísérleti színkülönbség-alapú becslő (a `key - másik két csatorna súlyozott átlaga` arányából az áttetszés) a Z0 szintetikus jeleneteken, Color Key (tolerancia 40, feather 10) mellett:

| Jelenet | Becslő MAE | Color Key MAE | Becslő hole | Color Key hole |
|---|---|---|---|---|
| smoke | 0,0365 | 0,1139 | 0,00 | 0,00 |
| disc | 0,0529 | 0,0141 | 0,17 | 0,00 |
| uneven | 0,0810 | 0,0190 | 0,17 | 0,00 |
| noisy | 0,0530 | 0,0141 | 0,17 | 0,00 |
| hair | 0,0762 | 0,0430 | 0,59 | 0,00 |

Tanulság: az áttetsző foltnál a becslő háromszor pontosabb, de a spillel szennyezett előtéren lyukat vág (a spill növeli a zöld csatornát, ezért a becslő átlátszónak ítéli). **A K-1 csak a K-2-vel együtt hasznos**: a becslőnek a spill-kompenzált színnel kell dolgoznia, vagy a Spill Suppress (P0-1) mögé kell kötni. A számok szintetikusak, hangolatlanok; a becslő alapértékei nincsenek a mérésre hangolva.

## 4. DÖNTÉS (István, 2026-12-07): jóváhagyva
1. A K-1…K-7 sorai és sorrendje érvényes.
2. A K-1 és K-2 **egy PR-ban** készül (külön nem használható).
3. A K-6 (Ultra-ág törlése) külön, későbbi PR.
A megvalósítást külön munkamenet végzi, a VFX-1 szabályai szerint: saját kód, külön PR Ready for review, „Gazda: …” issue, beolvasztás nélkül. Kiindulás: a kísérleti prototípus (az előzetes prototípus a projekt `poc/` mappájában, nincs commitolva); a mérési kapu a 2. pont célja.

## 5. Mit nem ellenőriztem
A G-33 mátrixsor és a VFX-CATALOG hiánylista-fejezete a repóban csak a soraiban szerepel, külön „kulcsolók” táblázat nincs; ez a lista ezt a táblázatot hozza létre. A K-3…K-7 célértékei javaslatok, a mérésük nem készült el.
