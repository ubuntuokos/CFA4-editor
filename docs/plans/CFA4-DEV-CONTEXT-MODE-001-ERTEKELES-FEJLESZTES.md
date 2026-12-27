# CFA4-DEV-CONTEXT-MODE-001 – értékelés és javított terv a CFA4 FEJLESZTÉSÉHEZ

**Állapot:** VÉGLEGES / JÓVÁHAGYOTT (István, 2026-11-28; D-CM1–D-CM6 a javasolt válaszokkal). Végrehajtás: a CM0–CM3 fázisok engedélyezve (D-CM6); a CM4 döntése és a CM5–CM7 külön jóváhagyást igényel. Végleges hely (D-CM7): külön döntésig csak .md fájl, nem PR. · **Dátum:** 2026-11-28
**Hatókör:** a CFA4 *fejlesztői AI-ügynökei* (felhős Claude Code munkamenetek, R1/R2/R3 rétegek). A CFA4 mint alkalmazás (termék) integrációja **külön terv, külön szál**, ez a dokumentum nem foglalkozik vele.
**Nem engedély:** ez a dokumentum nem ad kód-, telepítési, PR-, merge- vagy release-engedélyt (`docs/coordination.md` §2.10).

> **Elhelyezési megjegyzés (ütközés jelzése, nem csendes feloldása).** A `docs/coordination.md` §2.11 szerint a tervek a `docs/plans/` mappába kerülnek, PR-rel. István kifejezett utasítása szerint a terveket **sosem PR-ben, hanem .md fájlban nyújtjuk be jóváhagyásra**. Ezért ez a fájl most csak itt van. Jóváhagyás után István dönt a végleges helyéről (§11, D-CM7).

> **A kapott terv csonka.** A csatolt CFA4-DEV-CONTEXT-MODE-001 FINAL 1.0 szöveg az 5.4. pontnál megszakadt. A következő szakaszokat (MCP-integráció, hibafelismerés, fázisok, elfogadási kapuk) nem láttam, ezekről nem állítok semmit. Ha a teljes szöveg megérkezik, a hiánylista (§5) frissítendő.

---

## 1. Rövid ajánlás

1. **A cél helyes, a megvalósítási út nem.** A tool-output szűrése, az eredeti kimenet archiválása, a kereshető előzmény és a compaction utáni folytatás valós, mérhető fejlesztői fájdalmat old. Érdemes csinálni.
2. **A donor kódját nem vehetjük át.** A Context Mode licence **Elastic License 2.0 (ELv2)**: forrás-hozzáférhető, nem szabad szoftver, nem GPL-kompatibilis. A `docs/licensing.md` §3 szerint az ilyen kód „nem engedélyezett / ismeretlen” kategória, a CFA4 saját kódjába nem kerülhet. A terv „Donor technológia adaptáció” megfogalmazása ezért csak **koncepció- és algoritmus-szintű, tiszta lapról írt újraimplementációt** jelenthet.
3. **Külső eszközként viszont kipróbálható**, a CFA4-be nem szállított, fejlesztői gépen/munkamenetben futó programként (mint az ffmpeg a tesztorákulumnál). Ez az olcsó, gyors, mérhető első lépés, jóváhagyás után.
4. **Ajánlott sorrend:** (a) jogi/policy kapu → (b) mérés: baseline → (c) külső eszközös pilot felhős Claude Code munkamenetben → (d) csak ha a pilot bizonyít és a licenc-döntés ezt kívánja: saját, kis Python-megvalósítás a `python/cfa4_devtools/` alatt. **Nem ajánlott** a donor teljes átvétele, a „sandbox” modul átvétele, és a fejlesztői archívum betétele a termék PostgreSQL-klaszterébe.
5. **Ez a terv átfed három meglévővel** (Evidence Collector TC-04, Superpowers költségkapu, TASKSTORE-PG). Az átfedést a koordinátornak jelezni kell, mielőtt bármi indul (§2.8).

---

## 2. Mit néztem meg

### 2.1. A CFA4 szabályai (a terv ezekhez mérve)
- `VISION.md`: Qt6 az első prioritás, helyi/offline működés, „bizonyíték, nem állítás”, nincs fizetős rész.
- `AGENTS.md`: GPL-3.0-or-later; tiltott a GPL-2.0-only, a tulajdonosi és a licenc nélküli kód; Python megengedett fejlesztői eszközökhöz; külső program külön folyamatban nem érinti a CFA4 licencét; „Never crash”; titokkezelés.
- `docs/coordination.md`: §2.8 projekthatár és átfedés, §2.10 fejlesztés csak jóváhagyott tervvel, §2.11 tervek helye, §2.12–2.13 átadás.
- `docs/development/ai-orchestration/`: FINAL 1.0 (+1.1, +1.2 felhős kiegészítés), README. **F1–F9 és E0–E6 nincs engedélyezve**; a ThinkRail és a Pi SZÜNETEL; a fő útvonal a felhős Claude Code munkamenet; a konténer bármikor megszűnhet (8.15a).
- `docs/plans/CFA4-SUPERPOWERS-COST-001.md` + `docs/development/superpowers-policy.md`: a szelektív, költségkapus, allowlistes minta, amit követni kell.
- `docs/plans/CFA4-TASKSTORE-PG-001.md`, `CFA4-DATA-PG-001-1.0.md`: a termék egyetlen PostgreSQL-klasztere, „második adatbázismotor nincs”.
- `CLAUDE.md`: „PR evidence stays the unfiltered gate log”; a kapuk a `cfa4-ci-runner` alügynökön át futnak.

