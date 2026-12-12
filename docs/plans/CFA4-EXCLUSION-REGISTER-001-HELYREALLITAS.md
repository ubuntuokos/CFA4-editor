# CFA4-EXCLUSION-REGISTER-001 – ellenőrzés és helyreállítás a CFA4-editorban

**Állapot:** jelentés és tervmódosítási javaslat, tulajdonosi jóváhagyásra vár (R1.2, R1.14a)
**Dátum:** 2026-12-06
**Munkamenet:** https://claude.ai/code/session_01NntqCHvPmv7J3qrD4TWBmQ
**Ellenőrzött állapot:** `ubuntuokos/CFA4-editor` `main` @ `f57c034` (2026-12-06 13:37),
`ubuntuokos/CFA4-AI_modules` `main` @ `e2746cb` és nyitott PR-jai (2026-12-06 15:16)

---

## 1. Hol dolgozik ez a munkamenet

| Tároló | Ennek a munkamenetnek a munkája | Megjegyzés |
|---|---|---|
| `CinemaFundArchitecture4` (régi) | itt készült minden; a tároló megszűnt | |
| `CFA4-editor` | itt a helye: szabályok, nyilvántartás, CI-ellenőrzés, tervek | a folytatás itt történik |
| `CFA4-AI_modules` | **nincs itt teendője**: ez a munkamenet nem írt AI-alkalmazást | a kizárási szabályok az AI-workerekre is vonatkoznak (Conda, pickle, AGPL csak workerként), de ezek szabálytételek, nem AI-kód; a helyük a CFA4-editor szabályai között van |

**A CFA4-AI_modules-ról, csak tájékoztatásul (nem ennek a munkamenetnek a projektje, R1.3):** a
`main`-en nincs `docs/plans` mappa, és a CFA4-editor szabálymagja (R5.5 teljesítménykapu, R5.6
Conda) sincs még átvéve. Ezt két másik munkamenet nyitott PR-ja kezeli: a #70 („PLANS-1: jóváhagyott
AI-tervek a docs/plans alá”) és a #68 („SYNC-1: a CFA4-editor main bevezetése az AI-tárolóba”).
Ebbe nem nyúlok bele.

## 2. Megvan-e minden a CFA4-editorban a tervek szerint

### CFA4-RULE-PERF-GATE-001 (teljesítménykapu, Conda kizárva) – **rendben**

- `docs/plans/CFA4-RULE-PERF-GATE-001.md`: **megvan**.
- A szabály: megvan, a mag `AGENTS.md` R5.5 (teljesítménykapu) és R5.6 (Conda) sorában, a részletes
  szöveg a `docs/rules/platform.md` „Conditionally excluded technologies: the performance gate”
  pontjában.

### CFA4-EXCLUSION-REGISTER-001 (kizárt technológiák nyilvántartása) – **teljesen hiányzik**

A régi tárolóban a #2010 kész volt, a CodeRabbit alól kivételt kapott, de a beolvasztás előtt a
tároló megszűnt. A CFA4-editorban egyik része sincs meg:

| Fájl | Állapot |
|---|---|
| `docs/plans/CFA4-EXCLUSION-REGISTER-001.md` (FINAL 1.2) | **hiányzik** |
| `docs/plans/CFA4-EXCLUSION-REGISTER-001-DONTESEK.md` (elfogadva 2026-11-29) | **hiányzik** |
| `docs/plans/CFA4-EXCLUSION-REGISTER-001-DONTESEK-2.md` (elfogadva 2026-11-29) | **hiányzik** |
| `docs/excluded-technologies.md` (59 tétel) | **hiányzik** |
| `scripts/ci/check_excluded_technologies.py` és 20 tesztje | **hiányzik** |
| a hívás a `scripts/ci/check-linux-amd64.sh`-ban | **hiányzik** |
| a D3 tervezési szabály a `docs/agents.md` §5-ben | **hiányzik** |
| hivatkozás a nyilvántartásra a szabályokban | **hiányzik** |

A régi ág teljes tartalma ennél a munkamenetnél helyben megvan, ezért nem kell emlékezetből
újraírni. Próbaképp átvittem a CFA4-editor friss `main`-jére: az ellenőrző hibátlannak találja a
nyilvántartást, a 20 teszt zöld, és a nyilvántartás mind a 99 forrás-hivatkozása létező
fájlra mutat (a két döntési dokumentumon kívül, amelyek ezzel a helyreállítással kerülnek be).

### CFA4-PERF-GATE-MEASURE-001 (mérési eljárás) – **nincs jóváhagyva**

Ez a terv sosem kapott jóváhagyást, ezért nem kerülhet a `docs/plans/` mappába (R1.14a). A
szövege változatlan; jóváhagyás után kerül be.

