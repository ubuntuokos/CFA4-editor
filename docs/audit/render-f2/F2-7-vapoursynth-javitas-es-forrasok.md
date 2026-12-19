# F2-7: VapourSynth mérések javítása (tartománytévesztés), H-VS-2 és H-VS-4, forráselemzés

**Állapot:** István jóváhagyta 2026-12-19; változatlan tartalommal került a repóba (R1.14a).
**Dátum:** 2026-12-18. **Projekt:** CFA4-RENDER-INTEGRATION-PLAN-001, F2.
**Környezet:** felhős konténer (4 mag, nem a referenciagép), Python 3.13, VapourSynth R82, FFmpeg 6.1.1 (nem a rögzített). Dobható venv, a repóba semmi nem kerül.

## 1. Javítás: az F2-5 (#851) és az F2-6 vázlat következtetései tévesek voltak
A VapourSynth-útvonalon a `resize.Point(format=GRAY8)` korlátozott (limited) tartományban hagyta a képet, míg az FFmpeg `format=gray` és a referencia teljes tartományú volt. Ez ~9 dB hamis büntetést adott a VapourSynth-nek. Javítva: `range_in=LIMITED, range=FULL`.
**Érvénytelen:** az F2-5 „BM3D −9,16 dB” és az F2-6 „QTGMC 27,87 dB” számai. A #851 már beolvadt; a számait ez a jelentés felülírja, a tervfájl megfelelő fejezetét István jóváhagyása után kell javítani.

## 2. Javított eredmények
| Hipotézis | FFmpeg legjobb | VapourSynth legjobb | Különbség | Előregisztrált küszöb |
|---|---|---|---|---|
| H-VS-3 zajcsökkentés (20 kocka, luma) | nlmeans s=10 p=7 r=15: 38,00 dB, SSIM 0,9693 | BM3D tr=1, σ=30: 37,91 dB, SSIM 0,9767 | PSNR −0,10 dB (CI −0,127…−0,071); SSIM +0,007 | ≥ +1,0 dB és SSIM ≥ +0,005: **PSNR nem teljesül**, SSIM igen |
| H-VS-1 deinterlace (24 kocka) | bwdif: 35,90 dB, 0,9805 | QTempGaussMC „H” konfig: 36,03 dB, 0,9809 | +0,135 dB (CI 0,104…0,174); SSIM +0,000 | **nem teljesül** |
| H-VS-2 IVTC (50 telecine kocka, 40 igazság) | fieldmatch+yadif+decimate: 0 sorrendhiba, 49,13 dB | VFM+VDecimate hangolva: 0 sorrendhiba, 49,11 dB | −0,02 dB | sorrendhiba 0: **teljesül**; nyereség nincs |
| H-VS-4 debanding | gradfun s=11 r=32: 0,1119 | f3kdb range=31 y=255: 0,0996 | −11 % sávosodási hiba | a metrika definíciója a baseline-on rögzítendő (lásd 4. pont) |

Megjegyzések:
- **IVTC:** alapértelmezett VFM-mel 12 sorrendhiba volt (a comb-detektor minden kockát „fésűsnek” látott). `micmatch=2, chroma=False, cthresh=30, mi=100, field=0` mellett 0 hiba. A paraméterek ugyanazon a fixture-ön lettek hangolva, tehát túlillesztés-gyanús; több fixture kell.
- **Deinterlace:** a `tff=True/False` azonos kimenetet adott (a klip mezősorrend-jelzője dönt).
- A H-VS-3/-1 CI-k kockák közötti bootstrapből jönnek; egy fixture, 20–24 kocka.

## 3. Bővítmények: honnan, milyen licenccel
A korábbi „nincs PyPI-n” állításom hibás volt: rossz csomagneveket kerestem. Telepíthető (pip, Linux x86_64):
| Csomag | Licenc (PyPI-metaadat) | Megjegyzés |
|---|---|---|
| vapoursynth-mvutensils (mvu) | GPL-2.0 | csak mérésre (R3.2) |
| vapoursynth-mvtools, znedi3 | GPL-2.0 | csak mérésre |
| eedi3m | GPL-2.0-or-later | |
| vapoursynth-vivtc | MIT | IVTC |
| vapoursynth-bm3d, ffms2, zsmooth, dctfilter | MIT | |
| vapoursynth-scenechange | LGPL-2.1+ | jelenetváltás-észlelés; az Av1an is ilyet használ |
| vapoursynth-resize2 | LGPL-2.1 | |
| vsjetpack 3.0.0 (QTempGaussMC) | a csomag szerint, ellenőrizendő | |
- **Nem PyPI-n:** neo_f3kdb, f3kdb. A `darealshinji/vapoursynth-plugins` gyűjteményből a `flash3kyuu_deband` (GPL-3+) forrásból lefordult, de API3-as, amit az R82 már nem tölt be. Egy ~60 soros API4-es illesztőt írtam (`f2_f3kdb_api4_shim.cpp`), ezzel mérhető. Ez eldobható POC; termékbe vitele külön döntés és licenc-ellenőrzés (GPL-3+ összeegyeztethető a CFA4-gyel, de a forrás átvétele a R3.1 szerinti nyilvántartást igényli).
- A gyűjtemény többi tagja (fmtconv WTFPL, dfttest/fft3dfilter/nnedi3/it/sangnommod/tdeintmod GPL-2+): csak forrásból, autotools; nem mértem.
- **Licenc-szabály:** a GPL-2.0-only összetevők (mvtools, znedi3, mvutensils) nem kerülhetnek CFA4-kódba; mérésre István jóváhagyta (2026-11-27 körüli döntés). A D1-ben kizártak maradnak, ha a nyereség nem indokolja.