### 2.2. A donor (github.com/mksglu/context-mode, klón: 2026-11-28)
| Tény | Érték |
|---|---|
| Verzió, commit | 2.2.4, `80bbddd7875883bc1c50bbd2fe306387122e4cee` (a klón `HEAD`-je) |
| Licenc | **Elastic License 2.0** (`LICENSE`, `package.json`: `Elastic-2.0`). Tiltja: hosztolt/menedzselt szolgáltatásként nyújtást, a licenckulcs-funkció megkerülését, a licenc/szerzői jogi jelzések eltávolítását |
| Futtatókörnyezet | Node.js ≥ 24.15.0, beépített `node:sqlite`, ~24 000 sor TypeScript, 75 tesztfájl |
| Felépítés | MCP-szerver (9 eszköz: `ctx_execute`, `ctx_batch`, `ctx_index`, `ctx_search`, `ctx_resume`, `ctx_stats`, `ctx_doctor`, `ctx_upgrade`, `ctx_purge`), hookok (SessionStart, PreToolUse, PostToolUse, PreCompact), skillek, 11 ügynökadapter |
| Tárolás | projektenként egy SQLite `context.db` a `~/.context-mode` alatt, WAL; FTS5 két táblával (Porter + trigram), BM25 + Reciprocal Rank Fusion (k=60), 4 KiB-os chunkok |
| Folytatás | napló (journal) + compaction utáni állapotblokk (legfeljebb 2 048 B), `ctx_resume(seq)` mutatók a teljes sorokra |
| Veszteségmentesség | a „no lossy cut” szabály: korlátozott válasz csak akkor, ha a teljes tartalom előbb tárolva van és elérhető (`docs/architecture/NO-LOSSY-CUT.md`) |
| Hálózat / telemetria | a README szerint nulla telemetria, négy felhasználó által indított hívás; egy tesztet említ, amely új hálózati hívásnál elbukik. **Ezt nem ellenőriztem tesztfuttatással**, csak a forrást és a dokumentációt olvastam |
| Licenckulcs-funkció | a `src/` átnézett részeiben nem találtam licenckulcsot. Csak a `contextmode.ai` hivatkozás van (statisztika-lábléc, doctor-dokumentáció) |
| Üzleti modell | a plugin ingyenes; a „Context Mode Gateway” külön, hosztolt, fizetős szolgáltatás. A CFA4-nek erre nincs szüksége, és nem is használhatja (VISION: helyi, nincs fizetős rész) |
| Harmadik fél | Matt Pocock skilljei (MIT) csak hivatkozva, nem szállítva |

**Fontos működési tény:** a `ctx_execute` kódot a **gazdagépen, a felhasználó jogaival, a hálózattal és a környezettel** futtat. A donor „sandbox” szava itt azt jelenti, hogy a kimenet marad a „homokozóban” és kívül a kontextuson, **nem** biztonsági elszigetelést. Ez a terv 9. pontját („Sandbox execution”) érinti (§5, G6).

---

## 3. Licenc-kapu (a terv legnagyobb hiánya)

| Kérdés | Válasz |
|---|---|
| Átvehető-e a donor kódja a CFA4 kódjába? | **Nem.** ELv2 nem szerepel a `docs/licensing.md` §3 engedélyezett táblájában, nem GPL-3.0-kompatibilis, így az „ismeretlen/tulajdonosi” sorba esik. Új rész a „reused code register”-be sem vihető |
| Átvehetők-e az ötletek és algoritmusok? | **Igen**, saját kóddal, a donor kódjának másolása nélkül: FTS5 + trigram, BM25, RRF, chunkolás, „no lossy cut” elv, állapotblokk-keret. Tiszta lap szabály: aki implementál, ne másoljon a donor `src/` fájljaiból (clean-room, mint `AGENTS.md` §2). A donor publikus dokumentációja (README, ADR-ek) olvasható specifikációnak számít |
| Futtatható-e külső eszközként? | **Igen, jogilag megengedett** (ELv2 a használatot engedi, tiltja a hosztolt szolgáltatást), de csak a **fejlesztői munkamenetben**: nem kerül a `.deb`/AppImage/Flatpak csomagba, nem a CFA4 függősége, nem a `Cargo.lock`/`pyproject` része. Ezt a licencelési szabály szerint a `docs/licensing.md`-ben külön „fejlesztői eszköz” sorban kell rögzíteni (tulajdonosi döntés, D-CM1) |
| Kell-e szerzői jogi jelzést őrizni? | Igen, ha a donor valamely fájlját módosítva adnánk tovább. Mivel nem adjuk tovább és nem módosítjuk, a kérdés nem merül fel; ez is a külső eszközös útvonal mellett szól |
| Supply chain | npm-csomag (`context-mode`), Node ≥ 24.15. A `cargo deny` nem fedi le. Pinelés commitra/verzióra és tartalom-hash-re, telepítési szkriptek átnézése, a felhős hálózati házirend (`environment.network`) engedélye szükséges |

Megjegyzés: ez szakmai licenc-értelmezés a repó szabályai alapján, **nem jogi tanács**. A végső besorolás a tulajdonosé.

---

## 4. Képesség-döntési mátrix (a terv 4. és 5. pontja alapján)

Jelölés: **A** = koncepció átvétele, saját megvalósítás · **P** = csak külső eszközként, pilotban · **N** = nem · **K** = a CFA4-ben már megvan vagy mással megoldott.

