# CFA4-DEV-RULES-SYNC-001 FINAL 1.1: 1. módosítás (CodeRabbit-eredmények)

**Állapot:** FINAL 1.1, jóváhagyta István, 2026-12-08 16:34 („Jóváhagyva, javaslatok szerint”: M1–M3, az R1.9 kiegészítése a 3/2. javaslat szerint, az sdk R6.2-kivétele).
**Alap:** [CFA4-DEV-RULES-SYNC-001 FINAL 1.0](CFA4-DEV-RULES-SYNC-001-FINAL-1.0.md), jóváhagyva 2026-12-08 07:36.
**Érintett PR-ok:** CFA4-editor #422, CFA4-AI_modules #119, CFA4-sdk #23, CFA--ffmpeg #5, CFA4-Codecs #1, CFA4-private #2. Az sdk #24 (serde_json) nem érintett, az továbbra is „Ready for review”.

## 1. Mit talált a CodeRabbit (ellenőrizve a repókban)

| # | Probléma | Hol | Ellenőrzés |
|---|----------|-----|------------|
| P1 | A Codex csak az `AGENTS.md`-t olvassa. A terv szerint az SDK-szabályok és az sdk licenckivétele a `CLAUDE.md`-be kerültek, így a Codex nem látja őket. Ráadásul a mag 4. sora szerint „ütközésnél ez a fájl nyer”, ezért a `CLAUDE.md`-ben álló licenckivétel gyengébb, mint az R3.1. | sdk | igaz |
| P2 | Az R6.1 parancsai (`cargo xtask ci`, a Python-kapuk) nem futtathatók ott, ahol nincs `xtask` vagy Python-projekt. Az sdk CI-je minden PR-on automatikusan fordít és tesztel, ez ellentmond az R6.2-nek. | sdk, ffmpeg, Codecs, private | igaz: az sdk-ban nincs `xtask`, a másik háromban nincs `Cargo.toml` és `pyproject.toml` sem |
| P3 | Az R5.12 „[CI: a `human_only` paritásteszt]” jelölése olyan tesztre hivatkozik, amely csak az editorban van. | AI_modules (és a többi) | igaz |
| P4 | Az R0.3 a `VISION.md`-t említi, de link nélkül, és négy repóban nincs ilyen fájl. | sdk, ffmpeg, Codecs, private | igaz: csak az editorban és az AI_modules-ban van |
| P5 | Az R1.9 Claude-munkamenet URL-t kér minden PR-ban. Ember vagy Codex nem tud ilyet adni. | mind | igaz |
| P6 | Az R5.11 szerint az FFmpeg egyetlen forrása a CFA--ffmpeg Releases, de az AI_modules `scripts/dev/fetch-ffmpeg.sh` (22. sor) és a CFA--ffmpeg `release.yml` (17–22. sor) a CFA4-editor kiadásából tölt. | AI_modules, ffmpeg | igaz |
| P7 | Eltértem a jóváhagyott tervtől: a terv `scripts/rules/sync-agents-core.sh` és `scripts/rules/check-agents-core.sh` belépési pontot ír elő, én csak a `scripts/ci/agents_core.py`-t készítettem el. | editor és mind az öt repó | igaz (a terv 65–66. sora) |
| P8 | A jóváhagyott terv fájlneve és állapotsora nem `FINAL` jelölésű, a döntések nincsenek `D1…` táblában, és nincs változásnapló (a `docs/plans/` szokása, például `CFA4-DCPOMATIC-001-FINAL-1.0.md`). A terv 4. sora a `../reviews/DEV-RULES-001-review.md`-re mutat, amely nincs a repóban. | editor `docs/plans/` | igaz |

## 2. Javasolt módosítás

