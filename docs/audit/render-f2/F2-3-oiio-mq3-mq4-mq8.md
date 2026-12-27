# F2-3: OpenImageIO MQ-3, MQ-4, MQ-8 mérése és a veszteséges EXR tűrésének javaslata

**Dátum:** 2026-12-12 · **Állapot:** JÓVÁHAGYVA (István, 2026-12-12), változatlan tartalommal. Ugyanezen a napon István az MQ-3-ra a 2026-11-27-i szigorú olvasat alkalmazását és a 4. szakasz tűréseit új fixture-ön adott, általános jóváhagyással engedélyezte (a jelentés kérdéseire adott „jóváhagyom” válaszaként); a veszteséges mérés eredménye az F2-4-ben van.
**Jelleg:** az F2-preregistration.md 1. szakaszának és a közös MQ-kapunak (MQ-1/3/4/8) folytatása az OpenImageIO 3.2.3.0-ra (Python-kötés, külön venv; a wheel a beépített OpenColorIO-t hozza, konfiguráció: `ocio://default`). Az előregisztrációt nem módosítja. **Mérés, nem integrációs döntés (D1 dönt).**

## 1. MQ-3: színtér-konverziók (f64 igazság, 4913 szín: 17³ rács a [0,1] kockában)
Az igazságot a közzétett Rec.709/P3/Rec.2020 primérekből `f64`-ben számoltam, a ΔE2000-t Lab-ban, D65 fehérrel.

| Konverzió (OIIO `colorconvert`) | Legnagyobb ΔE2000 | Legnagyobb abszolút hiba |
|---|---|---|
| Rec.709 → P3-D65 (lineáris) | 1,1e-5 | 8,0e-8 |
| Rec.709 → XYZ-D65 | 3,5e-5 | 9,8e-8 |
| Rec.709 → Rec.2020 (lineáris) | 1,6e-5 | 9,7e-8 |

**A pontosság az EC-jelölt mért értékével azonos nagyságrendű** (1,8e-5). A szigorú „ΔE2000: 0” küszöb f32-es mátrixszámításnál nem teljesíthető, az F0V küszöb (0) a display-kódolt egész úton értelmezett; ezért a számokat közlöm, a PASS/FAIL ítéletet nem mondom ki.

