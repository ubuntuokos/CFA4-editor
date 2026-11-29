# CFA4-DEV-NVIDIA-SKILLEVALUATOR-001 – P réteg (termékintegráció) részletterve FINAL 1.0

**Állapot:** **VÉGLEGES, JÓVÁHAGYVA (István, 2026-11-28): a 8. pont (VISION §5 szöveg), a 9. pont minden ajánlása (P-Q1…Q6) és maga a részterv.** A P1 kódolása a D5-re vár; a DG-10 a FINAL 1.1 szerint kapunként. A további módosítás újabb jóváhagyást kér (`coordination.md` §2.10). A repóba vitel (`docs/plans/`) külön tulajdonosi döntés. Markdown-fájl, nem PR (a felhasználó szabálya). Ez a FINAL 1.1
terv F4 lépése (P-előkészítés: parancsok, séma, GUI-vázlat), előrehozva, mert a P a vállalt cél (E2/E4). **Kódot ez a dokumentum
nem indít:** a P1 belépési feltétele a D5 (a terv 6. pontja), a D réteget másik szál viszi. Ami ebben a dokumentumban a FINAL 1.1
tervhez képest új vagy eltérő, az a 9. pontban van összegyűjtve; ezek **tervmódosítási kérések voltak, most jóváhagyottak** (`docs/coordination.md`
§2.10).
**Alap:** FINAL 1.1 terv és összevetés (CFA4-DEV-NVIDIA-SKILLEVALUATOR-001-FINAL-1.1-terv, -osszevetes; a `docs/plans/` mappába vitelük külön, tulajdonosi döntés).
**Olvasott repóforrások (`main`):** `VISION.md`, `AGENTS.md`, `docs/coordination.md`, `docs/development/skillspector.md`,
`docs/plans/CFA4-DATA-PG-001-1.0.md`, `docs/plans/CFA4-QT6-FINISH-001.md`, `docs/architecture.md` (rétegek),
`crates/engine/src/commands.rs`, `crates/sandbox/src/profile.rs`, `python/cfa4_audit/commands.py`, `python/cfa4_qt/` (panelek).

---

## 1. Munkamegosztás a D réteggel

A D réteg (D0–D6) másik szálon fut, azt ez a szál nem ismétli. A P a D eredményére épül, ezért itt három kategória van:

| Kategória | Tartalom | Mikor |
|---|---|---|
| **Most (D-től független)** | Ez a részterv; a D→P interfész-szerződés javaslata (2. pont); a `VISION.md` §5 bővítésének szövege (8. pont, jóváhagyásra); az i18n- és automatizálásiazonosító-leltár (6. pont); a PG-séma tervezete (5. pont, csak papíron) | jóváhagyás után azonnal |
| **D-re vár** | P1 (engine-parancsok): a D5 jelentés-séma és fájl-registry elrendezése véglegessége kell hozzá | D5 kész |
| **Másra vár** | P2: PG-3; P3: QT6-FINISH-001 állása; P6: PG-4 és MI P10; P7–P9: SECURITY-001 B3/B7, COST-GATE-001 S2 | lásd FINAL 1.1 §10 |

Amit a D-szálnak jelezni kell: a 2. pont szerződés-javaslata. Amit Istvánnak: a 9. pont kérdései.

## 2. D→P interfész-szerződés (javaslat a D-szálnak)

A P ezt a felületet várja a D-től. Ahol a D-szál mást dönt, a P igazodik, de a változást jelezni kell, mert a P1 ráépül.

**2.1 Hívás.** A D réteg egy parancssori belépőt ad (`python -m cfa4_devtools.skillqa <ige> … --json`), igék: `import`, `validate`,
`scan`, `gate`, `activate`, `quarantine`, `report`, `list` (a terv 5. pont 2. alpontja szerinti nevek, 1:1 a `skill.*` parancsokkal).
Nincs shell-interpoláció, az argumentumok tömbben mennek; a hívó a környezetet szűri; a szkenner hálózat nélkül fut, kivéve a
kifejezetten engedélyezett OSV-ellenőrzést (FINAL 1.1 §4).

