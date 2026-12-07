# CFA4-editor hiányjelentés (VÉGLEGES, JÓVÁHAGYVA)

**Dátum:** 2026-12-06 · **Állapot:** VÉGLEGES, JÓVÁHAGYVA (István, 2026-12-06) · **Jelleg:** állapotfelmérés, kód és `docs/plans` nem módosult.
**Vizsgált:** `ubuntuokos/CFA4-editor`, `main` (f57c0347), a projekt `plans/` mappájával összevetve.

## 1. Hol folyt a munka
A CFA4-editor repóban folyt: a `main` tartalmazza a render-terv F0V/F1/F2/C0 anyagát és a `crates/render-contracts` crate-et (C0 v0). A korábbi tároló megszűnt, ezért ami csak a projekt `plans/` mappájában van, abból kell pótolni.

## 2. Megvan a repóban
| Projekt-anyag | Repó helye | Állapot |
|---|---|---|
| CFA4-GREENSCREEN-MATTING-INTEGRATION-001-0.1 | `docs/plans/` | azonos bájtra |
| CFA4-AI-MATTING-ENGINE-001-1.0 | `docs/plans/` | megvan (b1a1477b) |
| C0 szerződés-spec v0.1 (VEGLEGES) | `docs/audit/render-c0/C0-contracts-spec.md` | megvan, a szöveg átdolgozva (nem azonos) |
| C0 jelölt-leképezés | `docs/audit/render-c0/C0-candidate-mapping.md` | megvan, kisebb eltérés |
| Render-worker kimeneti index ADR | `docs/adr/ADR-RENDER-WORKER-OUTPUT-INDEX-2026-11-25.md` | megvan, elfogadott ADR |
| F2 előregisztráció, F2-0 MQ-1 alapvonal | `docs/audit/render-f2/` | megvan |
| Matte-plane ADR (vázlat) | `docs/adr/ADR-DRAFT-MATTE-PLANE-2026-11-24.md` | megvan |

## 3. Hiányzik a repóból (a projekt `plans/` mappájában megvan): DÖNTÉS: pótolandó
| Hiányzó anyag | Forrás | Döntés |
|---|---|---|
| F2 EC-jelölt MQ-1 mérési eredmény (32 bpc PASS, 8/16 bpc FAIL) | `F2-EC-JELOLT-MQ1-EREDMENY-2026-11-25.md` | Pótolandó, **frissítve** István 2026-11-27-i döntésével (MQ-3 szigorú olvasat, EC-jelölt FAIL, csak minta; MQ-1/MQ-4 PASS mérési eredményként marad) |
| F2 előkészítés MQ-1 javaslat | `F2-ELOKESZITES-MQ1-JAVASLAT-2026-11-25.md` | Nem pótolandó: az eredmény fedi, egyesítve az EC eredménnyel |
| MQ-3 határkör melléklet | `F2-MQ3-HATOKOR-MELLEKLET-JAVASLAT-2026-11-27.md` | Pótolandó a szigorú olvasat szerint |
| Z2-0 donor-kulcsoló mérés | `Z2-0-DONOR-KULCSOLO-MERES-2026-11-27.md` | Pótolandó **referenciaként** (István: a számok referenciák; donor-átvétel nem folytatódik) |
| Z2/Z3 előfeltétel-felmérés | `Z2-Z3-ELOFELTETEL-FELMERES-JAVASLAT-2026-11-27.md` | Pótolandó, de a donor-átvétel kivezetésével átírva: Z2 kulcsolók saját kóddal, VFX-1 és VFX-5 után |
| VFX-1 besorolás, VFX-5 sorrend | `VFX-1-BESOROLAS-VFX-5-SORREND-JAVASLAT-2026-11-27.md` | Pótolandó (jóváhagyott állapotban, változatlanul) |
| PoC kód `poc/f2-ec-mq1/` (mq1_engine, mq348, z2_0) | projekt `poc/` | Nem pótolandó: nem kerül a repóba (a jelölt kódjára épül, donor-átvétel leállt) |

## 4. DÖNTÉS: nem pótolandó
- `Z2-TERVSZOVEG-JAVITAS-JAVASLAT-2026-11-27.md`: István szerint elavult, nem hagyandó jóvá.

## 5. Eltérések ellenőrizve (soronkénti diff, 2026-12-06)
- `C0-contracts-spec.md`: 1 sor eltér, a kilépési feltétel a repóban KÉSZ, a projekt-másolatban NYITOTT. A repó az újabb, nincs hiány.
- `C0-candidate-mapping.md`: 2 sor, a repó az ADR-t elfogadottként és megvalósítottként hivatkozza. A repó az újabb.
- `ADR-RENDER-WORKER-OUTPUT-INDEX`: a projekt-másolat tervezet, a repóé ELFOGADVA és megvalósított (`worker.rs`: `Describe`, `Finished`, szerződésteszt). Az `is_consistent()` és a verziókezelés szövege a megvalósításhoz igazodik. A repó az újabb.
- Egyik eltérés sem hiány, a repó változatai a projekt-másolatok előrehaladott állapotai.
- A másik négy repót (sdk, AI_modules, private, az effekt-tároló) nem vizsgáltam.

## 6. DÖNTÉS: következő lépés
1. A 3. pont pótolandó anyagai md-ben a projekt `plans/` mappájában, a döntések szerint (elkészült: `F2-EC-JELOLT-MQ1-EREDMENY-2026-11-25-v2.md`, `Z2-Z3-ELOFELTETEL-FELMERES-2026-11-27-v2.md`; a többi már jóváhagyott; bevitel-lista: `DOCS-PLANS-BEVITEL-LISTA-2026-12-06.md`).
2. Kerülnek változatlanul a `docs/plans/` mappába egy PR-ban (R1.14a), „Ready for review”, és „Gazda: …” issue.
