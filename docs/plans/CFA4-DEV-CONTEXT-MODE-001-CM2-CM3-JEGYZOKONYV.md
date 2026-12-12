# CFA4-DEV-CONTEXT-MODE-001 – CM2/CM3 jegyzőkönyv (mérés a saját `ctx_archive` megvalósításon)

**Dátum:** 2026-12-12 · **Állapot:** JÓVÁHAGYVA (István, 2026-12-12) · **Terv:** `docs/plans/CFA4-DEV-CONTEXT-MODE-001-ERTEKELES-FEJLESZTES.md` (§7, G7, G11, AC-CM4, AC-CM7)
**Eszköz:** `scripts/dev/ctx_archive_measure.py` (a PR-ban), nyers adat: `CFA4-DEV-CONTEXT-MODE-001/cm2-cm3-measurement.json`. Repó: `CFA4-editor` main `fc879c54`. Offline, modell nélkül futott, 3 ismétlés (az eredmény determinisztikus, a 3 ismétlés azonos).

## Mit mértem, és mit NEM
- **A** = a nyers eszközkimenet, amit az ügynök a kontextusába olvasna. **B** = a `search` kerete (1 lekérdezés, top 5, ≤800 bájt/találat). Token-közelítés: UTF-8 bájt / 4 (A-ra és B-re ugyanúgy).
- 20 feladat, 5 kategória × 4: pytest napló (egy szándékosan bukó teszttel), `cargo clippy` hibák, `git diff`, `gh api` JSON, magyar terv/szabály olvasása. A kulcs-tényeket a szkript a fixture-ből vezette le, az archívumtól függetlenül.
- **Nem mértem:** USD, lépésszám, újrafuttatás, alügynök-költség. Nem hívtam modellt, ezért a G7 „valós Claude-munkamenet” elfogadási feltétele (token ≤ A, USD ≤ A élesben) **nem igazolt**; ez proxy-mérés. A lekérdezéseket én írtam a tények ismeretében, ez kedvez a keresésnek.

## Eredmény
| Kategória | A token | B token | Kulcs-tény a válaszban (B) |
|---|---|---|---|
| build/test napló | 21 195 | 3 599 | 6/8 |
| clippy/fordítás | 35 650 | 3 947 | 5/8 |
| git diff | 962 750 | 4 358 | 7/8 |
| gh JSON | 21 870 | 3 498 | 4/8 |
| terv/ADR (hu) | 26 677 | 4 121 | 2/4 |
| **Összesen** | **1 068 142** | **19 523 (1,8 %)** | **24/36 (67 %)** |

- **Hozzáférhetőség:** a találatok chunkjaiban mind a 36/36 kulcs-tény ott van; egy `fetch` a legjobb találatra (B + 1 fetch) összesen 35 985 token (3,4 % A-hoz képest), és 36/36.
- **Bizonyíték (AC-CM2):** az eredeti SHA-256 minden 60 futásban egyezik a nyers kimenetével; 0 bizonyítékvesztés. A kapunapló-osztály a G4 szerint nem szűrt (a mérés „work” osztályú).
- **Magyar készlet (G11/AC-CM7):** 10 lekérdezés (ragozott, ékezet nélküli); a kulcs-tényt tartalmazó chunk mind a 10-nél a top 3-ban van; a kulcs-tény a *látható kivonatban* 8/10-nél (a 2 hiány: „titokszures FAIL”, „megőrzés napos retention”).

## Talált hiba és javítás (a PR-ban)
Az első futás 17/36 látható tényt és 6/10 magyar találatot adott: a `search` a chunk **elejéből** adta a 800 bájtot, nem a találat környékéről. Javítva (`store._snippet`): az ablak a legkorábbi találatnál kezdődik (kis- és nagybetű, ékezet nem számít, hosszmegőrző hajtogatással), regressziós teszttel (`test_snippet_is_centred_on_a_late_match_and_accent_insensitive`). A javítás után: 24/36 és 8/10.

## Értékelés az elfogadási kapukkal
| Kapu | Állapot |
|---|---|
| AC-CM2 bizonyíték | **Teljesül** (SHA egyezik, 0 vesztés) |
| AC-CM4 token ≤ A, minőség ≥ A | **Token: igen (1,8 %, ill. 3,4 % fetch-csel). Minőség: csak fetch-csel teljesül (36/36), a puszta keresési válasz 67 %.** Valós USD/lépésszám: nem mért |
| AC-CM7 magyar keresés | **Teljesül a találat-szinten (10/10 top 3), 8/10 a látható kivonatban** |
| AC-CM3/5/6 | a CM5 tesztjei (23 sikeres) fedik; itt nem mértem újra |

## Következtetés és javaslat
1. A szűrés tokenmegtakarítása nagy és reprodukálható, de a keresési válasz önmagában nem tartja meg a minőséget: az ügynöknek a legjobb találatra `fetch`-et kell kérnie. A policy-ba (CM7) ezt „search, majd fetch” szabályként javaslom felvenni; ez dokumentációs változás, külön jóváhagyással.
2. Következő mérés (külön döntés): élő Claude-munkamenetes A/B a COST-001 mezőivel (USD, lépés). Ez az egyetlen mód a G7 teljes elfogadására.
3. Terv-módosítást nem kértem; a CM4 döntése (saját megvalósítás) érvényben marad.
