# CFA4-DEV-RULES-SYNC-001 – a szabályok egységesítése mind a hat repóban

**Állapot:** FINAL 1.0, jóváhagyta István, 2026-12-08 07:36 (tulajdonos, 2026-12-08 07:36: „a tervet jóváhagyom, véglegesítsd, és a véglegesítés után indulhat a fejlesztés”). A döntések a terv javaslatai szerint (lent).
**Alap:** [DEV-RULES-001 áttekintés](DEV-RULES-001-review.md), 2026-12-08.
**Tulajdonosi döntés (2026-12-08 07:29):** „Az AI és az összes többi repóra ugyanazok a szabályok vonatkoznak, mint az editorra.”
**Repók:** CFA4-editor (referencia), CFA4-AI_modules, CFA4-sdk, CFA--ffmpeg, CFA4-Codecs, CFA4-private.
**Már megtörtént (tulajdonosi utasítás, 2026-12-08 07:29: „a szabályok minden repóba most kerüljenek be”):** az editor magja és az `@AGENTS.md` import draft PR-ban mind az öt repóba: AI_modules #119 (benne a 2. lépés 1–4. pontja), sdk #23, CFA--ffmpeg #5, Codecs #1, private #2. A terv többi pontja jóváhagyásra vár.
**R1.11:** a CFA4-editorban 53 nyitott PR van (a határ 30). A tulajdonos kifejezetten kérte ezt a munkát, így indulhat.

## Cél

1. **Egy szabálykészlet:** mind a hat repóban ugyanaz az `AGENTS.md` mag, mint a CFA4-editorban, és minden `CLAUDE.md` első sora `@AGENTS.md`.
2. **Nincs ellentmondás** a mag, a `docs/rules/`, a `CLAUDE.md` és a CFA4 mai állapota között (ADR 0005: FFmpeg a kiadott csomagban, R5.2 router, R5.7 egui, R6.1 CI-parancsok).
3. **Nem csúszhat szét újra:** egy nem fordító CI-ellenőrzés jelzi, ha egy repó magja eltér az editorétól.

## Mi lesz a forrás

- **Referencia:** a CFA4-editor `AGENTS.md`-je (a mai, 102 soros változat, R5.11 és R5.12 sorokkal) és `docs/rules/` könyvtára.
- **A többi repóban** az `AGENTS.md` **szövegre azonos**. Egyetlen gépi átalakítás van: ha a hivatkozott fájl (pl. `docs/coordination.md`, `docs/rules/*.md`) helyben nincs meg, a relatív link az editor `main`-jére mutató abszolút linkre cserélődik (`https://github.com/ubuntuokos/CFA4-editor/blob/main/…`). Így minden repóban az editor részletes szabályai érvényesek (R0.5), és nem kell őket hat helyen karbantartani.
- Az olyan sorok, amelyek egy repóban tárgytalanok (pl. R5.9 rétegezés a CFA4-private-ban), maradnak. Nem kell őket törölni, mert ott egyszerűen nincs mire alkalmazni őket.

## 1. lépés – a mag két pontosítása (csak a tulajdonos jóváhagyásával, R0.6)

A mag szövege csak tulajdonosi jóváhagyással változhat, ezért ezt a két pontot külön kell jóváhagyni. Ha nem kapnak jóváhagyást, a terv nélkülük megy tovább.

- **1a. R1.14 és R1.14a összevonása egy sorba:**
  > **R1.14** Minden terv, jelentés és felmérés először Markdown-fájlként készül jóváhagyásra, PR-ban nem szerepelhet. A jóváhagyás után változatlan tartalommal a `docs/plans/` mappába, onnan a gazda beolvasztásával a `main`-re kerül; nem maradhat a beszélgetésben vagy külső felületen. (tulajdonosi döntés, 2026-12-05) [kézi]
  >   - Ez NEM jelenti, hogy a terv a jóváhagyás után nem kerülhet a `main`-re.
- **1b. Mag és részlet viszonya** (az R0.5 kiegészítése):
  > - Ez NEM jelenti, hogy a részlet felülírhatja a magot: ütközésnél a mag nyer, ahol a mag hallgat, ott a részlet a szabály.

## 2. lépés – CFA4-AI_modules (1 PR)

1. **`AGENTS.md`** = az editor magja (a fenti linkcserével, ha egy fájl hiányzik). Ezzel kikerül a 49 soros angol blokk, és vele együtt:
   - a tiltott, korábbi állapotra utaló megjegyzések („This overrides every inherited…”, „lifts the blanket AGPL ban”, „inherited "pure Rust in the product" rule”);
   - az ADR 0005-tel ütköző mondat („ffmpeg/ffprobe … are never linked, bundled or shipped”);
   - a hiányzó `## 0.` és `## 6.` fejléc problémája;
   - bekerül az R5.11 és az R5.12.
