# CFA4-LINEART-001 – ellenőrzés a CFA4-editor repóban (2026-12-06)

**Állapot:** jóváhagyásra (R1.14a). PR nem készült.
**Ellenőrzött:** `ubuntuokos/CFA4-editor`, `main` (`f57c0347`), ágak, PR-ok (nyitott és lezárt).

## 1. Eredmény röviden

A munka megvan a CFA4-editor repóban, és megfelel a tervnek. Kódot pótolni nem kell, mert a terv
(D7) szerint a megvalósítás csak a jövő évi kiadásban (2027) indul, külön munkamenetben.

## 2. Mit ellenőriztem

| Tétel | Elvárás | A `main`-en | Rendben |
|---|---|---|---|
| Terv | `docs/plans/CFA4-LINEART-001.md`, v1.1 (rétegjavítás) | megvan, 136 sor, „Verzió: 1.1 (jóváhagyva)”, 2026-11-14 | ✓ |
| v1.1 rétegjavítás | `cfa4-lineart` L2, csak L0-tól függ (`time`, `geom`, esetleg `color`); `LayerContent::LineArt` csak egyszerű adat; `xtask LAYERS` sor; nincs `SAME_LAYER` | mind benne a IV.1 és IV.3 pontban | ✓ |
| D1–D7 döntések | mind eldöntve | VII. fejezet, mind „Eldöntve (2026-11-12)” | ✓ |
| Hivatkozott fájlok | `docs/credits-plan.md`, `CFA4-SECURITY-001.md`, `CFA4-LIVE-STUDIO-001.md`, `docs/rules/assets.md`, `docs/licensing.md` | mind létezik, a linkek működnek | ✓ |
| C11 (1. lépcső, ismétlődő videóháttér) | kész | `docs/credits-plan.md` C11 „KÉSZ (2026-11-11)”, kód: `crates/credits/src/style.rs` `Background::repeat` (`loop`) | ✓ |
| A terv kódra vonatkozó állításai | `LayerContent` L1-ben; `geom`, `time`, `color` L0; `credits` L2; `render` L3; `golden` létezik | `crates/project/src/graphic.rs:255`; `xtask/src/main.rs` LAYERS egyezik | ✓ |
| C12 kód (`crates/lineart`) | még nem kell (D7: 2027) | nincs, és nincs is rá ág vagy PR | ✓ (helyes) |
| Licenc-nyilvántartás §5 sor | csak kódátvételkor (L1) | még nincs | ✓ (helyes) |

## 3. Talált hiányok (csak dokumentáció)

1. **`docs/credits-plan.md` C12-szakasza elavult.** „TERVEZET” állapotú, és azt írja: „részletes
   terve indulás előtt készül, a tulajdonos jóváhagyásával”. Ez a részletes terv már elkészült és
   jóvá van hagyva (CFA4-LINEART-001 v1.1), de a C12 nem hivatkozik rá.
2. **Régi tároló PR-számai.** A terv a `#981`, `#1015` számokat a megszűnt tárolóból hozza; a
   CFA4-editorban ezek a számok mást jelentenek (vagy nincsenek). A szöveg így is érthető, a
   fájlhivatkozások működnek. Ugyanez a „Projekt: CinemaFundArchitecture4” sor: a név helyes (CFA4),
   csak a régi tárolónevet idézi.

## 4. Javasolt pótlás (jóváhagyás után)

- **P1.** `docs/credits-plan.md` C12: az állapot „TERVEZET” helyett „JÓVÁHAGYOTT TERV (2026-11-14),
  megvalósítás a jövő évi kiadásban”, és az „Ütemezés” pont helyére hivatkozás:
  „Részletes terv: [`CFA4-LINEART-001`](plans/CFA4-LINEART-001.md) v1.1 (D1–D7 eldöntve).”
- **P2.** `docs/plans/CFA4-LINEART-001.md`: a `(#1015)` és `(#981)` jelölések törlése (a régi
  tároló PR-számai), a fájlhivatkozások maradnak. Verzió: 1.2, tartalmi változás nincs.

Ha jóváhagyod („mehet”), a P1–P2 egy kis dokumentációs PR-ba kerül a CFA4-editorban, Ready for
review állapotban, és nyitok hozzá egy „Gazda: …” issue-t. Ha nem kell, a terv így is teljes.
