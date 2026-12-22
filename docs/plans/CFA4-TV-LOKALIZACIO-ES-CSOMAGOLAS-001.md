# CFA4-TV-LOKALIZACIO-ES-CSOMAGOLAS-001 – A TV-tervek fordítási és terjesztési csomag-pótlása

> **RÉSZBEN FELVÁLTVA (2026-12-19 összevetés, JÓVÁHAGYVA, István, 2026-12-19):** az általános (nem TV-specifikus) fordítási és csomagolási szabályok a `CFA4-FINAL-PLAN` 18. szakaszának 18.1 alszakaszába (L-9…L-19) kerülnek közös szabályként; ez a fájl a **TV-alkalmazást** tartja meg (TV-szószedet, `tv.*` névtér, QC-/validátor-jelentés, `cfa4-ingest`, TV-profilok, TV kiadásgate-sorok). Az alább „Felváltva” jelölt bekezdések tartalma megmarad, de a közös szabály érvényes; ütközésnél a 8. fejezet táblája dönt. Törlés nincs.

> **Állapot: JÓVÁHAGYVA (István, 2026-12-19: „jóváhagyom mehet”).** A fejlesztés a fázisok kapui szerint indulhat. A dokumentum címe a hivatkozás. Terv, nem PR (R1.14a).
> **Dátum:** 2026-12-19 · **Érintett tervek:** CFA4-TV-EDITING-STUDIO-001 (összevetés és javaslat), CFA4-TV-INGEST-RUNDOWN-001, CFA4-TV-RUNDOWN-STORY-RS-G1-001, CFA4-TV-REPO-ALLAPOT-ES-POTLAS-001, CFA4-AI-MODULES-TERVMEGFELELES-001.
> **Vizsgált repók:** CFA4-editor, CFA4-sdk, CFA4-AI_modules (olvasás; a main-hez senki nem nyúl).

## 1. Eredmény röviden

**Mindkét terület hiányos a TV-tervekben.**

- **Fordítás:** a TV-tervek egyetlen helyen sem tárgyalják a fordítást. Egyik TV-terv sem említi az `i18n/`-t, a `tl!`-t, a nyelvi katalógust vagy a nyelvválasztót. Az új TV-szövegek (QC, ingest, csomag-validátor, rundown) így honosítás nélkül készülnének el.
- **Csomagolás:** a TV-tervek csak az A-terv platformsorát idézik („deb/Flatpak/AppImage/tar”, 22. sor) és a kiadásgate-et (26. sor). Nincs lépés arra, hogy az új TV-összetevők (`cfa4-qc` bővítés, `cfa4-ingest`, csomag-validátor, BacklotHub rundown-modul, profilok) bekerüljenek a csomagokba, és hogy ezt a kiadásgate ellenőrizze.

## 2. Fontos pontosítás: a repó nem Qt Linguistet használ

Az előzetes keresés Qt Linguist-fájlokat (`.ts`/`.qm`, `lupdate`/`lrelease`) feltételezett. **A repóban ilyen nincs, és szabály tiltja a második rendszert.**

| Tény | Forrás |
|---|---|
| Minden fordítás a top-level `i18n/<nyelv>.tsv`-be kerül; máshol nincs fordítási könyvtár | AGENTS.md R5.8; `docs/rules/platform.md` (tulajdonosi döntés, 2026-11-09) |
| Formátum: `context<TAB>forrás<TAB>fordítás`, a fejléc az `es.tsv`-ben van; egy katalógus egy nyelvre, az egui és a Qt6 GUI közösen használja | `python/cfa4_qt/i18n.py`, `docs/localization-parity.md` |
| Rust oldalon `tl!("…")` / `tlf!("…{name}", name)`; a registry-nevek (parancsok, effektek, panelek) kirajzoláskor fordítódnak | `docs/localization-parity.md` |
| Teszt bukik, ha egy `tl!` literál, menücímke vagy registry-név nem szerepel a spanyol katalógusban; a `zh-cn` ugyanígy; a többi nyelv „nem kötelező, de nem lehet bennük spanyol nélküli bejegyzés” | `docs/localization-parity.md` |
| Magyar: teljes mindkét felületen (`hu.tsv`); 34 katalógus a repóban | `i18n/`, parity-dokumentum |
| Csomagolás: az `package.sh` a katalógusokat a csomagba másolja (`cfa4_qt/i18n`), hiányzó katalógus esetén az angol forrásszöveg látszik | `python/cfa4_qt/i18n.py` |
| Motorhibák, vezérlőcsatorna, CLI és MCP üzenetei angolok maradnak | `docs/localization-parity.md` |

