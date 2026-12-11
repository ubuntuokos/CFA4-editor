# DEV-RULES-001 (CFA4-AGENT-RULES-001) – áttekintés mind a hat repóban

**Készült:** 2026-12-08 · **Állapot:** jóváhagyásra (javaslat, nem PR) · **Repók:** CFA4-sdk, CFA4-AI_modules, CFA--ffmpeg, CFA4-editor, CFA4-Codecs, CFA4-private (mind `main`)

## 1. Mi a DEV-RULES-001?

Önálló `DEV-RULES-001` fájl nincs. Ez a **CFA4-AGENT-RULES-001** terv commit-azonosítója
(`docs/plans/CFA4-AGENT-RULES-001.md`, 9. lépés: `DEV-RULES-001: AGENTS.md mag, docs/rules részletek, @AGENTS.md import`).
A terv (jóváhagyva 2026-11-29) lényege:

1. a `CLAUDE.md` első sora `@AGENTS.md`, így a szabályok minden munkamenetben betöltődnek;
2. az `AGENTS.md` egy ≤150 soros, R-számozott magyar **mag** („Ez NEM jelenti” sorokkal, R0.1 szigorúbb olvasat, R0.5 a részletek is kötelezők);
3. a régi részletes szöveg a `docs/rules/{platform,never-crash,assets}.md` alá kerül sorhűen;
4. a szabályok nem utalhatnak korábbi állapotra („replaces”, „lifts”, „korábbi”…);
5. minden `AGENTS.md §…` hivatkozás átírása szkripttel, CodeRabbit-lista bővítése.

## 2. Hol tart a hat repóban