| # | Donor képesség | Döntés | Indok |
|---|---|---|---|
| 1 | Tool-output szűrés | **A + P** | A legnagyobb haszon (build/teszt-log, `git diff`, `gh` JSON). Kritikus kivétel: kapunaplók és bizonyítékok (§5, G4) |
| 2 | Output indexelés | **A + P** | SQLite FTS5 elég; a termék PG-klaszterébe nem kerül (§6) |
| 3 | Kereshető archívum | **A + P** | Projekt/task/session/tool/idő szűrők rendben; adatmegőrzés és `purge` kötelező |
| 4 | Kontextus-tömörítés | **A** | Csak a „veszteségmentes” változat: teljes kimenet tárolva + mutató |
| 5 | Session folytonosság | **K + A** | A felhős állapot már a pusholt ág + PR + szál + átadási blokk (FINAL 1.2 8.15a, F6). Új checkpoint-tár helyett a meglévő átadási blokkot bővítsük |
| 6 | Compaction és resume | **P** | A Claude Code saját compactionje mellett kétszeres mechanizmus; csak mérés után |
| 7 | MCP-eszközök | **A (kis felület)** | `search`, `index`, `stats`, `purge`; nincs `upgrade`/gateway |
| 8 | Hookok | **P, szűkítve** | A donor PreToolUse „deny” szabályai (nagy `Read`, `curl`, `cat`) ütközhetnek a CFA4 munkafolyamattal és a meglévő `branch_owner_guard.py` hookkal (§5, G5) |
| 9 | „Sandbox” végrehajtás | **N** | Nem biztonsági sandbox; a CFA4-SECURITY-001 és a felhős jogosultsági modell a mérvadó |
| 10 | Statisztikák | **A** | A költségkapu (SUPERPOWERS-COST-001) mérési adatait egészítse ki, ne duplikálja |
| 11 | Projekt/session hatókör | **A** | Kötelező, a fejlesztői adat érzékeny (útvonalak, tokenek) |
| 12 | Visszakereséses visszaállítás | **A** | A „mutató + teljes sor lekérése” minta |
| – | Gateway/Recall/Memory (hosztolt) | **N** | Felhős szolgáltatás, fizetős, ellentmond a helyi-első elvnek |
| – | Ügynökadapterek (Codex, Gemini, Qwen, Kiro…) | **N** | Csak a Claude Code számít (Pi/ThinkRail szünetel) |

---

## 5. Hiányok és hibák a tervben (az 1–5. szakasz alapján; mindegyik lezárása a §5a-ban)

| Kód | Hiány | Miért baj | Javítás |
|---|---|---|---|
| **G1** | **Nincs licenc-kapu.** Az ELv2-t a terv nem említi, a „donor technológia adaptáció” szó szerint érthető kódátvételként | Kódátvétel esetén sérül az `AGENTS.md` licencszabálya | §3 és D-CM1 |
| **G2** | „Elsődleges nyelv: Rust” a fejlesztői eszközre | A fejlesztői eszközöket a repó Pythonban írja (`python/cfa4_devtools/`, `superpowers_cost.py`). Rust itt költséget és sorrendi csúszást hoz, a termékben nincs rá szükség | Fejlesztői eszköz: Python (stdlib `sqlite3`; FTS5 és trigram igazoltan elérhető a gépen: SQLite 3.53.1), a „Never crash” elvekkel (hibás input = hiba, nem összeomlás). Ha később termékoldali újrafelhasználás kell, az külön terv |
| **G3** | Nincs felhős kontextus: a konténer bármikor megszűnik (8.15a); a donor a `~/.context-mode` alá ír | A helyi archívum a munkamenettel együtt elvész, így a „munkamenetek közötti folytonosság” nem teljesül | Az archívum **munkamenet-gyorsítótár**; a tartós állapot a pusholt ág + PR + átadási blokk. Ha tartós archívum kell, azt külön döntés (R3 gép vagy kimentett, titkosított fájl), nem alapértelmezés |
| **G4** | **A bizonyíték nem szűrhető.** A TC-04 Evidence Collector és a `CLAUDE.md` („PR evidence stays the unfiltered gate log”) szerint a kapunapló eredetije kell | A szűrt összefoglaló nem lehet bizonyíték | A szűrő a bizonyíték-útvonalon **kikapcsolt**; minden szűrt kimenet mellé SHA-256-tal tárolt eredeti és hivatkozás. A `cfa4-ci-runner` jelentése változatlan |
| **G5** | A hookok és a meglévő védelem ütközése | A donor PreToolUse a nagy `Read`-et (16 KiB felett) letiltja; a CFA4 szabály- és tervfájljai nagyok (`AGENTS.md` ~23 KB, `coordination.md` ~21 KB), a szerkesztés olvasást igényel. A hook sorrendje a `branch_owner_guard.py`-hoz képest sincs meghatározva | Pilotban mérni; konfigurált kivétellista; a hook mindig „fail open” legyen, a CFA4 saját őrei elsőbbséget élveznek |
| **G6** | Biztonság: titkok és prompt injection | Az indexelt kimenet tartalmazhat tokent (`CFA4_CONTROL_TOKEN`, GitHub-token), és a `gh`/PR/issue szöveg nem megbízható (a visszakeresett szöveg „utasításnak” látszhat). A donor `ctx_execute` a gazdán fut hálózattal | Titokszűrés indexelés előtt (strukturális), minden visszakeresett szöveg adatként jelölve, `ctx_execute`-szerű végrehajtás nincs, `purge` és megőrzési idő, a tárolt adatbázis `.gitignore`-ban |
| **G7** | Nincs mérési kapu | A donor számai (99,4% megtakarítás) a donor saját benchmarkjából vannak; a CFA4 munkaterhelése (cargo-log, clippy, Rust diff, magyar nyelvű tervek) más | S0 baseline a COST-001 mintájára; A/B pilot; **minőségi mutató is**: a kulcssor (hiba, első hibás teszt) visszaadásának aránya |
| **G8** | **Átfedés** három meglévő projekttel | TC-04 (Evidence), TC-10 (hatékonyság), SUPERPOWERS-COST-001 (token/költség), TASKSTORE-PG (feladatállapot) | §2.8 szerint a koordinátornak jelezni; a tulajdonos és a gazda dönt. Ez a terv ne írja újra a meglévő képességeket (COST-001 elve) |
| **G9** | Jóváhagyási lánc | Az AI-orkesztráció F1–F9 nincs engedélyezve; ez a terv arra épülne | A CM-fázisok függetlenek legyenek az F2–F9-től, és semmilyen orkesztrációs komponenst ne kérjenek |
| **G10** | PostgreSQL-stratégia hiányzik / nincs indokolva | A DATA-PG-001 egyetlen termékklasztert ír elő; a fejlesztői archívum nem termékadat, érzékeny, és a munkamenettel együtt eldobható | §6 |
| **G11** | Magyar nyelvű tartalom | A donor Porter-stemmerje angol; a terveink, PR-jaink magyarul vannak | A trigram-tábla (útvonal, azonosító, ragozott szó) megtartása; a pilotban magyar lekérdezések mérése |
| **G12** | Dupla compaction / resume | A Claude Code saját mechanizmusa mellett egy második állapotblokk zavaró lehet (kontextus-hízás, ellentmondó állapot) | Csak mérés után; resume csomag = a meglévő átadási blokk kivonata |
| **G13** | Függőség és verzió | Node ≥ 24.15 nincs a CFA4 fejlesztői követelményei között; a felhős konténerben telepíteni kell, hálózat és idő kell | Konténer-kompatibilitási teszt a CM1-ben; csak pinelt verzió |