**Következmény:** a koordinátori feladat `.ts`/`.qm`/`lupdate`/`lrelease` elemei **nem pótolandók**, mert a meglévő TSV-rendszer tiltja őket (R5.8, R0.2). A pótlás a TSV-rendszerre épül. Ha a tulajdonos mégis Qt Linguist bevezetését akarja, az új tulajdonosi döntés és külön terv.

**Csomagolási pontosítás:** a `docs/releasing.md` a jelenlegi állapotban aarch64 és riscv64 csomagot is említ. Ez ellentmond az R5.1-nek (egyetlen cél: Linux x86_64). A meglévő történeti kód auditált átdolgozásig maradhat, de a TV-munka erre **nem építhet**, és a TV kiadásgate csak az x86_64 csomagokat ellenőrzi. Az átdolgozás nem ennek a tervnek a feladata.

## 3. Mi hiányzik pontosan

### 3.1 Fordítás

| # | Hiány | Hol keletkezik |
|---|---|---|
| L1 | Nincs szabály arra, hogy a TV-funkciók Qt6-szövegei `i18n/*.tsv`-be és magyarul is elkészülnek | TV-F1…F5, RS-G1…G5, IN-1… felületi lépések |
| L2 | A QC-jelentés emberi szövege (szabály címe, magyarázat, javasolt teendő) nincs honosítva; a gépi azonosító és a hibakód viszont stabil, nem fordítható | `cfa4-qc` bővítés (TV-F1), csomag-validátor (TV-F2) |
| L3 | Nincs döntés arról, hogy a jelentés fájlja (JSON/Markdown) angol marad-e, vagy a megjelenítés fordít | QC-jelentés, csomag-ítélet |
| L4 | Az ingest- és rögzítő-állapotok, karantén- és hibaüzenetek honosítása nincs tervezve | `cfa4-ingest` (IN-1, IN-2), TV-F3 |
| L5 | A rundown/story felület (BacklotHub, 27. lépcső) nem említi a fordítást; a BacklotHub Python-kódja nem használja a közös katalógust, csak a Qt6 panel | RS-G1…G5, `python/cfa4_backlothub` |
| L6 | A TV-szakszavak magyar szójegyzéke (rundown, story, ingest, karantén, growing media, tartalék/fallback, QC-szabály, severity) nincs rögzítve | minden TV-felület |
| L7 | Paritás-ellenőrzés a TV-szövegekre nincs a kapuban (a spanyol-kötelező teszt a `tl!`-ra működik, a Python-oldali `tr`-hívásokra és a BacklotHub-szövegekre nem biztos) | `python/tests`, i18n-teszt |
| L8 | A HTE (CFA4-HUNGARIAN-TRANSLATION-ENGINE-001) viszonya a TV-szövegekhez nincs kimondva: a HTE médiatartalom (felirat) fordítására való, **nem** a felület katalógusának gépi töltésére | HTE 1.1 §1 |

### 3.2 Csomagolás

| # | Hiány | Hol keletkezik |
|---|---|---|
| P1 | A TV-összetevők csomagba kerülése nincs tervezve: új bináris(ok) (`cfa4-ingest`), profilfájlok (`broadcast-*` TOML), szabálykatalógus, sablonok | `packaging/linux/package.sh`, `nfpm.yaml` |
| P2 | A nyelvi katalógusok csomagba kerülése már működik, de nincs kapu, amely a TV új szövegei miatti hiányt vagy a csomagolt katalógus eltérését ellenőrzi | `package.sh`, `i18n.py` |
| P3 | BacklotHub (Python, szerkesztőfolyamaton kívül, R5.4a) telepítése és csomagolása a TV rundown-modullal nincs tervezve: melyik csomagba, milyen függőségekkel (`--require-hashes`) | RS-G1…G5 |
| P4 | Formátumonkénti eltérések (deb / AppImage / tar / Flatpak) nincsenek feltérképezve a TV-összetevőkre: ingest-figyelő jogosultság, mappák elérése Flatpakban, külső media-mappák, DeckLink (külön szál) | `docs/decklink.md` mintájára |
| P5 | Verziózás: a TV-profilok és a QC-jelentés sémája saját verziót kap-e, és hogyan kapcsolódik a CFA4-verzióhoz (`cargo xtask version`) | TV-F1, TV-F2 |
| P6 | Aláírás és ellenőrzés: `SHA256SUMS.txt` megvan; TV-profilcsomag és szabálykatalógus integritása nincs kimondva | `docs/releasing.md` |
| P7 | A kiadásgate (A-terv 26. sor) nem tartalmaz TV-pontot: telepített csomagból QC-futtatás, csomag-validálás, nyelvváltás | kiadásgate |
| P8 | SDK/AI_modules viszonya: az SDK külön tároló, külön gazda, MIT OR Apache-2.0; a TV-protokollbővítés (ha lesz) új protokollverzió | CFA4-sdk AGENTS.md 2., 11. pont |

