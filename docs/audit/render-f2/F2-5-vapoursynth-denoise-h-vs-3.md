# F2-5: VapourSynth zajszűrés (H-VS-3) az FFmpeg legjobb szűrőjéhez képest, és a licenc-döntési pont

> **Javítás (2026-12-19):** a VapourSynth-oldali számok tartománytévesztés (limited/full) miatt hibásak voltak; a javított eredmény és a következtetés az [F2-7](F2-7-vapoursynth-javitas-es-forrasok.md) jelentésben van. Ez a jelentés az F2-7-ig tévesen szerepelt.

**Dátum:** 2026-12-13 · **Állapot:** JÓVÁHAGYVA (István, 2026-12-13), változatlan tartalommal. A licencpont 1. kérdésére (mérés kizárólag mérési célra, eldobható környezetben; D1-ben GPL-2.0-only esetén a komponens kizárt marad) István a „jóváhagyom, mehet” válasszal igent mondott. Jelleg: mérés, nem integrációs döntés (D1 dönt).
**Jelleg:** mérés, nem integrációs döntés (D1 dönt). Az előregisztráció (2026-11-23) VapourSynth sorát nem módosítja.

## Környezet
VapourSynth R82 (LGPL-2.1-or-later), Python 3.13.18, külön eldobható venv (A11: csak a worker-POC-hoz; a CFA4 nem függ tőle). Plugin: BM3D 12.0 (MIT), ffms2 5.2.1 (MIT), vs-jetpack 3.0.0 (MIT). FFmpeg 6.1.1 (a felhő-konténer rendszer-FFmpeg-je, nem a CFA4 rögzített FFmpeg-je; a szűrők a mérés szempontjából azonosnak vehetők, de ez eltérés).

## Mérés (H-VS-3: zajcsökkentés)
- **Fixture:** `retouch_noisy` generátora (`testsrc2` 1280×720 25 fps, `noise=alls=40:allf=t+u`, libx264 crf 10), az első **20 kocka**, csak a fényerőcsatorna (gray). **Zajmentes igazság:** ugyanaz a `testsrc2` zaj nélkül.
- **Metrika:** kockánkénti PSNR és SSIM az igazsághoz képest; a kockák bootstrap 95%-os CI-a (5000).
- **FFmpeg oldal:** 17 beállítás (hqdn3d ×4, atadenoise ×2, fftdnoiz ×5, vaguedenoiser ×2, nlmeans ×4), a **legjobb** beállítás a ugyanezen a felvételen választva (ez az FFmpeg javára torzít, a küszöb így szigorúbb).
- **VapourSynth oldal:** `bm3d` Basic+Final (térbeli) és VBasic/VFinal (időbeli, radius 1), σ ∈ {10, 20, 40, 60}.

| | PSNR átlag | SSIM átlag |
|---|---|---|
| **Legjobb FFmpeg:** `nlmeans s=10` | **37,32 dB** | **0,9642** |
| **Legjobb VapourSynth** (PSNR): BM3D időbeli σ=20 | 28,16 dB | 0,9335 |
| VapourSynth legjobb SSIM: BM3D időbeli σ=40 | 28,00 dB | 0,9636 |
| (referencia) hqdn3d erős 40:30:50:40 | 34,49 dB | 0,8625 |

**Különbség (VS − legjobb FFmpeg):** PSNR **−9,16 dB** (95% CI −9,18 … −9,14), SSIM **−0,0005** (CI −0,0007 … −0,0004).
**Küszöb (előregisztrált):** PSNR ≥ +1,0 dB és SSIM ≥ +0,005 a CI alsó határán → **nem teljesül** (a PSNR 9 dB-lel rosszabb, az SSIM a mérési zajon belül azonos).

## Korlátok és amit nem állítok
- A BM3D-t **csak egy beállításcsaláddal** próbáltam (σ-rács, alapértelmezett blokkméret, lépés és profil); a hangolása (blokklépés, `bm_range`, profil, fényerőn kívüli csatornák, a σ-skála) nem történt meg, ezért ez **nem azt bizonyítja, hogy a BM3D általában rosszabb**, csak azt, hogy ezen a beállításon, ezen a fixture-ön nem előnyös. A PSNR 28 dB körüli fennsíkja azt jelzi, hogy a BM3D itt a zaj egy részét nem távolítja el (a zaj időben-térben egyenletes és a fixture éles szegélyű tesztábra).
- A hipotézis négy részből áll (H-VS-1 deinterlace, H-VS-2 IVTC, H-VS-3 zajcsökkentés, H-VS-4 debanding); ez **csak a H-VS-3-at** méri, és nem a retusáló szűrőkészlet egészét.
- A zajmodell szintetikus (egyenletes időbeli+térbeli zaj), a videó x264-es (crf 10) tömörítésen ment át; valódi zajra az arány eltérhet.
- Csak 20 kocka, egy felvétel, nem referenciagép; a mérés minőségi (PSNR/SSIM), a gépfüggés kicsi.

## Licenc-döntési pont (a H-VS-1, H-VS-2, H-VS-4 előtt)
A deinterlace (QTGMC), az IVTC és a debanding mérése olyan pluginokat kíván, amelyek licence az F1 audit szerint PENDING, és a PyPI-csomagok metaadata szerint:

| Plugin | Csomag licenc-azonosítója | Megjegyzés |
|---|---|---|
| mvtools (v29) | `GPL-2.0` | a csomag licencfájlja csak a GPL-2 szöveg; a „vagy későbbi” kikötés a forrásfejlécben lehet, ezt itt nem láttam |
| znedi3 (3.3) | `GPL-2.0` | ugyanaz |
| eedi3 (10.0) | `GPL-2.0-or-later` | GPL-3-kompatibilis |
| neo_f3kdb (debanding) | nincs a PyPI-n | az F1 szerint GPL-3.0, csak külön folyamatban |

Az AGENTS.md (R3.2) a **GPL-2.0-only** kódot kizárja a CFA4 saját kódjából. A mérés eldobható venv-ben, a CFA4 tárolóba kerülő kód vagy függőség nélkül nem érint CFA4-kódot, az integráció viszont attól függne, hogy az „or later” kikötés fennáll-e.

**Döntés kell tőled:**
1. Futtathatom-e az mvtools- és znedi3-alapú QTGMC-láncot **kizárólag mérési célra**, eldobható venv-ben (CFA4-kód és -függőség nélkül), azzal a feltétellel, hogy a D1-ben GPL-2.0-only esetén a komponens REJECT/BLOCKED marad?
2. Ha nem, a H-VS-1, H-VS-2 és H-VS-4 mérése elmarad, a VapourSynth az F2-ben csak a zajcsökkentésen (H-VS-3) értékelhető, amelyen most nem előnyös.

## Következő lépés (döntés nélkül)
A BM3D beállítástér bővítése (blokklépés, profil, σ), hogy a H-VS-3 ítélete ne egyetlen konfiguráción álljon; a bővített rácsot a mérés előtt rögzítem a jelentésben.

## Reprodukálás
POC-kód nem kerül a repóba. Projektmappa: `render-f2/f2_vs_h_vs3.py`, `render-f2/f2_vs_h_vs3.json` (kockánkénti értékek).
