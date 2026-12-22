# F2-4: OpenImageIO veszteséges EXR-tömörítések mérése (PXR24, B44, B44A, DWAA, DWAB)

**Dátum:** 2026-12-12 · **Állapot:** JÓVÁHAGYVA (István, 2026-12-12), változatlan tartalommal. Jelleg: mérés, nem integrációs döntés (D1 dönt). A tűrések az F2-3 4. szakaszából jönnek, a mérés előtt rögzítve; a mérés új maggal (20261212) generált képen futott, nem az F2-1-ben látott fixture-ön. OpenImageIO 3.2.3.0, 640×360, 3 csatorna.
**Jelleg:** mérés, nem integrációs döntés (D1 dönt). A tűrések az F2-3 4. szakaszából jönnek, a mérés előtt rögzítve (István jóváhagyta 2026-12-12); a mérés **új maggal (20261212)** generált képen futott, nem az F2-1-ben látott fixture-ön. OpenImageIO 3.2.3.0, 640×360, 3 csatorna.

## Eredmény
| Tömörítés | Forrás | Mért | Tűrés (előre rögzített) | Ítélet |
|---|---|---|---|---|
| ZIP (veszteségmentes baseline) | f32 | legnagyobb hiba 0 | 0 | PASS |
| PXR24 | f32 | legnagyobb relatív hiba 1,53e-5 | ≤ 2⁻¹⁵ = 3,05e-5 | **PASS** |
| B44 | f32 | legnagyobb abszolút hiba 0 | 0 (az f32 csatorna nem tömörödik) | **PASS** |
| B44A | f32 | legnagyobb abszolút hiba 0 | 0 | **PASS** |
| B44 | half | legnagyobb relatív hiba 5,98 | ≤ 2⁻¹⁰ = 9,8e-4 | **FAIL a rögzített mérőszámmal** |
| B44A | half | legnagyobb relatív hiba 5,98 | ≤ 2⁻¹⁰ | **FAIL a rögzített mérőszámmal** |
| DWAA | f32 | PSNR 54,4 dB (legnagyobb abszolút hiba 0,079) | ≥ 45 dB | **PASS** |
| DWAB | f32 | PSNR 54,4 dB (legnagyobb abszolút hiba 0,079) | ≥ 45 dB | **PASS** |

Fájlméretek (B44 half 605 kB, DWA ≈ 285–293 kB, PXR24 1,36 MB, B44 f32 2,77 MB = a tömörítetlen csatornák): a DWA a legkisebb, a B44 f32 képen nem tömörít (várható).

## Amit őszintén jelzek
- **A B44 half-forrású tűrésem hibás mérőszám volt.** A relatív hiba a 0 körüli mintákon nem értelmezhető (a legnagyobb relatív hiba ott keletkezik, ahol az érték közel 0; az éleknél a B44 4×4-es blokkja a nullához közeli értékeket elmossa). A szabály szerint a mérést az előre rögzített mérőszámmal ítéltem: **FAIL**. Nem írom át utólag PASS-ra. A helyes mérőszám abszolút hiba lenne a félpontos csúcsra vetítve; ezt csak **új, jelölt verziójú melléklettel, újabb mérés előtt** vezethetem be, a döntés tiéd.
- A DWA 45 dB-je javaslat volt (nem baseline-ból); a mért 54,4 dB ezt 9 dB-lel teljesíti, de a küszöb megválasztása a te döntésed marad.
- A B44 f32-n mért 0 hiba azt jelenti, hogy a formátum az f32 csatornát nem is tömöríti (a fájl a tömörítetlennel egyező méretű), ez **nem tömörítési előny**.
- Egy képen, egy magon mért érték, nem sokszoros futás; 4 magos felhő-konténer; nem referenciagép (hibaértékek, nem sebesség).

## Összegzés a H-OIIO-1-hez (nem D1-döntés)
- Pixelhűség: veszteségmentes tömörítéseken 0; PXR24, B44 (f32), DWA az előre rögzített tűrésen belül.
- A B44 half-forrású FAIL a mérőszám hibája miatt nem értékelhető az OIIO ellen; abszolút-hibás mellékletre vár.
- A CFA4 saját olvasója a B44/B44A/DWAA/DWAB formátumokat nem olvassa (F2-1), tehát a lefedettségi előny a veszteséges családon is fennáll.
- Hátra: MQ-3 dönthető konfigurációs kérdése (F2-3), referenciagépes futás, majd VapourSynth.

## Reprodukálás
POC-kód nem kerül a repóba. Projektmappa: `render-f2/f2_oiio_lossy.py`.