**2.2 Válasz-boríték.** A repó meglévő mintájához igazítva (`cfa4_audit.commands.run_command`: soha nem dob, minden hiba
`{"ok": false, "code": …, "detail": …}`, a kód angol és stabil):

```json
{ "schema": "cfa4.skillqa.result/1", "ok": true, "code": null, "detail": null, "data": { } }
```

Szabály: egy parancs egy JSON-objektumot ír a stdout-ra, mást nem; a napló a stderr-re megy. Kilépési kód: 0 = a boríték érvényes
(`ok` lehet false is), nem 0 = a belépő maga omlott össze (a hívó ezt `SKILLQA_CRASHED`-nek veszi).

**2.3 Jelentés (D5).** Verziózott séma `cfa4.skillqa.report/1`, mezői legalább a D5 elfogadási kritériuma szerint: finding
azonosító, kategória, severity, fájl és sor, indoklás, javítási javaslat, szkenner-verzió; ezen felül: `input_sha256`, `origin`,
`policy_version`, `coverage` (`complete|partial|none`), `incomplete` (bool), `gate` (`PASS|WARN|REVIEW|BLOCK`), `state`
(a 7. pont állapotgépe), `mandatory_checks[]` (név, `done|missing`), `created_at` (UTC). A séma JSON Schema fájlként a repóba
kerül; a P1 ezt tölti be és **minden bejövő JSON-t ellene validál** (a skill-tartalom hostile adat).

**2.4 Fájl-registry.** A javaslat a D-szálnak (a terv a hash-címzettségen túl nem rögzíti): 
`${XDG_DATA_HOME:-~/.local/share}/cfa4/skills/<input_sha256>/{manifest.json, source/, reports/<report_id>.json, state.json}`.
`source/` az érintetlen, **nem végrehajtható** másolat (jogosultsági bitek nélkül); az állapotváltozások csak hozzáfűzve kerülnek a
`state.json`-ba. A P a registryt Rust oldalról **csak olvassa** (lista, jelentés), az írás mindig a D belépőn át megy.

**2.5 Hibakódok (angol, stabil), amelyeket a P a GUI-ban lefordít:** `SKILL_NOT_FOUND`, `SKILL_INVALID_ARCHIVE`,
`SKILL_LIMIT_EXCEEDED`, `SKILL_PATH_ESCAPE`, `SCAN_INCOMPLETE`, `SCANNER_MISSING`, `GATE_BLOCKED`, `ACTIVATION_NOT_ALLOWED`,
`OVERRIDE_NOT_PERMITTED`, `AUDIT_UNAVAILABLE`, `SKILLQA_CRASHED`, `SKILLQA_TIMEOUT`, `SKILLQA_OUTPUT_INVALID`.
(`AUDIT_UNAVAILABLE`: az AUDIT-001 I4 szerint auditköteles művelet nem hajtható végre, ha a napló nem írható.)

## 3. Architektúra és rétegezés

A „minden egy parancs” szabály (`crates/engine`, `CommandSpec`: id, label, menu, shortcut, params, enabled, run, journal)
és a rétegszabály (`cargo xtask layers`; az engine L4, az `audit` és a `sandbox` L1, a `store` L5) szerint:

```
Qt6 panel (python/cfa4_qt/panels/skills.py)
   │  engine.commands  (JSON, cfa4-cli serve)
engine: skill.* CommandSpec-ek (L4)  ──►  cfa4-skills (új, L2, tiszta Rust, nincs I/O-függőség a médiaúton)
   │                                        · jelentés- és registry-modell (serde), séma-validáció
   │                                        · állapotgép, policy-kiértékelés NEM (az a D-ben van, nem duplikáljuk)
   ▼                                        · Runner: felügyelt alfolyamat a D belépőhöz
cfa4_devtools.skillqa (Python, külön folyamat)  ──► SkillSpector venv (hash-zárolt, külön folyamat)
```

