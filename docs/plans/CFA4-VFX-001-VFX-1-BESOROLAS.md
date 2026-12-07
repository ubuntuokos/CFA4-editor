# VFX-1 besorolás és VFX-5 sorrend – javaslat jóváhagyásra

**Dátum:** 2026-11-27 · **Állapot:** VÉGLEGES, JÓVÁHAGYVA (István, 2026-11-27; a P0-1 indítása is) · **Alap:** `F0-capability-gap-matrix.csv` (G-01…G-36, a main-en), VFX-1 előzetes leltár, F2 MQ-eredmények (EC-jelölt MQ-3 FAIL, István döntése: szigorú olvasat), Z2-0 mérés.

## 1. Besorolás (PASS = átvehető/folytatható, BLOCKED = külső döntés vagy előfeltétel hiányzik, REFERENCE_ONLY = csak viselkedési minta, saját kód)

### 1.1 EC-donor (G-33) – egészében REFERENCE_ONLY
Az EC-jelölt az MQ-3 szigorú olvasata szerint kilépett (a jelölt csak minta). Ezért a VFX-5 „EC-donor effektek átvétele” **nem átvétel**, hanem a donor effektkészlete mint **viselkedési referencia**: az effekt-családok *mit tudnak* (Z2-0: futtatva mérve a kulcsolók), a megvalósítás **saját kód**, a CFA4-azonosítókkal.
Tisztaságszabály: a saját megvalósítás szabványos, nyilvánosan leírt algoritmusokra és a mért viselkedésre épül, a donor forrását nem másoljuk és nem fordítjuk át; aki a donor kódját olvasta, a Z0/Z2-0 mérőn és a leíráson keresztül adja át az elvárást.

### 1.2 A mátrix sorai (soronként; a G-33 kivételével a render-terv besorolása nem változik)
| Besorolás | Sorok |
|---|---|
| PASS (létező, bővíthető/mérhető) | G-03, G-05, G-06, G-07, G-08, G-11, G-12, G-13, G-19, G-20, G-21–G-25, G-28; G-02 és G-32 (létező, bővítés + mérés) |
| BLOCKED (előfeltétel vagy döntés) | G-01, G-04 (render F3/D1); G-09, G-10 (F5); G-14–G-17 (F7); G-18 (F6/F9, külön folyamat); G-26, G-27, G-29, G-30, G-31 (saját terveik: VFX-2/3/4, F8); G-36 (X-4/X-5 tulajdonosi döntés) |
| OWNED_BY_OTHER_PLAN | G-34, G-35 (VFX-7: csak hiánylista a gazdának) |
| REFERENCE_ONLY | G-33 (EC-donor, lásd 1.1) |

## 2. Z2 első sorai és a VFX-5 sorrendje (saját kóddal)
A sorrend a Z2-0 mért tényalapján áll (szintetikus, futtatva); a hiánylista sorai a G-33-ból **saját kódú** sorok lesznek.
| Sor | Mi | Miért ez a sorrend |
|---|---|---|
| **P0-1** | **Spill Suppress** (despill, önálló effekt, CPU, f32) | a Z2-0-ban a spill a legnagyobb, tisztán mérhető hiány: a CFA4 Color Key spillje 0,09–0,32, az Ultra 0,03; a referencia 0; önálló, kicsi, visszafordítható |
| P0-2 | Difference Matte (clean plate) | nincs a CFA4-ben; a matte-hiba mérhető a Z0-n |
| P0-3 | Inner/Outer garbage matte | maszkból matte, él-becsléssel; a Track Matte Key mellé |
| P1 | Áttetszést becslő képernyőszín-kulcsoló (a Z2-0 legerősebb különbsége: smoke MAE 0,010 a CFA4 0,11 ellenében) | az S4 szerint új kulcsoló csak a VFX-katalógus hiánylistája és ez a sorrend után; jóváhagyás után |
| P2 | Matte-tisztítás (choker, refine soft/hard) | az Edge Thin (Z1a) meglévő, erre épít |
Minden sor: golden az F0V-harnessen és a Z0 szintetikus mérőn (matte-hiba, spill, él), `ec.*`-alias **nincs** (nincs átvétel), a CFA4-azonosító új és állandó, minden sor a VFX-katalógus manifesztjébe `own` eredettel kerül.

## 3. Az első megengedett fejlesztési lépés
**P0-1 Spill Suppress**, saját kóddal, draft PR → Ready for review (zöld után) és a „Gazda: …” issue (#1784) listájára; beolvasztani nem szabad. Előtte nincs más előfeltétel: a Spill Suppress a meglévő effektregiszterbe kerül, nem új kulcsoló, ezért az S4 nem érinti; a P0-2/3 és P1 az S4 szerint a hiánylista jóváhagyása után.

## 4. Döntés kell tőled
1. A besorolás és a VFX-5 sorrend (javaslom: igen); ezzel az S4 szövege módosul („EC-donor effektek (G-33)” → „a G-33 hiánylistája saját kóddal”), ezt külön md-ben hozom.
2. A P0-1 indítása a jóváhagyás után (javaslom: igen).

## 5. Mit nem ellenőriztem
A besorolás a mátrix soraira szól, az EC-donor 308 effektjét **egyenként nem** soroltam be, és a regiszterexportot a rögzített SHA-n nem futtattam; a Z2-0 csak 4 kulcsolót mért. A Spill Suppress paraméterkészlete és mérőkapuja a P0-1 terve lesz. A render F3/F4 és D1 állása nem változott.