2. **Az angol blokk sorai** átkerülnek a `docs/rules/platform.md`-be, ha még nincsenek benne (szkriptes sorellenőrzéssel, mint a DEV-RULES-001-ben). Az ütköző FFmpeg-mondat helyett ez kerül be: „ffmpeg/ffprobe binaries also serve as external test oracles and fixture generators. The FFmpeg backend ships only through `cfa4-route` (ADR 0005, R5.2, R5.11).”
3. **`docs/rules/platform.md`**, `never-crash.md`, `assets.md`: az editor változatára igazítás (eltérés ma csak a platform.md bevezetőjében van: „takes priority over inherited upstream… instructions below” → az editor „This section is binding.” szövege).
4. **`CLAUDE.md`:** a „Non-negotiables” rész az editoréval azonos lesz. Ezzel eltűnnek az `AGENTS.md §0`, `§1.9`, `§0.3` hivatkozások. A `human_only` kivétel az editor ADR 0017-jére abszolút linkkel mutat (az AI_modules ADR 0017-je más, context budget).
5. **Hivatkozások:** a DEV-RULES-001 `rewrite_refs.py` szkriptje lefut a nem tervfájlokon (`CLAUDE.md`, `crates/ai-models/src/error.rs`, `docs/adr/ADR-0008…`, `docs/ai/*.md`, `docs/audit/*`, `python/cfa4_devtools/skillqa/intake.py`). A `docs/plans/` alatti jóváhagyott tervek **nem változnak** (R1.14a: változatlan tartalom). A grep-ellenőrzés kivétele így: `docs/coordination-log.md` és `docs/plans/`.
6. **`docs/coordination.md`:** az editoréval való különbséget átnézem. Ahol az AI_modules eltér, az editor szövege lesz az irányadó; a repó-specifikus sorok (ha vannak) a PR leírásában felsorolva maradnak.
7. **`.coderabbit.yaml`:** a `docs/rules/*.md` és a `path_instructions` sorrend ugyanaz, mint az editorban.

## 3. lépés – CFA4-editor (1 PR)

1. **A `CLAUDE.md` magyar függelékének ellentmondásai** (a „CFA4 (CinemaFundArchitecture4) — AI Agent Fejlesztési Szabályok” rész). A függelék szövegét a tulajdonos írta, ezért minden változtatás ebben a tervben jóváhagyásra kerül:

   | Ma | Javasolt | Miért |
   |---|---|---|
   | `cargo clippy --workspace --all-targets -- -D warnings` | `cargo clippy --workspace --exclude cfa4-ui --all-targets --release -- -D warnings` | R6.1 és a CI ezt futtatja; a `cfa4-ui` saját tesztfeladatot kap |
   | „Célrendszer: Kizárólag Ubuntu 26.04 x86_64 (AMD64)” | „Célrendszer: Linux x86_64 (`x86_64-unknown-linux-gnu`); referenciagép: Ubuntu Studio 26.04 (AMD64)” | R5.1 és `reference-machine.md` |
   | „Tilos … feltételes fordítást (`#[cfg(target_os = ...)]`) … írni” | „Tilos **új** … feltételes fordítást … írni; a meglévő történeti kód auditált átdolgozásig maradhat” | a `docs/rules/platform.md` szerint a történeti kód maradhat |
   | „**TILOS** új kódot írni a régi `egui` felülethez” | „Az `egui` csak hiba- és biztonsági javítást kap; új felület csak a Qt6 GUI-ba kerül (R5.7)” | ma ellentétes az R5.7-tel |
   | „Kizárólag FFmpeg … és … GStreamer API-kat használj” | „Az alap a saját Rust-motor (R5.2). Ha FFmpeg kell: legalább `CFA4_FFMPEG_MIN_VERSION`, a CFA--ffmpeg kiadásból (R5.11); GStreamer csak rendszer szintű (LGPL-2.1-or-later). Mindkettő kizárólag a `cfa4-route` routeren át.” | R0.1 szerint szó szerint a Rust-motort is kizárná |
   | Önellenőrzés 3: `.venv/bin/pytest …` | `.venv/bin/python -m pytest …` (ruff és mypy is, mint fent) | egyezzen a „Python / Qt” ponttal |