## 4. Javasolt pótlás (új fázisok, a TV-tervek sorába illesztve)

Az új lépések a meglévő TV-F/IN/RS lépések **mellé** kerülnek, nem helyettük. Ha a tulajdonos jóváhagyja, a TV-EDITING-STUDIO-001 és a TV-INGEST-RUNDOWN-001 tervfájljaiba új fejezetként és változásnapló-sorként kerülnek (R1.14b), új tervfájl nem készül.

### TV-L0 – Honosítási szabály és szószedet (dokumentum, kód nélkül)

> **Felváltva részben:** az első két pont (magyar fordítás kötelező, stabil azonosító és emberi szöveg szétválasztása) közös szabály: FINAL-PLAN L-9…L-12. A TV-szószedet a közös szószedet (L-13) TV-fejezete. Itt marad: a TV-kulcsok névtere és a TV-szakszavak.

- Minden TV-lépés „kész” feltétele: a felületi szöveg `tl!`/`tr` hívással, `i18n/<nyelv>.tsv` bejegyzéssel és **magyar fordítással** készül (R5.8). A katalógus sorait csak a lépés saját soraival bővítjük, nem rendezzük át (R1.10).
- Stabil azonosító és emberi szöveg szétválasztása: a QC-/validátor-szabály **azonosítója és hibakódja angol, stabil, nem fordítható**; a cím és a magyarázat fordítható katalógus-kulcs. A jelentés fájlja az azonosítót és az angol szöveget tárolja (reprodukálható, nem nyelvfüggő); a megjelenítő fordít (L2, L3 javaslata; **döntés: Q-L1**).
- TV-szószedet (`docs/` alatt, kb. 60–80 kifejezés): rundown, story, ingest, karantén, growing media, fallback, severity és társaik magyar megfelelői. A szószedet a `hu.tsv` meglévő szóhasználatához igazodik (clean-room, a fejléc szerint).
- Átvételi feltétel: szószedet jóváhagyva; a TV-szövegekre megállapodott kulcs-névtér a katalógusban (pl. `tv.qc.*`, `tv.ingest.*`, `tv.rundown.*`).

### TV-L1 – Felületi honosítás a TV-lépésekkel együtt (a lépések átvételi feltétele)

> **Felváltva részben:** a teszt- és Python-oldali szabályok, valamint a gépi fordítás tilalma közös szabály (L-12, L-14). Itt marad: mely TV-lépések szövegeire vonatkozik.

- A TV-F1 (QC), IN-1/IN-2 (ingest), TV-F2 (csomag), RS-G* felületi szövegei: magyar kötelező, a spanyol kötelező a meglévő teszt szerint; a többi nyelv opcionális, de nem lehet bennük spanyol nélküli bejegyzés.
- Python-oldali szövegek (BacklotHub, Qt6 panelek) ugyanazt a `python/cfa4_qt/i18n.py` katalógust használják; ha a BacklotHub szerkesztőfolyamaton kívül fut, a szövegeit a Qt6 panel fordítja, a modul angol kulcsot ad vissza (R5.4a nem sérül).
- Új teszt a TV-szövegekre: minden `tv.*` kulcsnak van magyar és spanyol fordítása; nincs olyan fordítás, amelynek nincs forrása; helyőrzők (`{name}`) egyeznek. (Ha az i18n-teszt már lefedi, csak a Python-oldali hívásokra bővül.)
- Motorüzenet, CLI, vezérlőcsatorna, MCP: angol marad (meglévő szabály).
- Gépi (HTE) használata a katalógus töltésére: **nem része ennek a tervnek**, és a HTE 1.1 ezt nem is tervezi (L8). Emberi áttekintés nélkül gépi fordítás nem kerül a katalógusba.