| Repó | AGENTS.md | `@AGENTS.md` import | docs/rules | Megjegyzés |
|---|---|---|---|---|
| CFA4-editor | mag, 102 sor | igen | megvan | A terv itt végre lett hajtva (+ RULES-REFS-001, #362). R5.11, R5.12, R1.14a már később került be. |
| CFA4-AI_modules | **158 sor, hibrid** | igen | megvan | A mag elé és a 6. szakasz helyére visszakerült a régi angol CFA4-blokk. |
| CFA4-sdk | saját, 20 sor, 7 pont | nem (csak link) | nincs | Más licenc (MIT OR Apache-2.0), nincs R-számozás. |
| CFA--ffmpeg | nincs | – | – | Csak README/LICENSE/workflow. |
| CFA4-Codecs | nincs | – | – | Csak „Initial commit”. |
| CFA4-private | nincs | – | – | Referencia-anyagok (SMPTE). |

## 3. Erősségek

- **Jó szerkezet:** rövid, egymondatos, azonosítós szabályok; `[CI]`/`[kézi]` jelölés megmutatja, mit fog a gép és mit nem.
- **„Ez NEM jelenti” sorok**: a tipikus ügynöki kiskapukat (pl. „folytasd” = jóváhagyás, „magamat gazdának nevezem”) előre lezárják.
- **Döntőbíró-szabályok** (R0.1, R0.2 legutóbbi dátum nyer, R0.5) egyértelművé teszik az ütközéskezelést.
- **Automatikus betöltés** (`@AGENTS.md`) valós problémát old meg; az editorban ez működik is (ez a munkamenet is betöltötte).
- Végrehajtható, szkriptelt terv sor-lefedettségi ellenőrzéssel – ritkán ilyen precíz egy szabály-migráció.

## 4. Hiányosságok és ellentmondások (súlyosság szerint)

### Magas

1. **AI_modules `AGENTS.md` eltér a tervtől.** 158 sor (>150), hiányzik a `## 0.` és a `## 6.` fejléc, a mag tetején angol régi blokk áll, benne pont azok a megjegyzések, amelyeket a terv 3. lépése tilt („This overrides every inherited…”, „lifts the blanket AGPL ban”, „inherited "pure Rust in the product" rule”). Valószínűleg egy későbbi köteg/merge írta vissza.
2. **Tartalmi ellentmondás az AI_modules magban:** „ffmpeg/ffprobe … are never linked, bundled or shipped” – miközben ugyanabban a repóban a `CLAUDE.md` szerint a `cfa4-ffmpeg` backend a kiadott csomag része (ADR 0005, 2026-10-25), és az editor R5.11 is előre fordított FFmpeg-et ír elő. R0.2 szerint a későbbi döntés nyer, de a „mag nyer” szabály (ütközésnél az AGENTS.md) épp a régit erősíti.
3. **Az AI_modules `CLAUDE.md` régi:** még `AGENTS.md §0`, `§1.9`, `§0.3` hivatkozások (25 ilyen találat a repó .md fájljaiban), és nincs benne a `human_only` kivétel. Az ottani hivatkozások a mai magban nem létező szakaszokra mutatnak.
4. **A `CLAUDE.md` végére (editor és AI_modules) illesztett magyar „Fejlesztési szabályok” blokk ütközik a maggal és a CI-vel:**
   - `cargo clippy --workspace --all-targets -- -D warnings` – hiányzik az `--exclude cfa4-ui --release`, ami ellentmond az R6.1-nek és a fenti „as CI runs them” sornak;
   - „TILOS új kódot írni a régi egui felülethez” vs. R5.7 „az egui hiba- és biztonsági javítást kap” – nem ugyanaz;
   - „Kizárólag FFmpeg … és GStreamer API-kat használj” – szó szerint olvasva a saját Rust-motort is kizárná (R5.2: a Rust-motor az alap); R0.1 szerint a szigorúbb olvasat érvényes, ami itt hibás eredményt adna;
   - „Ubuntu 26.04” vs. reference-machine „Ubuntu Studio 26.04”; a cél valójában `x86_64-unknown-linux-gnu` (R5.1).
   Ez a blokk nincs R-számozva, nem tartozik egyik szabálydokumentumhoz sem, és megkerüli az R0.6-ot.

### Közepes

5. **Lefedettség:** a CFA--ffmpeg, CFA4-Codecs és CFA4-private repóban nincs semmilyen ügynöki szabály, pedig ugyanazok a munkamenetek dolgoznak bennük. Különösen a CFA--ffmpeg (kiadások, SHA-256, R5.11) és a CFA4-Codecs (clean-room, nyilvános specifikáció, licenc) igényelne legalább egy rövid magot vagy hivatkozást.
6. **CFA4-sdk:** saját licenc (MIT OR Apache-2.0) indokolt lehet, de a „CFA4 szabályai érvényesek” (4. pont) nem mondja meg, melyik repó melyik R-sorai. Nincs `@`-import, nincs [CI]/[kézi] jelölés.
7. **R1.14 / R1.14a szerkezete:** az R1.14 még „a `docs/plans/` mappába kerül”, az R1.14a pontosítja; a két sor együtt olvasandó, de egy ügynök az R1.14-et önmagában is idézheti. A tervfájl magjában még a régi szöveg áll („`docs/plans/`, PR-ral”), ami a repóban lévő tervet olvasó ügynököt félrevezetheti.
8. **A terv repónevei elavultak** (`CFA4-video-editor/CinemaFundArchitecture4`, `main @ 39beee1`). Történeti dokumentumként rendben van, de érdemes jelölni, hogy végrehajtott, archív terv.
9. **Maradék `AGENTS.md §…` hivatkozások** az editor tervfájljaiban (pl. `CFA4-OPENUSD-3D-001-1.1.md`, `CFA4-SETTINGS-HW-006.md`, `CFA4-ST2098-IAB-2026-11-29.md`). A 6. lépés szkriptje szerint ezeknek sem kellett volna maradniuk.

### Alacsony

10. A „mag nyer” (fejléc) és R0.5 („a mag nem írja felül a részleteket”) együtt nehezen értelmezhető: ha a részlet szigorúbb, mi nyer? Egy mondat kellene: „ütközésnél a mag, hiány esetén a részlet”.
11. Sok `[kézi]` szabály van, amely gépesíthető lenne (pl. R1.11 30 PR-határ, R1.9 PR-leírás sor, R5.6 conda-tilalom grep).
12. A `docs/coordination.md` §2.9 és `.coderabbit.yaml` editorban rendben, AI_modules-ban ellenőrizendő.

## 5. Javaslatok (jóváhagyás után külön tervben)

1. **AI_modules mag helyreállítása** az editor-maggal azonosra (a régi angol blokk a `docs/rules/platform.md`-be, a tiltott megjegyzések törlése), a „never linked, bundled or shipped” mondat ADR 0005 szerinti javítása, `CLAUDE.md` frissítése, a 25 hivatkozás átírása.
2. **Egy forrás a magnak:** a magot egy repóban (pl. editor) tartani, a többibe szkripttel szinkronizálni, és CI-ellenőrzés, hogy a mag bájtra egyezik (repó-specifikus R-sorok külön fájlban, pl. `AGENTS.local.md`).
3. **A `CLAUDE.md` magyar függelékét** vagy R-sorokká alakítani (tulajdonosi jóváhagyással, R0.6), vagy törölni, és a parancsokat a CI-vel azonosra javítani.
4. **Minimális mag a CFA--ffmpeg, CFA4-Codecs, CFA4-private repóba** (`CLAUDE.md` = `@AGENTS.md`; R0, R1, R3 és a repóra vonatkozó sorok).
5. **R1.14 és R1.14a összevonása** egy sorba; a végrehajtott tervek fejlécébe „Állapot: végrehajtva, archív”.
6. **Mag és részlet viszonyának egy mondatos tisztázása** (4/10. pont).
7. A gépesíthető `[kézi]` szabályokból `[CI]` (külön, kis tervek).

## 6. Nyitott kérdések a tulajdonosnak

- Az AI_modules hibrid magja szándékos (más szabályok az AI repóra), vagy visszaírás történt?
- A CFA4-sdk maradjon önálló szabálykészlettel (MIT/Apache), vagy kapja meg a közös R0/R1 sorokat?
- Kell-e szabály a CFA--ffmpeg, CFA4-Codecs, CFA4-private repóba most, vagy csak amikor fejlesztés indul bennük?