Döntési pont (P-Q1, ajánlással a 9. pontban): a Rust `cfa4-skills` **vékony homlokzat**. A policy és a gate logikája egyetlen helyen,
a D-ben él, hogy ne legyen két, eltérő kimenetű kiértékelő. A Rust oldal ezt végzi: (a) `skill.list` és `skill.report` közvetlen
olvasás a registryből (így a lista Python nélkül is megjelenik), (b) a többi parancs a Runneren át hívja a D belépőt,
(c) a kimenetet méretkorláttal olvassa és séma szerint validálja, (d) az eredményt a motor parancsként adja ki.

**Runner szabályai (never crash, AGENTS §0 és ADR 0006 worker-minta):** külön folyamatcsoport; idő- és kimenetméret-korlát
(túllépés: kill a csoportra, `SKILLQA_TIMEOUT`); nincs `unwrap`/`expect`; a stdout méretkorlátos; nem UTF-8 kimenet hibakód, nem pánik;
a hívás a motor szálán kívül, háttérszálon fut, a UI sosem vár rá; a folyamat összeomlása hiba, nem a CFA4 összeomlása.
Regressziós teszt minden hibajavításhoz; fuzz a boríték-parserre.

**Nem lassulhat a médiaút (FINAL 1.1 DG-02):** a vizsgálat alacsony prioritású (`nice`, cgroup-korlát a H2 döntés szerint), és
referenciagépen mért kapuval igazolt: lejátszás és renderkockaidő változatlan a vizsgálat alatt (`reference-machine.md` mérési
szabályai). A fizikai mérés kihagyása esetén a `deferred-physical-tests.md` sora kötelező (`coordination.md` §2.14).

## 4. Parancsok (P1)

A terv öt parancsot nevez meg a 8 listában, de a registry-állapotgép két átmenetéhez nincs parancs (9. pont, P-Q3). A táblázat
a javasolt végleges készletet adja. A menüút **adat** (DG-09), nincs rögzített „AI Tools” menü. `journal`: a mutáló parancsok igen,
a lekérdezések nem. Minden mutáló parancs `cfa4_audit` eseményt ír; ha az írás nem lehetséges, a parancs nem fut (`AUDIT_UNAVAILABLE`).

| Id | Paraméterek | `enabled()` hamis, ha | Hatás | Audit |
|---|---|---|---|---|
| `skill.import` | `path` (könyvtár/fájl), `origin?` | nincs `path`; (Git URL: csak a `cfa4-fetch` útján, külön engedéllyel) | állapot: `imported`; végrehajtás nincs | import |
| `skill.validate` | `id`, `mode`: `quick\|full\|security\|compat\|revalidate` | a skill nem `imported` vagy későbbi | Tier 1 validáció | – (eredmény a jelentésben) |
| `skill.scan` | `id` | nincs szkenner (`SCANNER_MISSING`) | SkillSpector + a kézi áttekintés rögzítése | scan |
| `skill.gate` | `id` | hiányzik a scan | PASS/WARN/REVIEW/BLOCK | gate |
| `skill.activate` | `id`, `confirm: true`, `override_reason?` | gate BLOCK és a policy nem engedi; nincs megerősítés | `active` (7. pont szerint) | activate / override |
| `skill.deactivate` *(új, P-Q3)* | `id` | nem `active` | `disabled` | deactivate |
| `skill.quarantine` | `id`, `reason` | már karanténban | `quarantined` | quarantine |
| `skill.release` *(új, P-Q3)* | `id`, `confirm: true` | nincs karanténban | vissza `validated`-ra, **újravizsgálási kötelezettséggel** | release |
| `skill.report` | `id`, `format: json\|md` | – | jelentés olvasása | – |
| `skill.list` | szűrők: `state`, `gate`, `text` | – | lista | – |