### TV-L2 – Honosítási kapu (CI)

> **Felváltva:** az L-12 közös honosítási teszt példánya; a `tv.*` névtérre ugyanaz a teszt fut.

- A TV-lépések PR-jaiban a kapu futtatja az i18n-pariteszteket és a magyar-teljesség ellenőrzést a `tv.*` névtérre.
- Egy PR akkor sem kerülhet átadásra, ha új felületi szöveg magyar fordítás nélkül maradt (R6.1: csak zöld állapot).
- Hiányzó fizikai teszt (pl. valós anyanyelvi átnézés) sor a `docs/development/deferred-physical-tests.md`-be (R1.15).

### TV-K1 – Csomagtartalom-leltár (dokumentum)

> **Felváltva részben:** a leltár formája közös (L-16); ez a TV-sorok.

- Táblázat: minden TV-összetevő → melyik csomagformátumba kerül (deb / AppImage / tar / Flatpak), hova települ, milyen jogosultságot kér.
- Új összetevők: `cfa4-ingest` (bináris vagy `cfa4-cli` alparancs, **döntés: Q-K1**), `broadcast-*` profilok (adatfájl, nem kód), szabálykatalógus, BacklotHub rundown-modul, honosítási katalógusok.
- Flatpak: ingest-figyelt mappák és külső média elérése (portál vagy kifejezett `--filesystem`), a DeckLink/Broadcast külön szálon marad (nem ebből a tervből, a memória szerint).
- Átvételi feltétel: a leltár minden sorához van telepítési hely és tesztlépés.

### TV-K2 – Csomagolás bővítése (kód, PR)

> **Felváltva részben:** az x86_64-szabály (L-15), a `schema_version` és az integritás (L-17) közös; itt a TV-összetevők csomagba illesztése marad.

- `packaging/linux/package.sh` és `nfpm.yaml` bővítése a TV-összetevőkkel; `.deb`-ben a profilok és a katalógusok a `/usr/share/cfa4/` alá, AppImage/tar/Flatpak ugyanazzal a tartalommal.
- Csak x86_64 (R5.1); az aarch64/riscv64 ágakat ez a munka nem bővíti.
- Verziózás: a profil- és jelentés-séma saját `schema_version`-t kap, amit a csomag-validátor ellenőriz (P5); a CFA4-verzió továbbra is egyetlen helyről jön (`cargo xtask version`).
- Integritás: `SHA256SUMS.txt` a TV-fájlokra is; a profilcsomag SHA-256-ját a csomag-validátor naplózza (P6). Aláírás: a meglévő kiadási folyamat szerint, új aláírási rendszer nincs.
- Átvételi feltétel: a telepített csomagban a magyar nyelv kiválasztható, a TV-szövegek magyarul látszanak, hiányzó katalógusnál az angol forrásszöveg jelenik meg (nincs összeomlás, R2.1).

### TV-K3 – TV kiadásgate-pontok

> **Felváltva részben:** a közös kiadásgate-lista L-18; az alábbi sorok a TV-példányok.

Az A-terv 26. sorának egyesített kapulistájába (TV-EDITING-STUDIO-001 8. fejezet) új sorok:

| Kapu | Ellenőrzés |
|---|---|
| Telepített csomag, QC | a telepített csomagból egy szintetikus mintán QC-jelentés készül, a szabályazonosítók stabilak |
| Telepített csomag, validátor | a csomag-fixtúrára PASS/WARN/FAIL a vártnak megfelelő; „sikert nem állít sikertelen validációnál” |
| Nyelv | a csomagban a `hu` és `en` katalógus megvan és betölthető; nyelvváltás után a TV-panelek szövege vált |
| Tartalom | a leltár (TV-K1) minden fájlja a csomagban van, SHA-256 egyezik |
| Formátumok | deb, AppImage, tar.gz, Flatpak (x86_64) ugyanazt a TV-tartalmat adja |
| Licenc | `cargo deny check` és attribúció az új függőségekre és profilokra (R3.3, R4.2) |

### TV-K4 – SDK és AI_modules viszony

