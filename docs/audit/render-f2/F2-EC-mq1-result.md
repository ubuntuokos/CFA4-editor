# F2: MQ-1 mérés az EC-jelölten (#11) – eredmény

**Dátum:** 2026-11-25 · **Jelleg:** mérés, nem integrációs döntés (D1 dönt) · **Anyag:** szintetikus (F2-0 fixture: 3 réteg, −0,2…4,0, `f64` igazság).
**Jelölt:** a F1 audit szerinti állapot, `171e92b07720` (0.24.1, MIT OR Apache-2.0), csak olvasásra klónozva a CFA4 tárolón kívülre; **a CFA4 tárolóba semmi nem került belőle**.
**Módszer:** izolált harness a CFA4 tárolón kívül (`/mnt/project-files/poc/f2-ec-mq1/`), amely a jelölt saját raszter-kompozitorát (`composite_warp_changed`, az a lépés, amellyel a rétegeket a vászonra helyezi) futtatja a mérő F2-0 fixture-én, és az F2-0 mérővel (`range_meter.rs`, ugyanaz a forrásfájl, nem másolat) méri. Mindhárom bitmélység-módot a jelölt saját kvantáló függvényeivel és szintjeivel (8 bpc: 255, 16 bpc: 32768, 32 bpc: nincs kvantálás) futtattam.

## Eredmény

| Mód | Minták | Tartományon kívüli | Legnagyobb hiba (tartományon kívül) | 0..1-be vágott | MQ-1 |
|---|---|---|---|---|---|
| **32 bpc (float)** | 6144 | 3856 | 4,74e-7 (határ 1,94e-6) | 0 | **PASS** |
| 16 bpc (32768 szint) | 6144 | 3856 | 1,82 | 3856 | FAIL |
| 8 bpc (255 szint) | 6144 | 3856 | 1,83 | 3856 | FAIL |

- **32 bpc:** a kimenet −0,1625 … 2,575 (az igazság tartománya); a hibák **megegyeznek a CFA4 CPU-alapvonalával** (4,74e-7 és 1,25e-7 tartományon belül), tehát a jelölt Normal módú rétegelhelyezése 32 bit/csatornán úgy tartja meg a tartományon kívüli értéket, mint a CFA4.
- **16 és 8 bpc:** a rétegek forrása és minden elhelyezés eredménye 0..alfa közé vágódik (a jelölt `quantize_levels` a színt `0..=alfa`-ra szorítja), így a kimenet 0,0 … 1,0, és mind a 3856 tartományon kívüli minta elvész. Ez a F1 auditban előre jelzett viselkedés (8/16 bites projektben minden réteg után kvantál), most mérve.
- A 16 bpc a jelölt szerint 15+1 bites (1,0 = 32768), de a kvantáló a 1,0 fölé nem enged, ezért a „≥ 16 bit” sem teljesíti az MQ-1-et.

## Mit jelent a H-EC-1-re
A hipotézis (32 bites ábrázolás rétegenkénti kvantálás nélkül futtatható, **a jelölt módosítása nélkül**): a kompozitor-primitív szintjén **igazolt**, a 32 bpc módban. A feltétel az, hogy a projekt 32 bpc legyen; **a jelölt alapértelmezett projektmélysége 8 bpc**, tehát a CFA4-adapternek 32 bpc-t kell kérnie, a 8/16 bpc út MQ-1-hez nem használható.

## Amit ez nem állít
- Csak a Normal módú elhelyezést mértem (a CFA4 alapvonal is ezt). A többi keverési módot, az effektláncot, a színkezelést (MQ-3), az alfa-konvenciót (MQ-4) és a lineáris fényű keverést (MQ-8) **nem** mértem; az MQ-1 teljes igazolásához a teljes renderelési útvonal (motor, kimeneti kódolás) is kell, nemcsak a kompozitor-primitív. A harness a jelölt raszter-crate-jét hívja, nem a teljes motort.
- A mérés a jelölt MQ-1 kapuját egyelőre csak részben zárja: **MQ-1 PASS a kompozitor-primitívre 32 bpc-n**; az első 3 munkanapi kapu (MQ-1/3/4/8) többi tagja nyitott.
- Sebesség, GPU, gépközi zaj: referenciagép (PENDING). A számok szintetikusak.

## Javaslat
1. Az MQ-1 a primitívre PASS: a jelölt marad az F2-ben, az MQ-3/4/8 mérése következik (ugyanezzel a mérő-megközelítéssel, a jelölt saját színtér- és alfa-függvényeire).
2. A teljes útvonalra az MQ-1 igazolását a motor szintjén kell megismételni (a jelölt `engine`/`render` crate-jén át, 32 bpc projekttel); ez nagyobb munka (a projektmodell fordítása), ezért külön jóváhagyást kérek.
3. A jegyzőkönyvbe: a 8/16 bpc út kizárása a CFA4-adapterből (capability `RgbaF32, 32` a szerződés szerint: a `FailClosed` a 8/16 bites projektre exportnál).

---

# Kiegészítés (2026-11-27): MQ-1 a teljes kompozit-motoron, MQ-3, MQ-4, MQ-8

**Jóváhagyás:** István „Haladj logikusan” (2026-11-27), a nyitott lépésekre. Ugyanaz az izolált harness (`/mnt/project-files/poc/f2-ec-mq1/`, `mq1-engine` és `mq348`), szintetikus anyag, a CFA4 tárolóba semmi nem került a jelöltből.

