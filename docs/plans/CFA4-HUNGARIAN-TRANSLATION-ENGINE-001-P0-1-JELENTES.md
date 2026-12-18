# CFA4-HUNGARIAN-TRANSLATION-ENGINE-001 – P0 jelentés, 1. rész (licenc, formátum, duplikáció, szószedet-eredet), 1.0

> **Állapot:** JÓVÁHAGYVA, VÉGLEGES (István, 2026-12-11). R1.14a szerint a jóváhagyás után került változatlan tartalommal a `docs/plans/` mappába; a §2 első sora a 2026-12-07-i helyesbítés szerint pontosítva (az AI-réteg a `CFA4-AI_modules` tárolóban van).
> **Alap:** `ubuntuokos/cfa4-editor` `main` `ccc23e0` (2026-12-07); a terv 1.1 a `main`-en van ([`CFA4-HUNGARIAN-TRANSLATION-ENGINE-001-1.1.md`](CFA4-HUNGARIAN-TRANSLATION-ENGINE-001-1.1.md)).
> **Mérés:** a Hugging Face API-ból (modellkártya, fájllista, revízió) olvasva, modell **nem** lett letöltve, függőség nem lett telepítve.

## 1. Licenc és formátum (a repók tényleges adatai)

| Modell | Licenc (HF) | Rögzített revízió (sha) | Súlyformátum | Nyelvek | Besorolás |
|---|---|---|---|---|---|
| NYTK/translation-marianmt-en-hu | GPL-3.0 | 6499e728 | `pytorch_model.bin` (pickle) | en, hu | GPL-kompatibilis; **konverzió kell** |
| NYTK/translation-m2m100-1.2B-multi12-hungarian | MIT | e611597e | `pytorch_model.bin` | hu, bg, cs, de, en, hr, pl, ro, ru, sk, sl, sr, uk | nyílt; konverzió kell |
| NYTK/translation-bart-en-hu | Apache-2.0 | 86dc4d69 | `pytorch_model.bin` | en, hu | nyílt; konverzió kell |
| Helsinki-NLP/opus-mt-en-hu | Apache-2.0 | f2ee4d3f | `.bin` + TF | en→hu | nyílt; konverzió kell |
| **Helsinki-NLP/opus-mt-hu-en** | Apache-2.0 | cdf0ec88 | `.bin` + TF | hu→en | **létezik**, nyílt; P1 HU→EN jelölt megerősítve |
| NYTK/translation-nllb-200-3.3B-multi12-hungarian | **CC-BY-NC-4.0** | b23caeb0 | 3 × `.bin` | mint M2M100 | nem kereskedelmi súly: felhasználói letöltés, licenc rögzítve és megjelenítve, nincs csomagban |
| SZTAKI-HLT/opennmt-en-hu | **CC-BY-NC-SA-4.0** | c76cf4ba | `model.bin` (CTranslate2-formátum, a fájllista alapján) + `sp_m.model` | en, hu | nem kereskedelmi, share-alike; csak opcionális, felhasználó által letöltött; benchmark-jelölt |

**Megállapítások**
1. **Mind a hat HF-súly pickle (`.bin`)**, safetensors egyik sem. A repó szabálya (`weights_only` / safetensors) miatt a HTE nem tölthet be közvetlenül: a konverzió külön, felhasználói jóváhagyású lépés (letöltés → sha256 rögzítés → konverzió safetensors/CT2 formátumra egy elszigetelt workerben). A konvertált fájl saját sha256-ot kap a nyilvántartásban, az eredetire hivatkozással.
2. A három szabad licencű P1 modell (Marian GPL-3.0, M2M100 MIT, OPUS hu-en Apache-2.0) mind használható az első kapuban. Az NLLB és a SZTAKI NC: a terv §5 besorolása helyes marad.
3. A modellkártyák licencmezőit a HF API adja; a repók `LICENSE`-szövegét és a tanítóadat-licencet (a négy jegyzékmező közül a `dataset`) a P0 2. részben, a modell tényleges letöltése után kell rögzíteni.
4. **Nyelvfelismerő modell:** ebben a körben nem vizsgáltam; marad a P0 2. részre (jelölt: fastText `lid`; licenc ellenőrizendő).

