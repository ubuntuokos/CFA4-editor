# CFA4-SKILLS-PLAN-001 – A CFA4 skill-terveinek újraelemzése és új, összevont skill-terv

> **Felváltva (a három tároló szerinti átdolgozás): [FINAL 1.1](CFA4-SKILLS-PLAN-001-FINAL-1.1.md)** (2026-12-06). Ez a szöveg a változatlan alap; ahol az 1.1 eltér (egy tároló helyett három), az 1.1 érvényes (CFA4-PLANS-DUPLIKACIO-001, 2.5).


**Állapot:** **FINAL 1.0, JÓVÁHAGYVA** (István, 2026-11-29 12:58, Europe/Budapest: „a javaslatait elfogadom,
vezesd be a tervbe”). A 7. fejezet D1–D9 döntése a javaslatok szerint eldőlt. A további módosítás újabb
jóváhagyást kér (`docs/coordination.md` §2.10). A szabályfájlokat (pl. a §2.11 kiegészítése) ez a terv nem
írja át: azok külön PR-ban, a D1 alapján változnak.
**Dátum:** 2026-11-29 · **Alap:** `main` @ `39beee18` · **Kérte:** István, a „CFA4 Skills” projektben
(„elemezd újra a CFA4 terveit és készítsd el az új tervet”, pontosítva: a skill-tervekről van szó) ·
**Készítette:** Claude.
**Benyújtás:** a felhasználó szabálya szerint md-fájlként ment jóváhagyásra (0.1); a jóváhagyás után
PR-ben kerül a `main`-re (D1).

**Hatókör.** „Skill” itt kétféle dolgot jelent, és a terv mindkettőt kezeli:

1. **Fejlesztői skillek és ügynök-eszközök:** amit a CFA4-en dolgozó MI-munkamenetek használnak
   (`.claude/skills/`, `.agents/skills/`, `.claude/agents/`, külső skill-gyűjtemények, mint a Spec Kit,
   a Superpowers, az EGM, a Context Mode vagy az ffmpeg-skill). Ezek nem kerülnek a CFA4-csomagba.
2. **Skill-kezelés a termékben:** a CFA4 alkalmazás maga importál, vizsgál és aktivál ügynök-skilleket
   (`CFA4-DEV-NVIDIA-SKILLEVALUATOR-001`, P réteg, `cfa4-skills` crate, `skill.*` parancsok).

---

## 0. Összefoglaló