## MQ-1 a teljes motoron (a jelölt projektmodelljén át, `render_frame`)
64 eset, mindegyikben 3 réteg (alap Normal, Add, Screen; színek 0,1…4,0, átlátszóság 50% és 100%), `f64` igazság, az F2-0 mérővel.

| Mód | Tartományon kívüli minták | Legnagyobb hiba (tartományon kívül) | 0..1-be vágott | MQ-1 |
|---|---|---|---|---|
| **32 bpc** | 172 | 3,72e-7 (határ 1,92e-6) | 0 | **PASS** |
| 16 bpc | 172 | 3,0 | 172 | FAIL |
| 8 bpc | 172 | 3,0 | 172 | FAIL |

A teljes motoron át is MQ-1 PASS 32 bpc-n, a Normal mellett Add és Screen módban is (a jelölt saját tesztje is ezt állítja); ez különbség a CFA4-hez képest, ahol a Normal módon kívüli módok [0, 1]-re vágnak. 8/16 bpc-n FAIL. **A H-EC-1 a jelölt módosítása nélkül igazolt 32 bpc-n.**

## MQ-3 (színkezelés)
- **DCI-P3 és X′Y′Z′ mint színtér nincs** a jelöltben (a támogatott: sRGB, Rec. 709, Rec. 2020, Display P3, ACEScg, ACES2065-1, Rec. 2100 PQ/HLG); ez az MQ-3 szövege szerint („DCI-P3 és X′Y′Z′ felé”) **FAIL**, kódolvasással és `ColorSpace::parse` ellenőrzéssel.
- A jelölt meglévő konverziója pontos: sRGB → Display P3, 4913 szín, független `f64` referenciával: legnagyobb ΔE₀₀ **1,8e-5** (lebegőpontosan). 8 bitre kerekítve legfeljebb 0,96 ΔE₀₀ marad, ez a 8 bites kerekítés sajátja, nem a konverzióé.
- Matrixból az X′Y′Z′ építhető (a jelölt `to_xyz()` adja a lineáris mátrixot), de ez a jelölt módosítása vagy CFA4-oldali (cfa4-color) megvalósítás lenne.

## MQ-4 (alfa)
208 egyenes (straight) alfájú pixel átlátszatlan háttéren: alfa-hiba **0**, színhiba 7,2e-8, az egyenes↔premultiplikált körút 7,2e-8: **PASS**. A jelölt kifejezetten megkülönbözteti a kettőt (`from_rgba8` egyenesből premultiplikál, `straight()` visszaad).

## MQ-8 (lineáris fényű keverés)
A lehetőség **megvan**: a projektbeállítás `blend_linear` („Blend Colors Using 1.0 Gamma”) és a „Linearize Working Space”, alapértelmezetten kikapcsolva. A primitív lineáris adaton helyes (50% fehér feketén: 0,5 lineáris = 0,7354 sRGB), gamma-térben 0,2140 lineárist ad. A `blend_linear` bekapcsolt motor-útját nem mértem.

## Döntési szabály, és mi a döntésed
Az előregisztráció szerint az MQ-kapu bukásakor a jelölt csak mintának marad, az MQ-1-re pedig kifejezetten: ha jelölt-módosítás nélkül nem igazolható, kilép. **MQ-1: PASS (32 bpc), MQ-4: PASS, MQ-8: a lehetőség megvan, MQ-3: a leírt formában FAIL (DCI-P3 és X′Y′Z′ nincs).** Ezt a döntést neked kell meghoznod:
1. **Szigorú olvasat:** az MQ-3 FAIL, a jelölt csak mintának marad (a szöveg szerint).
2. **Hatókörre szűkített olvasat:** a jelölt a kompozitálásban dolgozik (32 bpc, munkatér-független), a kimeneti DCI-P3 / X′Y′Z′ transzformációt a CFA4 meglévő színkezelése végzi az adapteren kívül; az MQ-3 a jelölt színterei (sRGB, P3, Rec. 2020) pontosságára szűkül, ami PASS. A szűkítés az előregisztráció módosítása lenne, ezért csak a te döntéseddel és új, mérés előtti melléklettel lehetséges.
Javaslatom: a 2. olvasat, mert a jelölt értéke (32 bpc kompozitálás, Add/Screen a tartományon túl) független a kimeneti transzformációtól, és azt a CFA4 már tudja; a döntés a tiéd.

## Amit nem mértem
A `blend_linear` bekapcsolt motor-útját, effektláncot, GPU-t, sebességet, gépközi zajt (referenciagép PENDING); X′Y′Z′ ΔE-t (nincs mit mérni).

---
## DÖNTÉS (István, 2026-11-27): szigorú olvasat – rögzítve 2026-12-06
Az MQ-3 az EC-jelöltre **FAIL**, a jelölt az előregisztráció szerint **csak mintának marad**; a szűkített olvasat (2.) nem lép életbe. Az MQ-1 (32 bpc, teljes motoron is) és az MQ-4 **PASS** mérési eredményként rögzített marad; az MQ-8 csak lehetőségként igazolt. A fenti „Javaslatom: a 2. olvasat” elvetve. Részletek: `F2-MQ3-HATOKOR-MELLEKLET-JAVASLAT-2026-11-27.md`.
Következmény: donor-átvétel nem folytatódik; Z2 kulcsolók saját kóddal (VFX-1/VFX-5 szerint).
**Állapot: VÉGLEGES, jóváhagyásra a `docs/plans` bevitelhez.** A jegyzőkönyv a PoC-kódra (`poc/f2-ec-mq1/`) hivatkozik, az nem kerül a repóba.