## 2. Duplikációs tábla ellenőrzése a repó mostani állapotán

| Képesség | Egyetlen tulajdonos | Ellenőrzés (2026-12-07) |
|---|---|---|
| Modellnyilvántartás, licenc, cache | `cfa4-ai-models` (`CFA4-AI_modules` tároló, ADR 0008) / `ai` séma | Az `ai` séma van (`crates/store/src/ai*`); a `cfa4-ai-models` az AI_modules tárolóban van (MM-F1…F3 első része), `cfa4-ai-jobs` nincs és nem függőség → a Model Manager-integráció (P1.4, AC-06) a `cfa4-ai-models` állapotától (MM-F2/F3) függ |
| Sor, erőforrás, ütemezés | `cfa4-tasks` + ACS | `crates/tasks` megvan |
| CPU/GPU-útválasztás | `cfa4-route` | `crates/route` megvan |
| Adatbázis | `cfa4-store` | megvan; új `hte` séma nem ütközik (`ai`, `tasks`, `cache`, `mi*` léteznek) |
| ASR | `cfa4-speech` | megvan |
| Szám/mértékegység-normalizálás | `cfa4-tts-text` | megvan (`normalize.rs`) |
| Lekérdezés, magyar morfológia | Media Intelligence | `crates/store` `mi*`; a MI tervek a `docs/plans`-ban |
| Fordítás/TM/glossary | **HTE** | **a repóban nincs fordító crate, panel vagy parancs → nincs duplikáció** |
| Feliratsáv | Subtitle Studio / `crates/captions` | megvan; fordítási panel nincs |

Eredmény: kódszinten nincs duplikáció, a terv táblája érvényes. Egyetlen függőség: az AI_modules `cfa4-ai-models` (MM-F2/F3) a Model Manager-integrációhoz.

## 3. A szószedet-seed eredete

Az `i18n/hu.tsv` (5757 sor) fejléce kimondja: clean-room, minden bejegyzés az angol címkék egyszerű jelentéséből készült, szokásos magyar videószerkesztő szókinccsel, saját- vagy kereskedelmi lokalizációs erőforrás nélkül. Ez **megfelel** az AGENTS R4.6/R3.2 szabályainak, ezért a glossary induló javaslatainak elsődleges forrása lehet. A HTE glossary-seed csak ebből és nyílt licencű szószedetekből épülhet; a seed minden sora `eredet = i18n/hu.tsv` jelölést kap. A `hu.tsv`-nek nincs `.attribution` sidecarja, mert nem asset; ez nem akadály.

## 4. Mi vár még a P0-ban, és mire kell jóváhagyás

| Lépés | Állapot | Jóváhagyást kérő döntés |
|---|---|---|
| Licenc/formátum | kész (1. pont) | – |
| Duplikációs tábla | kész (2. pont) | – |
| Szószedet-eredet | kész (3. pont) | – |
| **Runtime-mérés a referenciagépen** (CTranslate2 / ONNX / candle / worker; RAM-korlátozott és CPU-only futás) | **nem indítható jóváhagyás nélkül** | A három P1 modell letöltése a mérési célra (méret a HF-fájllistából nem derül ki), konvertáló környezet (Python venv, `--require-hashes`) és új mérési függőségek. A terv §18 szerint modell letöltés és függőség telepítés külön engedélyt igényel |
| Nyelvfelismerő jelölt | nyitott | licencvizsgálat (kis, metaadat-szintű lépés) |
| Magyar benchmark-korpusz | nyitott | nyílt licencű forrás kiválasztása, rögzített commit + sha256 |

## 5. Javaslat a folytatáshoz
A runtime-mérésre a három P1 modellt és egy CPU-only + RAM-korlátozott mérési keretet kérem engedélyezni (mérés a `docs/development/reference-machine.md` szabályai szerint, a lejátszás/render képkocka-idő ellenőrzésével). A letöltés közvetlenül a HF-ről, a felhasználó kifejezett jóváhagyásával, a rögzített revíziókkal, a letöltött fájlok sha256-ával történik. A P0 2. részének jelentése ezután készül.
