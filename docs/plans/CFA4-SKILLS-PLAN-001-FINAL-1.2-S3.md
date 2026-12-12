# CFA4-SKILLS-PLAN-001 – FINAL 1.2: S3 termékintegráció (részletes terv)

**Állapot:** **FINAL 1.2 (S3), JÓVÁHAGYVA** (István, 2026-12-12, 04:16 Europe/Budapest: „a tervet jóváhagyom, véglegesítsd, a véglegesítés után indulhat a fejlesztés”; D10–D18 és E7–E9 a javaslatok szerint). A tartalom a jóváhagyott 0.1 tervezettel azonos, csak az állapotsor és a 7. fejezet döntéssora változott. A fejlesztés a 4. fejezet belépő kapui (S3-0) szerint indul; a beolvasztás a gazda dolga.
**Munkamenet:** https://claude.ai/code/session_01NntqCGCZ4rpxG4GALzHcoB
**Dátum:** 2026-12-12 · **Kérte:** István („haladj tovább a projekt tervei szerint”) · **Készítette:** Claude
**Alap:** a FINAL 1.0 (S3, 5. fejezet) és a FINAL 1.1 (jóváhagyva 2026-12-06, 4. fejezet: SK-X1…X5) változatlan; ez a dokumentum az S3-at bontja fázisokra a 4. fejezet határain belül.
**Nem része:** a SkillEvaluator D2–D6 és D3.0 (a SkillEvaluator-projekt), a publikálási ellenőrző (a platformlistára vár), az `cfa4-media-ops` (külön projekt).
**Beillesztés jóváhagyás után (R1.14a, R1.14b):** a projekt tervfájljának új fejezete (S3), a „Változásnapló” új sorával; nem külön tervfájl. Javasolt sor: `2026-12-xx | 1.2 | S3 részletes terv: fázisok S3-0…S3-7, kockázatok, D10–D18 döntések`.

---

## 0. Röviden

1. Az S3 célja: egy felhasználó vagy ügynök a CFA4-ben (Qt-panel, CLI, MCP) **ugyanazon a parancsúton** importálhat, vizsgálhat, kapuztathat és aktiválhat skillt, auditnyommal, úgy, hogy a skill **soha nem worker, nem beszél SDK-protokollt, és a CFA4 nem futtatja a kódját**.
2. A repó mai állapota szerint **az S3 még nem indulhat**: az editorban a SkillEvaluator D0 és D1 van meg (intake, fájl-registry, 2.13.7 lock). Nincs D2–D5, nincs jelentés-séma, nincs `crates/skills`, nincs `skill.*` parancs, és a SkillEvaluator FINAL 1.2 terve + P-részterve **nincs az editor `docs/plans` mappájában** (csak az AI_modules régi másolatában). Ezért az S3 első lépése belépési kapu (S3-0), nem kód.
3. Az S3 hét fázisra bomlik (S3-0…S3-7). A P6–P9 (szemantikus dedup, sandbox-profil a Tier 3-hoz, Tier 3, Skill Lift) **nem része az első körnek**; külön jóváhagyás kell (D15).
4. Három új, a terv által felvetett tervezési döntés kér tulajdonosi jóváhagyást: aktiválás, felülbírálás, kioldás és harness-telepítés **`human_only`** (D11, ADR 0017); **egyetlen író** a registryre, a Python `skillqa` (D12); a PG csak **újraépíthető index** (D14).
5. Egy **ütközést** jelzek (E7): az `cfa4-media-ops` terv (`CFA4-FFMPEG-SKILL-PLAN-001`) szerint az ffmpeg-skill szkriptjei az alkalmazásban futnak; ez ellentmond az SK-X4-nek és a VISION §5-nek („a skill kódját a CFA4 nem futtatja”). Nem az én projektem; jelzem a gazdának, és kérek döntést (D17).
6. Jóváhagyásig nem fejlesztek. Döntéseket a 7. fejezet gyűjti (D10–D18, E7–E9).

---

