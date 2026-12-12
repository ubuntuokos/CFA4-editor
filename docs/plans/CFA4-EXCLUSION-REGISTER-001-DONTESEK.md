# CFA4-EXCLUSION-REGISTER-001 – a 7 nyitott besorolás

**Állapot:** ELFOGADVA – a tulajdonos a javaslatokat elfogadta 2026-11-29-én („javaslataidat elfogadom”)
**Dátum:** 2026-11-29
**Alap:** #2010, `docs/excluded-technologies.md` „Tulajdonosi döntésre váró besorolások” szakasz
**Jóváhagyás után:** a döntések beírása a nyilvántartásba a #2010-ben (Ok, Kapu, Hatókör oszlop és
a döntés dátuma a Forrásban), a „Tulajdonosi döntésre váró” szakasz kiürül.

Egyik döntés sem old fel kizárást. A „Kapu: igen” csak annyit jelent, hogy egy későbbi terv mérés
után javasolhatja a bevonást, és arról is külön döntesz.

---

## 1. EX-042 – SpiffWorkflow (Python BPMN-munkafolyamat-motor)

- **Forrás:** `docs/plans/backlothub/CFA4-BACKLOTHUB-G2-04-WORKFLOW-ENGINE-MAG-2026-11-11.md`:
  „SpiffWorkflow (BPMN) elvetve, ahogy a G1-ben.” Az okot sem a G2-04, sem a G1 nem írja le.
- **Amit tudunk:** a BacklotHub saját workflow-motort kapott (G2-04). A SpiffWorkflow licence
  LGPL-3.0, GPL-3-kompatibilis (a felvételkor ellenőrizendő). Licenc- vagy biztonsági akadályt a
  forrás nem említ.
- **Lehetőségek:**
  - **A:** `INTEG`, Kapu: igen. Második motor lenne a saját mellett; mérés után bevonható, ha előnyt hoz.
  - **B:** `TULAJ`, Kapu: nem. Végleges kizárás, mert a BacklotHub saját motort használ.
- **Javaslat: A.** Licencakadály nincs, a kizárás oka csak az, hogy nem kell második motor.

## 2. EX-049 – OxiMedia (mint egész)

- **Forrás:** `docs/plans/OXIMEDIA-FOLLOWUP-2026-11-15.md`: „maga nem használható”, de két ötlete
  átvehető; újraértékelés 2027 elején. A CIEDE2000/SSIM-metrikák átírása már bent van
  (`cfa4-metrics`, Apache-2.0, nyilvántartva).
- **Amit tudunk:** Apache-2.0, tiszta Rust „FFmpeg + OpenCV” jellegű könyvtár. Licencakadály
  nincs. A CFA4 saját Rust-motorja mellett második médiamotor lenne.
- **Lehetőségek:**
  - **A:** `INTEG`, Kapu: igen; a 2027-es újraértékelés ennek a sornak a felülvizsgálata.
  - **B:** `TULAJ`, Kapu: nem.
- **Javaslat: A.** Ez egyezik a terv saját újraértékelési szándékával.

## 3. EX-058 – az upstream segédkönyvtár-gyűjtemény opcionális DWG-hídja

- **Forrás:** `docs/plans/CFA4-VFX-001-VFX-0B-DONOR-LICENCE-AUDIT.md`: „MPL-2.0 harmadik fél, külön
  függőség; kizárt, nem vesszük át.” Ok nincs megadva.
- **Amit tudunk:** maga a híd MPL-2.0, ami GPL-3-kompatibilis. A DWG olvasása azonban mindig egy
  mögöttes könyvtáron múlik, és ezeknek nagyon eltérő a licence: van GPL-3-as és van zárt is. Hogy
  ez a híd melyiket használja, azt a forrás nem rögzíti.
- **Lehetőségek:**
  - **A:** a mögöttes DWG-könyvtár licencének ellenőrzése, utána besorolás (`INTEG`, Kapu: igen, ha
    nyílt; `LIC`, Kapu: nem, ha zárt). Addig a sor marad „tulajdonosi döntés kell”.
  - **B:** `PLAT`, Kapu: nem. A CAD-formátumok nem részei a CFA4 céljának.
  - **C:** `LIC`, Kapu: nem, ellenőrzés nélkül, óvatosságból.
- **Javaslat: A.** Az ellenőrzés egy licencvizsgálat, kód nem kell hozzá. Amíg nincs eredmény, a
  sor nem kerülhet a kapu alá.
- **A licencvizsgálat eredménye (2026-11-29, az elfogadott A szerint):** az EC-donor
  (`CFA4_effectcraft` @ `171e92b0`) `Cargo.lock`-ja a `storytold/craft-libs` gyűjteményre mutat; ott a
  `crates/dwg` (`craft-dwg`) az `acadrust` 0.6.6 crate-et használja változatlanul. Az `acadrust`
  (crates.io, `hakanaktt/acadrust`) tiszta Rust, licence MPL-2.0, „Incompatible With Secondary
  Licenses” (Exhibit B) jelölés nélkül, tehát GPL-3-kompatibilis; a DWG-olvasó részei a MIT licencű
  ACadSharpból származnak (`THIRD_PARTY_NOTICES.md`). Zárt vagy GPL-2.0-only komponens nincs benne.
  **Besorolás: `INTEG`, Kapu: igen.** Bevonás csak külön terv, mérés és jóváhagyás után, külön
  folyamatban (a híd ehhez saját gyermekfolyamat-workert ad), MPL-2.0 sorral a `docs/licensing.md`
  §5 regiszterében.