P5-től: `skill.dedup.scan`, `skill.relation.list`; P8-tól: `skill.eval.run`. A CLI és az MCP a motor parancsain át éri el mindet
(`cfa4-cli mcp` változatlanul, a séma a `params` leírásból jön). Az `activate` és a `quarantine` MCP-n át is csak `confirm: true`-val
fut; az ügynök nem aktiválhat észrevétlenül (FINAL 1.1 §5.7).

## 5. Adatmodell a PG-regisztrybe (P2, csak tervezet)

Alap: a fájl-registry (D5) az **igazság**, a PG a belőle újraépíthető index, ugyanúgy, ahogy a DATA-PG I5 a `mi.transcript`-nél.
Így a DB nélküli út (R3) automatikusan teljesül, és nincs kettős igazságforrás. Ez a DATA-PG-001 §4.2 sématérképét bővíti
(új sor: `skills`), ezért a módosítás a DATA-PG projektet érinti: a tulajdonos és a gazda együtt dönt (`coordination.md` §2.8).

| Tábla | Kulcsmezők (javaslat) |
|---|---|
| `skills.skill` | `id uuid PK`, `input_sha256 bytea UNIQUE`, `name text`, `origin text`, `license text`, `state text`, `updated_at timestamptz` |
| `skills.report` | `id uuid PK`, `skill_id`, `schema text`, `policy_version text`, `scanner_version text`, `coverage text`, `incomplete bool`, `gate text`, `created_at timestamptz`, `doc jsonb` |
| `skills.finding` | `id uuid PK`, `report_id`, `category text`, `severity text`, `file text`, `line int`, `rationale text`, `fix text` |
| `skills.transition` | `(skill_id, seq) PK`, `from_state`, `to_state`, `at timestamptz`, `actor_kind` (os_user/agent/system), `reason`, `audit_event_id uuid` |
| `skills.relation` (P5) | `(a, b, kind)`, `kind` ∈ DUPLICATE, SIMILAR, OVERLAPPING, DEPENDENCY, CONFLICT, COMPLEMENTARY, REPLACEMENT_CANDIDATE; `score real`, `method text` |
| `skills.embedding` (P6) | a `mi.embedding_model`-re hivatkozva; modellenként külön, a vektorok nem keverednek (DATA-PG I6) |
| `skills.eval_run` (P8) | a futás minden paramétere a FINAL 1.1 P8/P9 kritériuma szerint |

Szerepek a DATA-PG §4.1 szerint (`cfa4_owner_skills`, `cfa4_app_skills`, a `cfa4_audit`-ban csak INSERT/SELECT). Az idők `timestamptz`,
a hash `bytea` + algoritmus. A névterek: **nem** a `ai`/`registry` séma, és a `cfa4-ai-registry`-től független (Á4).
Az állapotváltozás-napló a `cfa4_audit` eseményre hivatkozik, nem másolja a tartalmát.

## 6. Qt6 felület (P3)

**Hely:** `python/cfa4_qt/panels/skills.py` (új), a meglévő panelmintára (pl. `tasks.py`, `qc.py`). A menübejegyzés a `skill.*`
parancsok `menu` adatából épül (`python/cfa4_qt/commands.py`); a paneleket a QT6-FINISH-001 menetrendje szerint (P3 belépés).
Új widget a `crates/ui-egui`-ba nem kerül.

**Nézetek (vázlat):**
1. **Lista:** név, eredet, állapot, gate, utolsó vizsgálat ideje; szűrés állapotra és gate-re; import gomb; aktiválás nem a listából.
2. **Részletek:** metaadat, hash, eredet, licenc; fül: *Biztonság* (finding-táblázat, severity szerint, fájl:sor),
   *Kompatibilitás* (deklarált harness, statikus), *Jelentés* (a teljes JSON/MD), *Előzmény* (állapotváltások, audit-hivatkozás).
