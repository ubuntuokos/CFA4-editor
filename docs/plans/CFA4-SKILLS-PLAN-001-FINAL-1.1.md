# CFA4-SKILLS-PLAN-001 – FINAL 1.1: a három tároló szerinti átdolgozás

**Állapot:** **FINAL 1.1, JÓVÁHAGYVA** (István, 2026-12-06 02:50 és 02:51, Europe/Budapest: „a javaslataid elfogadom, rögzítsd”, „jóváhagyom, véglegesítsd”; E1–E6 a javaslatok szerint, az E2 az alábbi pontosítással). Md-fájl, PR nélkül. A FINAL 1.0 (jóváhagyva 2026-11-29) változatlan alap; ez a
dokumentum azt írja át a három tároló szerint.
**Dátum:** 2026-12-06 · **Kérte:** István („ellenőrizz mindent a három tárolóban a tervhez képest, a hiányzót írd újra”)
· **Készítette:** Claude.

## 0. Röviden

1. A FINAL 1.0 egyetlen tárolót feltételezett (`CinemaFundArchitecture4`). Most három van, és **skill-tartalom csak a
   `CFA4-editor`-ban van**. Az `CFA4-sdk`-ban és a `CFA4-AI_modules`-ban nincs skill, ügynök, SkillSpector-fájl vagy
   skill-terv (átnéztem a teljes fát, `git grep skill`: nulla találat).
2. **Az editor már előrébb jár a FINAL 1.0-nál** a SkillEvaluator D-rétegében (kész a D1 kód, a D0 jelentés, a
   hash-zárolt `skillspector-2.13.7.lock`), de **nincs benne az S0–S2 eredménye**: a skill-nyilvántartás, a négy
   munkaskill, a §2.11 kiegészítés, a Superpowers-lezárás, a terv maga. Ezek a #2116-ban vannak, a régi tárolón.
3. **A tárolók közti rész hiányzik a tervből:** semmi nem mondja ki, hogyan viszonyul a skill az SDK worker-protokollhoz
   és az AI-réteghez. Ezt a 4. fejezet pótolja.
4. A döntendő pontok a 6. fejezetben vannak (E1–E6). Jóváhagyásig nem fejlesztek.

## 1. Mit találtam (tároló szerint)