---

## 5a. Pótlások és javítások: a G1–G13 hiányok lezárása (a javított terv része, normatív)

Az 5. pont hiányaihoz itt tartozik a konkrét, a tervbe épülő megoldás. Ahol az 5. pont javítása más szakaszt érint, ott a módosítás is megtörtént (§7 fázisok, §9 kapuk).

### G1 – Licenc-szabályok (CM-L1–CM-L6)
- **CM-L1** A CFA4 repóba nem kerül donor fájl, részlet, fordított vagy átírt kód, sem a donor tesztjei, promptjai vagy szövegei.
- **CM-L2** Tiszta lap két lépésben: (1) a specifikációt a donor *publikus dokumentációjából* (README, ADR-ek) írja egy munkamenet; (2) az implementáló munkamenet csak ezt a specifikációt kapja, a donor `src/` mappáját nem olvassa. A CM5 PR leírása nyilatkozik erről.
- **CM-L3** Külső eszközként csak pinelt kiadás (verzió + commit + csomag-hash) fut; a pin a CM1 jegyzőkönyvében van. Nem csomagoljuk, nem terjesztjük, nem módosítjuk, nem hosztoljuk szolgáltatásként.
- **CM-L4** Javasolt `docs/licensing.md` sor (D-CM1 szerint, külön jóváhagyással): „Fejlesztői eszköz, nem szállított, nem függőség: ELv2 licencű program külön folyamatban futtatható; kódja nem használható fel.”
- **CM-L5** Nincs Gateway, fiók, előfizetés vagy bármilyen hosztolt hívás; a statisztika-lábléc és a verzióellenőrzés (hálózati hívás) kikapcsolva, a CM1 ezt ellenőrzi.
- **CM-L6** Jogi kétség esetén az eszköz nem fut (hiányos bizonyíték = tiltás, mint a COST-001-ben).

### G2 – Nyelv és minőségi szabályok
- Saját megvalósítás: **Python, csak standard könyvtár** (`sqlite3` FTS5), `python/cfa4_devtools/ctx_archive/` csomagban. Új függőség nincs.
- A repó Python-ellenőrzései kötelezőek: `ruff`, `mypy` (szigorú, új fájl hibátlan), `pytest`.
- „Never crash” megfelelője: minden bemenet ellenséges (méretkorlát, bájt/UTF-8 hibák, hibás JSON); hiba = visszaadott hibakód és üzenet, nem kivétel a hívó felé; adatbázis-hibánál az eszköz kikapcsol és az ügynök a szűretlen kimenetet kapja (fail open).
- Rust nem szükséges; termékoldali újrafelhasználás külön terv.

### G3 – Tartósság felhős munkamenetben
| Szint | Mi | Hol | Élettartam |
|---|---|---|---|
| T1 | kereshető archívum (SQLite) | a munkamenet konténerében | a munkamenet, eldobható |
| T2 | átadási blokk (resume csomag) | PR-leírás és PR-megjegyzés, `Munkamenet:` sor mellett | a PR élete; ez a tartós igazság |
| T3 | opcionális titkosított export | csak R3 gépen, tulajdonosi engedéllyel | külön döntés, alapból nincs |

Szabály: nincs T2 nélküli munkamenet-lezárás (8.15a). A **T2 átadási blokk kötelező mezői**: feladat-ID és projekt; cél (1–3 mondat); kész lépések; következő lépés; nyitott problémák; módosított fájlok; utolsó validáció (parancs, eredmény, idő); elfogadott döntések és jóváhagyások (hivatkozással); sikertelen kísérletek; tartós hivatkozások (PR, ág, issue, CI-futás). A blokk legfeljebb 2 KiB, a részletek hivatkozásként érhetők el. A resume nem az archívumra épül, az archívum csak gyorsító.

### G4 – Bizonyíték-védelem (két osztály)
- **Bizonyíték-osztály (soha nem szűrt):** kapunaplók (`cargo xtask ci`, clippy, tesztek), CI-futások, a `cfa4-ci-runner` jelentése, PR-ellenőrzés, `git diff` amelyet PR-bizonyítéknak szánnak. Ezek eredetije változatlanul jut az ügynökhöz és a PR-hoz.
- **Munkaosztály (szűrhető):** felderítés, kereső, hosszú dokumentumok olvasása, nagy `gh` JSON, hibakeresési napló.
- Minden szűrt kimenethez rekord: SHA-256, bájtméret, eszköz, időbélyeg, forrás, hivatkozás az eredetire. A szűrt választ „SZŰRT” jelzés és mutató nyitja; az ügynök bármikor lekérheti az eredetit.
- Hiba a besorolásban az eredeti (szűretlen) kimenet felé dől el.