**Hatókör (a MQ-3 szó szerinti követelménye: DCI-P3 és X'Y'Z'):** az OIIO beépített konfigurációjában (27 színtér) **nincs DCI-P3 (DCI fehérrel) és nincs X'Y'Z' (γ 2,6)**; van P3-D65 és CIE XYZ-D65. Az István által 2026-11-27-én az EC-jelöltre kimondott **szigorú olvasat** szerint ez MQ-3 = FAIL az OIIO beépített alapkonfigurációjára. Az OIIO/OCIO saját konfigurációval bővíthető (ADR 0003 A2: ACES-konfig a `crates/ocio`-ban), tehát a hiány konfigurációs, nem képességbeli; ezt **nem mértem** (nincs ilyen konfig a környezetben). A két eredményt (szigorú: FAIL; mért pontosság a meglévő terekre) egymás mellett rögzítem, a döntés tiéd: ugyanazt a szigorú olvasatot alkalmazzuk-e, mint az EC-jelöltnél, vagy mérjük a CFA4 saját DCI-P3/X'Y'Z' konfigurációjával (ez új, jelölt verziójú melléklet a mérés előtt).

## 2. MQ-4: alfa (straight / premultiplied)
4096 minta, alfa ∈ {0, 1e-6, 0,001, 0,25, 0,5, 0,999, 1}, RGB 0…2 (tartományon kívüli is).

| Mérés | Eredmény |
|---|---|
| `premult` hibája az f64 igazsághoz | 6,0e-8 |
| alfa eltérés a premult→unpremult körút után | **0** |
| `unpremult` relatív hiba (α > 0) | 1,1e-7 |
| nem véges érték (NaN/∞) | 0 (α = 0-nál az RGB 0) |
| straight és premultiplied megkülönböztethető | igen |

Az előregisztrált MQ-4 feltétele (alfa eltérés 0, peremhiba nincs): **teljesül** ezen az anyagon. Nem mértem: EXR-ben az „associated/unassociated” alfa jelölés megőrzését (az EXR a szabvány szerint premultiplikált).

## 3. MQ-8: lineáris fényű keverés
Kép: sRGB-kódolt előtér (α = 0…1) és hátteret `over` kompozit; út: sRGB → lineáris → `over` → sRGB, `f64` igazsággal.

| Mérés | Eredmény |
|---|---|
| lineáris fényű keverés legnagyobb hibája | 1,3e-5 |
| a display-térbeli (kódolt értéken végzett) keverés eltérése ettől | 0,28 |

A lineáris fényű keverés **választható és helyes** (az eltérés a kódolt keveréstől 4 nagyságrenddel nagyobb a mért hibánál). A 1,3e-5 hiba nagyobb az f32-kerekítésnél; az OCIO sRGB-függvényének közelítéséből ered, nem mértem szét.

## 4. A veszteséges EXR tűrésének javaslata (a mérés előtt rögzítendő, jóváhagyásra)
Az előregisztráció 3. pontja szerint a tűrés a veszteségmentes baseline-ból jön, tömörítésenként külön, a mérés előtt. **Őszintén:** az F2-1 mérésben a veszteséges fixture-ök visszaolvasási hibáját már láttam (PXR24 6,1e-5, DWAA/DWAB 7,9e-2 legnagyobb abszolút hiba, B44/B44A 0, mert az f32 képen a B44 a lebegőpontos csatornát változatlanul hagyja); ezért az alábbi számok **nem függetlenek** attól a fixture-től. A tűrést ezért **új, még nem látott fixture-ön** kell mérni (új mag), és az alábbi javaslatot a mérés előtt jóváhagyni.

| Tömörítés | Javasolt tűrés (a mérés előtt) | Indoklás |
|---|---|---|
| PXR24 | relatív hiba ≤ 2⁻¹⁵ (3,1e-5) mintánként | a formátum a 32 bites lebegőpontos mantissza alsó 8 bitjét elhagyja (a szabvány tulajdonsága) |
| B44, B44A | f32 forráson: 0 (a csatorna nem tömörödik); half forráson: relatív ≤ 2⁻¹⁰ | a B44 a half csatornákat tömöríti; az f32-hez nem nyúl |
| DWAA, DWAB | PSNR ≥ 45 dB a veszteségmentes baseline-hoz képest a [0, csúcs] tartományon, minőségi szint 45 (alapérték) | a DWA-nak nincs szabványos hibahatára; a 45 dB javaslat, nem mérésből jön |

**Döntés kell tőled:** az értékek (különösen a DWA 45 dB-je, amelyet nem a baseline-ból, hanem javaslatként adok) és az, hogy új fixture-ön (új maggal) mérjem-e. Jóváhagyás nélkül a veszteséges tömörítéseket nem mérem.

## 5. Korlátok
4 magos felhő-konténer, nem referenciagép (a ΔE és hibaértékek számítási pontosságot mérnek, nem sebességet, ezért a gépfüggés kicsi); 4913 színes rács, nem teljes gamut-lefedés; OCIO beépített konfig (nem az ADR 0003 A2 ACES-konfigja); az MQ-4 és MQ-8 szintetikus véletlen mintán.

## Összegzés a H-OIIO-1-hez és az MQ-kapuhoz (nem D1-döntés)
- MQ-1: PASS (f32 út; F2-2).
- MQ-3: mért pontosság jó (≤ 3,5e-5 ΔE2000); a szó szerinti DCI-P3 / X'Y'Z' **nincs az alapkonfigurációban** → szigorú olvasat szerint FAIL, konfigurációval bővíthető; döntés kell.
- MQ-4: PASS ezen az anyagon.
- MQ-8: választható és helyes lineáris fényű keverés.
- Következő: a tűrés jóváhagyása után a veszteséges tömörítések mérése; utána VapourSynth (H-VS-1…4); a GEGL küszöbeit a GEGL első mérése előtt kell rögzíteni.

## Reprodukálás
POC-kód nem kerül a repóba. Projektmappa: `render-f2/f2_oiio_mq348.py` (MQ-3/4/8 mérő; `OpenImageIO` és `numpy` kell).
