# ADR 0025 – Kreatív stúdiók: két-repós határ, regisztráció és csomagolás

**Dátum:** 2026-12-29 · **Állapot:** javasolt; a jóváhagyott `CFA4-CREATIVE-AI-WORKFLOW-001` FINAL 2.0 A fázisa alapján ·
**Terv:** 22. fejezet, 39. fejezet (A), 41.2 ·
**Minta:** ADR 0021 (Audio Layer modulhatár)

## Döntés

1. **Gazdák.** A stúdiók üzleti logikája, Qt6-paneljei, agentjei és workerei a `CFA4-AI_modules`-ban vannak. A projekt, az idővonal, a render, a parancsregiszter, a `story` / `ai` séma migrációi, az `approval`, az `audit` és a `tasks` a `CFA4-editor`-é. A meglévő `creative-workflow` nem költözik.
2. **Függés iránya.** Csak az AI_modules függ az editortól, rögzített commitra. A közös crate-ek kanonikus példánya az editoré; a stúdiók az AI_modules-beli másolatokat nem módosítják.
3. **Folyamathatár.** A stúdió-crate-ek nem épülnek be az editor motorjába. A saját folyamatukban futnak, és a projektet csak a `cfa4-cli serve` parancsaival (`plan.prepare` / `plan.commit` / `plan.discard`) módosítják.
4. **Regisztráció.** Az editor Qt6 felülete a `cfa4.studios` Python entry point csoportból tölti be a stúdiókat. Egy bejegyzés egy `register(host)` függvény; a `host` ad dokkolható panelt, menüpontot és „Új projekt” menüpontot. A betöltés hibája naplózott üzenet, az editor fut tovább (R2.1). Stúdió nélkül az editor változatlanul működik.
5. **Csomagolás.** Az AI_modules a `python/cfa4_qt/studios/` almappát adja ki külön terjesztési csomagként (`cfa4-studios`), a `cfa4_qt` többi része nélkül. Telepítve ugyanabba a `cfa4_qt` mappába kerül; fejlesztői (editable) telepítéshez az editor `cfa4_qt/__init__.py` fájlja `pkgutil.extend_path`-t használ. Mindkét telepítési módot teszt fedi.
6. **Crate-térkép.** `cfa4-screenplay` (B), `cfa4-story` (B), `cfa4-storyboard` (C), `cfa4-filmdsl` (C), `cfa4-continuity` (D), `cfa4-director` (D), `cfa4-genmedia` (E), `cfa4-music-compose` (F), `cfa4-mpa` (G). Egy stúdió indulhat egy crate-ben (R1.14c).
7. **Adat.** A stúdiók tartós adata a meglévő `story` sémába kerül, új migrációs lépésként (`cfa4_store.migration`, `story` komponens, v2-től). A migrációt az editor adja.

## Nem része

Modellbetöltés, generálás, új jóváhagyási út, editor-másolat rendezése az AI_modules-ban.