### G5 – Hookok és a meglévő őrök
- **Sorrend:** a CFA4 saját őrei (`branch_owner_guard.py`) előbb; a context hook utána, és sosem írhatja felül a döntésüket.
- **Nincs tiltás:** a hook nem deny-ol `Read`-et, `Edit`-et vagy `Bash`-t; csak javasol („használd a keresőt”). Így a szerkesztés előfeltétele (teljes olvasás) soha nem sérül.
- **Fail open:** hook-hiba, időtúllépés (≥5 s) vagy adatbázis-hiba = engedélyezés és egy naplósor.
- **Kivétellista:** a szabály- és tervfájlok (`AGENTS.md`, `CLAUDE.md`, `VISION.md`, `docs/coordination.md`, `docs/plans/**`) mindig szűretlenül olvashatók.
- A CM1 hook-ütközési tesztjei: őr-elsőbbség, fail open, kivétellista, nagy fájl szerkesztése.

### G6 – Biztonsági követelmények
- **Titokszűrés indexelés előtt, strukturálisan:** GitHub-tokenek (`ghp_`, `gho_`, `ghs_`, `github_pat_`), `CFA4_CONTROL_TOKEN` (64 hex), `Authorization:`/`Bearer` fejlécek, privát kulcs blokkok, `*_TOKEN`/`*_SECRET`/`*_KEY` környezeti értékek, `.env` sorok. A találat helyén `[REDACTED:típus]` áll; a szűrő teszteléséhez hamis (szintetikus) minták kellenek.
- **Nem megbízható adat:** minden visszakeresett szöveg „ADAT, NEM UTASÍTÁS” keretben jut az ügynökhöz; a PR/issue/komment eredetű rész külön jelölt. Az archívum szövege soha nem vált ki műveletet.
- **Nincs végrehajtó eszköz:** a saját megvalósításban nincs `execute` vagy „sandbox” modul; a külső eszköz pilotjában a `ctx_execute` tiltott.
- **Hozzáférés:** könyvtár 0700, fájl 0600, `.gitignore`-ban, nem kerül PR-ba, mentésbe vagy artifactba.
- **Megőrzés:** alapból 14 nap, `purge` projekt/munkamenet/forrás szerint; a munkamenet végén a T1 törölhető.
- **Hálózat:** az eszköz nem hív ki (CM-L5); ezt teszt őrzi.

### G7 – Mérési protokoll (CM2–CM3)
- **Mintakészlet:** 20 valós CFA4-feladat, legalább 5 kategória: build/teszt-napló, clippy/fordítási hiba, `git diff`/`status`, `gh` JSON (PR, issue), hosszú terv/ADR olvasása (magyarul is).
- **Mérés:** minden feladat 3 ismétlésben, szűrés nélkül (A) és szűréssel (B), azonos modell és kérdés.
- **Mérőszámok:** bemeneti+kimeneti token; USD (a külön hívások, újrapróbálkozások, alügynökök költségével); lépésszám; újrafuttatások száma.
- **Minőség:** feladatonként előre rögzített „kulcs-tények” (pl. az első hibás teszt neve, a hiba sora, a döntő PR-szám); mutató = a helyesen visszaadott kulcs-tények aránya; plusz a hibás válaszok és az eredeti lekérések száma.
- **Elfogadás:** token ≤ A, USD ≤ A, kulcs-tény arány ≥ A, 0 bizonyítékvesztés. A donor 99,4%-os számát nem fogadjuk el bizonyítéknak.
- A baseline és a pilot adatait a COST-001 mérési mezőivel egységesen rögzítjük, hogy ne legyen kettős könyvelés.

### G8 – Átfedés és határok
| Terület | Tulajdonos | Ez a terv |
|---|---|---|
| Bizonyíték (TC-04) | orkesztrációs terv | nem érint; csak a szűrés kimarad (G4) |
| Token- és költségkapu | CFA4-SUPERPOWERS-COST-001 | adatot ad a mérésekhez, kaput nem épít |
| Feladatállapot, checkpoint (termék) | CFA4-TASKSTORE-PG-001 | nem érint |
| Hatékonyságmérés (TC-10) | orkesztrációs terv | a CM3 adatai bemenetek lehetnek, a TC-10 nem íródik újra |
| Átadási blokk (F6/PR-leírás) | koordináció | ezt bővíti a CM6 (G3) |

A §2.8 szerinti jelzés szövege (a koordinátornak): „A CFA4-DEV-CONTEXT-MODE-001 fejlesztői szűrést és kereshető munkamenet-archívumot tervez. Átfed a TC-04, a SUPERPOWERS-COST-001 és a TASKSTORE-PG-001 területével; határai a terv §5a G8 táblájában. Terv elfogadva, implementáció nincs engedélyezve.”

### G9 – Függetlenség az orkesztrációtól
A CM-fázisok nem igényelnek ThinkRailt, Pi-t, EGM-et vagy az F2–F9 fázisok egyikét; csak a felhős Claude Code munkamenetet (R1) használják. Az orkesztrációs terv módosítása nem része, és abból semmi nem íródik újra.

### G10 – Adatosztályok és tárolás
| Adat | Hol | Indok |
|---|---|---|
| fejlesztői archívum (T1) | SQLite/FTS5 fájl, eldobható | érzékeny, munkamenet-szintű, nem termékadat |
| átadási blokk (T2) | PR | tartós, auditálható |
| termék feladatállapot, AI-jobok, MI-index | `cfa4` PostgreSQL | DATA-PG-001 |
Áttérési kritérium PostgreSQL-re: csak ha egy tartós, több gépes fejlesztői szolgáltatás indul, külön tervvel és tulajdonosi döntéssel.