## 4. Debanding mérőszám (javaslat, István hagyja jóvá)
Igazság hiányában: a bandázott kocka 81×81-es dobozszűrése a „sima” becslés; mérőszám = a 16×16-os átlagolt kimenet RMS-eltérése ettől (a dither kiátlagolódik, a sávlépcső megmarad); mellette a sor egyedi szintjeinek száma. Korlát: a fixture lineáris gradiens, 5 kocka gyakorlatilag azonos, így a CI nem értelmezhető. A f3kdb legjobb beállítása szélső (y=255, range=31); valós anyagon zajt/életlenséget okozhat. Ezért H-VS-4 „előny jelezve, nem eldöntve”.

## 5. Az István által küldött linkek elemzése
| Forrás | Mit találtam | Használható a CFA4-ben? |
|---|---|---|
| darealshinji/vapoursynth-plugins | autotools-gyűjtemény régi (API3) bővítményekkel | Csak forrásreferenciaként/portolva (API4-shim példa fent); összességében nem függőségnek |
| pypi vapoursynth-scenechange | LGPL-2.1+, kész Linux-wheel | Igen, jelenetváltás-észlelés a workerben; dinamikus kötés, LGPL-kompatibilis |
| vapoursynth.com/doc/packaging | bővítmények wheelként `…/vapoursynth/plugins`-be, autobetöltés; `py3-none` címke, `vapoursynth>=74`, példa `requires-python>=3.12` | Igen: a CFA4 worker venv-je így csomagolható; egy wheel minden Python 3-ra, ez az A11-et (kevés Python-verzió) támogatja |
| flossy83/QTGMC, DTL2020/QTGMC | **AviSynth**-szkriptek (`.avsi`), licenc nem szerepel, Linuxra nincs build | Nem közvetlenül: AviSynth nem CFA4-cél. A VapourSynth-oldali megfelelő a vs-jetpack QTempGaussMC, azzal mértem. Licenc hiányában kód nem vehető át (R3.2) |
| avisynth.nl QTGMC | a lap nem volt elérhető (503) | nem értékeltem |
| deepwiki Av1an VapourSynth | 429, nem volt elérhető | nem értékeltem; az Av1an Rust+VapourSynth, a scenechange ugyanonnan ismert |
| vsdb.top / beta.vsdb.top | bővítményadatbázis, upstream-címek, licencek nélkül | Útmutatónak jó a forrás megtalálására; licencet mindig a repóból kell ellenőrizni |
| homeofvapoursynthevolution.github.io | a lap csak a DFTTest-et mutatta | a szervezet repói (pl. f3kdb-utódok) forrásként számba vehetők, licencek ellenőrzése után |

## 6. Összegzés és kérdések (István dönt)
1. A VapourSynth egyik mért hipotézisen sem éri el az előregisztrált ≥ +1,0 dB-t; IVTC-n a hibaszám 0, de FFmpeg is eléri. A preregisztrációt nem módosítom.
2. D1-javaslat (nem kötelező): a VapourSynth worker maradhat opcionális „kényelmi” jelölt (QTGMC-stílusú deinterlace, scenechange), de a küszöböt nem teljesíti; az F1 licenc-ellenőrzés a GPL-2.0-only összetevőkre érvényes.
3. A debanding mérőszám (4. pont) jóváhagyása kell, mielőtt H-VS-4-et lezárom.
4. A #851 (F2-5) tévesen szereplő számainak javítása a tervfájl megfelelő fejezetében: jóváhagyással, külön PR-ban (R1.14b szerint a tervfájl fejezetként, nem új fájl; a korábbi F2-x jelentések a `docs/audit/render-f2/` alatt vannak, a szabály értelmezésében kérem a döntést).
5. A két nem elérhető oldal (avisynth.nl, deepwiki) később újra megnézhető.

## Reprodukálás
POC-kód nem kerül a repóba. Projektmappa: `render-f2/f2_vs_ivtc.py`, `f2_vs_ivtc_tuning.py`, `f2_vs_deband.py/.json`, `f2_f3kdb_api4_shim.cpp`.
