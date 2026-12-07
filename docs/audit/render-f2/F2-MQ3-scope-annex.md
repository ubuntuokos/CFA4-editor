# F2 előregisztráció – melléklet-javaslat: az MQ-3 hatóköre az EC-jelöltre (jóváhagyásra)

**Dátum:** 2026-11-27 · **Állapot:** VÉGLEGES, a szigorú olvasat jóváhagyva (lásd a döntést a végén) · **Tárgy:** az F2 előregisztráció (2026-11-23) MQ-3 sora, EC-jelölt (#11).

## Mi történt
Az MQ-3 szövege szerint a jelöltnek a DCI-P3 és X′Y′Z′ felé is helyesen kell konvertálnia. A mérés (2026-11-27): ezek a színterek **nincsenek** a jelöltben, tehát a leírt formában MQ-3 = FAIL. A jelölt meglévő konverziója pontos (sRGB → Display P3, 4913 szín, legnagyobb ΔE₀₀ 1,8e-5).

## A javasolt melléklet (2. olvasat)
Az EC-jelöltre az MQ-3 hatóköre: **a jelölt saját színterei** (sRGB, Rec. 709, Rec. 2020, Display P3, ACEScg) konverziójának pontossága. A kimeneti DCI-P3 / X′Y′Z′ transzformációt a CFA4 meglévő színkezelése (`cfa4-color`) végzi az adapteren kívül; a jelölt a kompozitálásban dolgozik (32 bpc, munkatér-független).
Eredmény ezen az olvasaton: **PASS** (a fenti ΔE₀₀).

## Amit őszintén rögzíteni kell
- **Ez a melléklet a mérési számok ismerete után készül.** Az előregisztráció lényege, hogy az olvasat a mérés előtt rögzül; ezt a feltételt a melléklet **nem teljesíti**. Ezért a szigorú olvasat eredménye (FAIL) és a szűkített olvasat eredménye (PASS) **mindkettő** bekerül a jegyzőkönyvbe, a döntés indoklásával.
- A szűkítés nem szünteti meg a hiányt: DCI-P3/X′Y′Z′ kimenethez a CFA4 oldali színkezelésre épülünk, és az adapter szerződésteszttel igazolandó (nem mértem).
- A jelölt MQ-1 PASS-a (32 bpc) és MQ-4 PASS-a független ettől a döntéstől.

## Döntés kell tőled
1. **Szigorú olvasat:** MQ-3 FAIL, a jelölt csak mintának marad.
2. **Szűkített olvasat a fenti utólagos melléklettel** (javaslatom, a jelölt értéke független a kimeneti transzformációtól), mindkét eredmény rögzítve; ez adja meg, hogy a donor-átvétel (Z2) folytatódik-e.

---
## DÖNTÉS (István, 2026-11-27): szigorú olvasat
Az MQ-3 az EC-jelöltre **FAIL**, a jelölt az előregisztráció szerint **csak mintának marad**; a szűkített melléklet nem lép életbe. Az MQ-1 (32 bpc) és MQ-4 PASS mérési eredményként rögzített marad.
Következmény: a donor-átvétel (Z2 átfogalmazása) a jelölt kilépése miatt nem folytatódik átvételként; a Z2-0 mért számai referenciaként szolgálnak, a megvalósítás saját kóddal, a VFX-katalógus és a VFX-5 szerint.