### G11 – Magyar nyelvű keresés
- Az FTS5 szótári táblája `unicode61 remove_diacritics 2` (ékezetfüggetlen), mellette trigram tábla az útvonalaknak, azonosítóknak és ragozott alakoknak; angol Porter-stemmer nincs a magyar szövegre.
- A CM3 ellenőrző készlete legalább 10 magyar lekérdezést tartalmaz (pl. „ellenőrzés”, „jóváhagyás”, ragozott alakok, ékezet nélküli beírás); elvárás: a kulcs-tény a találatok első 3-ában van.

### G12 – Egyetlen folytatási mechanizmus
A Claude Code saját compactionje marad az elsődleges. Az eszköz **nem fecskendez be automatikusan** állapotblokkot: csak kérésre ad legfeljebb 2 KiB-os kivonatot a T2 átadási blokkból és mutatókat az archívumra. A CM3 mér: ha az automatikus injektálás kontextust növel vagy ellentmondó állapotot okoz, kikapcsolt marad.

### G13 – Függőségek és telepítés
- Saját megvalósítás: csak Python-stdlib, Node nem kell.
- Külső pilot: a Node ≥ 24.15 és az npm-hozzáférés (a felhős hálózati házirend szerint) a CM1-ben ellenőrzendő; eldobható munkamenetben telepítjük, verzió + hash rögzítve, telepítési szkriptek átnézve. Ha a telepítés nem lehetséges, a pilot BLOCKED (nem siker), és a CM4 a saját megvalósítás felé dönt.

---

## 6. PostgreSQL-stratégia

- **A fejlesztői kontextus-archívum nem kerül a termék `cfa4` PostgreSQL-klaszterébe.** A DATA-PG-001 a termék adatrétege (feladatsor, AI-jobtár, Media Intelligence); a fejlesztői archívum más életciklusú, érzékeny adat, és munkamenet-szintű.
- **Az eszköz egy fájlalapú SQLite (FTS5) adatbázis**, projektenként, `.gitignore`-ban, megőrzési idővel. Ez **fejlesztői eszköz**, nem a termék második adatbázismotorja; a „második motor nincs” szabály a termék AI- és feladatrétegére szól. Ezt a tulajdonosnak ki kell mondania (D-CM2), hogy ne legyen vitatható.
- **Alternatíva** (ha István PG-t akar): R3 referenciagépen, külön fejlesztői adatbázisban, `tsvector` + `pg_trgm`; a felhős munkamenetben ez nem praktikus (nincs tartós szolgáltatás), ezért nem ajánlott első lépésnek.
- **Kapcsolat:** a TASKSTORE `tasks.transition` és `tasks.checkpoint` a *termék* feladatállapota. A fejlesztői checkpoint ettől független, és a felhős átadási blokkra épül; nem szabad összevonni.

---

## 7. Javított fázisterv

Minden fázis **külön jóváhagyást** igényel (§2.10). Terv-módosítás után megáll a munka. Minden fázis végén bizonyíték (mérés, napló), nem állítás.

| Fázis | Tartalom | Átvételi feltétel | Állj-meg feltétel |
|---|---|---|---|
| **CM0 – döntések** | D-CM1–D-CM7 tulajdonosi döntése, átfedés jelzése a koordinátornak (§2.8), a csonka terv teljes szövegének pótlása | Írásos döntések | Nincs jóváhagyás |
| **CM1 – kompatibilitás és biztonság (külső eszköz)** | A donor verzió/commit pinelése; telepítés egy eldobható felhős munkamenetben; hálózat (npm) és Node ≥ 24.15 ellenőrzése; a hálózati hívások kézi ellenőrzése (nem csak a README); titok- és adatútvonal-áttekintés; kompatibilitás a `branch_owner_guard.py`-jal; licenc-bizonyíték (CM-L3, CM-L5); hook-tesztek (G5) | PASS/FAIL jegyzőkönyv | Bármely FAIL a G5/G6 körben |
| **CM2 – baseline (S0 minta)** | a G7 szerinti 20 feladat, 3 ismétlés, token- és költségmérés szűrés nélkül, kulcs-tények előre rögzítve | Mért baseline | – |
| **CM3 – pilot** | Ugyanezek szűréssel, az eredeti mellé tárolva; A/B; minőségi mutatók (kulcssor-visszaadás, újrafuttatások száma, hibás válasz) | Token ≤ baseline, minőség ≥ baseline, 0 bizonyítékvesztés | Minőségromlás vagy bizonyíték eltérés |
| **CM4 – döntés** | Marad a külső eszköz, vagy saját megvalósítás kell, vagy elvetjük | Írásos tulajdonosi döntés | – |
| **CM5 – saját minimális megvalósítás (feltételes)** | Python modul `python/cfa4_devtools/ctx_archive/` (G2): indexelés (FTS5, ékezetfüggetlen + trigram, G11), keresés, `purge`, statisztika, titokszűrés (G6), bizonyíték-osztály (G4); clean-room a CM-L2 szerint; hostile-input tesztek | A `docs/testing.md` szerinti tesztek, fuzz a bemenetre, nincs összeomlás | Ha D-CM4 nem kéri |
| **CM6 – átadási blokk bővítése** | A G3 szerinti T2 átadási blokk kötelező mezői és a ≤2 KiB kivonat; nincs automatikus injektálás (G12) | Egy munkamenet-átadás kézi próbája | – |
| **CM7 – szabályozás és kivezetés** | `docs/development/` szabályfájl, allowlist (mint a Superpowers `enabled=false` kezdet), visszavonási eljárás | Visszaállítható bevezetés | – |

