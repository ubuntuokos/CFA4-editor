# CFA4-VIDEO-EXTERNAL-SOURCES-001 – a tényleges állapot (cfa4-editor) és az eltérések

> **Állapot:** JÓVÁHAGYVA – végleges (1.0). István 2026-12-06-án (Europe/Budapest, 01:34) jóváhagyta a 3. fejezet javításait. Az R1.14a szerint jóváhagyás után került változatlan tartalommal a `docs/plans/` mappába.
> **Előzményjegyzet (D-12, 2026-12-10):** a T-1 és a T-2 régi számai (#2088, #2089, #2143) a korábbi tárolóé. A T-1 „nincs beolvasztva” és a „0 találat” mondata a 2026-12-06-i pillanatkép; a #37 azóta beolvadt. A T-5 sorszámai (VISION 187, SECURITY D5 128) akkor igazak voltak; 2026-12-10-én a külső videóforrás a `VISION.md` 188. sora, a D5 a 131. A táblázat a 2026-12-06-i állapotot őrzi. A megfeleltetés: [előzmények](CFA4-VIDEO-EXTERNAL-SOURCES-001-ELOZMENY.md) 4. fejezete.
> **Forrás:** kizárólag az `ubuntuokos/cfa4-editor`, `main` @ `5502b57` (2026-12-05 17:03 CET), nyitott PR-ok és issue-k 2026-12-06-án, 00:15 CET.

## 1. Mi egyezik
- **Séma:** `SCHEMA_VERSION == 17` (`crates/format/src/lib.rs:418`), `v16_to_v17` az OM-A1b-é (`Project::objects`); `Project::external` nincs → v18 az F1 terv E-1 szerint.
- **`cfa4-fetch`:** `apps/cfa4-fetch` és `crates/fetch-client` (L3) létezik; `xtask` LAYERS: `("fetch-client", 3)`, `("fetch", 6)`, `("sandbox", 1)`; `ureq` csak az `apps/cfa4-fetch/Cargo.toml`-ban → E-2 szerint.
- **Hiányzik, ahogy a terv írja:** `crates/project/src/external.rs`, `crates/external`, `("external", 2)` LAYERS-sor.
- **Szabályok:** R1.14a (2026-12-05) és coordination §2.11 megvan; az F1 terv a jóváhagyás utáni bevitelt követi.
- **Ütközés a séma- és fájlterületen:** a 33 nyitott PR között egyik sem érinti a `crates/format`, `crates/project/src/lib.rs`, `apps/cfa4-fetch`, `crates/fetch-client`, `VISION.md`, `CFA4-SECURITY-001.md` fájlt. Az F0 és az F1 tehát nem ütközik.

## 2. Mi tér el
| # | Terv / előzmény szerint | A cfa4-editorban ma | Hatás |
|---|---|---|---|
| T-1 | Az F0 a #2088 PR (Gazda: #2089), a belépési kapu (F1 terv E-3, 0. fejezet) | A #2088/#2089 a korábbi tárolóban volt, az már nem létezik. Az F0 a **#37** (Gazda: #38), nincs beolvasztva; `VISION.md` és `CFA4-SECURITY-001.md`: 0 találat az EXTERNAL-SOURCES-ra | Az E-3 kapu ugyanaz, de az F0 azonosítója #37. A #35 és #41 szövege a #2088-ra hivatkozik (történeti, a #41 jelöli). |
| T-2 | Az átvétel zára #2143 (F1 terv fejléce) | A zár a **#34**. A #35 fejléce már a #34-re mutat | Egyezik (a #35-ben kijavítva a bevitelkor). |
| T-3 | A korábbi tároló „nem létezik” (nincs magyarázat) | A **#4** (REPO-SLUG-001) leírása: „az új tároló”; a PR-ok „a régi tárolóból átvitt” ágak. A projekt átköltözött a cfa4-editorba | Az előzmény-jegyzék (#41) „korábbi tároló” sorai pontosíthatók: a korábbi tároló az átköltözés előtti tároló. |
| T-4 | Az alap terv (1.0) fejléce: „A dokumentum a `main`-re nem került fel” | Ebben a tárolóban az alap terv a `docs/plans/`-ben van (a `main`-en) | Elavult mondat az alap tervben; az F0-val együtt javítandó, tervmódosítás. |
| T-5 | VISION.md:186 a cloud-AI kérdés, SECURITY D5 a 122. sor (alap terv) | VISION §8: a kérdés a 187. sor; SECURITY D5: a 128. sor | Csak sorszám; az F0 (#37) a tényleges sorokba ír. |
| T-6 | R1.11: 30 felett új témát csak kérésre | 33 nyitott PR | István kifejezett kérése megvan (átvétel, F0 külön PR); más teendő nincs. |
| T-7 | `xtask` LAYERS: csak a saját sor | A #20 (draft, PLR-F1) az `xtask/src/main.rs`-t és az `AGENTS.md`-t érinti; a #18 a `docs/coordination.md`-t | Az F1.5 `LAYERS`-sora ütközhet a #20-szal; csak a saját sort adom hozzá, a `main`-t behúzom (R1.10). |

## 3. Mi változik a tervben (javaslat, jóváhagyásra)
1. Az F1 terv 0. fejezetében (E-3) és a 6. fejezetben az „F0 (#2088)” helyett „F0 (#37)”. A többi tartalom változatlan.
2. Az alap terv fejlécének elavult mondata (T-4), a sorszámok (T-5) és a v17 → v18 (E-1) átvezetése az alap tervben egy külön, jóváhagyott tervmódosításban; az F1 kódolás ezt nem várja meg, mert az F1 terv már felülírja az alapot ott, ahol eltér.
3. Az előzmény-jegyzékbe (#41) egy sor az átköltözésről (T-3).
Ezekhez a tervfájlok jóváhagyás utáni, külön docs-PR-ban kerülnek a `main`-re. A jóváhagyott fájlokat addig nem módosítom.