> **Felváltva:** közös szabály, L-19.

- A TV-lépések nem nyúlnak SDK-fájlhoz a saját PR-jukban (R1.7, SDK 11. pont). Ha a TV új protokollüzenetet vagy manifestmezőt kér, az új protokoll-/manifestverzió, külön SDK PR az SDK gazdájától; az AI_modules-beli másolat az SDK `main`-jéhez igazodik.
- Az AI_modules-ban a TV AI-s része (memória: ide kerül) ugyanazt az i18n-szabályt követi (a repóban saját `i18n/` van); csomagolása a `packaging/` szerint, külön leltár nélkül nem indul.

## 5. Sorrend és függés

TV-L0 (azonnal, kód nélkül) → TV-K1 (leltár) → TV-L1 a TV-F1/IN-1/TV-F2/RS-G* lépésekkel együtt → TV-L2 kapu → TV-K2 → TV-K3. A TV-K4 folyamatos. A Qt6-fájlokat érintő felületi munka a meglévő szabály szerint a Qt6 befejezése utáni sorba áll (TV-EDITING-STUDIO-001, felületi lépések); a TV-L0, TV-K1 és a katalógus-névtér azonban Qt6-fájl nélkül haladhat.

## 6. Döntések a tulajdonosnak

| # | Kérdés | Javaslat |
|---|---|---|
| Q-L1 | A QC-jelentés fájlja angol, stabil azonosítókkal és angol szöveggel készüljön, a megjelenítő fordítson? | **Igen**: reprodukálható, nyelvfüggetlen; a Qt6 nézet magyarul mutat |
| Q-L2 | Kötelező nyelvek a TV-szövegekre | **hu + en (forrás) + es** (a meglévő teszt miatt); a többi opcionális |
| Q-L3 | Qt Linguist (`.ts`/`.qm`) bevezetése a TSV helyett | **Nem** (R5.8, 2026-11-09 döntés); csak külön tulajdonosi döntéssel |
| Q-K1 | `cfa4-ingest` önálló bináris vagy `cfa4-cli` alparancs | **Alapértelmezés: `cfa4-cli` alparancs** (egy bináris, egy csomagtartalom). Önálló bináris csak akkor, ha a TV-K1 leltár indokolja (külön Flatpak-jogosultság vagy külön folyamat-életciklus); az indokot a leltár sora rögzíti |
| Q-K2 | Az aarch64/riscv64 ágak (`releasing.md`) auditált eltávolítása külön projekt legyen-e | **Igen, külön**; a TV rájuk nem épít (közös szabály: FINAL-PLAN L-15; a `package.sh` már csak x86_64-et enged) |
| Q-K3 | A TV-profilok (TOML) saját verziót és aláírást kapjanak-e | Saját `schema_version` igen; új aláírási rendszer nem |

## 7. Ellenőrzési bizonyíték (mit néztem meg)

- A TV-tervek (`/mnt/project-files/tv-editing-studio/*.md`) és a `docs/plans/CFA4-TV-*.md` szövegében a fordítás/csomagolás kulcsszavai: csak a platformsor (22.) és a kiadásgate (26.) találat.
- CFA4-editor: `i18n/` (34 katalógus, TSV), `docs/localization-parity.md`, `docs/rules/platform.md` (R5.8-szöveg), `python/cfa4_qt/i18n.py`, `docs/releasing.md`, `packaging/`.
- CFA4-sdk: nincs csomagolási vagy i18n tartalma a TV-hez; saját szabályai az AGENTS.md-ben.
- CFA4-AI_modules: saját `i18n/` és `packaging/` van.
- Összevetés (8. fejezet): az editor `main` (`docs/localization-parity.md`, `docs/releasing.md`, `packaging/linux/package.sh`, `python/tests/test_qt_translations.py`, `i18n/`), az editor #1071 és #1073 ágai.
- Nem futtattam kódot, nem módosítottam a repókat.

## 8. Összevetés a CFA4-FINAL-PLAN 18. szakaszával (2026-12-19, jóváhagyva)