## 1. Források és mai állapot (a repóból ellenőrizve, 2026-12-12)

Tárolók és commitok (SK-X5 szerint „tároló + commit” formában): `CFA4-editor` `a8b6a2a707b0` (2026-12-12), `CFA4-sdk` `548b84c211ff` (2026-11-11), `CFA4-AI_modules` `bc334a3ce197` (2026-12-11).

| Terület | Mai állapot | Forrás |
|---|---|---|
| Skill-nyilvántartás, munkaskillek | él: `docs/development/skills.md`, `.claude/skills/*` (6), `.agents/skills/cfa4-elephant`; „Tároló” oszlop megvan | editor |
| D1 intake és fájl-registry | kész: `python/cfa4_devtools/skillqa/{intake,registry,cli,errors}.py`, tesztek; `<sha256>/manifest.json`, `state.jsonl`, `source/`; gyökér `$CFA4_SKILLS_HOME` | editor |
| D0 és 2.13.7 lock | `docs/development/skillevaluator/{D0-report.md,skillspector-2.13.7.lock}`; a telepítő még a régi verzión | editor |
| D2–D5 (validáció, SkillSpector-adapter, gate, jelentés-séma) | **nincs**; a `schemas/cfa4.skillqa.report.v1.schema.json` nincs meg | editor (nincs `docs/development/skillevaluator/schemas`) |
| `crates/skills`, `skill.*` parancs, MCP | **nincs** (`git ls-files | grep skill` a `crates/` alatt üres) | editor |
| SkillEvaluator FINAL 1.2 és P-részterv | az editorban **nincs**; a FINAL 1.2 az AI_modules `docs/plans/` régi másolatában van; a P-részterv (#2065) nem található | AI_modules `bc334a3ce197` |
| Sandbox-profilok | `ProcessKind` 10 fajtája, skill-scanner nincs köztük | editor `crates/sandbox/src/profile.rs` |
| `human_only` | ADR 0017 JÓVÁHAGYVA (2026-12-04); a lista a parancsregiszterben él, bővítéséhez ADR-módosítás vagy tulajdonosi jóváhagyás kell (8. pont) | editor |
| PostgreSQL | `cfa4-store` modulok: `ai`, `cache`, `mi`…; `skills` séma nincs; a PG-3 állapotát nem erősítettem meg (lásd 8. fejezet) | editor |
| Qt6 GUI | `python/cfa4_qt/`; `qt-parity.md`: kb. 100 ✅ és 6 🟡 sor; a QT6-FINISH-001 fázisai (Q1b–Q5) nyitottak | editor |
| `cfa4-fetch` (`crates/fetch-client`), `cfa4_audit` (Python), `crates/audit` | megvan | editor |
| SDK | `cfa4-ai-protocol` (Rust), `python/src`, `schemas/{host,manifest,protocol}`, MIT OR Apache-2.0; skill-fogalom nincs | sdk |
| AI-réteg ADR 0008 | „Elemzés → Javaslat → Előnézet → Alkalmazás”, Alkalmazás előtt projektverzió-ellenőrzés, egy visszavonható lépés | AI_modules `docs/adr/ADR-0008-ai-processing-layer.md` |

---

## 2. A 4. fejezet szabályai: mit jelentenek az S3-ban, és ki kényszeríti ki

| Szabály | Az S3-ban | Kikényszerítés (javasolt, a megfelelő fázisban) |
|---|---|---|
| **SK-X1** skill nem worker, nem beszél protokollt | a `crates/skills` nem függ az `cfa4-ai-*` crate-ekre; a skill-parancsok nem indítanak workert; a skill által kért AI-munka csak a szokásos engine-parancson át megy | `cargo xtask layers` új tiltás: `cfa4-skills` ∌ `cfa4-ai-protocol`/`cfa4-ai-*`; Python-teszt: `cfa4_devtools.skillqa` nem importálja a `cfa4_ai`-t |
| **SK-X2** SDK-ba nincs skill, séma, GPL | az S3 az SDK-t **egy sorral sem módosítja**; a skill-jelentés sémája az editorban él | az SDK-tárolóban nem nyitok PR-t; a másik két tároló README-mondata (E6) külön, kis PR, jóváhagyás után |
| **SK-X3** ADR 0008 lépcső nem kerülhető meg | a skill javaslatot tehet; alkalmazni csak a normál parancsúton lehet (undo-lépés, projektverzió-ellenőrzés), és a `human_only` parancsot az ügynök nem hívhatja | nincs olyan `skill.*` parancs, amely projektet módosít; a skill által javasolt műveletek a meglévő parancsokon át futnak |
| **SK-X4** az ffmpeg-skill ügynöki tudás | az S3-7 import az ügynöki skill útja; **nem** kerül médiaútba, `cfa4-route`-ba, SDK-képességbe | a registry-sor „kind: agent-skill”; a `cfa4-route` nem olvassa a skill-registryt (teszt) |
| **SK-X5** nincs tárolók közti útvonal-hivatkozás | az S3 szövege csak „tároló + commit” formában hivatkozik | kézi ellenőrzés a PR-ban; a hivatkozó mondat nem útvonal |

Nem hozok be új SK-szabályt. A 3. fejezet D11 és D12 döntései az R5.12 és az ADR 0017 alkalmazásai, nem új SK-X pontok.

---

## 3. Architektúra

```
Qt-panel ─┐
CLI ──────┼─► engine parancsregiszter (skill.*) ─► cfa4-skills (Rust, olvasó + parancsréteg)
MCP ──────┘                                          │ egyetlen író: alfolyamat, JSON-boríték
                                                     ▼
                         python -m cfa4_devtools.skillqa  (D1–D5; policy egy függvényben)
                                                     │
                       $CFA4_SKILLS_HOME/<sha256>/{manifest.json,state.jsonl,reports/,source/}
                                                     │ (olvasás)         (audit: cfa4_audit, fail-closed)
                                  PG `skills` index (S3-4, újraépíthető)
```

1. **Rust oldal (`crates/skills`, `cfa4-skills`)**: a registry **olvasója**, a boríték-értelmező (`cfa4.skillqa.result/1`), a séma-validátor (jelentés), és a `skill.*` parancsok. Új L5-ös crate, mint a `cfa4-media-ops`; az `xtask` LAYERS-be egy új sor (R1.10: csak saját sor).
2. **Egyetlen író (D12)**: minden állapotváltoztatás (import, gate, aktiválás…) a Python `skillqa` alfolyamatán megy, mert a gate-kiértékelés egy függvény (SkillEvaluator FINAL 1.2, 6a.4), és a `state.jsonl` csak nő. A Rust nem ír a registrybe, csak olvas. Így nincs két policy-megvalósítás.
3. **A scanner nem worker és nem skill.** A SkillSpector (és a `skillqa`) a CFA4 saját, felügyelt segédfolyamata (SkillEvaluator DG-02); **nem** az SDK worker-protokollján beszél, hanem a meglévő egyszeri JSON-borítékon (`ok`, `code`, `detail`, `data`). Az ADR 0006 „worker-minta” a felügyeletre vonatkozik (külön folyamat, nem a motorban), nem az SDK-protokollra.
4. **Nincs skill-végrehajtás.** Sem a Rust, sem a Python oldal nem futtat skillből származó szkriptet. A skill tartalma adat; a jelentésben szereplő skill-eredetű szöveg **ellenséges adat**: az MCP-válaszban `untrusted: true` jelöléssel és méret-/vezérlőkarakter-szűrve megy ki; a Qt-panel `PlainText` formátumban rajzolja (nincs rich text, nincs link, nincs automatikus HTML-felismerés).
5. **Parancsok és jogosultság (D11):**

| Parancs | Hatás | `human_only`? | Audit |
|---|---|---|---|
| `skill.list`, `skill.report`, `skill.validate`, `skill.scan`, `skill.gate` | csak olvas vagy jelentést ír | nem | best effort |
| `skill.import` | tartalomcímzett másolat, **nem aktivál** | nem (ügynök is hívhatja; a Git URL csak `cfa4-fetch`-en, külön engedéllyel) | best effort |
| `skill.quarantine`, `skill.deactivate` | csökkenti a kitettséget, visszafordítható | nem (ADR 0017 8. pont: visszafordítható, nem jelent jogosultságot) | **fail-closed** |
| `skill.activate`, `skill.override` (felülbírálás `--override-reason`-nel), `skill.release` (kioldás karanténból), `skill.harness.install` | az ügynök kitettségét **növeli** | **igen** | **fail-closed**, challenge a `input_sha256`-hoz, `report_id`-hez és `policy_version`-höz kötve |

   Indoklás: ha az ügynök MCP-n át aktiválhatná a saját skilljét, a kapu értelmét vesztené (az ADR 0017 ugyanezt a problémát oldja a Plan Review-nál). A `human_only` listát az ADR 0017 szerint ADR-módosítás vagy tulajdonosi jóváhagyás bővíti; ez a D11 ilyen kérés.
6. **Nincs automatikus aktiválás**, nincs automatikus feltöltés, nincs letöltés kérés nélkül (FINAL 1.2 5. pont 5–7.).
7. **Két külön hely**: a fejlesztői skillek (a repóban, `skills.md`) és az importált skillek (`$CFA4_SKILLS_HOME`). A Qt-panel az utóbbit kezeli; a repóbeli skillek csak olvasva, jelölve látszanak.

---

## 4. Fázisok

Minden fázis külön, friss `main`-ből induló PR-sorozat (R1.5), egy PR egy téma (R1.6), „Ready for review”, a beolvasztás a gazdáé, „Gazda: …” issue a listával (R1.12). Gépi kapuk (R6.1): `cargo xtask ci`, `cargo test --workspace --exclude cfa4-ui --release`, Python: `ruff`, `mypy`, `pytest`. Minden összeomlás-javításhoz regressziós teszt (R2.6); a parser és a borítékolvasó bemenete ellenséges (R2.4).

### S3-0 – Belépő kapu (nincs kód)

Cél: a feltételek igazolása, mielőtt bármi indul.
1. **Átvétel az editorba** (a SkillEvaluator-projekt dolga, itt csak feltétel): a FINAL 1.2 terv és a P-részterv `docs/plans/`-ben; a D5 jelentés-séma a repóban.
2. **D2–D5 kész** (a jelentés-séma beolvasztva). A FINAL 1.0 D3 döntése szerint a P1 csak a D5 után olvadhat be.
3. **ADR 0017 kiegészítés** (D11): a `skill.*` human_only tagjai felvéve, külön jóváhagyott ADR-módosítással.
4. **Mérési alap**: a referenciagépen a mai Qt-indulás és az engine-memória mérése (az S3-2 után összevetésre; `docs/development/reference-machine.md`).
**Átvétel:** a négy pont dokumentált és jóváhagyott; ellenkező esetben az S3-1 nem indul.

### S3-1 – P1: `cfa4-skills` és a `skill.*` parancsok (CLI, MCP)

1. **S3-1a (olvasó)**: `crates/skills`: registry-olvasó, boríték- és jelentés-validátor (a D5 séma ellen), `skill.list`, `skill.report`. Menüút a parancsadatban (DG-09; nincs rögzített „AI Tools” menü). Automatizálási azonosítók.
2. **S3-1b (írásra képes, nem kitettség-növelő)**: `skill.import`, `skill.validate`, `skill.scan`, `skill.gate`, `skill.quarantine`, `skill.deactivate` az alfolyamaton át; a hibakódok angolak és stabilak (`SKILLQA_CRASHED`, ha a belépő nem ad érvényes borítékot).
3. **S3-1c (kitettség-növelő, kockázatos PR)**: `skill.activate`, `skill.override`, `skill.release`: `human_only`, challenge, audit fail-closed (`AUDIT_UNAVAILABLE`, ha a napló nem írható). Kockázatos (human_only-lista, biztonsági kapu): CodeRabbit kell (§2.9).
**Elfogadás:** DB nélkül az olvasó parancsok működnek; a `human_only` parancsot az MCP, a headless MCP, a CLI és a vezérlőcsatorna elutasítja (`HUMAN_ONLY_REFUSED`), tesztelve; `cfa4-skills` nem függ az AI-crate-ekre (xtask layers); a skill soha nem fut le (teszt: a forrásfa nem kap végrehajtási bitet, nincs `exec`).

### S3-2 – Scanner-folyamat termékként (kockázatos PR)

A SkillEvaluator DG-02 termékfeltételei: hash-zárolt függőségek (`--require-hashes`), a Python-futtatókörnyezet és a függőségek eredete és licence a `licensing.md` §5-be, felügyelt külön folyamat, mérés a referenciagépen (a lejátszás/render nem lassul), csomagolás (`.deb`, AppImage, Flatpak, tarball).
1. Új `ProcessKind` a `cfa4-sandbox`-ban a scannerhez: hálózat nélkül, olvasás a registry-gyökérre és a scanner saját könyvtárára, írás csak a `reports/`-ra. A SECURITY-001 B7 átfedése miatt a PR leírása jelzi az átfedést, és a tulajdonos és a gazda dönt (R1.4).
2. A scanner telepítése nem tölt le semmit kérés nélkül; offline: `INCOMPLETE`, soha nem „PASS”.
3. Kihagyott fizikai mérés: sor a `deferred-physical-tests.md`-be (R1.15).
**Átvétel:** a scanner a sandboxban fut, hálózat nélkül; a referenciagépes mérés (vagy a feljegyzett halasztás) kész; a csomagok eredet-/licencsorai rendben (`cargo deny check`, `cargo xtask assets`).

### S3-3 – P4: harness-profil (Claude Code és MCP)

1. **Csak a ténylegesen létező útvonalak**: Claude Code (`.claude/skills` felhasználói vagy projekt szinten) és az MCP; a többi harness `NOT_TESTED`/`UNSUPPORTED`.
2. `skill.harness.install`: `human_only`, külön megerősítés, **másolat** (nem symlink), a registry hash-éhez kötve; meglévő azonos nevű skillt nem ír felül; eltérés-észlelés (drift) és eltávolítás; az utat a fájlválasztó/portál adja (B3-hoz igazodva).
3. A telepített skill a CFA4-ből nem fut; a harness olvassa.
**Elfogadás:** telepítés és eltávolítás visszafordítható, auditált; felülírás nincs; drift jelezve; az eddigi `.claude/skills` működése változatlan (regressziós ellenőrzés).

### S3-4 – P2: PG-index

Entry: PG-3 igazoltan kész és a DATA-PG sématérképben a `skills` sor jóváhagyva (a DATA-PG projekt közös fájlja: csak saját sor, R1.10).
1. `skills` séma a `cfa4-store`-ban, migrációval; **a PG újraépíthető index** (D14): a hiteles forrás a fájl-registry és az audit-lánc; a PG törlése/újraépítése adatvesztés nélkül megy.
2. DB nélkül a D5 fájl-registry működik (DATA-PG P15). Nem keveredik a `cfa4-ai-registry`-vel.
**Elfogadás:** az index fájlokból újraépíthető; DB nélkül minden olvasó parancs fut; séma-/migrációs teszt zöld.

### S3-5 – P3: Qt-panel

Entry: S3-1 kész; a QT6-FINISH-001 állása. Új felület a Qt6-ba kerül (R5.7), így az egui-eltávolítástól nem függ; a tulajdonosi döntés (D16) kell az ütemezésre.
1. Registry-lista, részletek, biztonsági és kompatibilitási nézet, import/vizsgálat, review-sor, karantén.
2. **Védelem az ellenséges tartalom ellen**: minden skill-eredetű szöveg `PlainText`, hosszkorlát, vezérlőkarakter-szűrés; nincs link, nincs HTML.
3. **A `human_only` gombok és párbeszédek nem automatizálhatók** (ADR 0017 3–4. pont: nincs automation id, kapuzár); minden egyéb widgetnek automation id-ja van.
4. Minden szöveg `i18n/<nyelv>.tsv`-ben (R5.8), tesztekkel a `python/tests/`-ben; képernyőkép a `cfa4-ui-nezd-meg` szerint.
**Elfogadás (FINAL 1.0 S3 átvétele):** a panelről egy skill importálható, a jelentése olvasható, az aktiválás megerősítéssel és auditsorral történik; ügynök ezt a lépést nem tudja végrehajtani.

### S3-6 – P5: lexikális deduplikáció

Entry: S3-4. Exact (hash) és lexikális (n-gram/MinHash), modell nélkül; kapcsolatok csak jelölve (DUPLICATE, SIMILAR…); **törlés vagy összevonás csak jóváhagyással**, automatikus soha. A szemantikus (P6) nem része.
**Elfogadás:** duplikáció kimutatható törlés nélkül; offline működik.

### S3-7 – Az első valódi import: az ffmpeg-skill

Jelölt: `kajisho5/ffmpeg-skill` 2.22.1, commit `8b6c30528d70b262d8211c6ad0cf88b0de93d8c2`, MIT, 42 eszköz (CFA4-FFMPEG-SKILL-F0, 2026-11-29). Ügynöki tudásanyagként (SK-X4); az `cfa4-media-ops` adapter nem érintett.
1. Import → validáció → SkillSpector → kézi tanúsítvány → gate → (ha az ítélet engedi, és ember megerősíti) aktiválás, mind a panelről.
2. **Az átvétel nem „PASS”, hanem a lánc átfutása és az ítélet dokumentálása.** A skill sok Python-szkriptet tartalmaz (subprocess-hívások); a SkillSpector valószínűleg figyelmeztet. REVIEW vagy BLOCK esetén a skill nem aktiválódik, és ezt rögzítem (D18); felülbírálás csak a policy engedélyével, `--override-reason`-nel.
3. Bejegyzés a `skills.md`-be (Tároló: editor; commit, licenc, ítélet, állapot), és a registry-azonosító.
4. Az ffmpeg-skill platformadatai csak forrással igazolva használhatók (FINAL 1.0 S3.4); a publikálási ellenőrző nem része.
**Átvétel:** a lánc egy külső skillen végigfutott, a jelentés olvasható a panelen, az audit-sor megvan.

### Az S3 utáni, külön jóváhagyást kérő fázisok (D15)

P6 (szemantikus dedup: PG-4 és a Media Intelligence P10 döntése), **P7** (`skill-eval-host`: csak a Tier 3-hoz kell; SECURITY-001 B3/B7), P8 (Tier 3: COST-GATE-001 S2, DG-06/07), P9 (Skill Lift). A FINAL 1.0 az S3-ba sorolta a P7-et; ennek az S3-on kívülre vitele tervmódosítás, ezért D15 kéri.

---

## 5. Az S3 teljes átvételi feltétele

1. A panelről egy skill importálható, vizsgálható, a jelentés olvasható; az aktiválás emberi megerősítéssel és fail-closed auditsorral történik.
2. Ügynök (MCP, CLI, vezérlőcsatorna) nem tud aktiválni, felülbírálni, kioldani vagy harnessbe telepíteni (`HUMAN_ONLY_REFUSED`, teszt).
3. Az SDK-tároló változatlan; `cfa4-skills` nem függ AI-crate-ekre; a skill kódja sehol nem fut.
4. DB nélkül az olvasó parancsok működnek; a PG-index fájlokból újraépíthető.
5. A scanner sandboxban, hálózat nélkül fut; hiányos vizsgálat soha nem PASS/WARN.
6. Legalább egy külső skill (S3-7) végigment a láncon.
7. A mérés a referenciagépen megtörtént, vagy a halasztás a `deferred-physical-tests.md`-ben szerepel.

---

## 6. Kockázatok

| # | Kockázat | Szint | Kezelés |
|---|---|---|---|
| K1 | Az ügynök a saját skilljét aktiválja (kapu megkerülése) | Magas | D11: `human_only`, challenge, kapuzár; teszt minden belépési pontra |
| K2 | Prompt injection a skill szövegén át (jelentés, panel, MCP-válasz) | Magas | skill = adat; szűrés; `untrusted` jelölés; `PlainText`; `--no-llm` alap |
| K3 | Az SDK-ba szivárog skill-fogalom vagy GPL-kód | Magas | az S3 nem nyúl az SDK-hoz; layers-tilalom; SK-X2 ellenőrzés a PR-okban |
| K4 | Két policy-megvalósítás (Rust és Python) eltér | Magas | D12: egyetlen író és egy kiértékelő függvény; a Rust csak olvas |
| K5 | A scanner téves negatív | Magas | kötelező kézi tanúsítvány; fail-closed; `INCOMPLETE` → REVIEW |
| K6 | Az S3 előbb indul, mint a D5 (séma nélküli P1) | Magas | S3-0 kapu; a FINAL 1.0 D3 döntése |
| K7 | Python-futtatókörnyezet a csomagokban: méret, licenc, 3.14/YARA build | Közepes | S3-2: hash-zárolás, licencsor, mérés; a 3.13 a validált alap |
| K8 | Ütközés SECURITY-001 B7-tel (sandbox-profil) | Közepes | R1.4: jelzés, a tulajdonos és a gazda dönt; a profil kockázatos PR |
| K9 | A DATA-PG sématérkép közös fájl | Közepes | csak saját sor (R1.10); az S3-4 a DATA-PG projekt jóváhagyásával |
| K10 | Harness-telepítés felülír vagy a repó skilljeit érinti | Közepes | másolat, nincs felülírás, drift-észlelés, regressziós ellenőrzés |
| K11 | A SkillEvaluator terve a három tárolóban szétszóródik (régi másolat) | Közepes | S3-0 1. pont; SK-X5; az AI_modules régi példánya nem hiteles |
| K12 | A hosszú S3 lefoglalja a 30 PR-os keretet (R1.11) | Alacsony | az S3-at több, kis PR-ban, a PR-szám ellenőrzése fázisonként |

---

## 7. Döntések és észrevételek (István)

**Döntés (István, 2026-12-12): minden javaslat elfogadva** (D10–D18, E7–E9).

| # | Kérdés | Javaslat |
|---|---|---|
| **D10** | Ki végzi az S3 kódját? A P1–P5 a SkillEvaluator-projekt munkacsomagja is; a skill-projekt (ez) a sorrendet és az integrációs átvételt tartja (R1.3) | A kódot a SkillEvaluator-projekt munkamenetei végzik e terv átvételi feltételei szerint; ez a terv nem vesz át tőlük feladatot. Ha te másképp döntesz, nevezd meg a projektet |
| **D11** | `human_only`: `skill.activate`, `skill.override`, `skill.release`, `skill.harness.install`; nem `human_only`: import, vizsgálat, karantén, deaktiválás | igen; az ADR 0017 külön, jóváhagyott módosítása (S3-0) |
| **D12** | A registry egyetlen írója a Python `skillqa`; a Rust csak olvas és parancsot ad | igen |
| **D13** | A scanner a CFA4 felügyelt segédfolyamata saját JSON-borítékkal, **nem** az SDK-protokollon | igen (SK-X1/X2 miatt) |
| **D14** | A PG `skills` séma csak újraépíthető index; hiteles forrás a fájl-registry és az audit | igen |
| **D15** | A P6–P9 (benne a P7) kikerül az S3-ból, külön jóváhagyásig (FINAL 1.0 S3.2 módosítása) | igen |
| **D16** | A Qt-panel (S3-5) ütemezése: a QT6-FINISH-001 lezárása előtt is indulhat (új UI úgyis a Qt6-ba kerül, R5.7), vagy csak a Q1b–Q3 után? | indulhat előtte, mert nem függ az egui-eltávolítástól |
| **D17** | Az ffmpeg-skill szerepe (E7): az S3-7 csak az ügynöki tudásanyag útja; az `cfa4-media-ops` terv szövegét a saját projektje igazítsa az SK-X4-hez | igen; a gazdának jelzem |
| **D18** | Az S3-7 átvétele a lánc átfutása és a dokumentált ítélet, nem a PASS | igen |
| **E7** | **Ütközés:** a `CFA4-FFMPEG-SKILL-PLAN-001` (jóváhagyva 2026-11-29) szerint a skill rögzített szkriptjei az `cfa4-media-ops`-on át, az alkalmazásban futnak („nem agent-skillként”). Ez ellentmond az SK-X4-nek („ügynöki tudás, nem backend”) és a VISION §5-nek („a skill kódját a CFA4 nem futtatja”). Lehetséges feloldás: a media-ops a szkripteket **saját rögzített függőségként** (`CFA4-PIN`) vendorolja, a skill-registry nélkül; ez nem az S3 kérdése, de a terminológia és a licencsor miatt egyeztetni kell | jelzés a gazdának; a döntés a tulajdonosé és a gazdáé (R1.4) |
| **E8** | A SkillEvaluator FINAL 1.2 és a P-részterv nincs az editorban; az AI_modules példánya régi, ezért nem hiteles | a SkillEvaluator-projekt vigye át (S3-0) |
| **E9** | A `skills.md` a SkillEvaluator FINAL 1.2-re „még nincs az editor docs/plans mappájában” megjegyzéssel hivatkozik; az átvétel után a hivatkozás frissítendő | S3-0, kis PR |

---

## 8. Ellenőrizve és nem ellenőrizve

**Ellenőriztem** (a három tároló sekély klónjában, 2026-12-12): az editor fájllistái (`git ls-files`), `docs/development/skills.md`, a skillqa D1 leírása és kódfái, a sandbox `ProcessKind`-ok, az ADR 0017 szövege, a coordination §2.8–2.13, a FINAL 1.0/1.1, a SkillEvaluator FINAL 1.2 6a.4–6a.5, 6., 7., 9., 10. fejezete (AI_modules példány), az ffmpeg-skill terv és F0 fejléce, az SDK szerkezete és AGENTS.md-je, az ADR 0008 (AI-réteg) munkafolyamat-szakasza.
**Nem ellenőriztem:** nyitott PR-ok és ágak (a munkamenetnek itt nincs GitHub-API-lekérdezése; a #1993, #2065 sorsa ismeretlen); a PG-3 tényleges állapota (a `cfa4-store` modulokból következtetek, nem teszteltem); a D2–D5 más ágakon készülő részei; a `docs/plans/CFA4-QT6-FINISH-001.md` aktuális fázisállapota a nyitott PR-okban; a SkillSpector 2.13.7 viselkedése az ffmpeg-skillen (a verdikt az S3-7-ben derül ki); az AI_modules és az SDK tartalma soronként.

**Nem csinálok:** kódot, PR-t, beolvasztást, az SDK vagy az AI_modules módosítását, a SkillEvaluator D2–D6/D3.0 vagy a publikálási ellenőrző munkáját.

## 9. Következő lépés

István jóváhagyása (D10–D18, E7–E9). Utána: a terv az S3 fejezetként a projekt tervfájljába kerül (R1.14b), és az S3-0 kapu feltételeit a SkillEvaluator-projekt és a gazda hozza rendbe; az S3-1 csak a D5 beolvadása és a D11 ADR-módosítás után indulhat.

## 10. Változásnapló

| Dátum | Verzió | Változás |
|---|---|---|
| 2026-12-12 | 0.1 | Első tervezet, jóváhagyásra |
| 2026-12-12 | FINAL 1.2 | Jóváhagyva; állapotsor és döntéssor frissítve, tartalom változatlan |