1. **A legnagyobb, élő skill-projekt a SkillEvaluator** (D és P réteg). A D0 bekerült (#1980), a D1 (#2061),
   a P réteg részterve (#2065), a P1 kód (#1993) és a VISION §5 kiegészítése (#1985) nyitott PR.
   **A fő terv (FINAL 1.2) és az összevetése a `main`-en még nincs, a #2123 PR-ban vár beolvasztásra**; a `main`-en csak a részterveik vannak.
2. **A P1 kód a D5 előtt készül.** A P1 belépési feltétele a terv szerint a D5 (jelentés-séma), a P1
   feltevései (2026-11-29) ezt jóváhagyással áthidalták, de a D2–D5 még nincs kész: a séma változása
   átdolgozást okozhat a #1993-ban.
3. **A SkillSpector verziója szétvált:** a `cfa4-skill-review` 2.13.2-re van rögzítve, a SkillEvaluator
   legalább 2.13.7-et kér, és a kettő más ítéletet ad ugyanarra a skillre. A frissítés külön lépés.
4. **Több skill-terv lezárult vagy elakadt:** Spec Kit (lezárva a pilotnál, 2026-11-14), Worktrunk
   (NOT_APPLICABLE, 2026-11-06), ThinkRail Pi (szünetel). A Superpowers-terv 2026-10-29 óta
   „validáció folyamatban”, eredmény nélkül.
5. **Három skill-anyag repón kívül van** (a §2.11 szerint a `docs/plans/` alá kellene): az ffmpeg-skill
   értékelése, a publikálási ellenőrző terve (mindkettő Claude-dokumentum), és a Context Mode
   értékelése (#2085, még nem olvadt be).
6. **Nincs skill-nyilvántartás.** Nem látszik egy helyen, melyik skill engedélyezett a CFA4-munkában,
   milyen forrásból, commitból, licenccel és milyen vizsgálati ítélettel.
7. **Hiányoznak a CFA4-specifikus munkaskillek**, amelyek a gyakran ismételt, szabálysértésre hajlamos
   lépéseket (terv beadása, PR-átadás, kapuk, UI-képernyőkép) rögzítenék.
8. **Javaslat:** négy szakasz: **S0 rendrakás** → **S1 a SkillEvaluator D-rétegének lezárása** →
   **S2 CFA4-munkaskillek és nyilvántartás** → **S3 termékintegráció (P réteg) és az első valódi
   skill-import**. Döntési pontok a 7. fejezetben.

---

## 1. Források

Elolvasva: `VISION.md`, `AGENTS.md`, `CLAUDE.md`, `docs/coordination.md`, a `.claude/` és az `.agents/`
tartalma, `docs/development/skillspector.md`, `superpowers-policy.md`, `egm-design-review.md`,
`docs/development/skillevaluator/D0-report.md`, `docs/development/spec-kit/integration-plan.md`,
`docs/audit/spec-kit/SK-F5-2026-11-14.md`, `docs/development/worktrunk/CFA4-DEV-WORKTRUNK-001-1.1.md`,
`docs/plans/CFA4-SUPERPOWERS-COST-001.md`, `docs/plans/CFA4-AI-ORCHESTRATION-F2-001.md`, valamint a nyitott
PR-ok ágairól: a P réteg részterve és a P1 feltevései (#2065), a D1 intake leírása (#2061), a Context Mode
értékelése (#2085). A projekt korábbi munkájából: az ffmpeg-skill értékelése és a publikálási ellenőrző
terve (Claude-dokumentumok, tartalmukat itt nem dolgoztam fel újra).

**Korlát (a 0.1 idején):** a SkillEvaluator fő terve és összevetése nem volt a `main`-en (azóta: #2123, FINAL 1.2), ezért csak a
részterveken át látszik. A `CFA4-AI_modules` repót ebben a munkamenetben nem tudtam olvasni.

---

## 2. Leltár: a meglévő skillek és skill-tervek állapota

### 2.1. A repóban lévő skillek és ügynökök

| Elem | Mire való | Állapot | Megjegyzés |
|---|---|---|---|
| `.claude/skills/gazda` | a beolvasztási gazda szerepe, csak `/gazda` hívásra | él | a #2102 frissíti (új repócím, merge queue) |
| `.claude/skills/cfa4-skill-review` | külső skill biztonsági áttekintése SkillSpectorral | él, kézi indítású | SkillSpector 2.13.2-re rögzítve (2.3 pont) |
| `.agents/skills/cfa4-elephant` | CFA4-kontextus az EGM-tervezéshez és -review-hoz | él, opcionális | az EGM maga nincs telepítve, csak dokumentált opció |
| `.claude/agents/cfa4-ci-runner` | minőségi kapuk futtatása (Haiku, csak olvas) | él | `CLAUDE.md` szerint kötelező a kapukhoz |
| `.claude/agents/cfa4-branch-lister` | ág-leltár (Haiku, csak olvas) | él | a #2102 ezt is módosítja |
| `.claude/settings.json` | `opusplan` modell, ágtulajdon-őr hook | él | |

### 2.2. Fejlesztői skill-tervek

| Terv | Állapot | Értékelés |
|---|---|---|
| `CFA4-DEV-SPEC-KIT-001` 1.2 | **lezárva a pilotnál** (D13, 2026-11-14): nem kerül a `main`-re | Kész. Nyitott maradt a 6. fejezet 3. pontja: a három hasznos elem (megállás nyitott kérdésnél, PR-bontás, bizonyítékmátrix) átvétele a tervezési szabályokba, „külön döntéssel”. Ez a döntés nem látszik. |
| `CFA4-DEV-WORKTRUNK-001` 1.1 | **lezárva, NOT_APPLICABLE** (2026-11-06) | Kész, nincs teendő. |
| `CFA4-SUPERPOWERS-COST-001` FINAL 1.0 | „végrehajtási validáció folyamatban” 2026-10-29 óta | **Elakadt.** Nincs mérési jelentés. Le kell zárni vagy újra kell indítani (D5). |
| `docs/development/egm-design-review.md` | opcionális, csak dokumentáció | Rendben, de nem látszik, hogy használják. |
| `CFA4-DEV-AI-ORCHESTRATION-001` (+ F2) | F2 jóváhagyva 2026-11-25; ThinkRail Pi szünetel | A skill-terület szempontjából: az F2 szabályjegyzéke és AIQT-profilja a munkaskillek (S2) alapja lehet. |
| `CFA4-DEV-CONTEXT-MODE-001` | értékelés jóváhagyva 2026-11-28; donor ELv2, ezért saját megvalósítás | A terv még nincs a `main`-ben (#2085). A CM5–CM7 kódja nyitott PR (#1994); az értékelés szerint a CM5–CM7 külön jóváhagyást kért: **ellenőrizendő**, hogy ez megvan-e. |
| `CFA4-APP-CONTEXT-MODE-001` (CTX) | C0 terv 1.0, C1, C1b nyitott PR | Termékoldali MCP-kimenet-költségvetés, ügynökbarátság. **ADR-számütközés:** a #1997 `ADR-0017-context-budget.md`-t hoz, a #1932 `ADR-0017-rendszerszintu-komponensek.md`-t. |

### 2.3. A SkillEvaluator (termékbe kerülő skill-kezelés)

| Rész | Állapot | Hely |
|---|---|---|
| Fő terv **FINAL 1.2** + összevetés | jóváhagyva (2026-11-29), **beolvasztásra vár a #2123-ban** | `docs/plans/CFA4-DEV-NVIDIA-SKILLEVALUATOR-001-FINAL-1.2.md` és `…-OSSZEVETES.md` |
| D0 előkészítő jelentés | **beolvadt** (#1980) | `docs/development/skillevaluator/` |
| D1 intake és parser, fájl-registry | **beolvasztva a `main`-be** (5672089; #2061) | `python/cfa4_devtools/skillqa/` |
| D2–D6 (validáció, SkillSpector-adapter, audit, jelentés, kapu) | nincs elkezdve | – |
| P réteg részterve FINAL 1.0 + P1 feltevések FINAL 1.0 | jóváhagyva, nyitott PR (#2065, Gazda #1986) | `docs/plans/` (az ágon) |
| P1: `cfa4-skills` crate és `skill.*` parancsok | nyitott PR (#1993) | `crates/skills`, `crates/engine/src/skills.rs` |
| VISION §5: „ügynök-skillek kezelése” | nyitott PR (#1985, a 32. kötegben, #2090) | `VISION.md` |
| P2–P9 (PG-index, Qt-panel, harness-telepítés, dedup, sandbox, eval) | tervezve, függőségekre várnak | részterv 7. pont |

**Megállapítások:**

- **SkillSpector-verzió.** A `cfa4-skill-review` 2.13.2-t használ, a SkillEvaluator legalább 2.13.7-et.
  A D0 szerint a 2.13.7 ugyanarra a skillre (`cfa4-elephant`) más ítéletet ad (`SAFE` a korábbi
  `CAUTION` helyett), és a JSON szerkezete is eltérhet. A két út addig nem adhat összevethető eredményt,
  amíg egy verzión nincsenek. A frissítés a `skillspector.md` „Telepítés frissítése” lépése szerint
  külön felülvizsgálat (S1.1).
- **Python 3.14 és YARA.** A `yara-python` 3.14-en nem előre fordított kerékként települ. Ez a P réteg
  csomagolását érinti (P-függőség), a fejlesztői használatot nem.
- **Sorrend.** A P1 kódja (#1993) a D5 sémája előtt készül. Ha a D5 eltér a P-réteg 2. pontjának
  szerződésétől, a #1993 átdolgozandó. Javaslat: a #1993 beolvasztása a D5 után (D3 döntés).
- **Elnevezés.** A projekt neve „CFA4 Skills”, a crate neve `cfa4-skills`. Ez nem hiba, de érdemes
  rögzíteni, hogy a crate a termékbeli skill-kezelés, a projekt pedig minden skill-munka gyűjtőhelye.

### 2.4. Repón kívüli skill-anyagok (a §2.11 szerint át kell vinni)

| Anyag | Hol van | Mi a teendő |
|---|---|---|
| SkillEvaluator terv + összevetés | **#2123** (FINAL 1.2: az 1.1 teljes szövege + adatvédelem, Tier 3, roadmap-viszony, D2–D5) | nem kell átvinni, a gazdára vár; másik munkamenet PR-ja, nem nyúlunk hozzá (§2.4) |
| ffmpeg-skill (kajisho5/ffmpeg-skill) értékelése, 2026-10-26 | Claude-dokumentum; a **CFA4 FFmpeg Skill terv 1.1** a **#2158**-ban (`CFA4-FFMPEG-SKILL-PLAN-001.md`), az F0-jelentés a #2154-ben vár beolvasztásra | a tulajdonos 2026-11-29-én a tervet jóváhagyta és a fejlesztést elindította (F0-jelentés állapotsora); az F0-jelentés a #2154-ben vár beolvasztásra; az eredeti értékelés külön átvitele nem szükséges, ha az F0-jelentés lefedi |
| Publikálási ellenőrző terve (`cfa4-publish`, `publish.check`, P0–P4) | Claude-dokumentum, szüneteltetve a régiós platformdöntésig | **átvitel megtörtént:** `docs/plans/CFA4-PUBLISH-CHECK-001.md` („SZÜNETEL” állapottal); a platformlista eddigi döntései (P1: YouTube, Shorts, TikTok; P2: Reels, Facebook, X, LinkedIn, Kwai, podcast/broadcast) benne maradnak |
| Context Mode értékelése | nyitott PR (#2085) | a gazdára vár |

---

## 3. Ütközések és nyitott ellentmondások

1. **A tervek helye: a felhasználó szabálya és a `docs/coordination.md` §2.11.** István szabálya: a terv
   md-fájlban megy jóváhagyásra, nem PR-ben. A §2.11 szerint a terv a `docs/plans/` alá kerül, „saját ágon,
   PR-rel”. A korábbi szálak ezt eltérően kezelték (van, ahol a terv „md, nem PR” jelölést kapott, és a
   repóba vitel „külön tulajdonosi döntés” lett). Javaslat (D1): **jóváhagyásig md-fájl, az ágon és a
   projekt fájljai között; PR csak a jóváhagyás után**, és ez kerüljön be a §2.11-be egy mondattal.
2. **ADR 0017 kétszer** (#1932 és #1997). A gazda dönti el beolvasztáskor; javaslat: a korábbi PR (#1932)
   marad 0017, a #1997 0018 lesz.
3. **P1 a D5 előtt** (2.3 pont).
4. **SkillSpector 2.13.2 és 2.13.7 párhuzamosan** (2.3 pont).
5. **Spec Kit „átvétel Spec Kit nélkül” pontja** nincs eldöntve (2.2 pont).

---

## 4. Hiányok

| Hiány | Miért kell | Javaslat |
|---|---|---|
| **Skill-nyilvántartás** | Nem látszik egy helyen, mi engedélyezett, honnan, milyen licenccel és ítélettel. A kódátvételi nyilvántartás (`docs/licensing.md` §5) mintájára. | `docs/development/skills.md`: skillenként név, hely, forrás és commit, licenc, `cfa4-skill-review` ítélete és dátuma, állapot (aktív, opcionális, lezárt), ki használja |
| **CFA4-munkaskillek** | A gyakran ismételt lépések szabályai ma szétszórva vannak (`CLAUDE.md`, `coordination.md`, memória). Egy skill rövidebb kontextussal és kevesebb hibával vezeti az ügynököt. | 5.3 pont, prioritási sorrendben |
| **Skill-szabály a használati keretre** | A `CLAUDE.md` takarékossági szabálya (opusplan, Haiku-alügynökök) a skillekre nem mond semmit. Minden `.claude/skills/` skill leírása minden munkamenet kontextusába bekerül. | szabály: új projekt-skill alapból `disable-model-invocation: true`, rövid leírással; mérés a Spec Kit AC-SK-15 módszerével |
| **Első valódi import a SkillEvaluatoron** | A D/P réteget eddig csak a saját `cfa4-elephant` skillen próbálták. | Az ffmpeg-skill az első külső jelölt (S3.3); a tulajdonos a skillt 2026-11-29-én jóváhagyta (CFA4 FFmpeg Skill terv 1.1) |

---

## 5. Javasolt szakaszok

### S0 – Rendrakás (csak dokumentáció)

1. A 2.4 táblázat anyagainak átvitele a `docs/plans/` alá, változatlan tartalommal, egy-egy külön PR-ban
   (D1 szerint: a jóváhagyás után).
2. A Superpowers-terv állapotának eldöntése (D5): lezárás „nem alkalmazott” jelöléssel, vagy egy rövid,
   mért validáció.
3. A Spec Kit nyitott pontja (D6): a három elem átvétele a `docs/agents.md`-be vagy elvetése.
4. A §2.11 kiegészítése a D1 szerint (szabályfájl, ezért kockázatos PR: CodeRabbit kell, §2.9).
5. Az ADR 0017 ütközés jelzése a gazdának (a döntés az övé és a tulajdonosé, §2.8).

**Átvétel:** minden skill-terv a repóban van, mindegyiknek egyértelmű állapotsora van, az ütközések eldöntve.

### S1 – A SkillEvaluator D-rétegének lezárása

1. **SkillSpector-frissítés 2.13.7-re** = a SkillEvaluator **D3.0** feladata (FINAL 1.2, D-Q5: külön, kockázatos PR, CodeRabbittel, a D3 adapter előtt). Ez a terv csak a sorrendet rögzíti, a munkát a SkillEvaluator-projekt végzi (§2.8, projekthatár).
   A hash-zárolt lista (`skillspector-2.13.7.lock`) a `main`-en már megvan; az ítélet a lefedettségi mezőkre (`analysis_completeness.*`) épül.

2. **D1 beolvasztva** (5672089); **D2–D6** a SkillEvaluator FINAL 1.2 szerint (F2: D1 → D2 → D3, F3: D4 → D5 → D6), azt a projektet vezeti, nem ez a terv.
3. **A D5 sémája után** a #1993 (P1) igazítása és beolvasztása (D3).

**Átvétel:** a `python -m cfa4_devtools.skillqa` a teljes import → validate → scan → gate → report láncot
végigviszi egy skillen, egyetlen SkillSpector-verzióval, a D5 sémája a repóban van, a P1 arra épül.

### S2 – Nyilvántartás és CFA4-munkaskillek

1. **`docs/development/skills.md` nyilvántartás** (4. fejezet), a meglévő öt elemmel feltöltve.
2. **Munkaskillek**, mindegyik kézi indítású (`disable-model-invocation: true`), rövid leírással, és mindegyik
   átmegy a `cfa4-skill-review`-n, mielőtt a `main`-re kerül. Javasolt sorrend:

| # | Skill | Mit rögzít | Miért most |
|---|---|---|---|
| 1 | `cfa4-terv` | terv írása: helye (`docs/plans/`), állapotsor, döntési tábla, md-fájl jóváhagyásra, PR csak utána (D1), csatolás a projektbe | a leggyakoribb, és ma a legtöbb eltérés itt van |
| 2 | `cfa4-pr-atadas` | PR-átadás: `Munkamenet:` sor, CodeRabbit kell / nem kell (§2.9 fájllista), Ready for review, „Gazda:” issue, ágtulajdon | minden PR-nál ugyanaz a lépéssor |
| 3 | `cfa4-ui-nezd-meg` | `cfa4-qt --smoke --screenshot`, a képernyőkép csatolása, összevetés | a `CLAUDE.md` előírja, ritkán teszik meg |
| 4 | `cfa4-fixture` | tesztminták ffmpeggel a `target/fixtures/` alá, soha nem commitolva | ismétlődő, könnyű elrontani |

   A kapuk futtatását a meglévő `cfa4-ci-runner` alügynök végzi, ehhez nem kell új skill.
3. **Mérés:** a munkamenetenkénti kontextus-többlet a Spec Kit AC-SK-15 módszerével, a négy skill előtt és után.

**Átvétel:** a nyilvántartás a `main`-en van; a négy skill vizsgálati ítélettel, mért kontextus-többlettel.

### S3 – Termékintegráció és az első valódi import

1. **P réteg** a részterv szerint: P2 (PG-index, a PG-3 után), **P3 Qt-panel** (a `CFA4-QT6-FINISH-001`
   menetrendje szerint), P4 (harness-telepítés külön megerősítéssel), P5 (lexikális dedup).
   A P6–P9 a saját függőségeire vár (MI P10, SECURITY-001 B3/B7, COST-GATE-001 S2).
2. **P7 sandbox-profil**: kockázatos PR (`crates/sandbox`), CodeRabbit kell.
3. **Első valódi import: az ffmpeg-skill (a skill 2026-11-29-én jóváhagyva, a fejlesztés külön projektben, a CFA4 FFmpeg Skill terv 1.1 szerint fut; ez a pont csak a SkillEvaluator-lánc átfutását rögzíti, az adaptert és a futtatást nem érinti).** A teljes láncon (import → vizsgálat → kapu → aktiválás) egy
   külső, ismert skillel. Ha az ítélet engedi, fejlesztői skillként a nyilvántartásba kerül.
4. **A publikálási ellenőrző** a régiós platformdöntés után indul (VISION 8. pont), az ffmpeg-skill
   platformadatai csak forrással igazolva használhatók.

**Átvétel:** a Qt-panelről egy skill importálható, a jelentése olvasható, az aktiválás megerősítéssel és
auditsorral történik, és legalább egy külső skill végigment a láncon.

---

## 6. Ami nem változik

- A `VISION.md`, az `AGENTS.md`, a `docs/coordination.md` és a `CLAUDE.md` szabályai, amíg a D1 alapján a
  §2.11 kiegészítése külön jóvá nem hagyott PR-ban meg nem történik.
- A SkillEvaluator fő terve, P-részterve és P1-feltevései: ez a terv csak sorrendet javasol köztük.
- A fejlesztői skillek nem kerülnek a CFA4-csomagba, és semmi nem töltődik le kérés nélkül.

---

## 7. Döntések (István, 2026-11-29: minden javaslat elfogadva)

| # | Kérdés | Döntés |
|---|---|---|
| D1 | A terv md-fájlban megy jóváhagyásra (az ágon és a projekt fájljai között), PR csak a jóváhagyás után; ez egy mondattal kerüljön be a `coordination.md` §2.11-be? | **elfogadva:** igen |
| D2 | Elfogadod ezt a tervet a skill-munka összevont sorrendjének (S0 → S1 → S2 → S3)? | **elfogadva:** igen |
| D3 | A P1 kód (#1993) a D5 sémája után olvadjon be, ne előtte? | **elfogadva:** igen |
| D4 | A SkillSpector 2.13.7-re frissüljön a `cfa4-skill-review`-ban is, hogy egy verzió legyen? | **elfogadva:** igen, a D0 zárolt listájával; a végrehajtás a SkillEvaluator D3.0-é (D-Q5), nem ennek a PR-nak |
| D5 | A Superpowers-terv: lezárjuk „nem alkalmazott” jelöléssel? | **elfogadva:** igen, mert a validáció egy hónapja nem indult el |
| D6 | A Spec Kit három hasznos eleme kerüljön be a `docs/agents.md`-be? | **elfogadva:** igen, a `cfa4-terv` skillel együtt |
| D7 | Készüljön `docs/development/skills.md` nyilvántartás, és a négy CFA4-munkaskill ebben a sorrendben? | **elfogadva:** igen |
| D8 | Az ffmpeg-skill legyen az első külső skill, amely végigmegy a SkillEvaluator láncán? | **elfogadva:** igen |
| D9 | A repón kívüli anyagok (2.4 pont) átvitele most induljon? | **elfogadva:** igen, a SkillEvaluator főtervvel kezdve; kiderült, hogy az már a #2123-ban beolvasztásra vár |

---

## 8. Következő lépések (a jóváhagyás után)

1. A terv FINAL 1.0, a döntésekkel, PR-ben a `main`-re kerül (D1).
2. Az S0 lépései külön, kis PR-okban indulnak, a D9 szerinti sorrendben.
3. A D3 és a D4 döntést a SkillEvaluator szálai kapják meg a koordinátoron át.

## 9. Végrehajtási napló: az ütközések rendezése (2026-11-29)

István kérésére („az ütközéseit és ellentmondásait rendezd”) a 3. fejezet öt pontja, mind ebben a PR-ban
(István döntése: egy PR, külön commitokban):

| # | Ütközés | Rendezés | Állapot |
|---|---|---|---|
| 1 | A tervek helye: a felhasználó szabálya és a §2.11 | `docs/coordination.md` §2.11 új pontja: jóváhagyás előtt md-fájl, PR csak utána (D1) | **rendezve** (commit `SKILLS-D1`; szabályfájl, ezért CodeRabbit kell) |
| 2 | ADR 0017 kétszer (#1932, #1997) | Más munkamenetek PR-jai, ezekhez nem nyúlunk (§2.4); jelezve a gazdának a #2117 issue-ban, javaslattal (#1932 = 0017, #1997 → 0018) | **a gazdára és a tulajdonosra vár** (§2.8) |
| 3 | P1 (#1993) a D5 előtt | D3 rögzítve a #2117 Gazda issue-ban: a #1993 csak a D5 beolvadása után | **jelezve**; a sorrendet a gazda tartja be |
| 4 | SkillSpector 2.13.2 és 2.13.7 | A 0.1–1.0 idején ebben a PR-ban volt megoldva (commit `SKILLS-D4`). A FINAL 1.2 (#2123, D-Q5) szerint ez a SkillEvaluator D3.0 külön PR-ja, ezért a commit **visszavonva** (`git revert`, tulajdonosi döntés kártyán, ajánlás szerint). | **átadva a D3.0-nak** (SkillEvaluator-projekt) |
| 5 | A Spec Kit három eleme | **Helyesbítés:** a 0.1 tévesen nyitottnak írta. A három elem 2026-11-14 óta a `docs/agents.md` 5. fejezet 2. pontjában van (tulajdonosi döntés, D13 nyomán). A D6 ezzel teljesült, további teendő nincs. | **már rendezett volt** |

Ezen felül a D5: a `CFA4-SUPERPOWERS-COST-001` „LEZÁRVA – NEM ALKALMAZOTT” (commit `SKILLS-D5`).

## Változásnapló

| Dátum | Változat | Változás |
|---|---|---|
| 2026-11-29 | 0.1 | Első tervezet: leltár, ütközések, hiányok, S0–S3, D1–D9 |
| 2026-11-29 | FINAL 1.0 | István jóváhagyta; D1–D9 a javaslatok szerint; a fájlnév FINAL 1.0 |
| 2026-11-29 | FINAL 1.0 | 9. fejezet: az ütközések rendezésének naplója; a Spec Kit-pont helyesbítése (már rendezett volt) |
| 2026-11-29 | FINAL 1.0 | A repón kívüli anyagok állapota: publikálási terv átvéve (`CFA4-PUBLISH-CHECK-001.md`), ffmpeg-skill jóváhagyva (FFmpeg Skill terv 1.1, F0 a #2154-ben), D1 beolvasztva |
| 2026-11-29 | FINAL 1.0 | Megtalálva a repón kívülinek hitt anyagok: SkillEvaluator FINAL 1.2 + összevetés (#2123), FFmpeg Skill terv 1.1 (#2158). Átvitelre nincs szükség, a gazdára várnak |
| 2026-11-29 | FINAL 1.0 | A SkillSpector-frissítés kikerült a #2116-ból (D-Q5, projekthatár): a D3.0 feladata. Az S2.2 négy munkaskill és a nyilvántartás bekerült |
