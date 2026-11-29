# CFA4-EXCLUSION-REGISTER-001 – döntések a 8 bites Python-videókönyvtárakról (EX-045, EX-046)

**Állapot:** ELFOGADVA – a tulajdonos a javaslatokat elfogadta 2026-11-29-én („javaslataidat elfogadom”)
**Dátum:** 2026-11-29
**Alap:** #2010, `docs/excluded-technologies.md` EX-045 (MoviePy, Manim, VidGear) és EX-046 (Movis)
**Jelenlegi állapot:** mind a négy `MIN`, Kapu: „tulajdonosi döntés kell”. A mozis render-láncban
nem használhatók; más útvonalon (pl. előnézet, 8 bites forrás) csak külön tervvel, tételenként (D2).
**Jóváhagyás után:** a döntések a nyilvántartásba kerülnek a #2010-ben; ha a négy könyvtár eltérő
döntést kap, az EX-045 szétválik, és új azonosítót kap a kivált tétel (EX-059-től; a régi azonosító
nem használható újra).

## Közös háttér

- **Forrás:** `docs/plans/CFA4-RENDER-INTEGRATION-PLAN-001.md` A11 és 646. sor: „Kizárva ebből a
  ciklusból: Lumen, MoviePy, Movis, Manim, PyAV, VidGear.” Az ok a mozi-minőségi kapu: az MQ-1
  legalább 16 bites belső pontosságot kér (f32), ezek a könyvtárak 8 biten dolgoznak.
- **Licenc:** mind a négy GPL-3-kompatibilis (MIT, illetve Apache-2.0), tehát licencakadály nincs.
- **A CFA4-ben már megvan:** saját Rust-motor, idővonal, effektek, címek és grafika, parancs- és
  MCP-vezérlés (a szkriptes szerkesztés ezen át megy), élő stúdió libobs-szal, FFmpeg és GStreamer
  mint kiegészítő backend.

---

## 1. MoviePy

- **Mi ez:** Python-könyvtár szkriptes videószerkesztéshez (vágás, összefűzés, címek, kompozitálás,
  effektek). Licenc: MIT.
- **Amit hozna:** semmi olyat, ami a CFA4-ben nincs meg. A szkriptes szerkesztés a CFA4-ben a
  parancsokon és az MCP-n át megy, pontos `Tick`-idővel.
- **Ami ellene szól:** 8 bites RGB (MQ-1 FAIL); a képkockákat numpy-tömbként viszi át, ezért lassú;
  saját FFmpeg-binárisra támaszkodik (`imageio-ffmpeg`), ami második FFmpeg lenne a CFA4 rögzített
  FFmpeg-je mellett.
- **Lehetőségek:**
  - **A:** végleges kizárás minden útvonalon: `MIN`, `TULAJ`, Kapu: nem.
  - **B:** marad a mostani állapot: más útvonalon tételenként döntesz.
- **Javaslat: A.** Nincs olyan képessége, amiért egy későbbi terv bevonná.

## 2. VidGear

- **Mi ez:** Python-keretrendszer valós idejű videófeldolgozáshoz (kamerabemenet, streamelés,
  képstabilizálás, írás). OpenCV-re épül. Licenc: Apache-2.0 (a logója külön, CC-BY-NC-SA, de az nem
  kerülne át).
- **Amit hozna:** a valós idejű bemenet és streamelés a CFA4-ben az élő stúdió (libobs, nyílt
  protokollok) dolga.
- **Ami ellene szól:** 8 bites BGR (OpenCV); második rögzítő- és streamelő-réteg lenne az élő
  stúdió mellett.
- **Lehetőségek:** mint az 1. pontnál.
- **Javaslat: A.**

## 3. Movis

- **Mi ez:** Python-könyvtár „szerkesztés kódként”: kompozíciók, rétegek, effektek, animáció.
  Licenc: MIT.
- **Amit hozna:** a kompozíciós modell a CFA4 saját motorjában megvan.
- **Ami ellene szól:** 8 bites; a render-terv szerint „mozi láncba nem”; második kompozíciós motor
  lenne.
- **Lehetőségek:** mint az 1. pontnál.
- **Javaslat: A.**

## 4. Manim

- **Mi ez:** animációs motor magyarázó, matematikai videókhoz: képletek (LaTeX), grafikonok,
  geometriai animáció. Licenc: MIT (a közösségi változat).
- **Amit hozna:** egyedi képességet: LaTeX-képletek és matematikai animáció. Ilyen a CFA4-ben
  nincs; a saját címek és grafika ezt nem fedik le.
- **Ami ellene szól:** 8 bites kimenet; nehéz függőségek (LaTeX-disztribúció, Cairo, Pango).
- **Lehetőségek:**
  - **A:** végleges kizárás, mint a többinél.
  - **B:** marad a mostani állapot: a mozis láncban nem, de egy későbbi terv javasolhatja
    választható, külön folyamatban futó grafikagenerátorként, amely kész klipet ad át (a 8 bit a
    grafikánál, például oktatóvideónál, elfogadható lehet); erről akkor döntesz tételenként.
- **Javaslat: B.** Ez az egyetlen a négy közül, amely valódi hiányt pótolna. A mostani állapot
  semmit nem enged be automatikusan, csak nyitva hagyja a lehetőséget egy későbbi tervnek.

---

## Összefoglaló (javaslat szerint)

| Tétel | Ok | Kapu | Azonosító |
|---|---|---|---|
| MoviePy, VidGear | MIN, TULAJ | nem | EX-045 (szűkítve erre a kettőre) |
| Movis | MIN, TULAJ | nem | EX-046 |
| Manim | MIN | tulajdonosi döntés kell | EX-059 (új, kiválik az EX-045-ből) |

Ha a javaslatokat elfogadod, a render-terv „ebből a ciklusból kizárva” mondata a MoviePy, VidGear
és Movis esetében végleges kizárássá válik. A terv szövegét nem írom át (archív rögzítés), a
nyilvántartás az irányadó.
