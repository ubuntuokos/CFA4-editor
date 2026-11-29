# CFA4-DEV-NVIDIA-SKILLEVALUATOR-001 – D réteg részterve (D2–D5) FINAL 1.0

**Állapot:** **JÓVÁHAGYVA** (István, 2026-11-29: „haladj tovább logikusan”; a D-Q1…D-Q7 pontok az ajánlás szerint) · FINAL 1.0.
A FINAL 1.1 terv D2–D5 munkacsomagjainak kidolgozása, a P réteg jóváhagyott részterve (FINAL 1.0, 2. pont: D→P szerződés) figyelembevételével.
A D0 (PR #1980) beolvasztva; a D1 (PR #2061) leírása: `docs/plans/CFA4-DEV-NVIDIA-SKILLEVALUATOR-001-D1-skill-intake.md`.
A 7. pont döntései jóváhagyottak (D-Q3 és D-Q6 a P szál szerződéséhez képesti eltérés: jelezni kell a P szálnak).
**Alap:** FINAL 1.1 terv, D0 jelentés (`docs/development/skillevaluator/D0-report.md`), D1 leírás.

---

## 1. Kiinduló állapot és szabályok

- D1 kész: `python -m cfa4_devtools.skillqa import|list --json`, `cfa4.skillqa.result/1` boríték, fájl-registry
  (`<sha>/{manifest.json, source/, state.jsonl}`), korlátok 200 fájl / 5 MB / 8 szint.
- A belépő minden igéje: egy JSON-boríték a stdout-on, nem dob kivételt, angol stabil hibakódok (P-szerződés 2.2, 2.5).
- Kötelező szabályok (FINAL 1.1 §5): never crash (hostile bemenet), a skill nem fut le, az értékelő védelme (a skill adat, nem
  utasítás), nincs automatikus letöltés, import ≠ aktiválás, mérés a referenciagépen, a policy és a gate **egyetlen helyen**, a D-ben.
- Python, stdlib-first (`cfa4_devtools` mintája), `mypy` strict és `ruff` tiszta; a SkillSpector külön, hash-zárolt venv-ben fut.

## 2. D2 – Validációs motor (Tier 1)

**Belépő igék:** `validate <id|path> --mode quick|full|security|compat|revalidate`. A `path` megadása először importál (D1).
**Kimenet:** a D5 jelentés egy szakasza (`validation`), a finding-ek a közös sémában (5. pont).

**Szabálykatalógus** (azonosító → súlyosság; a katalógus verziózott, `rules_version` a jelentésben; a pontos lista a kódban, itt a családok):

| Család | Mit néz | Példák (severity) |
|---|---|---|
| `STR` struktúra | `SKILL.md` megléte és mérete, üres/duplikált fájl, törött belső hivatkozás, nem támogatott struktúra (pl. plugin-manifest), futtatható fájl jelenléte | törött hivatkozás MEDIUM, duplikált fájl LOW, futtatási bit INFO→MEDIUM ha szkript is van |
| `META` metaadat | `name` (egyedi, kisbetűs-kötőjeles, egyezik a mappanévvel), `description` (nem üres, hossz), `license`, verzió/forrás, deklarált eszközök és jogosultságok (`allowed-tools` stb.), külső függőségek | hiányzó `name` HIGH, hiányzó `license` LOW |
| `FM` frontmatter | szigorú YAML-részhalmaz: ismétlődő kulcs, tabulátor, horgony/címke, nem lezárt, túl hosszú; a harness-eltéréseket tükrözi | ismétlődő kulcs HIGH (egy harness eldobja), tabulátor HIGH |
| `TECH` technikai minőség | trigger egyértelműsége, bemenet/kimenet megadása, túlzott hossz, ellentmondó vagy redundáns utasítás, hiányos lépés | csak statikus, heurisztikus; MEDIUM/LOW, **nem blokkol** |
| `COMPAT` CFA4-kompatibilitás | Linux/amd64, hálózatfüggés, helyi modell használhatósága, tiltott workflow (pl. CFA4-szabályt sértő), nem engedélyezett eszköz | tiltott eszköz HIGH, hálózatigény MEDIUM |
| `HAR` harness (statikus, B3) | betöltődik-e Claude Code / Codex / Copilot CLI / Hermes / OpenClaw / OpenCode / pi alatt; Claude Code csak `.claude/skills`-t olvassa | `NOT_LOADED` a használt harnessen HIGH, többin INFO |

**Frontmatter-feldolgozás (döntési pont D-Q1):** a stdlib-ben nincs YAML. Javaslat: **saját, szigorú részhalmaz-elemző** (skalárok,
idézett és blokk-skalárok `|`/`>`, egyszerű listák), amely minden más szerkezetet `FM_UNSUPPORTED` találattal jelez, soha nem találgat.
Ez egyezik a „hiányos vizsgálat nem PASS” elvvel, és nem hoz be függőséget. (Alternatíva: PyYAML a SkillSpector venv-ből alfolyamatban:
több függőség és folyamathívás, kevesebb pontosság a szigorúságról.)

**Módok:** `quick` = STR+META+FM; `full` = mind; `security` = csak a D3 adapter; `compat` = COMPAT+HAR; `revalidate` = `full` + összevetés
a korábbi jelentéssel (változott-e finding). A `quick` és a `full` hálózat, kulcs, GPU, Docker és modell nélkül fut.

**Elfogadás (FINAL 1.1 D2):** internet és modell nélkül lefut; minden szabályhoz pozitív és negatív teszt; hostile bemeneten (D1 korpusz) hibakód, nem pánik.

## 3. D3 – Biztonsági adapter

**D3.0 – verziófrissítés külön PR-ban (a D0 3. pontja):** a repó 2.13.2-es telepítője a hash-zárolt 2.13.7-re vált. A SkillSpector a
GitHub-kiadás kerekéből (SHA-256-tal ellenőrizve, ahogy a SkillEvaluator is teszi), a függőségei a `skillspector-2.13.7.lock` fájlból
`--require-hashes` mellett települnek; `pip check`; a `skillspector.md`, a teszt és a licenc-sor frissül; a `cfa4-skill-review` skill verdict-szabálya a
`analysis_completeness` mezőkre épül (a `SAFE` önmagában nem APPROVE). A telepítés **kifejezett parancs marad** (nincs automatikus letöltés).

**Adapter (`skillqa/scan.py`):**
- Futtatás alfolyamatban, szűrt környezettel, időkorláttal (`SKILLQA_TIMEOUT`), a kimenet méretkorlátos és JSON-sémával validált
  (`SKILLQA_OUTPUT_INVALID`); `--no-llm --fail-on-incomplete --format json`; hiányzó szkenner: `SCANNER_MISSING`.
- **Leképezés:** `issues[]` → közös finding (azonosító, kategória, severity normalizálva `CRITICAL/HIGH/MEDIUM/LOW/INFO`, fájl, sor, bizonyíték,
  javítás, `scanner`, `scanner_version`); `analysis_completeness.is_complete` és `status` → `coverage` (`complete|partial|none`) és `incomplete`.
- **Fail-closed:** részleges, hiányos vagy nem futott vizsgálat → `incomplete=true` → a gate legfeljebb REVIEW; nem lehet PASS/WARN.
- Az OSV.dev online ellenőrzés függőségneveket küldhet: alapból **kikapcsolt/nem engedélyezett**, külön kapcsolóval és a jelentésben jelezve; offline → `partial`, tehát REVIEW.
- **Kötelező kézi forrásáttekintés (FINAL 1.1 §7):** a `scan` mellett egy **áttekintési tanúsítvány** (`review` rekord: ki — `os_user` vagy `agent`,
  mikor, verdikt APPROVE/CAUTION/REJECT, jegyzet, a skill `input_sha256`-ja) kerül a registrybe. A tanúsítvány nélkül a kötelező ellenőrzés hiányzik → REVIEW.
  A `cfa4-skill-review` Claude Code skill ezt a rekordot a végén a belépőn át írja. A tanúsítvány a tartalomhoz kötött: új tartalom új áttekintést kér.

**Elfogadás:** hiányzó/részleges scan nem ad PASS-t; a szkenner verziója és lefedettsége a jelentésben; a korpusz minden kategóriáját jelzi vagy
dokumentáltan nem jelzi (false negative lista); a téves riasztás kezelése: csak kézzel, indokkal, a jelentésben látható kivétel (nincs automatikus baseline).

## 4. D4 – Quality Gate és audit

**Policy:** verziózott TOML a `config/dev/skillqa-policy.toml`-ban (`policy_version`), kategóriánként küszöbökkel; a szabályfájl változása a jelentésben
rögzített, és újravizsgálást indít. A kiértékelés **egy függvény** a D-ben (a P Rust oldala nem duplikálja).

**Kiértékelés (FINAL 1.1 §7 szerint):** kötelező ellenőrzések: intake/hash, STR+META+FM, SkillSpector teljes lefedettséggel, kézi tanúsítvány, COMPAT.
`INCOMPLETE` → REVIEW. BLOCK: CRITICAL finding vagy a policy tiltó kategóriái (credential-lopás, kiszivárogtatás, destruktív művelet, tiltott jogosultság, súlyos prompt injection).
WARN: csak LOW/MEDIUM, dokumentált; opcionális hiányzik. PASS: nincs HIGH/CRITICAL, nincs megmagyarázatlan MEDIUM.

**Állapotgép:** `imported` → `validated` → `approved`/`review`/`blocked`/`quarantined` → `active`/`disabled`. Parancsok (P-szerződés 4. pont): `import`, `validate`,
`scan`, `gate`, `activate`, `deactivate`, `quarantine`, `release`, `report`, `list`. Az `activate` csak `approved` (PASS/WARN) állapotból és `--confirm` mellett;
BLOCK-ból csak a policy kifejezett engedélyével, `--override-reason`-nel, auditsorral. A `release` mindig újravizsgálást ír elő. Az állapotváltozás a `state.jsonl`-ba megy (hozzáfűzve).

**Audit-adapter (döntési pont D-Q2):** a közös `cfa4_audit` (Python, `psycopg`, PostgreSQL) eseményt kér; a P-szerződés szerint auditköteles művelet
nem hajtható végre, ha a napló nem írható (`AUDIT_UNAVAILABLE`). Ez a D rétegben PostgreSQL-t jelentene minden állapotváltozásnál. Javaslat az ésszerű felosztásra:
- **auditköteles (fail-closed):** `gate` döntés rögzítése, `activate`, `deactivate`, `quarantine`, `release`, felülbírálás. Ezek a skill *ügynöki kitettségét* érintik.
- **nem auditköteles, helyi naplóval:** `import`, `validate`, `scan`, `review`: tartalomcímzett, ismételhető jelentésrekordok, nem változtatják a kitettséget.
  Ha a napló elérhető, ezekről is íródik esemény (best effort), de hiánya nem akadály.
- Az adapter `cfa4_audit`-ot lustán importálja, a DB-kapcsolatot a CFA4 szerinti konfigurációból (`db.toml`) veszi; DB nélkül az auditköteles igék `AUDIT_UNAVAILABLE`-t adnak,
  az olvasó igék (`list`, `report`, `validate`, `scan`) működnek (DB nélküli út).
- A `actor_kind`: `os_user` kézi hívásnál, `agent` ha a hívó így jelzi (`--actor agent`), `system` automatikus újravizsgálatnál. Identity (M2) nélkül nincs jogosultsági szint; a felülbírálás explicit megerősítés + auditsor.

**Elfogadás:** kritikus finding esetén az aktiválás blokkolt; felülbírálás auditsort hagy, audit nélkül nem megy; DB nélkül az olvasó igék működnek; policy-verzió a jelentésben.

## 5. D5 – Jelentés, fájl-registry, újravizsgálási triggerek

**Jelentés** `cfa4.skillqa.report/1` (JSON Schema a repóban: `docs/development/skillevaluator/schemas/cfa4.skillqa.report.v1.schema.json`; a P1 ezt tölti be és ellene validál):
`report_id`, `input_sha256`, `origin`, `created_at` (UTC), `policy_version`, `rules_version`, `scanner{name,version,commit_or_wheel_sha256}`, `coverage`, `incomplete`,
`mandatory_checks[{name,status}]`, `review{…}|null`, `findings[{id,category,severity,file,line,rationale,risk,fix,scanner,scanner_version}]`, `harness[{harness,status}]`, `gate`, `state`, `notes[]`.
A **hostile adat** elve: a finding szövegei méret- és vezérlőkarakter-szűrtek a jelentésbe írás előtt; a GUI további védelme a P3-ban van.
**Markdown** jelentés ugyanebből generálva (`report --format md`), a skill-eredetű szöveg kódblokkban/idézetként, nem formázásként.

**Registry:** a D1 elrendezés + `reports/<report_id>.json` (hozzáfűzés, nem felülírás). A P a registryt Rust oldalról csak olvassa.

**Újravizsgálási triggerek (FINAL 1.1 D5):** `input_sha256` változás (új tartalom = új registry-bejegyzés), `rules_version`, `policy_version`, szkenner-verzió, új deklarált eszköz/MCP.
Parancs: `list --stale` mutatja, melyik jelentés elavult; `validate --mode revalidate` újraszámol és összevet. Automatikus aktiválás újravizsgálat után nincs.

**Elfogadás:** minden finding minden kötelező mezővel; a séma ellen a P1 és a tesztek validálnak; új verzió újraértékelést kér; a `state.jsonl` csak nő.

## 6. Tesztelés, korpusz, CI (D6 előkészítése)

- **Szintetikus, inert korpusz** `python/tests/skillqa_corpus/` alatt: minden minta szöveg, futtathatatlan, jelölt (`# CORPUS: inert`); kategóriák a FINAL 1.1 §8 szerint, plusz az értékelő elleni injekció (scanner és Claude-felülvizsgáló ellen). A korpusz nem tartalmaz valós titkot vagy működő kizsákmányolást.
- Unit, integrációs (import→validate→scan→gate→audit), offline, mutációs fuzz a frontmatter- és a borítékparserre, `catch_unwind`-megfelelő: a belépő minden bemenetre boríték.
- CI: `ruff`, `mypy` strict (új fájl átmegy), `pytest`; a SkillSpector-tesztek (D3) csak ha a kifejezett telepítés megvan, különben `skipped` jelzéssel, **nem** zöld bizonyítékként (`SKIPPED` nem siker); általános CI-kapuba nem kerül.
- Kockázatos PR (CodeRabbit kell, §2.9): `.claude/` (a `cfa4-skill-review` módosítása), a `config/dev/…` policy és az `install-skillspector.sh` változása — ezeket külön PR-ban, a kérés és a jelölés szerint.

## 7. Tervmódosítások és döntési pontok (jóváhagyva)

| # | Mit kérek | Miért |
|---|---|---|
| **D-Q1** | A frontmatter szigorú részhalmaz-elemzője a stdlib-ben (nincs YAML-függőség); minden nem támogatott szerkezet `FM_UNSUPPORTED` találat | nincs új függőség, nincs találgatás; a hiányos vizsgálat nem PASS |
| **D-Q2** | Az auditköteles igék (gate, activate, deactivate, quarantine, release, felülbírálás) fail-closed `cfa4_audit`-tal; az `import/validate/scan/review` nem auditköteles (best-effort esemény) | a D réteg így PostgreSQL nélkül is használható a vizsgálatra, de az aktiválás nem megy naplózás nélkül; ez **pontosítja** a P-szerződés „minden mutáló parancs auditál” sorát |
| **D-Q3** | A `state.json` helyett `state.jsonl` (a D1-ben már így) a P-szerződésben is | JSON-tömb nem fűzhető hozzá átírás nélkül; a P1 olvasója soronként olvas |
| **D-Q4** | **Kötelező kézi áttekintési tanúsítvány** (`review` rekord) a tartalomhoz kötve; nélküle a gate REVIEW | a FINAL 1.1 §7 „kézi forrásáttekintés” kötelező ellenőrzésének gépi nyoma |
| **D-Q5** | D3.0: a SkillSpector 2.13.2 → 2.13.7 frissítés és a hash-zárolt telepítés **külön, kockázatos (`.claude/`, telepítő) PR-ban**, CodeRabbit-tel, mielőtt a D3 adapter épül rá | a `skillspector.md` előírja az új verzió külön felülvizsgálatát |
| **D-Q6** | Új hibakódok a P-szerződés 2.5 listájához: `SKILL_IO_ERROR`, `SKILLQA_BAD_ARGUMENTS`, `SKILLQA_INTERNAL`, `SCAN_TIMEOUT` helyett a meglévő `SKILLQA_TIMEOUT` | a D1-ben már használatban; a P1 fordítási listája bővül |
| **D-Q7** | OSV.dev online ellenőrzés alapból kikapcsolva (offline `partial` → REVIEW); bekapcsolás külön kapcsolóval, jelezve | a függőségnevek elhagyhatják a gépet (VISION 2.3) |

## 8. Sorrend (jóváhagyás után)

1. **D2** (D-Q1) → külön PR. 2. **D3.0** (D-Q5, kockázatos PR, CodeRabbit) → **D3** adapter (D-Q4, D-Q7). 3. **D4** policy + állapotgép + audit-adapter (D-Q2). 4. **D5** séma + jelentés + triggerek.
5. **D6** korpusz és tesztek **folyamatosan**, minden WP-vel együtt (nem a végén). Minden WP külön PR „Ready for review” állapotban, „Gazda:” issue-ban listázva; a beolvasztás a gazdáé.
A D5 végleges sémáját jelzem a P szálnak (P1 belépési feltétel).