Forrás: a `CFA4-FINAL-PLAN` 18. szakasza (editor #1071, L-1…L-8, H-23, H-24) és ez a terv. A cél: egy funkcióhalmaz, a professzionálisabb pont marad. A közös szabályok a FINAL-PLAN 18.1 alszakaszában vannak (L-9…L-19, ELDÖNTVE).

| Funkció | FINAL-PLAN 18. szakasz | Ez a terv | Végleges |
|---|---|---|---|
| Fordítási rendszer | `i18n/*.tsv` (L-3, L-2), Qt Linguistról nem szól | részletes indoklás, `.ts`/`.qm` nem (2. fejezet, Q-L3) | **TV-LOK**: L-9 |
| Kötelező nyelvek | `hu` + `es` (L-2) | `hu` + `en` (forrás) + `es` (Q-L2) | egyező: L-2 érvényes |
| Kulcs-névterek | `recipe.<id>.name` (L-3) | `tv.qc.*`, `tv.ingest.*`, `tv.rundown.*` (TV-L0) | **TV-LOK** általánosítva: L-10 |
| Stabil azonosító és fordítható szöveg | nincs | szabályazonosító/hibakód angol és stabil; a megjelenítő fordít (TV-L0, Q-L1) | **TV-LOK**: L-11 |
| Honosítási teszt | `test_qt_translations.py` zöld (L-2) | kulcsonként hu+es, helyőrző-egyezés, árva fordítás tilos, Python-oldal (TV-L1, TV-L2) | **TV-LOK**: L-12 |
| Hiányzó fordítások pótlása | ~300 sor/nyelv (L-1, H-23) | nincs | **FINAL-PLAN**: L-1; a gépi fordítás szabálya **TV-LOK**-ból: L-14 |
| Szószedet | nincs | TV-szószedet (TV-L0) | **TV-LOK**, közössé téve: L-13 |
| Hiányzó katalógus viselkedése | nincs | angol forrásszöveg, nincs összeomlás (TV-K2) | **TV-LOK**: L-12 |
| Felületi betű | `cfa4-doctor --strict` jelzi (L-7) | nincs | **FINAL-PLAN**: L-7 |
| Paritás-dokumentum | frissítés a tényleges számokkal (L-8) | nincs | **FINAL-PLAN**: L-8 |
| Csomagformátumok és célplatform | `packaging/linux/`, négy formátum (L-4) | csak x86_64, aarch64/riscv64 nem (P4, Q-K2) | **TV-LOK**: L-15 |
| Telepítési hely | `usr/share/cfa4/` (L-4) | `/usr/share/cfa4/` (TV-K2) | egyező |
| Csomag-tartalomleltár | nincs | leltár formátumonként, jogosultsággal, tesztlépéssel (TV-K1) | **TV-LOK**: L-16 |
| Adatverzió és integritás | recept-séma additív verzió (J-4) | `schema_version`, `SHA256SUMS.txt`, nincs új aláírás (TV-K2) | **TV-LOK**: L-17 |
| Kiadásgate | F15 binary License Gate, SBOM, `cargo deny`, FFmpeg-rögzítés (L-5), csomagolt `--smoke` | telepített csomagból QC/validátor, nyelv, tartalom-hash, formátum-egyezés (TV-K3) | **mindkettő egyesítve**: L-18 |
| Modell a csomagban | nincs modell, letöltés jóváhagyással (L-6, H-24) | nincs szabály | **FINAL-PLAN**: L-6; a TV AI-része ezt követi (L-19) |
| SDK/AI_modules viszony | nincs | TV-K4 | **TV-LOK**: L-19 |
| TV-specifikus tartalom | nincs | QC-jelentés, `cfa4-ingest`, TV-profilok, rundown | **TV-LOK** marad |

Ütközés nincs: a két terv egyetlen ponton sem mond ellent egymásnak; a különbség a részletesség és a hibaállóság.

## Változásnapló

| Dátum | Változás |
|---|---|
| 2026-12-19 | Első változat, jóváhagyásra (nem végleges). |
| 2026-12-19 | Jóváhagyva (István); a tartalom változatlan, csak az állapotsor és ez a sor változott. |
| 2026-12-19 | **Összevetés a CFA4-FINAL-PLAN 18. szakaszával (JÓVÁHAGYVA, István, 2026-12-19):** fejléc („részben felváltva”), „Felváltva” jelölések a TV-L0…TV-K4 alatt, Q-K1 lezárva (alapértelmezés: `cfa4-cli` alparancs), Q-K2 kiegészítve, új 8. fejezet (összevetési tábla). A korábbi szöveg nem törlődött. |