**M1. Repó-specifikus szakasz az `AGENTS.md`-ben (P1, P2, P3).**
- Új magsor: **R0.7** „Egy repó `AGENTS.md`-jének végén álló »Repó-specifikus kiegészítés« szakasz a tulajdonos által jóváhagyott eltéréseket rögzíti. Ahol eltér a magtól, abban a repóban az nyer.” Hozzá egy sor: „Ez NEM jelenti, hogy a szakasz tulajdonosi jóváhagyás nélkül bővíthető.”
- A szakasz egy jelölősor (`<!-- repo-specifikus kiegészítés -->`) után áll. Az `agents_core.py` hash-e csak a jelölő előtti részt nézi, így a mag továbbra is mind a hat repóban bájtra azonos.
- **sdk:** az „SDK-specifikus kiegészítés” és a licenckivétel a `CLAUDE.md`-ből ide kerül. A `CLAUDE.md` ezután csak `@AGENTS.md` és egy rövid megjegyzés.
- **Minden repó:** a szakasz kimondja, melyik R6-kapu érvényes ott:
  - **sdk:** a README „Ellenőrzés” parancsai. Kivétel az R6.2 alól: a kis SDK-workspace CI-je PR-on automatikusan fordít (ezt jóvá kell hagyni, lásd 3. kérdés).
  - **ffmpeg, Codecs, private:** nincs Rust- vagy Python-projekt, ezért csak az `agents-core` ellenőrzés fut. Az R6.1 akkor lép életbe, amikor ilyen kód kerül a repóba.
  - **AI_modules, sdk, ffmpeg, Codecs, private:** az R5.12 paritástesztje csak az editorban fut, itt kézi.

**M2. `VISION.md`-link (P4).** A magban a `VISION.md` linkké válik. Ahol a fájl hiányzik, a szinkron a meglévő szabály szerint a CFA4-editor `main`-re mutató abszolút linkre írja át. Ez csak formai változás.

**M3. A terv követése (P7, P8).**
- P7: a két shellszkript vékony burokként elkészül (`agents_core.py sync` és `check`), a CI-hívás nem változik. Ez a jóváhagyott terv pótlása, nem új tartalom.
- P8: a terv tartalma változatlan marad (R1.14a). A fájl új neve `CFA4-DEV-RULES-SYNC-001-FINAL-1.0.md`, az állapotsor „FINAL 1.0, jóváhagyta István, 2026-12-08 07:36”. A végére változásnapló és egy `D1–D4` döntési tábla kerül, a már jóváhagyott döntések szövegével. Ez a módosítás `…-FINAL-1.1-MODOSITAS.md` néven mellé kerül. A hiányzó áttekintést (`DEV-RULES-001-review.md`) változatlanul bemásolom a `docs/plans/` alá, és a link oda mutat.

**M4. Nem ebben a projektben (P6).** Az FFmpeg letöltési forrásának átállítása (AI_modules `fetch-ffmpeg.sh`, CFA--ffmpeg `release.yml`) más projekt, az R1.3 szerint nem veszem át. Egy „Gazda:” issue-ban jelzem a CFA4-editorban, hogy kell rá terv.

## 3. Döntések, amelyek a tulajdonosé

1. **M1–M3 bevezetése.** Javaslat: igen.
2. **R1.9 nem Claude-munkamenetre (P5).** Javaslat: az R1.9 kiegészül egy sorral: ember vagy más ügynök esetén `Munkamenet: <eszköz> – <név>` (például `Munkamenet: Codex – István`), a commit végére pedig `Session: <ugyanez>` kerül. A `cfa4-branch-ownership` CI ezt elfogadja. A CI módosítása az editorban külön lépés ebben a projektben.
   Másik lehetőség: az R1.9 csak Claude-munkamenetekre vonatkozik, a többieknél nincs ilyen sor.
3. **sdk R6.2-kivétel.** Javaslat: igen, mert az sdk fordítása kicsi és gyors. Másik lehetőség: az sdk CI-je is címkére fut, mint az editoré.

## 4. Lépések jóváhagyás után

1. Editor (#422): P7 shellszkriptek, P8 fájlnév, állapotsor, döntési tábla és változásnapló, R0.7, `VISION.md`-link, az `agents_core.py` jelölőkezelése és tesztje, új hash. Ha a 2. kérdésre „igen” a válasz, az R1.9 kiegészítése és a `cfa4-branch-ownership` módosítása is.
2. `agents_core.py sync` a többi öt repóba, majd a repó-specifikus szakaszok megírása (M1).
3. CodeRabbit-válasz minden szálra, az új fejen újabb CodeRabbit-ellenőrzés, majd „Ready for review” és a Gazda-issue (#423) frissítése.

## 5. Átvételi feltételek (kiegészítés)

- [ ] Az `agents_core.py check` mind a hat repóban zöld, a jelölő utáni szakasz nem számít bele a hash-be.
- [ ] Az sdk `AGENTS.md`-je tartalmazza az SDK-szabályokat és a licenckivételt.
- [ ] Minden repó szakasza megnevezi a nála érvényes R6-kapukat.
- [ ] A CodeRabbit-szálak mind a hat PR-on megválaszolva vagy javítva, új blokkoló megjegyzés nincs.