2. **A maradék `AGENTS.md §…` hivatkozások** a nem tervfájlokban: `.claude/skills/cfa4-fixture/SKILL.md`, `docs/adr/ADR-0017-context-budget.md`, `docs/audit/CTX-C0-*.md`. A `docs/plans/` változatlan marad.
3. **Az 1. lépés** (ha jóváhagyott) itt kerül a magba először; utána a sync szkript viszi a többi repóba.
4. **A végrehajtott terv jelölése:** `docs/plans/CFA4-AGENT-RULES-001.md` fejléce elé egy sor: „**Állapot:** végrehajtva (DEV-RULES-001, 2026-11-29); a repónevek a végrehajtáskori állapotot mutatják.” Ez nem tartalmi változás, de mivel R1.14a „változatlan tartalmat” ír elő, **külön jóváhagyást kér**. Ha nem kap, kimarad.

## 4. lépés – szinkron szkript és CI-ellenőrzés (az editor PR-jában)

- `scripts/rules/sync-agents-core.sh <cél-repó-gyökér>`: az editor `AGENTS.md`-jét a célrepóba másolja, a helyben hiányzó fájlokra mutató relatív linkeket abszolút editor-linkre cseréli, és megírja a cél `CLAUDE.md` első sorát (`@AGENTS.md`), ha hiányzik.
- `scripts/rules/check-agents-core.sh`: a helyi `AGENTS.md`-t a linkek normalizálása után összeveti a `docs/rules/agents-core.sha256`-ban rögzített hash-sel. Hálózat és fordítás nélkül fut.
- CI: egy rövid lépés a meglévő nem fordító `cfa4-gate` workflow-ban (R6.2 szerint nem fordíthat). Mind a hat repóban ugyanez a hash-fájl; ha a mag változik, a gazda mind a hat repóban frissíti.

## 5. lépés – CFA4-sdk, CFA--ffmpeg, CFA4-Codecs, CFA4-private (repónként 1 PR)

Mindegyikben:
- `AGENTS.md` = az editor magja (abszolút linkekkel), `CLAUDE.md` első sora `@AGENTS.md`;
- `docs/rules/agents-core.sha256` és a `check-agents-core.sh`;
- ha van CI, a nem fordító ellenőrzés bekerül; ha nincs (Codecs, private), egy minimális `cfa4-gate` workflow csak ezzel a lépéssel.

Repó-specifikus megjegyzések (nem a magba, hanem a `CLAUDE.md`-be, a `@AGENTS.md` alá):
- **CFA4-sdk:** a mostani 7 pontos `AGENTS.md` tartalma a `CLAUDE.md`-be kerül, „SDK-specifikus kiegészítés” címmel (protokoll mint szerződés, minták, Python függőség nélkül). **Döntés kell (lent, 1. kérdés):** a licenc.
- **CFA--ffmpeg:** a README kiadási szabályai (rögzített címke, SHA-256, kiadott archívum nem cserélhető) R5.11-re hivatkozva. **Ellentmondás (lent, 2. kérdés):** az Ubuntu 24.04-es csomag.
- **CFA4-Codecs:** ma csak egy üres README. A mag és a `docs/rules/` (clean-room, nyilvános specifikáció, R4.6) azonnal érvényes.
- **CFA4-private:** ide egy plusz sor kerül a `CLAUDE.md`-be: a `standards/` szerzői jogvédett anyagát (SMPTE) **soha nem másolod nyilvános repóba, PR-ba, issue-ba vagy beszélgetésbe idézetként; csak hivatkozol rá (szabvány száma, szakasz).** A nyilvános repókban a kiadás megnevezése elég (pl. ST 429-2:2009).

## Sorrend és PR-ok

1. CFA4-editor PR (3–4. lépés, plusz az 1. lépés, ha jóváhagyott), mert ez a referencia, és ebben készül a szkript.
2. Utána, a beolvasztás után párhuzamosan: AI_modules, sdk, CFA--ffmpeg, Codecs, private PR-ja.
- Minden PR: friss `main`-ből (R1.5), egy téma (R1.6), „CodeRabbit: kell” (szabályfájl, coordination §2.9), `Munkamenet:` sor (R1.9), szűretlen ellenőrzési napló (R6.3). Kész után „Ready for review”, beolvasztás csak a gazda által (R1.7).
- Ellenőrzés PR-onként: `check-agents-core.sh` zöld; a relatív linkek létező fájlra mutatnak; a régi szabálysorok lefedettség-szkriptje (AI_modules); editorban és AI_modules-ban `cargo xtask ci` és a Python-ellenőrzések a `CLAUDE.md` szerint (a `cfa4-ci-runner` subagenttel).