3. **Aktiválás-megerősítő:** gate-állapot, finding-összegzés, felülbírálásnál kötelező indoklás; BLOCK-nál a gomb tiltott, kivéve ha a policy
   kifejezetten engedi; külön, nem alapértelmezett gomb.
4. **Review-sor** (REVIEW állapotú skillek) és **karantén** nézet, innen a `skill.release`.
5. **Hosszú műveletek:** a vizsgálat háttérfeladat; a Task Manager panel mutatja (a motor `tasks.*` parancsai, amint léteznek;
   addig a panel saját, megszakítható állapotsávja). A UI nem blokkol.

**Biztonság a megjelenítésben (új, kötelező):** a finding szövege, a skill leírása és neve **ellenséges, támadó által írt adat**.
Minden címke és cella `Qt.PlainText` formátumban jelenik meg (nincs automatikus rich-text/HTML és nincs kattintható hivatkozás);
a hosszú szöveget a nézet levágja; a fájlnév vezérlő- és irányító karakterektől (bidi) megtisztítva. A skill szkriptje a GUI-ból soha nem indul.

**Automatizálás:** minden interaktív widgetnek azonosító: `skills.list`, `skills.list.row.<id-rövid>`, `skills.import`,
`skills.detail.tab.<security|compat|report|history>`, `skills.detail.findings`, `skills.activate`, `skills.activate.confirm`,
`skills.activate.override_reason`, `skills.quarantine`, `skills.release`. Az állapot serde, a vezérlőcsatornán olvasható/állítható.

**i18n:** csak `i18n/<kód>.tsv` (környezet, forrás, fordítás), a közös fájlokra a §2.5 szabály (csak a saját sorok). Kulcs-előtag a
`skills.` kontextus; a hibakódok (2.5) külön `skills.error` kontextusban. A belső hibakód angol marad.
**Képernyőkép-ellenőrzés:** `cfa4-qt --smoke --screenshot`, a nézetek mindegyikére, a Qt6 GUI-teszthez (`test_qt_gui.py`) igazítva.

## 7. A többi P-munkacsomag részletei

- **P4 Harness-profil:** csak a ténylegesen létező útvonalak: Claude Code (`.claude/skills/`, felhasználói és projekt szint) és az MCP
  (`cfa4-cli mcp`). Minden más `NOT_TESTED`, ThinkRail/Pi `UNSUPPORTED`. A deklarált kompatibilitás statikus (D2); a futtatásos ellenőrzés a P8.
  **Az aktiválás tényleges jelentése a terv szerint nem rögzített** (P-Q2).
- **P5 Deduplikáció:** exact (SHA-256 a normalizált fájlkészleten), lexikális (szó-n-gram shingle + MinHash/Jaccard, modell nélkül,
  küszöbök konfigurálhatók és a jelentésben szerepelnek). A kapcsolat javaslat, nem döntés: törlés vagy összevonás csak jóváhagyással, auditsorral.
- **P6 Szemantikus dedup:** a Media Intelligence beágyazó rétegén; modellverzió-követés; PG-4 és az MI P10 döntés előtt nem indul.
- **P7 Sandbox:** új `ProcessKind` a `crates/sandbox/src/profile.rs`-ben (`skill-eval-host`: hálózat nélkül, írás csak a futás saját könyvtárába,
  fail-closed). **Kockázatos PR** (`crates/sandbox` profil): CodeRabbit kell (`coordination.md` §2.9). H2: erőforráskorlát-mechanizmus D0 mérése után.
- **P8/P9:** a FINAL 1.1 szerint, COST-GATE-001 S2 előtt fizetős hívás nincs; most nem részletezzük.

## 8. `VISION.md` §5 bővítése (külön PR, csak István jóváhagyásával)

A `VISION.md` a legfelső szintű cél, ezért a módosítás **nem ennek a tervnek a részeként** történik. Javasolt szöveg a §5 „Tervezett irányok” listájához
(piszkozat, nem commitolva):