| Tároló | Állapot | Skillekhez tartozó tartalom |
|---|---|---|
| `ubuntuokos/CFA4-editor` | élő, utolsó commit 2026-12-05 (#24), ~4 000 fájl | `.claude/skills/{gazda,cfa4-skill-review}`, `.agents/skills/cfa4-elephant`, `.claude/agents/{ci-runner,branch-lister}`, `python/cfa4_devtools/skillqa/` (D1 intake és fájl-registry), `docs/development/skillevaluator/` (D0, 2.13.7 lock), `skillspector.md`, FFmpeg-skill terv és F0, Superpowers-fájlok, VISION §5 skill-sor, `docs/coordination.md` gazda-szerep |
| `ubuntuokos/CFA4-sdk` | utolsó commit 2026-11-11 (MIT OR Apache-2.0), 50 fájl | worker-protokoll 3. változat, manifest-séma 6., host-séma, Rust `cfa4-ai-protocol`, Python `cfa4-ai`. **Skill: nincs.** Mintaworker (ONNX) a tervezett 3. lépés, még nincs |
| `ubuntuokos/CFA4-AI_modules` | utolsó commit 2026-11-16, 1 540 fájl | az editor régebbi másolata (crates, docs) + az AI-réteg dokumentumai (`ADR-0008`, `docs/ai/*`, ACS, PostgreSQL-réteg). **Skill: nincs**, `.claude/` sincs |

Eltérések az editoron belül, amelyeket a FINAL 1.0 nem ismert:

- **D3.0 félkész:** a `skillspector-2.13.7.lock` megvan, de a telepítő (`scripts/dev/install-skillspector.sh`) és a
  `skillspector.md` még 2.13.2-t ír. A lock fejléce szerint „a CFA4 telepítője még nem használja”.
- **D1 kód kész, D5 nincs:** a `skillqa/registry.py` tartalomcímzett (`<sha256>/manifest.json`, `state.jsonl`,
  `source/`). A D5 `reports/<report_id>.json` része nincs meg. A FINAL 1.0 és a SkillEvaluator FINAL 1.2 ugyanezt a
  `state.jsonl` elnevezést használja, tehát az elrendezés összefér, csak bővül.
- **A `CFA4_SKILLS_HOME` / `~/.local/share/cfa4/skills` gyökér** már kódban van; a FINAL 1.0 és a `skills.md`
  tervezett szövege ezt még nem említi.
- Az editor `CLAUDE.md`-je más szám alatt hivatkozik terveket, mint a #2116; a #2116 másolata a régi tárolón van, és
  nem biztos, hogy az editor azzal azonos történetből jött (az editor klónja egy commit mély, a közös ős nem
  ellenőrizhető).

## 2. Mi hiányzik vagy nem teljes a FINAL 1.0-ban

| # | Hiány | Súly |
|---|---|---|
| H1 | Nincs kimondva, melyik tároló a **terv és a skillek otthona** (a §2.11 „docs/plans” melyik tárolóra érvényes) | magas |
| H2 | Az S0–S2 kimenetei (#2116) **nincsenek az editorban**; a régi tárolóra készültek | magas |
| H3 | Skill és worker **viszonya nincs definiálva** (SDK-protokoll, AI-réteg ADR 0008) | magas |
| H4 | A P réteg (`skill.*` parancsok) és az SDK **licenchatára** (MIT/Apache ↔ GPL) nincs leírva | közepes |
| H5 | A D3.0 állapota (lock kész, telepítő nem) és a D1 kód nem szerepel a leltárban | közepes |
| H6 | Az AI_modules régi másolatban élő duplikált fájlok kockázata (ugyanaz a doksi két helyen) nincs kezelve | alacsony |
| H7 | Az ffmpeg-skill és az AI-réteg képesség-manifestje (`manifest.schema.json`) viszonya nincs leírva | közepes |

## 3. Átírt szakaszok

### S0 (rendrakás), újraírva

- **S0.1 – otthon:** a skill-tervek, a skill-nyilvántartás és a munkaskillek **kizárólag a `CFA4-editor`-ban** élnek. Az
  SDK és az AI_modules nem kap `.claude/skills` mappát és skill-tervet (H1, H6). Ezt a szabályt az editor
  `docs/development/skills.md` első sora rögzíti, a másik két tároló README-je egy mondatban hivatkozik rá.
- **S0.2 – átvétel:** a #2116 tartalma (a terv, `skills.md`, négy skill, §2.11 bullet, Superpowers-lezárás) az
  editorba kerül, **új, az editor `main`-jéből induló ágon**, ugyanazzal a tartalommal (H2). A régi tárolón nincs teendő (E2).
- **S0.3 – ütközés az editor friss tartalmával:** az átvétel előtt egyenként összevetem a fájlokat az editor
  `main`-jével (különösen `CLAUDE.md`, `docs/coordination.md` §2.11, `superpowers-policy.md`), mert ott 2026-11-29 óta
  telt idő.

### S1 (SkillEvaluator D-réteg), pontosítva

- D3.0: a lock már megvan; hiányzik a telepítő átállítása hash-zárolásra és a `skillspector.md` frissítése. Ez a
  SkillEvaluator-projekt feladata (FINAL 1.2, D-Q5, külön kockázatos PR); itt csak a leltárban javítom az állapotot (H5).
- D5: a `skillqa` meglévő registry-je a kiindulás; a `reports/<id>.json` bővítés a SkillEvaluator-projekté.
- Ezt a skill-projekt **nem implementálja**, csak figyeli (a FINAL 1.0 projekthatára változatlan).

### S2 (nyilvántartás és munkaskillek), kiegészítve

- A `skills.md` **új oszlopot kap: „Tároló”** (editor / sdk / ai_modules). Ma mind editor; az oszlop azért kell, hogy
  a három tároló között ne vesszen el, hova tartozik egy skill.
- A `skills.md` „Viszony a SkillEvaluator registryhez” szakasz kimondja a `CFA4_SKILLS_HOME` gyökeret és hogy a
  fejlesztői skillek (repóban) és az importált skillek (felhasználói gyökér) két külön hely.

### S3 (termékintegráció), kiegészítve a 4. fejezettel

A P réteg csak akkor indulhat, ha a 4. fejezet határai jóváhagyva vannak.

## 4. Tárolók közti szerződés (új)

**Elv:** a skill és a worker két különböző dolog, nem keveredik.

| | Skill | Worker |
|---|---|---|
| Mi az | utasításcsomag az MI-ügynöknek (SKILL.md, szkriptek mint adat) | önálló folyamat, JSON-lines protokollon beszél a gazdával |
| Hol él | editor (fejlesztői: repó; importált: `CFA4_SKILLS_HOME`) | kód bárhol; szerződés: SDK |
| Licenc | CFA4: GPL-3.0-or-later; külső: saját licencével, nyilvántartva | SDK: MIT OR Apache-2.0, a worker bármilyen |
| Futtatás | a CFA4 **nem futtatja** a skill kódját (VISION §5) | a gazda indítja, `CFA4_AI_SOCKET` |
| Jogosultság | `skill.*` parancsok és MCP az editorban | csak a protokoll üzenetei |

Ebből a szabályok:

1. **SK-X1:** skill nem indít workert és nem beszél a protokollon. Ha egy skill AI-munkát kér, az editor parancsán át
   teszi (ugyanaz az út, mint a felületé), és a gazda dönt az útválasztásról.
2. **SK-X2:** az SDK-ba **nem kerül skill-fogalom, séma vagy GPL-es kód** (az SDK `AGENTS.md`-je tiltja a GPL-t).
   Ha később kell skill-manifest, az editorban él, az SDK nem függ tőle.
3. **SK-X3:** az AI_modules ADR 0008 „Elemzés → Javaslat → Előnézet → Alkalmazás” lépcsőjét a skill nem kerüli meg:
   a skill javaslatot tehet, alkalmazni csak a lépcső szerint lehet.
4. **SK-X4:** az ffmpeg-skill (`kajisho5/ffmpeg-skill`, MIT) **ügynöki tudásanyag**, nem médiaháttér és nem worker.
   A médiaháttér az ADR 0005 / `cfa4-route`; a skill a háttér CLI-jének helyes használatát tanítja az ügynöknek, és
   nem kerül az SDK képesség-manifestjébe (H7).
5. **SK-X5:** egy tárolóban elfogadott skill-terv nem hivatkozik a másik két tároló fájljára útvonallal (csak
   „tároló + commit” formában), mert ezek egymás nélkül is klónozhatók.

## 5. Mit nem csinálok (határ)

Az SDK-protokollt, a manifest-sémát, az ADR 0008-at és az AI-réteg kódját nem módosítom: ezek más projektek.
A fenti hiányok közül ami nem skill (pl. az SDK README „10 állapot” vs. host-séma 12 állapot, a mintaworker hiánya,
az AI_modules régi másolata az editorhoz képest) **jelzés a gazdának**, nem ennek a tervnek a feladata:

- SDK README „10 állapot”, a `host.schema.json` 12-t sorol (már szerepel az editor Context Mode-értékelésében, nincs javítva).
- Az AI_modules 2026-11-16 óta nem mozdult, az editor viszont továbbment; az ADR 0008 hivatkozásai az
  AI_modules `main`-re mutatnak.

## 6. Döntések (István)

| # | Kérdés | Javaslat |
|---|---|---|
| E1 | A skill-terv és a nyilvántartás otthona: csak az editor | igen |
| E2 | A #2116 sorsa | **Döntés (2026-12-06): a régi `ubuntuokos/CinemaFundArchitecture4` tároló nem létezik, ott semmit nem zárunk le. A #2116 csak forrás; a tartalom az editorba megy, az editor `main`-jéből induló új ágon.** |
| E3 | A 4. fejezet SK-X1…X5 szabályai | elfogadni |
| E4 | `skills.md` „Tároló” oszlop | igen |
| E5 | A D3.0 maradjon a SkillEvaluator-projektnél | igen |
| E6 | A másik két tároló README-jébe egy hivatkozó mondat az editor skill-szabályairól | igen, külön, kis PR-ban a gazda beolvasztásával, jóváhagyás után |

## 7. Ellenőrizve és nem ellenőrizve

Ellenőriztem: mindhárom tároló `main`-je, sekély klónban, 2026-12-06-án; fájllisták, `git grep skill`, a registry
kódja, a lock fejléce, a telepítő verziója, az SDK README és protokoll első fejezetei, az ADR 0008 eleje.
**Nem ellenőriztem:** az editor és a régi tároló közös történetét (sekély klón), az editor nyitott PR-jait és
ágait (a munkamenetnek nincs GitHub-írási/olvasási hozzáférése az `ubuntuokos` tárolókhoz, csak anonim git),
az AI_modules és az SDK teljes tartalmát soronként. Ahol ez számít, a gazda erősítse meg.

## 8. Következő lépés

Az átvétel (S0.2, S0.3) az editorba: ehhez az editor tárolóhoz írási hozzáférés kell (ma csak anonim olvasás). Amíg ez nincs, az átvétel kész fájlkészletét md/fájl formában készítem elő, és a gazda viszi be.