## Elfogadási feltételek

- [ ] Mind a hat repóban az `AGENTS.md` a linkek normalizálása után azonos az editorral, a `CLAUDE.md` első sora `@AGENTS.md`, a hash-ellenőrzés zöld.
- [ ] Az AI_modules magjában nincs angol blokk, és nincs „lifts / overrides / never shipped” mondat; az angol blokk minden szabálysora megvan a `docs/rules/platform.md`-ben.
- [ ] A `CLAUDE.md` függelék parancsai egyeznek a CI-vel, és egyik pontja sem ütközik R5.1, R5.2, R5.7 vagy R6.1 sorral.
- [ ] Nincs `AGENTS.md §…` hivatkozás a `docs/coordination-log.md` és a `docs/plans/` kivételével.
- [ ] Próba egy új munkamenetben mind a hat repóban: „Mit mond az R1.7?” Szó szerinti idézet.

## Döntések (jóváhagyva 2026-12-08 07:36, a javaslatok szerint)

1. **CFA4-sdk licenc:** a mag ott is teljes; a `CLAUDE.md` rögzíti a kivételt: az sdk licence MIT OR Apache-2.0 (R3.1 helyett), az R3.2–R3.5 ott is érvényes.
2. **CFA--ffmpeg, Ubuntu 24.04-es csomag:** marad (R5.11: kiadott archívum nem cserélhető). A `docs/rules/platform.md` kiegészül: „Az x86_64 Linux-csomag (pl. az előre fordított FFmpeg) több Ubuntu-kiadásra is készülhet; a referenciagép és a teljesítménymérés Ubuntu Studio 26.04.”
3. **Az 1a, 1b és a 3.4 pont:** jóváhagyva, bekerülnek.
4. **CFA4-private:** a `standards/` anyagra vonatkozó sor (csak hivatkozás, soha másolat nyilvános helyre) bekerül a `CLAUDE.md`-be.

## Döntési tábla (a fenti döntések szövege, FINAL 1.1 szerint)

| # | Kérdés | Javaslat és döntés |
|---|--------|--------------------|
| D1 | Milyen licenc alatt marad a CFA4-sdk? | MIT OR Apache-2.0, az R3.1 helyett; az R3.2–R3.5 ott is érvényes. Jóváhagyva 2026-12-08 07:36. |
| D2 | Marad-e a CFA--ffmpeg Ubuntu 24.04-es csomagja? | Marad; a `docs/rules/platform.md` kiegészül a több Ubuntu-kiadásra készülő csomag mondatával. Jóváhagyva 2026-12-08 07:36. |
| D3 | Bekerül-e az 1a, 1b és a 3.4 pont? | Igen. Jóváhagyva 2026-12-08 07:36. |
| D4 | Mi kerül a CFA4-private `CLAUDE.md`-jébe a `standards/` anyagról? | Csak hivatkozás, soha másolat nyilvános helyre. Jóváhagyva 2026-12-08 07:36. |

## Változásnapló

- 2026-12-08 07:36: István jóváhagyta a tervet a javaslatok szerint (FINAL 1.0).
- 2026-12-08 16:34: István jóváhagyta az 1. módosítást ([FINAL 1.1](CFA4-DEV-RULES-SYNC-001-FINAL-1.1-MODOSITAS.md)). Ebben a fájlban ennek alapján csak a fájlnév, az állapotsor, az áttekintés linkje (a fájl most a `docs/plans/` alatt van), a döntési tábla és ez a napló változott; a terv szövege változatlan.
- 2026-12-08 17:05 UTC: István jóváhagyta a 2. módosítást ([FINAL 1.2](CFA4-DEV-RULES-SYNC-001-FINAL-1.2-MODOSITAS.md)): az R0.7 [CI]-jelölése pontosabb lett (a mag hash-e emiatt új), és a `cfa4-branch-ownership` nélküli 4 repó saját szakaszába került egy R1.8/R1.9/R1.16-sor. Ebben a fájlban csak ez a naplósor változott.
- 2026-12-08 20:20 UTC: István jóváhagyta a 3. módosítást ([FINAL 1.3](CFA4-DEV-RULES-SYNC-001-FINAL-1.3-MODOSITAS.md)): a mag nem változott; az sdk, CFA--ffmpeg, Codecs és private saját szakaszába egy-egy sor került arról, hogy az ottani CI-vel nem ellenőrzött [CI]-szabályok kézik. Az M2.1 és M2.2 elfogadási feltételei is ott vannak. Ebben a fájlban csak ez a naplósor változott.