## 4. EX-045 – MoviePy, Manim, VidGear (8 bites csővezeték)

- **Forrás:** `docs/plans/CFA4-RENDER-INTEGRATION-PLAN-001.md` A11: „Kizárva **ebből a ciklusból**”;
  MoviePy: MQ-1 FAIL (8 bites RGB), Manim: 8 bites kimenet, VidGear: OpenCV, 8 bites BGR.
- **Amit tudunk:** a render-terv mozi-minőségi kapuja (MQ-1: legalább 16 bites belső pontosság)
  miatt estek ki. Licencakadály nincs. A kizárás a render-terv aktuális ciklusára szól.
- **Lehetőségek:**
  - **A:** `MIN`, Kapu: nem a mozis render-láncban; előnézetben vagy 8 bites forrás útvonalán csak
    külön tervvel és a te tételenkénti döntéseddel (D2).
  - **B:** `MIN`, Kapu: nem, minden útvonalon.
- **Javaslat: A.** Ez a D2 döntésed szó szerinti alkalmazása, és nyitva hagyja a render-terv
  következő ciklusát.

## 5. EX-046 – Movis

- **Forrás:** ugyanaz (A11): „Mozi láncba nem.”
- **Amit tudunk:** Python videókompozíciós könyvtár, a mozis láncra alkalmatlannak ítélve.
  Licencakadály nincs.
- **Lehetőségek és javaslat:** mint a 4. pontnál, **A**.

## 6. EX-050 – Natron (`openfx-misc` kódja, és a Natron mint kimenet-orákulum)

- **Forrás:** `docs/adr/ADR-0003-aswf-and-conversion-sources.md`: a kód átvétele helyett tiszta
  szobás saját megvalósítás; a Natron régebbi (Qt4) Qt-re épül, a referenciagépen nem indul el vagy
  összeomlik; „ha később valaki a Natron kódjának átvételét javasolná, az új tulajdonosi döntést kér.”
- **Amit tudunk:** a licenc (GPL-2.0-or-later) GPL-3-kompatibilis, tehát nem ez az akadály, hanem a
  platform: régi Qt, nem fut a célgépen.
- **Lehetőségek:**
  - **A:** `PLAT`, `ELÉR`, Kapu: nem. Átvétel csak új tulajdonosi döntéssel, ahogy az ADR írja.
  - **B:** `ELÉR`, Kapu: igen. Ha egyszer Qt6-ra kerül és fut, a kapu alá eshet.
- **Javaslat: A.** Ez követi az ADR 0003-at. Ha a Natron Qt6-ra kerül, a sort új döntéssel lehet
  átírni.

## 7. EX-057 – Sony RAW X-OCN AMA Plugin (nablet)

- **Forrás:** `docs/plans/CFA4-PROCODEC-002-2026-11-11.md`: az Avid Media Composer zárt bővítménye,
  csak macOS-re és Windowsra; Linuxon nem fut, fejlesztői SDK nincs benne. Az X-OCN státusza „csak
  metaadat/proxy”.
- **Amit tudunk:** zárt komponens. A zárt kód és bővítmény tilalma (EX-007) alól egyetlen kivétel
  van, a BRAW-adapter (GPL-3 7. pont szerinti kiegészítő engedély, külön folyamat).
- **Lehetőségek:**
  - **A:** `LIC`, `ELÉR`, Kapu: nem. Ha Linuxos Sony-SDK jelenik meg, az új tulajdonosi döntés a
    BRAW-kivétel mintájára.
  - **B:** `ELÉR`, Kapu: igen. Megjelenő Linuxos SDK esetén a kapu alá esik.
- **Javaslat: A.** A B ütközne a zárt komponensek tilalmával: azt a teljesítménykapu nem oldhatja
  fel, csak a te külön döntésed.

---

## Összefoglaló táblázat (javaslat szerint)

| Tétel | Ok | Kapu | Megjegyzés |
|---|---|---|---|
| EX-042 SpiffWorkflow | INTEG | igen | |
| EX-049 OxiMedia | INTEG | igen | újraértékelés 2027 elején |
| EX-058 DWG-híd | INTEG | igen | a licencvizsgálat után (2026-11-29): `acadrust`, MPL-2.0, nyílt |
| EX-045 MoviePy, Manim, VidGear | MIN | tulajdonosi döntés kell | mozis láncban nem; más útvonalon tételenként (D2) |
| EX-046 Movis | MIN | tulajdonosi döntés kell | mint fent |
| EX-050 Natron | PLAT, ELÉR | nem | új döntés kell az átvételhez (ADR 0003) |
| EX-057 Sony X-OCN | LIC, ELÉR | nem | Linuxos SDK esetén új döntés a BRAW mintájára |