> - **ügynök-skillek kezelése:** külső vagy saját MI-ügynök-skillek importálása, statikus és biztonsági vizsgálata helyben, minőségkapu
>   (PASS/WARN/REVIEW/BLOCK), karantén és naplózott aktiválás; az import nem aktiválás, a vizsgált skill tartalma adat, nem utasítás;
>   a skill kódját a CFA4 nem futtatja; semmi nem töltődik fel a felhasználó gépéről.

Kapcsolódó ellenőrzés: ütközés a §2.3 (az MI helyi), a §5 alsó határa (a Tier 1 nem MI, CPU-n fut: E8) és a §8 felhős döntés (felfüggesztve) szabályával nincs.
Amikor István jóváhagyta a szöveget, külön ágon, külön PR-ban kerül be; a P3 ezt nem várja meg, de a P3 lezárása igen.

## 9. Tervmódosítási kérések és nyitott kérdések (István döntése kell)

| # | Kérdés | Ajánlás |
|---|---|---|
| **P-Q1 ✔** | A `skill.*` parancsok a Rust motorban (L4) vékony homlokzatok a Python belépő fölött, vagy a Python oldalon is önálló parancsregiszter (mint a `cfa4_audit.commands`) a motor mellett? | **Rust homlokzat**: a „minden egy parancs” szabály a `crates/engine` regiszterére mutat, a Qt GUI és az MCP onnan olvas; a policy a D-ben marad. |
| **P-Q2 ✔** | Mit jelent az **aktiválás** a gyakorlatban? A terv (7. pont, P4) csak az állapotot nevezi meg. Lehetőségek: (a) csak registry-állapot; (b) mellé külön, megerősítést kérő „telepítés a harness-ba” lépés (a hash-ellenőrzött, inert másolat bemásolása a `.claude/skills/`-be); (c) automatikus. | **(a) az M1-ben, a (b) külön, nem automatikus lépésként a P4-ben**; (c) tiltott. Az (b) a felhasználó könyvtárába ír, ezért külön megerősítés és auditsor kell. |
| **P-Q3 ✔** | A 7. pont állapotgépéhez két parancs hiányzik: `disabled`-ből/`active`-ból kilépés (`skill.deactivate`) és a karanténból kijutás (`skill.release`). Felvehetők-e a 8 parancs mellé (10 lesz)? | Igen; a `release` mindig újravizsgálatra kötelez, és csak megerősítéssel fut. *Ez tervmódosítás: jóváhagyásig a P1 parancskészlete nem zárható.* |
| **P-Q4 ✔** | A fájl-registry az igazság, a PG csak index (5. pont)? | Igen, ez teljesíti a DB nélküli utat, és nincs kettős igazság. A DATA-PG sématérkép módosításához a gazda is kell. |
| **P-Q5 ✔** | A GUI-megjelenítés kötelező védelme (6. pont, PlainText, vezérlőkarakter-szűrés) kerüljön-e a P3 elfogadási kritériumai közé? | Igen. |
| **P-Q6 ✔** | A P szál D-függőségei: a 2. pont szerződését a D-szálnak jelezzem-e, és a D5 végleges sémájához igazodjam-e? | Igen. Jelenleg a projektben nincs külön, D rétegen dolgozó szál látható; a D-szál azonosítása a koordinátor dolga. |

## 10. Elfogadási kritériumok a P-előkészítéshez (ez a dokumentum)

- A parancskészlet (4. pont), az adatmodell (5. pont), a GUI-vázlat és a megjelenítési védelem (6. pont) Istvántól jóváhagyott, vagy a P-Q1…Q6 válaszai beépítve.
- A 2. pont szerződését a D-szál megkapta, és a D5 sémájával egyeztetve van.
- A `VISION.md` §5 szövege külön PR-ban, István jóváhagyásával kerül be (nem ennek a tervnek a része).
- A FINAL 1.1 terv `docs/plans/` mappába vitelekor (`coordination.md` §2.11, István döntése) ez a részterv mellé vagy a tervbe beolvasztva kerül.