## 3. Mit kell a helyreállításhoz módosítani (jóváhagyást kér, R1.2)

A CFA4-editor szabályszerkezete a régi tárolóhoz képest megváltozott (az `AGENTS.md` most
számozott szabálymag, a részletek a `docs/rules/` mappában vannak). Ezért a jóváhagyott terv
négy pontja nem hajtható végre szó szerint:

- **M1 – a hivatkozás helye.** A terv K3 lépése az `AGENTS.md` „See also” részébe tenné a
  nyilvántartás hivatkozását, de ilyen rész már nincs.
  **Javaslat:** a hivatkozás a `docs/rules/platform.md` teljesítménykapu-pontjának végére kerül egy
  mondattal („Melyik kizárt technológia eshet a kapu alá: `docs/excluded-technologies.md`”). Az
  `AGENTS.md` szabálymagja nem változik.
- **M2 – a nyilvántartás forrás-hivatkozásai.** Tizenegy tétel (EX-001, -002, -003, -007, -008, -013,
  -014, -026, -027, -033, -034) a régi `AGENTS.md` szakaszaira hivatkozik („Media backends”,
  „GStreamer”, „Qt 6 GUI”, „§1, §2”), amelyek most a `docs/rules/platform.md`, a
  `docs/rules/assets.md`, illetve az `AGENTS.md` R-sorai. Az EX-001 a régi tároló #1919-es PR-jára
  hivatkozik.
  **Javaslat:** a hivatkozásokat az új helyükre írom át (pl. `AGENTS.md` R5.6;
  `docs/rules/platform.md` „Media backends”), a régi PR-számot elhagyom.
- **M3 – előzmény-nyomok a nyilvántartásban.** Az EX-045, EX-058 és EX-059 sorában szerepel, hogy
  mi volt korábban („2026-11-29-ig az EX-045 része volt”, „a Manim 2026-11-29 óta az EX-059”). A
  szabályszövegekben nem maradhat nyoma annak, hogy korábban mi hogyan volt.
  **Javaslat:** ezek a félmondatok kikerülnek; a sorokban csak a mostani állapot és a döntés
  hivatkozása marad. Az azonosítók nem változnak (ez a nyilvántartás saját szabálya).
- **M4 – a terv szövege.** A FINAL 1.2 terv a régi tároló #2010-es PR-ját és az `AGENTS.md`
  „See also” részét említi. Az R1.14a szerint a jóváhagyott terv **változatlanul** kerül a
  `docs/plans/` mappába.
  **Javaslat:** a terv változatlan marad; az M1–M3 módosításokat ez a dokumentum rögzíti, és
  jóváhagyás után ez is a `docs/plans/` mappába kerül (`CFA4-EXCLUSION-REGISTER-001-HELYREALLITAS.md`),
  hogy a terv és a megvalósítás eltérése nyomon követhető legyen.

## 4. A helyreállító PR (jóváhagyás után)

- Egy PR, friss `main`-ből (`claude/exclusion-register-restore`), egy témával. Ennek a
  munkamenetnek most nincs nyitott PR-ja a CFA4-editorban (TC-02 rendben).
- A nyitott PR-ok száma 65, tehát 30 fölött van; új téma ilyenkor csak a tulajdonos kifejezett
  kérésére indulhat (R1.11). A 2026-12-06-i utasításod („a hiányokat pótolni kell”) ezt a kérést
  jelenti; ha nem így érted, a PR addig vár.
- Tartalom: a három jóváhagyott tervfájl és ez a jelentés a `docs/plans/` mappába; a nyilvántartás
  (M2, M3 szerint); az ellenőrző szkript és tesztjei; a hívás a `check-linux-amd64.sh`-ban; a D3
  sor a `docs/agents.md` §5-ben; a hivatkozás a `docs/rules/platform.md`-ben (M1).
- CodeRabbit: a PR szabályfájlt és CI-szkriptet érint, ezért kockázatos (R1.13). A korábbi kivétel
  a régi #2010-re szólt; erre a PR-ra új kivétel kell, vagy megvárom a review-t.

## 5. Döntések

| Pont | Javaslat |
|---|---|
| M1 – a hivatkozás a `docs/rules/platform.md`-be | elfogadni |
| M2 – a forrás-hivatkozások átírása az új helyekre | elfogadni |
| M3 – az előzmény-nyomok törlése a nyilvántartásból | elfogadni |
| M4 – a terv változatlanul, az eltérés ebben a dokumentumban | elfogadni |
| R1.11 – a 2026-12-06-i utasítás kifejezett kérésnek számít | igen |
| CodeRabbit ennél a PR-nál | kivétel (a tartalom ugyanaz, mint a már átnézett #2010-é) vagy várakozás |