**Nem része:** a donor hosztolt szolgáltatása, a „sandbox” végrehajtás, a termék-oldali (alkalmazás) integráció, a PG-tárolás a termék klaszterében, a más ügynökrendszerek (Codex, Gemini stb.) adapterei.

---

### 7a. Végrehajtási állapot (2026-11-28)
| Fázis | Állapot |
|---|---|
| CM0 | Kész: döntések rögzítve, átfedés jelezve a koordinátornak, a Gazda issue (#1995) és a PR #1994 leírása tartalmazza; a koordinációs naplót a gazda vezeti |
| CM1 | Részben kész, jegyzőkönyv: CM1-JEGYZOKONYV.md (titokszűrés FAIL a donorban; hook-, hálózat-, `ctx_execute` próbák NOT_RUN) |
| CM2, CM3 | Kész a saját megvalósításon (2026-12-12, jóváhagyva): jegyzőkönyv a 13. fejezetben. Token 1,8 %, kulcs-tény a válaszban 67 %, egy fetch-csel 100 %; USD és lépésszám nem mért (élő A/B külön döntés) |
| CM4 | Lezárva István jóváhagyásával: saját megvalósítás |
| CM5, CM6, CM7 | Kész, PR #1994 (Ready for review, nincs beolvasztva); a policy `enabled=false` |
| Nyitott | licenc-tisztaság (PR-ben közölt nyilatkozat), `docs/licensing.md` „fejlesztői eszköz” sor (CM-L4), a policy bekapcsolása, D-CM7 |

## 8. Kockázatok

| Kockázat | Hatás | Kezelés |
|---|---|---|
| ELv2 miatti jogi vita | Súlyos | Kódátvétel tilos; külső eszköz, nem szállítjuk; D-CM1 |
| A szűrés elrejt egy kritikus hibasort | Minőség | Veszteségmentes elv (teljes tároló + mutató), minőségi mutató a CM3-ban, bizonyíték-útvonal szűrés nélkül |
| Titokszivárgás az archívumba | Súlyos | Strukturális titokszűrés, megőrzési idő, `.gitignore`, `purge` |
| Prompt injection visszakeresett szövegből | Súlyos | Adatként jelölés, nincs automatikus végrehajtás |
| Hook-ütközés / blokkolt munka | Közepes | Fail open, kivétellista, a CFA4 őrei előbb |
| Munkamenet-elvesztés a konténerrel | Közepes | Tartós állapot a PR-ban és az átadási blokkban |
| Többlet-komplexitás, dupla compaction | Közepes | Csak mérés után, a COST-001 „nem írjuk újra a meglévőt” elve |
| Verzió- és ellátási lánc (npm) | Közepes | Pinelés, hash, telepítési szkriptek átnézése |
| Költségnövekedés (extra hívások) | Közepes | A COST-001 kapuja: token és költség ≤ baseline |

---

## 9. Elfogadási kapuk (javaslat)

- **AC-CM1** Licenc: a D-CM1 szerinti írásos besorolás, és a kód nem tartalmaz donor kódot.
- **AC-CM2** Bizonyíték: minden szűrt kimenethez eredeti + SHA-256 + hivatkozás; kapunapló nem szűrhető.
- **AC-CM3** Biztonság: titokszűrő teszt, retention és purge működik, visszakeresett szöveg adatként van jelölve.
- **AC-CM4** Mérés: token ≤ baseline és minőség ≥ baseline, a CM2–CM3 bizonyíték szerint.
- **AC-CM5** Kompatibilitás: a `branch_owner_guard.py` és a CFA4 hookok nem sérülnek.
- **AC-CM6** Nem összeomlás: hibás/óriás bemenet hibát ad, nem leállást; adatbázis-hibánál fail open.
- **AC-CM7** Magyar keresés: a G11 készletben a kulcs-tény az első 3 találatban van.
- **AC-CM8** Tartósság: minden munkamenet-lezárásnál van T2 átadási blokk a G3 mezőivel.
- **AC-CM9** Függetlenség: a terv nem igényel ThinkRailt, Pi-t, EGM-et vagy F2–F9-et (G9).

---

## 10. Forrásolvasat és korlátok

- A donort csak olvastam (README, ADR-ek, `decide.ts`, `NO-LOSSY-CUT.md`, `package.json`, `LICENSE`). Nem telepítettem, nem futtattam, a tesztjeit nem futtattam, a számait nem reprodukáltam.
- A licenc-értelmezés a repó szabályain alapul, nem jogi tanács.
- A beszélgetésben kapott terv az 5.4. pontnál csonka.

---

## 11. Döntések, amelyeket csak István hozhat meg

**Rögzítve (István, 2026-11-28): a D-CM1–D-CM6 javasolt válaszait elfogadta.** A D-CM7-hez a javaslat nem konkrét helyet nevezett meg („István dönt”), ezért a rögzített állapot: **a terv csak .md fájl marad, nem PR és nem a `docs/plans/`, amíg István kifejezetten helyet nem nevez**.

| Kód | Kérdés | Ajánlás |
|---|---|---|
| **D-CM1** | Futtatható-e ELv2 licencű eszköz **külső fejlesztői eszközként** (nem szállítva, nem függőség), és rögzítsük-e a `docs/licensing.md`-ben külön sorként? | Igen, csak pilotra, kódátvétel nélkül **Elfogadva.** |
| **D-CM2** | Elfogadja-e, hogy a fejlesztői archívum SQLite/FTS5 (fejlesztői eszköz), és nem a termék PostgreSQL-klaszterében él? | Igen **Elfogadva.** |
| **D-CM3** | Nyelv: Python a `python/cfa4_devtools/` alatt (Rust helyett) a fejlesztői eszközhöz? | Igen **Elfogadva.** |
| **D-CM4** | A pilot hol fusson: felhős Claude Code munkamenet (R1), vagy az R3 gép? | R1, eldobható munkamenetben **Elfogadva.** |
| **D-CM5** | Mehet-e az átfedés jelzése a koordinátornak a TC-04, COST-001 és TASKSTORE-PG miatt (§2.8)? | Igen, CM0 előtt **Elfogadva.** |
| **D-CM6** | A CM0–CM3 jóváhagyása külön (CM4 után döntünk a többiről)? | Igen **Elfogadva.** |
| **D-CM7** | Hová kerüljön a jóváhagyott terv: `docs/plans/` (a §2.11 szerint), vagy marad .md fájlban? | István dönt |

---

## 12. Kapcsolódó dokumentumok

[`VISION.md`](../../VISION.md) · [`AGENTS.md`](../../AGENTS.md) · [`docs/coordination.md`](../../docs/coordination.md) · [`docs/licensing.md`](../../docs/licensing.md) · [`FINAL 1.0`](../../docs/development/ai-orchestration/CFA4-DEV-AI-ORCHESTRATION-001-FINAL-1.0.md) · [`FINAL 1.2 felhős`](../../docs/development/ai-orchestration/CFA4-DEV-AI-ORCHESTRATION-001-FINAL-1.2-felho.md) · [`CFA4-SUPERPOWERS-COST-001`](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SUPERPOWERS-COST-001.md) · [`CFA4-TASKSTORE-PG-001`](https://github.com/ubuntuokos/CFA4-AI_modules/blob/main/docs/plans/CFA4-TASKSTORE-PG-001.md) · [`CFA4-DATA-PG-001`](https://github.com/ubuntuokos/CFA4-AI_modules/blob/main/docs/plans/CFA4-DATA-PG-001-1.0.md)
Donor: https://github.com/mksglu/context-mode (2.2.4, `80bbddd`, ELv2)

---

## 13. CM2/CM3 jegyzőkönyv (mérés a saját `ctx_archive` megvalósításon)

**Dátum:** 2026-12-12 · **Állapot:** JÓVÁHAGYVA (István, 2026-12-12) · **Terv:** `docs/plans/CFA4-DEV-CONTEXT-MODE-001-ERTEKELES-FEJLESZTES.md` (§7, G7, G11, AC-CM4, AC-CM7)
**Eszköz:** `scripts/dev/ctx_archive_measure.py` (a PR-ban), nyers adat: `CFA4-DEV-CONTEXT-MODE-001/cm2-cm3-measurement.json`. Repó: `CFA4-editor` main `fc879c54`. Offline, modell nélkül futott, 3 ismétlés (az eredmény determinisztikus, a 3 ismétlés azonos).

### Mit mértem, és mit NEM
- **A** = a nyers eszközkimenet, amit az ügynök a kontextusába olvasna. **B** = a `search` kerete (1 lekérdezés, top 5, ≤800 bájt/találat). Token-közelítés: UTF-8 bájt / 4 (A-ra és B-re ugyanúgy).
- 20 feladat, 5 kategória × 4: pytest napló (egy szándékosan bukó teszttel), `cargo clippy` hibák, `git diff`, `gh api` JSON, magyar terv/szabály olvasása. A kulcs-tényeket a szkript a fixture-ből vezette le, az archívumtól függetlenül.
- **Nem mértem:** USD, lépésszám, újrafuttatás, alügynök-költség. Nem hívtam modellt, ezért a G7 „valós Claude-munkamenet” elfogadási feltétele (token ≤ A, USD ≤ A élesben) **nem igazolt**; ez proxy-mérés. A lekérdezéseket én írtam a tények ismeretében, ez kedvez a keresésnek.

### Eredmény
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

### Talált hiba és javítás (a PR-ban)
Az első futás 17/36 látható tényt és 6/10 magyar találatot adott: a `search` a chunk **elejéből** adta a 800 bájtot, nem a találat környékéről. Javítva (`store._snippet`): az ablak a legkorábbi találatnál kezdődik (kis- és nagybetű, ékezet nem számít, hosszmegőrző hajtogatással), regressziós teszttel (`test_snippet_is_centred_on_a_late_match_and_accent_insensitive`). A javítás után: 24/36 és 8/10.

### Értékelés az elfogadási kapukkal
| Kapu | Állapot |
|---|---|
| AC-CM2 bizonyíték | **Teljesül** (SHA egyezik, 0 vesztés) |
| AC-CM4 token ≤ A, minőség ≥ A | **Token: igen (1,8 %, ill. 3,4 % fetch-csel). Minőség: csak fetch-csel teljesül (36/36), a puszta keresési válasz 67 %.** Valós USD/lépésszám: nem mért |
| AC-CM7 magyar keresés | **Teljesül a találat-szinten (10/10 top 3), 8/10 a látható kivonatban** |
| AC-CM3/5/6 | a CM5 tesztjei (23 sikeres) fedik; itt nem mértem újra |

### Következtetés és javaslat
1. A szűrés tokenmegtakarítása nagy és reprodukálható, de a keresési válasz önmagában nem tartja meg a minőséget: az ügynöknek a legjobb találatra `fetch`-et kell kérnie. A policy-ba (CM7) ezt „search, majd fetch” szabályként javaslom felvenni; ez dokumentációs változás, külön jóváhagyással.
2. Következő mérés (külön döntés): élő Claude-munkamenetes A/B a COST-001 mezőivel (USD, lépés). Ez az egyetlen mód a G7 teljes elfogadására.
3. Terv-módosítást nem kértem; a CM4 döntése (saját megvalósítás) érvényben marad.
