# CFA4-SUBTITLE-STUDIO-PLAN-001 — FINAL 1.2

## Professzionális feliratozó munkakörnyezet — egységes, végleges, jóváhagyott terv

| Dokumentumadat | Érték |
|---|---|
| Verzió | FINAL 1.2 |
| Állapot | **Jóváhagyva** a tulajdonos által, 2026-10-30; a D1–D4 döntések beépítve, a D5 kiegészítés 2026-11-07. A FINAL 1.1-et e változat váltja fel |
| Dátum | 2026. október 30. |
| Projekt | CFA4 — CinemaFundArchitecture4 |
| Tulajdonos, jóváhagyó | ubuntuokos (Horváth H. István) |
| Érvényes alap | [FINAL 1.1](SUBTITLE-STUDIO-PLAN-001-FINAL-1.1.md) (jóváhagyott; a tárolóba vételkor csak az upstream márkanév lett semleges „upstream” szóra cserélve, `AGENTS.md`) |
| Beolvasztott javaslat | „1.2 JAVASLAT — CFA3–CFA4 összevetés és kiegészítési javaslat” (2026-10-30, nem jóváhagyott) |
| Új ebben a változatban | Összevetés a CFA4 `main` tényleges kódjával (`a3886a4`, 2026-10-30) és a `VISION.md`-vel |
| Végrehajtás | A fejlesztés nem indul el ezzel a dokumentummal; az F0 indítása külön tulajdonosi döntés |

## 0. Összefoglaló

Az 1.1 funkcionális célja (a Kdenlive feliratozójánál professzionálisabb, Subtitle Edit-szintű
munkakörnyezet) és technikai alapja (Rust-motor, Qt6-felület, egész alapú idő, adatmegőrzés,
NLE-szabályok, AC-01–12, F0–F8) **változatlanul érvényes**. Az 1.2 javaslatból ez a változat
átveszi: az önállóan indítható feliratozó belépést, a külön narrációs felelősségi kört, a
verziózott átadást, a revízióütközés kezelését és a fordítás/narráció elavulási szabályait.

A két korábbi dokumentum egyike sem vizsgálta a CFA4 kódját (1.1 §1, 1.2 §8). Ez a változat
megtette, és a legfontosabb eredménye: **a CFA4-ben már működő feliratozó alap van**. A terv ezért
nem új motor és új adatmodell építését írja elő, hanem a meglévő `cfa4-project` feliratmodell és
`cfa4-captions` crate **bővítését**, a meglévő `captions.*`, `transcript.*` és `tts.*` parancsokra
építve.

Négy pont tulajdonosi döntést igényelt; a tulajdonos 2026-10-30-án döntött róluk (9. fejezet):
a feliratozó **külön alkalmazásként is indítható**, és a CFA4-en belül is a helyén van (D1); a
fejlesztés **a Qt6-felület elkészülte után azonnal** indul (D2); külső fordítás **csak
kapcsolható, külön folyamatként** (D3); egy nyelv (például a magyar) hangjának megléte **nem
kiadási feltétel** (D4).

## 1. Források és bizonyítottság

| Jel | Forrás | Mit bizonyít |
|---|---|---|
| S1 | [FINAL 1.1](SUBTITLE-STUDIO-PLAN-001-FINAL-1.1.md) | A jóváhagyott követelmények, kapuk és elfogadási feltételek |
| S2 | 1.2 JAVASLAT (CFA3-összevetés) | A FA3/CFA3 előzményekből levezetett kiegészítések; maga is javaslat |
| S3 | CFA4 `main` @ `a3886a4`: `docs/captions.md`, `crates/captions/README.md`, `crates/project/src/caption.rs`, `docs/transcripts.md`, `crates/speech`, `crates/tts`, `crates/engine/src/narration.rs`, `docs/qt-parity.md` 3.23 | A ma meglévő feliratozó, átirat- és narrációs képességek (dokumentáció és forrás olvasásával; build és teszt ebben a munkában **nem futott**) |
| S4 | `VISION.md`, `AGENTS.md`, `docs/coordination.md`, ADR F8, ADR 0004, ADR 0005, `docs/licensing.md` | A kötelező keretek |
| S5 | `ubuntuokos/CFA4-AI_modules`: ADR 0006 (AI-feldolgozó réteg, elfogadva 2026-10-30) | Az ASR, fordítás és modellkezelés közös rétege |
| S6 | `ubuntuokos/CFA3-CinenemFoundArchitecture3` (`a021ef3`, 2026-10-16) README | A CFA3-ban a Subtitle Studio és a Narration Studio **külön felület**; részletes feliratozó terv a nyilvános tárolóban nincs |

Az S6 megerősíti az 1.2 javaslat megállapítását: az eredeti FA3/CFA3 feliratozó terv teljes
szövege nem került elő (MISSING_SOURCE). A CFA3-ból átvett követelmények ezért az S2-ben
rögzített, visszakeresett kivonatokra támaszkodnak, és nem pótolhatók kitalált követelménnyel
(AC-22).

## 2. Rögzített keretek (az 1.1 2. fejezete, a `VISION.md`-hez igazítva)

| Terület | Követelmény | Változás az 1.1-hez képest |
|---|---|---|
| Termék | A CFA4 része; **külön alkalmazásként is indítható**, és a CFA4-en belül is elérhető (D1, tulajdonosi döntés 2026-10-30) | Az 1.2 javaslata szerint, a 4.1 megvalósításával |
| Projekt | Minden fejlesztés a CFA4-be kerül; upstream módosítása nélkül | — |
| Platform | Ubuntu 26.04 LTS minden grafikus változata, AMD64; Wayland és X11 (`VISION.md` 3.) | Bővítés: nem csak „Ubuntu és variánsai”, hanem a 3. pont tesztmátrixa |
| Felület | **Csak Qt6** (Qt6 Widgets + PySide6). Az egui befagyasztva: feliratozó újdonság nem kerül bele (tulajdonosi döntés, 2026-10-24) | Új kifejezett szabály |
| Motor | A meglévő Rust-motor (`crates/engine`) parancsai; minden művelet parancs, MCP-ről és CLI-ről is vezérelhető (`CLAUDE.md`) | Pontosítás: nem külön „szerkesztőmotor”, hanem a meglévő parancsrendszer bővítése |
| Idő | `cfa4_time::Tick` (254 016 000 000/s, egész). Lebegőpontos másodperc szerkesztési számításban tilos | Az 1.1 §5 követelménye már teljesül (3.3) |
| Média | Saját Rust-motor az alap, FFmpeg (≥ 9.0.2) és GStreamer kiegészítő háttér az útválasztón keresztül (ADR 0005, ADR 0004) | Hivatkozás pontosítva |
| AI | Helyi, CPU-s tartalékkal; gyorsítás **gyártófüggetlenül** (VA-API/Vulkan/NPU mellett NVIDIA), ADR 0004 útválasztón és ADR 0006 rétegen keresztül | Bővítés: gyártófüggetlenség és ADR 0006 |
| Licenc | GPL-3.0-or-later; GPL-3-kompatibilis kód átvehető fejléccel és nyilvántartási sorral (`docs/licensing.md` §3, §5); GPL-2.0-only, AGPL, licenc nélküli és zárt kód tilos | Új kifejezett szabály |
| Hibatűrés | `docs/rules/never-crash.md` §0: minden fájl, paraméter és állapot ellenséges bemenet; nincs `unwrap`/`panic`; minden parser mutációs fuzz-tesztet kap | Új kifejezett szabály |
| OxiMedia | Kísérleti jelölt; az alapműködés nem függhet tőle | — |

## 3. A CFA4 mai állapota (S3) és az 1.1 céljainak összevetése

### 3.1. Ami már megvan

| Terület | Meglévő CFA4-képesség | Hol |
|---|---|---|
| Adatmodell | `CaptionTrack` (név, formátum, nyelv, stílus, kimenet, zár, sync lock) és `Caption` (stabil `id`, `start`/`duration` `Tick`-ben, szöveg, beszélő, WebVTT cue id és beállítások, `vtt_blocks`); a `.fcproj` része | `crates/project/src/caption.rs` |
| Fájlformátumok | SRT, WebVTT, SCC (CEA-608), MCC (CEA-608 + 708), EBU STL, TTML/IMSC1, DFXP — **olvasás és írás**, képkockapontosan, property-tesztekkel | `crates/captions` |
| Szerkesztés | `captions.add/split/merge/setText/setTimes/trim/move/delete/select/goTo/setTrack/setStyle/import/export/list`, undo | `docs/captions.md` |
| NLE-kapcsolat | Sync-lockolt feliratsáv követi a beszúrást és kivágást; „Add Edit to All Tracks” a feliratot is vágja | `docs/captions.md` |
| Qt6-felület | Text panel ▸ Captions fül (lista, keresés, időkód-szerkesztés, stílussáv), Captions munkaterület | `docs/qt-parity.md` 2.2, 3.23 (✅) |
| Megjelenítés | Program monitor, beégetés exportkor (`burnCaptions`), oldalfájl exportkor | `crates/captions/src/burn.rs` |
| Beszédfelismerés | Whisper candle-lel, CPU-n, szóidők, nyelvfelismerés, beszélő-szétválasztás; az átirat **médiaidőben** tárolva; `transcript.createCaptions` | `crates/speech`, `docs/transcripts.md` |
| Narráció | `tts.*` parancsok, Formant és Kokoro-82M hangok, narrációs klip az idővonalon | `crates/tts`, `crates/engine/src/narration.rs` |

### 3.2. Az 1.1 céljaihoz képest hiányzik

| Hiány | Az 1.1 helye | Megjegyzés |
|---|---|---|
| **ASS/SSA** olvasás, írás, stílus, réteg, megjelenítés | §4, §11 A-szint | Az A-szint legnagyobb hiánya |
| Kliphez kötött felirat (forrásidő-kapcsolat) | §7 | Ma a felirat sorozatidőben él, csak sync lock van; az átirat már médiaidős |
| Szó-/szótagidő a feliratban, bizonytalanság | §5 | Az átiratban megvan, a feliratba nem kerül át |
| Revíziók, változás-összehasonlítás | §4, §5 | Ma undo/redo és mentés/helyreállítás van |
| Fordítási és lektorálási állapot, terminológia, memória | §4, §9 | — |
| Formátumspecifikus kiegészítő adattárolás | §6 | Ma csak WebVTT-re (`settings`, `vtt_blocks`) |
| Veszteségjelentés más formátumba exportálás előtt | §6 | — |
| Konfigurálható QC-profil | §10 | A Media QC (#302, #305, #317 nyitott PR-ok) más célú; illeszthető |
| Hullámforma/spektrogram a feliratidőzítéshez | §4 | A Qt idővonal hullámformája megvan, felirat-specifikus nézet nincs |
| iTT, PGS, VobSub, OCR, Teletext, 608/708 videóba ágyazás | §11 B–D | A 608/708 beágyazás a roadmap M10-ben is nyitott |
| Önálló belépés NLE-projekt nélkül | 1.2 §3.1 | — |
| Fordítás, magyar TTS | §9, 1.2 §3.2 | A Kokoro-hangok ma csak amerikai angolok |

### 3.3. Következmény a tervre

1. Az 1.1 §5 „saját feliratdokumentumát” a **meglévő `cfa4-project` modell bővítése** valósítja
   meg, projektséma-verzió emeléssel és a régi projektek változatlan megnyitásával. Párhuzamos,
   második modell nem készül (ez az 1.2 „egyetlen CFA4-adatmodell” elvét is teljesíti).
2. Az 1.1 F2 „Rust szerkesztőmotorja” a meglévő `crates/engine` parancsrendszer és a
   `cfa4-captions` bővítése. Új háttérszerver nem kell.
3. Az 1.1 §11 B- és D-szintjének egy része (TTML/IMSC, EBU STL, SCC/MCC) már olvasható és
   írható; ezekre az F0 a támogatási mátrixot (AC-01) és a hiányzó profilellenőrzést rögzíti,
   nem újraírást.
4. A `CaptionFormat` enum ma egy mezőben keveri a fájl- és szolgáltatásfogalmat (`Subtitle`,
   `CEA-608`, `CEA-708`, `Teletext`). Az 1.1 §5 utolsó bekezdése szerint az ASS képi réteg, a
   nyelvi sáv és a CEA-szolgáltatás külön fogalom: az F1 ezt **visszafelé kompatibilisen**
   szétválasztja.
5. **A meglévő feliratozó leváltása (D5).** Ez a feliratozó lesz a CFA4 **egyetlen** feliratozója,
   és leváltja az upstreamtől örökölt feliratozót (feliratsávok az idővonalon, Text panel ▸
   Captions, az egui- és a Qt6-felületen). Az örökölt kód (a `cfa4-project` feliratmodellje, a
   `cfa4-captions` olvasói és írói, a `captions.*` parancsok) az 1–4. pont szerint kiindulási
   alap lehet, de csak annyiban, amennyiben az új modellbe illeszkedik; a cél nem az örökölt
   felület továbbfejlesztése. Az örökölt feliratozó **addig marad és használható**, amíg a
   Qt6-felület el nem készül (D2), és amíg a teljes átállást igazoló tesztek el nem készülnek
   (AC-26). Addig az upstream-szinkronból érkező változtatásai is bekerülhetnek (tulajdonosi
   döntés, 2026-11-07). Az örökölt felület csak ezután szűnik meg. A régi projektek
   feliratsávjai az új feliratozóban nyílnak meg (AC-23).

## 4. Termékszerkezet

### 4.1. Külön indítható alkalmazás és CFA4-munkaterület, közös motor (D1)

| Belépés | Mit nyit meg | Megvalósítás |
|---|---|---|
| **Feliratozás munkaterület** a videószerkesztőben | Az 1.1 három belépési pontja: projektfelirat, klipfelirat, külső feliratfájl | A meglévő Captions munkaterület és Text panel bővítése |
| **CFA4 Feliratozó** külön alkalmazásként | Helyi videó és/vagy feliratfájl, a teljes NLE-projekt betöltése nélkül | Saját menübejegyzés, ikon, ablakcím és fájltársítás (`.srt`, `.vtt`, `.ass`, `.ttml` …); a CFA4 csomagjában települ, és ugyanazt a Rust-motort, Qt6-komponenseket és beállításokat használja. A Feliratozóból a dokumentum egy lépésben átadható a CFA4 videószerkesztőnek, és vissza |

Mindkét belépés ugyanazokat a parancsokat, import/exportot, QC-t és fájlformátumot használja
(AC-14). Külön kódbázis vagy külön motor nem készül. Hogy a külön alkalmazás saját programfájl
vagy a `cfa4` program saját indítási módja legyen, az F0 felmérése és az F3 eldönti (csomagolás,
indítási idő, párhuzamos futás). Két menübejegyzés önmagában nem teljesíti a követelményt: a két
belépés közötti oda-vissza együttműködés a közös kiadási kapu része (AC-15).

A `VISION.md` 1. pontja ma „egyetlen, egységes” alkalmazást ír. A D1 döntés ezt a feliratozóra
pontosítja; a `VISION.md` szövegének frissítése külön PR (a tulajdonos döntése szerint).

### 4.2. Narráció

A feliratból készülő narráció a `VISION.md` **Szinkronizálás** területéhez tartozik, saját
felülettel és felelősséggel. A feliratozó nem épít saját TTS-motort: a meglévő `tts.*`
parancsokhoz és később az ADR 0006 M13 (beszédszintézis) motorcsaládjához csatlakozik a
6. fejezet szerződésével.

| Feliratozó felelőssége | Narrációs oldal felelőssége |
|---|---|
| Jóváhagyott szöveg, nyelv, cue-azonosító, időablak és időalap, caption-revízió átadása | Hangválasztás, jogosultság, szintézis, hangminőség, audioasset |

A narrációs klip ma „megtartja a hosszát” (tulajdonosi döntés, 2026-10-07). Ez összhangban van az
1.2 §4 szabályával: túl hosszú beszédnél a szöveg és az idővonal nem változik észrevétlenül, a
felhasználó választ (újragenerálás, engedélyezett nyújtás, szövegmódosítás, idővonal-módosítás).

### 4.3. Stáblista és címek

Külön tartomány marad (ADR F10, `crates/credits`). A beszédfelirat cue-modellje nem váltja ki a
stáblista adatmodelljét. A közösen használt rész a `crates/text` szövegmotor. Az élő adás (OBS)
tervezet a `VISION.md` 4. pontja szerint külön döntés; a feliratozóba nem öröklődik automatikusan.

## 5. Adatmodell-bővítés (F1)

Az 1.1 §5 felsorolása változatlanul a cél. A meglévő modellhez képest hozzáadandó:

| Elem | Tartalom |
|---|---|
| Sávszerep | Nyelv (BCP 47), szerep (normál, SDH, forced narrative, alternatív, kommentár), stabil azonosító, a forrássáv hivatkozása fordításnál |
| Fogalmi szétválasztás | Fájlformátum ≠ szolgáltatás (CEA-608/708 csatorna, Teletext-oldal) ≠ ASS-réteg |
| Időkapcsolat | `projektidőhöz rögzített` vagy `kliphez kötött` (klip azonosító + forrásidő), az 1.1 §7 választása szerint |
| Szóidő | Opcionális szó/szótag `Tick`-tartományok és bizonytalanság, az átiratból átvihetően |
| Stílus | Sávstílus mellett nevesített stílusok és cue-szintű felülírás (ASS-kompatibilis) |
| Eredeti mezők | Formátumspecifikus kiegészítő tár (ASS `[Script Info]`, ismeretlen sorok, TTML-attribútumok), az AC-02 adatmegőrzéshez |
| Szerkesztői állapot | Cue-nként: piszkozat, ellenőrzésre vár, javítandó, jóváhagyott; **külön** a zárolás (szerkesztésvédelem) és az elavultság jelzése |
| Revízió | Dokumentumrevízió-szám, cue-szintű változásnapló, az automatikus műveletek eredete (motor, modell, beállítás, forrásrevízió; 1.1 §9) |

A fordítás és az időzítés állapota külön mező, hogy egy egyszerű időeltolás ne tegye
fordítandóvá a változatlan szöveget (1.2 §4).

### 5.1. Egyidejű szerkesztés

Az önálló belépés és a videószerkesztő ugyanazt a dokumentumot szerkesztheti. Minden módosító
parancs tartalmazza a várt revíziót. Eltéréskor nincs csendes „utolsó író nyer”: különbséglista,
ellenőrzött újraalkalmazás vagy külön munkaváltozat következik; a történeti revíziók megmaradnak
(AC-16). Ez a minta megegyezik az ADR 0006 projektverzió-ellenőrzésével, ezért közös
megvalósítás javasolt.

## 6. Caption → Narration átadási szerződés (F1)

Az 1.2 §4 mezőcsoportjai a cél; a mezőnevek az F1-ben a meglévő `cfa4-project` és ADR 0006
jobsémához illesztendők.

| Mezőcsoport | Tartalom |
|---|---|
| Azonosítás | projekt, feliratdokumentum, caption-revízió, cue-azonosító, kérésazonosító |
| Bemenet | jóváhagyott szöveg, nyelv, beszélő, célidőablak és időalap |
| Hang | hangreferencia és jogosultsági hivatkozás, ha releváns |
| Végrehajtás | motor/modell (ADR 0006 modellkezelő), beállítások, megszakítás és ismétlés azonosítója |
| Kimenet | audioasset és revízió, tényleges hossz, cue-hoz rendelés, minőségi jelentés |
| Átvétel | elfogadva/elutasítva, hibakód, időzítési eltérés, veszteségjelentés |

Szövegváltozás után a korábbi narráció korábbi revízióként megmarad, de elavultként jelölt
(AC-19). Hiányzó motor vagy kiesés esetén nincs észrevétlen szolgáltatóváltás (AC-20).

A CFA3 átadási elve (forrásrevízió, nyugta, idempotens ismétlés) mérnöki referencia. A CFA4 nem
függhet a CFA3 SDK-tól, adatbázisától, Temporal-, HRB- vagy más platformelemétől.

## 7. AI, fordítás, OCR

Az 1.1 §9 szabályai változatlanok, a következő illesztéssel:

- **ASR:** a meglévő `cfa4-speech` (Whisper, candle, CPU) az alap; új motorok az ADR 0006 rétegen
  és az ADR 0004 útválasztón keresztül, gyártófüggetlen gyorsítással és CPU-s tartalékkal.
- **Modellkezelés:** az 1.1 „külön modulkezelője” az ADR 0006 modellkezelője; modell nem töltődik
  le a felhasználó tudta nélkül, licenc és forrás rögzítve (`VISION.md` 5.).
- **Szóillesztés:** javított átirat újraillesztése az átirat médiaidős szóidőire építve.
- **Fordítás:** alapból helyi modell. Külső szolgáltatás a D3 tulajdonosi döntés szerint: **csak kapcsolható, külön folyamatként**, alapból
  kikapcsolva, a felhasználó kifejezett bekapcsolásával; a helyi szerkesztés és fordítás hálózat
  nélkül is működik (9. fejezet, D3). Az ADR 0006 nyitott kérdése (a SeamlessM4T v2 nem kereskedelmi
  licence) ide is vonatkozik.
- **OCR:** PGS/VobSub a C-szinten; képre égetett felirat felismerése későbbi bővítés (1.1 §4).
- **Nyelvek:** a CFA4 többnyelvű alkalmazás. A magyar ASR, időzítés és OCR minőségét az AC-08
  szerint külön kell mérni, de egy nyelv (köztük a magyar) hangjának vagy modelljének megléte
  **nem kiadási feltétele** a feliratozónak vagy a narrációs körnek (D4). A narráció azokon a
  nyelveken érhető el, amelyekhez van telepített hang; a többinél a felület ezt jelzi.

## 8. Komponensek és licencszűrés

Az 1.1 §8 táblázata érvényes, a következő szűréssel (`docs/licensing.md`, `deny.toml`):

| Jelölt | Licencállapot | Szerep |
|---|---|---|
| Subtitle Edit | GPL-3.0 — kód átvehető fejléccel és nyilvántartási sorral | Funkcionális és kódreferencia (a `VISION.md` 4. pontjában a feliratozás mintaprogramja) |
| Aegisub | BSD (a forrásfájlok egyenként ellenőrizendők) | ASS-szerkesztési munkafolyamat referenciája |
| Subtitle Composer | GPL-2.0-or-later (egyenként ellenőrizendő) | A FA3-ban fő jelölt volt; CFA4-ben referencia és kompatibilitási cél, nem alap |
| libass | ISC | Elsődleges ASS-megjelenítési referencia (AC-06 orákulum); üzemi beépítése ADR-t igényel a „pure Rust” szabály miatt |
| Rust-crate-ek (subparse, ass-rs stb.) | Egyenként, `cargo deny check licenses` | Csak ha jobbak a meglévő `cfa4-captions` olvasóknál; a meglévők nem cserélendők ok nélkül |
| OxiMedia | Az 1.1 §8.1 szerint | Kísérleti; a #345 (metrikák) mintája szerint csak ellenőrzött részfunkció |
| Kdenlive | GPL | Munkafolyamat-referencia (`docs/plans/CFA4-KDENLIVE-PLAN-001-FINAL-1.0.md`) |

Ismeretlen licencű projekt (például a Samaku, ha az ellenőrzés nem talál licencet) csak
funkcionális referencia lehet, kódja nem.

## 9. Tulajdonosi döntések (2026-10-30, D5: 2026-11-07)

| # | Kérdés | Döntés | Előzmény |
|---|---|---|---|
| D1 | Önálló feliratozó? | **Külön alkalmazásként is indítható, és a CFA4-en belül is a megfelelő helyén van** (4.1) | Az 1.2 önálló Qt6-feliratozót javasolt; a `VISION.md` 1. pontja egyetlen alkalmazást ír, ezért a szöveg frissítése külön PR |
| D2 | Mikor induljon a fejlesztés? | **A Qt6-felület elkészülte után azonnal** (10. fejezet) | A `VISION.md` 6. pontja: a Qt6-felület az első prioritás |
| D3 | Külső fordítószolgáltatás? | **Csak kapcsolható, külön folyamatként** (7. fejezet) | A `VISION.md` 8. pontjában nyitott kérdés, a feliratozóra eldöntve |
| D4 | Függjön-e a kiadás egy nyelv (a magyar) hangjától? | **Nem:** a CFA4 többnyelvű, a magyar hang megléte nem mérvadó (7. fejezet, 12. fejezet) | Az 1.2 a narrációt a közös csomag feltételének tekintette |
| D5 | Mi lesz a meglévő, upstreamtől örökölt feliratozóval? | **Ez a feliratozó váltja le; a CFA4-nek ez lesz a feliratozója** (3.3, 5. pont; AC-26) | Tulajdonosi döntés, 2026-11-07 |

Az örökölt feliratfelületet érintő upstream-szinkron PR-ok (2026-11-07-én nyitva: #548, #560,
#699) a tulajdonos 2026-11-07-i döntése szerint **bekerülhetnek**: az örökölt feliratozó a
leváltásig marad, és az új feliratozó fejlesztése még nem indult el (D2).

## 10. Fejlesztési sorrend és kapuk

**Indítás (D2, tulajdonosi döntés 2026-10-30):** a feliratozó fejlesztése a Qt6-felület
elkészülte után **azonnal** indul, az F0-val. A Qt6-felület akkor számít elkészültnek, amikor az
ADR F8 2–7. lépése lezárult, és a `docs/qt-parity.md` szerint a Qt6-változat pontról pontra
tudja, amit az egui (`VISION.md` 2.1). Ez felülírja az 1.1 §12 azon mondatát, hogy az adatmodell
és a Rust-motor a Qt6-felület befejezése mellett fejleszthető. Ha a tulajdonos ennél korábbi
mérföldkövet (például csak az idővonal és az előnézet lépését) akar indítási pontnak, azt a
`VISION.md` 6. pontjában kell rögzíteni.

Az 1.1 F0–F8 fázisai és belépési feltételei ezen felül érvényesek, ezekkel a kiegészítésekkel:

| Fázis | Eredmény (1.1 + 1.2 + e változat) | Belépési feltétel |
|---|---|---|
| F0 — Audit | A 3. fejezet táblázatainak igazolása futtatással (`cargo test -p cfa4-captions`, Qt `test_text_panel`); támogatási mátrix a meglévő 7 formátumra; jelöltek licencauditja; CFA3-követelmények eredetmátrixa a MISSING_SOURCE jelöléssel; teljesítménycélok rögzítése | A Qt6-felület elkészülte (D2), utána azonnal |
| F1 — Modell és szerződések | Az 5. és 6. fejezet specifikációja, projektséma-emelés terve, revízió- és review-állapotok, egyidejű szerkesztés | F0 |
| F2 — Motor | Modellbővítés, ASS/SSA olvasó-író mutációs fuzz-tesztekkel, kiegészítő tár, veszteségjelentés, revízióellenőrzött parancsok | F1 |
| F3 — Qt6 felület | A Text panel és Captions munkaterület bővítése; a külön indítható Feliratozó (D1) | Stabil Qt6 shell és lejátszás (ADR F8 2–4. lépés) |
| F4 — NLE és QC | Kliphez kötött felirat, vágáskövetés, sebesség, oda-vissza út a két belépés között, QC-profil (a Media QC-vel közös riportséma, ha a #302 bekerül) | F2–F3 |
| F5 — AI és lokalizáció | ASR/szóillesztés/fordítás/OCR az ADR 0006 rétegen; narrációs átadás a meglévő hangokkal (D4) | ADR 0006 F-kapui, stabil modell |
| F6 — Typesetting | ASS-vizuális eszközök, karaoke, libass-orákulum (AC-06) | Igazolt ASS-megjelenítés |
| F7 — Export | 608/708 beágyazás, muxolt sáv, beégetés, exportprofilok | ADR 0005 médiahátterek kapui |
| F8 — Kiadás | A `VISION.md` 3. pontjának Ubuntu-változatain, Waylanden és X11-en igazolt működés | A kiadásba vállalt képességek |

Minden fázis külön PR-sorozat, egy PR egy téma (`docs/coordination.md`). Naptári határidő az F0
eredménye után adható.

## 11. Elfogadási feltételek

Az AC-01–AC-12 (1.1 §13) és az 1.2 AC-13–AC-22 feltételei érvényesek, a következő pontosítással:

| ID | Követelmény |
|---|---|
| AC-01 … AC-12 | Változatlanul az 1.1 szerint |
| AC-13 | A feliratozó **NLE-projekt nélkül** közvetlenül indítható; helyi média és felirat megnyitható |
| AC-14 | A két belépés azonos dokumentumon azonos szerkesztési szemantikát és exportot ad |
| AC-15 | Feliratozó → videószerkesztő → feliratozó út megőrzi a cue-azonosságot, stílust, időkapcsolatot és revíziót |
| AC-16 | Egyidejű szerkesztés nem okoz csendes felülírást vagy elveszett módosítást |
| AC-17 | A narrációs kérés rögzített caption-revízióra hivatkozik; a visszaadott audio ahhoz visszaköthető |
| AC-18 | A narráció időtúllépése látható; szöveg és idővonal nem módosul észrevétlenül |
| AC-19 | Szövegváltozás után az érintett fordítás/narráció elavultsága helyesen jelölt; a régi revízió megmarad |
| AC-20 | Hiányzó motor, kiesés és megszakítás esetén nincs észrevétlen szolgáltatóváltás vagy hibás részleges elfogadás |
| AC-21 | Az átadási csomag visszanyitható, a hivatkozott assetek és revíziók feloldhatók |
| AC-22 | A CFA3 → CFA4 követelményeredet tételesen nyomon követhető; hiányzó forrást nem pótol kitalált követelmény |
| **AC-23** (új) | A régi (mai sémájú) `.fcproj` feliratsávjai a bővített modellben változatlan tartalommal nyílnak meg és menthetők vissza |
| **AC-24** (új) | Minden új olvasó (ASS, iTT, PGS, VobSub) mutációs fuzz-tesztje `catch_unwind` alatt összeomlás nélkül fut (`docs/rules/never-crash.md` §0.8) |
| **AC-25** (új) | Minden feliratozó művelet parancs, és a CLI-ről, a vezérlőcsatornáról és MCP-ről is elérhető, automatizálási azonosítókkal a Qt-felületen |
| **AC-26** (D5) | Az örökölt feliratozó minden képessége (a `docs/captions.md` parancsai, formátumai, beégetés, sync lock) elérhető az új feliratozóban, tételes összevetéssel igazolva, mielőtt az örökölt felület megszűnik |

## 12. Kiadási fokozatok

1. **Szerkesztői alap:** kézi szerkesztés, SRT/VTT/**ASS**, helyes időkezelés, helyreállítás,
   a külön indítható Feliratozó és a videószerkesztő-integráció (AC-01–07, 13–16, 23–25).
2. **Professzionális feliratozó:** többnyelvű munka, QC-profilok, fordítás/lektorálás, OCR,
   szóillesztés, fejlett ASS, és a narrációs kör azokon a nyelveken, amelyekhez van hang (D4:
   egyetlen nyelv hangja sem kiadási feltétel). A Kdenlive-nél jobb megoldást itt összehasonlító méréssel kell
   igazolni (1.1 §14).
3. **Broadcast és speciális bővítések:** 608/708 beágyazás, szabványprofilok és a ritkább
   formátumok.

## 13. Az 1.1-hez és az 1.2 javaslathoz képest

| Téma | Döntés ebben a változatban |
|---|---|
| Funkcionális cél, F0–F8, AC-01–12 | Az 1.1 szerint marad |
| Önálló feliratozó | Az 1.2-ből átvéve: külön indítható alkalmazás és CFA4-munkaterület közös motorral (D1) |
| Narráció | Az 1.2-ből átvéve; a meglévő `tts.*`-re és az ADR 0006-ra illesztve; a 2. kiadási fokozatban, nyelvi feltétel nélkül (D4) |
| Adatmodell | Új modell helyett a meglévő `cfa4-project` bővítése (3.3) |
| Szerkesztőmotor | A meglévő `crates/engine` parancsrendszer és `cfa4-captions` |
| Formátumsorrend | Az 1.1 szerint, de a már meglévő B/D-szintű formátumok auditálva, nem újraírva; az ASS az első új formátum |
| Modulkezelő, GPU | Az ADR 0006 modellkezelője és az ADR 0004 gyártófüggetlen útválasztója |
| Review-állapotok, revízióütközés, elavulás | Az 1.2-ből átvéve |
| CFA3 platform | Referencia, nem futásidejű függőség (1.2 szerint) |
| Indítás | A Qt6-felület elkészülte után azonnal (D2); az 1.1 párhuzamos fejlesztési mondata helyett |
| Külső fordítás | Csak kapcsolható, külön folyamat (D3) |
| Új elfogadási feltételek | AC-23–25 |

## 14. Átadási állapot

**Elkészült:** az 1.1 és az 1.2 javaslat egyesítése, összevetve a CFA4 `main` dokumentációjával
és forrásával, valamint a `VISION.md`-vel; a D1–D4 tulajdonosi döntések (2026-10-30) beépítése.

**Nem igazolt e dokumentummal:** a 3. fejezet állításai dokumentáció- és forrásolvasáson
alapulnak; build vagy teszt nem futott. Implementáció nem indult.

**Jóváhagyás:** a tulajdonos 2026-10-30-án jóváhagyta a tervet.

**Következő lépés:** a terv beolvasztása a `main`-be (a gazda feladata); a `VISION.md` pontosítása
a D1 szerint külön PR-ban (#362); az F0 a Qt6-felület elkészülte után azonnal indul (D2).

## 15. F0 audit jelentés (2026-12-12)

Dátum: 2026-12-11 · Alap: SUBTITLE-STUDIO-PLAN-001 FINAL 1.2 §10 (F0) · Repó: ubuntuokos/CFA4-editor, main `8a8d5a2`
Állapot: jóváhagyva (István, 2026-12-12).
Csak olvasás és tesztfuttatás történt; a repóban nem változott semmi.

### 1. A 3. fejezet igazolása futtatással

Parancs: `cargo test -p cfa4-captions -p cfa4-project --release` (Rust 1.97.1, külön target-könyvtár).

| Csomag | Teszt | Eredmény |
|---|---|---|
| cfa4-captions (egység) | 73 | zöld |
| cfa4-captions `roundtrip` | 13 | zöld |
| cfa4-captions `ttml_body_timing` | 10 | zöld |
| cfa4-captions `ttml_clock_overflow` | 1 | zöld |
| cfa4-captions `ttml_speakers` | 12 | zöld |
| cfa4-project (egység) | 115 | zöld |

Nem futtattam: a Qt `test_text_panel` (és a többi felirat-Qt-teszt). Ehhez a Python-környezet és a Qt kell; az F1 első lépése. Ez nyitott F0-elem, a jelentés ezt nem állítja igazoltnak.

#### Eltérések a FINAL 1.2 3. fejezetéhez képest (a main mai állapota)
- Új crate-ek október óta: `dcst` (D-Cinema felirat, SMPTE ST 428-7; csak olvasás, a `captions` részeként), `vobsub` (VobSub olvasó), `dvbsub` (DVB felirat-dekóder, ETSI EN 300 743). Ezek **képalapú** források; OCR crate nincs.
- Új motorparancsok a `captions.*` alatt: `duplicate`, `importAsTitles`, `showActiveOnly`, `showAll`, `hideAll`, `merge`, `split`, `trim`.
- `transcript.*` (generate, extract, createCaptions, removeFillers, removePauses, renameSpeaker, search...) és `tts.*` (create, voices, preview, render, downloadVoices...) már léteznek: a beszédfelismerés és a TTS nem kezdőpont, hanem meglévő alap.
- **ASS/SSA elemző és író nincs** (sem `crates/`, sem `python/` alatt). A `crates/matroska` csak a `S_TEXT/ASS` és `S_TEXT/SSA` kodekazonosítót és a script-fejlécet hordozza. Ez marad a legnagyobb hiány (F3).
- A modell: `CaptionFormat {Subtitle, Cea608, Cea708, Teletext}`, `Caption {id, start, duration, text, speaker, cue_id, settings}`, `CaptionTrack {…, style, vtt_blocks}`. Idő: `cfa4_time::Tick`. Soronkénti ASS-stílus, réteg (layer), margó, `\\pos`, effektek, ASS-szkriptfejléc: **nincs** a modellben.
- Qt: `python/cfa4_qt/panels/text.py`, `caption_properties.py`. Az egui kód fagyasztott (R5.7).

### 2. Formátum-támogatási mátrix (AC-01 alap)

| Formátum | Olvasás | Írás | Szerkesztés a GUI-ban | Renderelés | Ismert veszteség |
|---|---|---|---|---|---|
| SRT | igen | igen | igen | égetés (`burn.rs`) | stílus csak egyszerű jelölés |
| WebVTT | igen | igen | igen | égetés | pozíció/régió részben (`settings`, `vtt_blocks`) |
| SCC | igen | igen | igen | CEA-608 | 608 karakterkészlet, 32 oszlop |
| MCC | igen | igen | igen | CEA-608/708 | 708 ablakok korlátozottan |
| EBU STL | igen | igen | igen | égetés | GSI/TTI mezők teljes megőrzése ellenőrzendő |
| TTML / IMSC1 / DFXP | igen | igen | igen | égetés | régiók, stílusláncok: a teszt a beszélőket és az időzítést fedi |
| D-Cinema (ST 428-7) | igen | **nem** | csak import | — | írás hiányzik (DCP-felirat: ISDCF/CINECERT terv) |
| **ASS / SSA** | **nem** | **nem** | **nem** | **nem** | teljes hiány (F3) |
| VobSub, DVB-sub | olvasás (kép) | nem | nem | — | OCR nélkül nem szerkeszthető szöveg |
| PGS/SUP, iTT, Teletext-írás | nem ellenőrzött | nem ellenőrzött | — | — | F1-ben felmérendő |

A „GUI-ban szerkesztés” oszlop a Qt-tesztek futtatásáig a kód olvasásán alapul (nem futtatott igazolás).

### 3. Jelöltek licencaudit-ja

Korlát: a munkamenethez a külső repók (Subtitle Edit, libass, Aegisub stb.) nincs csatolva, a GitHub 403-at ad, ezért **licencet nem olvastam ki**. Csak a repó saját dokumentuma használható:
- `docs/licensing.md` §3: GPL-3.0 kód (pl. Subtitle Edit) átvehető fejléc és átvett-kód nyilvántartás mellett.
- Minden más jelölt (libass: ISC; Aegisub: BSD/GPL vegyes; Whisper/CTranslate2-modellek; fordítószolgáltatások) **ellenőrizetlen**, nem kerülhet be addig (R4.3 elve, R3.2).
Kérés: engedély a jelölt-repók olvasási csatolására (`add_repo`, csak olvasás), vagy a tulajdonos adja meg a jelöltlistát. Addig az audit **nyitott**.

### 4. CFA3-követelmények eredetmátrixa

A CFA3 forrásszövegek a repóban nincsenek (a `CFA4-CFA3-CREATIVE-001` is MISSING_SOURCE-ként jelöli). Ezért minden CFA3-ból származtatott követelmény sora **MISSING_SOURCE**; a mátrixot a FINAL 1.2 saját követelménylistájára építem: forrás = „FINAL 1.1 (jóváhagyott)” vagy „1.2 javaslat”, a CFA3-hivatkozás pedig MISSING_SOURCE, amíg a forrás nem kerül elő. Teljes sorokra bontás az F1 elején, ha a tulajdonos pótolja a CFA3-forrást; különben a mátrix a 1.2 követelményeit CFA3-forrás nélkül rögzíti.

### 5. Teljesítménycélok és mérési terv (javaslat)

Referenciagép: Dell Precision 7910 (2×Xeon E5-2696 v4, 512 GiB RAM, Ubuntu Studio 26.04, Qt 6.10.2). Mérés korlátozva (`taskset`, cgroup), `lscpu` rögzítve (reference-machine.md).

| Terhelés | Javasolt cél (jóváhagyandó) |
|---|---|
| 2 000 esemény betöltése és megjelenítése (Qt lista) | < 200 ms, görgetés 60 fps |
| 20 000 esemény (hosszú film) | < 1,5 s betöltés, szerkesztési művelet < 50 ms |
| Több sáv (8×) egyszerre | nincs 100 ms feletti UI-szünet |
| Nagy ASS (50 000 sor, F3) | parse < 2 s, memória < 200 MiB |
| Hullámforma + videó egyidejű lejátszás | képkocka-pontos, nincs eldobott kocka |
Alapmérés: az F1 első lépése (ma nincs mért alap, a számok javaslatok).

### 6. Átfedések más tervekkel (R1.4) és illeszkedés

| Terv / ADR | Átfedés | Javaslat |
|---|---|---|
| CFA4-KDENLIVE-PLAN-001 (KDN-6, KDN-9, KDN-26–33) | Felirat-tételek a Feliratozóhoz rendelve; KDN-29 (17 CPS / 42 karakter) csak QC-előbeállítás | A Feliratozó viszi; KDN-tételeket nem veszem át saját döntéssel, a gazda egyeztessen |
| CFA4-HUNGARIAN-TRANSLATION-ENGINE-001-1.1 | A TM és a szószedet adatmodellje a HTE-é; a Feliratozó fogyasztó | A Feliratozó csak felületet ad; HTE-fázisok 5–6 a Qt6 és a Feliratozó után |
| HLS-ABR-WEBVTT-2026-11-15 | A `cfa4-captions` `vtt::write` közös | VTT-író változtatása csak kompatibilisen |
| ISDCF-DOCS, CINECERT v2.3, DCP-VALIDATION | DCP-időzített szöveg szabályai, D-Cinema írás hiánya | D-Cinema írás külön döntés; az ISDCF-szabályok QC-szabályként |
| CFA4-CFA3-CREATIVE-001 | 9:16 gyors klipszerkesztő libass-stílusú felirat | ASS-stílusmodell (F3) közös alap; egyeztetés szükséges |
| ADR-0014 (App Launcher) | D1: külön indítható Feliratozó | `apps.toml` app-definíció, `launcher.*` parancsok |
| ADR-0016 (BacklotHub ütközéskezelés) | FINAL 1.2 §5.1 egyidejű szerkesztés | az ADR szerinti modell |
| ADR-0006 hivatkozás a tervben | Az „AI-réteg” hivatkozás a `CFA4-AI_modules`-ra vonatkozott; az ADR-0006 ma BacklotHub/PostgreSQL | FINAL 1.2 keresztreferenciáinak javítása (kisebb tervjavítás, jóváhagyással) |
| Nyitott PR-ok #548, #560, #699 (régi számozás) | régi felirat-UI, D5 szerint beolvasztható | a CFA4-editor számozásában újra azonosítandó |

### 7. Eltérések és kockázatok a tervhez képest
1. **D2 vs. mai utasítás.** A D2 szerint a fejlesztés a Qt6 GUI elkészülte után indul. A Qt6 GUI még nem kész (CLAUDE.md). A tulajdonos mai kifejezett utasítása („kezd meg a fejlesztést”) a későbbi döntés (R0.2), de R1.2 miatt kérem a megerősítést: **az F0 után az F1 azonnal indulhat, vagy a Qt6 GUI végére vár?**
2. A #708/#709 azonosítók a CFA4-editor számozásában nem léteznek (átnevezés). A D5/AC-26 a main-en benne van.
3. A licenc- és CFA3-forrás-audit külső hozzáférés nélkül nem zárható (3., 4. pont).
4. A Qt-oldali tesztek futtatása F1-re marad.

### 8. Javasolt döntések
- Az F0 jelentés jóváhagyása így, a nyitott elemekkel együtt (licencaudit, CFA3-mátrix, Qt-teszt).
- Engedély a jelölt-repók olvasási csatolására a licencaudithoz.
- D2: indulhat az F1, vagy várjon.

## 16. F1 specifikáció: modell és szerződések (2026-12-12)

Dátum: 2026-12-12 · Alap: SUBTITLE-STUDIO-PLAN-001 FINAL 1.2 §5, §6, §10 (F1) · F0 audit: PR #606 (jóváhagyva)
Állapot: jóváhagyva (István, 2026-12-12). A `cue_uuid` javaslat érvényes, a 6.1 pont (ADR 0006 jobséma) az F5 kapuja.
Indítás: István 2026-12-12: az F1 azonnal indul (a D2 „Qt6 után” sorrendet ez felülírja, R0.2).

### 1. Kiindulás (a main mai kódja)

- `crates/project/src/caption.rs`: `Caption {id: ClipId, start, duration: Tick, text, speaker, cue_id: Option<String>, settings: String}`; `CaptionTrack {id: TrackId, name, format, language: String, style: CaptionStyle, enabled, locked, sync_lock, captions, vtt_blocks}`; `CaptionFormat {Subtitle, Cea608, Cea708, Teletext}`.
- Projektfájl: `crates/format`, burkolóval, `SCHEMA_VERSION = MIGRATIONS.len()+1`, egylépéses migrációk; újabb fájlt a régi build tisztán elutasít.
- Átirat: `transcript.rs` (`Word {text,start,end,speaker,confidence}`); narráció: `narration.rs` + `tts.*` parancsok.
- Minden új mező `#[serde(default)]`, a meglévő mezők neve és jelentése nem változik (AC-23).

### 2. Adatmodell-bővítés (FINAL 1.2 §5 → konkrét mezők)

#### 2.1. Sáv (`CaptionTrack`)
| Új mező | Típus | Megjegyzés |
|---|---|---|
| `role` | enum `Normal, Sdh, ForcedNarrative, Alternative, Commentary` | alap: `Normal` |
| `language` | marad `String`, érték BCP 47; ellenőrzés íráskor, a régi szabad szöveg érintetlen marad | |
| `source_track` | `Option<TrackId>` | fordításnál a forrássáv |
| `binding` | enum `Project` \| `Clip { clip_id, source_time_origin: Tick }` | időkapcsolat; alap `Project` |
| `styles` | `Vec<NamedStyle>` (név + ASS-kompatibilis stílus) | a `style: CaptionStyle` sávstílus marad alapértelmezettnek |
| `extra` | `ExtraStore` (lásd 2.3) | formátumspecifikus megőrzés |
| `revision` | `u64`, alap 0 | dokumentumrevízió (3. fejezet) |
| `change_log` | korlátos `Vec<ChangeEntry>` | cue-szintű napló; felső korlát (javaslat 10 000 bejegyzés, a régi pruning), R2.4 |

A **fájlformátum nem sávtulajdonság**: az export-formátum az exportbeállításban él. A `CaptionFormat` marad a *szolgáltatás* (608/708 csatorna, Teletext) jelzője; az ASS-réteg a cue `layer` mezője. Így a három fogalom (fájlformátum, szolgáltatás, réteg) nem keveredik.

#### 2.2. Cue (`Caption`)
| Új mező | Típus | Megjegyzés |
|---|---|---|
| `cue_uuid` | UUIDv7 `String` | stabil azonosító oda-vissza úton (AC-15); a meglévő `cue_id` (VTT azonosító) változatlan marad, a kettő külön |
| `style_name` | `Option<String>` | hivatkozás `styles`-ra |
| `style_override` | `Option<CueStyleOverride>` | cue-szintű felülírás (ASS: margók, `\pos`-szerű pozíció, színek) |
| `layer` | `i32`, alap 0 | ASS-réteg |
| `word_times` | `Vec<WordTime {start,end: Tick, confidence: f32}>`, alap üres | szó/szótag idő; az átiratból (`transcript::Word`) átvehető; bizonytalanság 0..1 |
| `review` | enum `Draft, NeedsReview, NeedsFix, Approved` | szerkesztői állapot |
| `edit_lock` | `bool` | szerkesztésvédelem, **külön** a `review`-tól |
| `translation_state` | enum `Current, Stale, NotApplicable` | külön az időzítéstől |
| `timing_state` | enum `Current, Stale` | időeltolás nem teszi `Stale`-lé a fordítást |
| `narration_stale` | `bool` | szövegváltozás után a narráció elavult (AC-19) |
| `origin` | `Option<Origin>` | automatikus művelet eredete (motor, modell, beállítás-hash, forrásrevízió) |

Szabály: a szöveg módosítása a származtatott fordítást és narrációt `Stale`-re állítja; a `start`/`duration` módosítása csak `timing_state`-et. A régi revízió a naplóban/revíziótárban megmarad.

#### 2.3. Kiegészítő tár (AC-02, AC-23)
`ExtraStore`: formátum-címkézett, ismeretlen elemeket sértetlenül őrző tár: `ass_script_info` (rendezett kulcs–érték sorok), `ass_unknown_lines`, `ttml_attrs`, `vtt_blocks` (a meglévő mező belekerülhet az F2-ben, a régi mező olvasása megmarad). Korlátok: elemszám és bájt (R2.4); túllépéskor veszteségjelentés, nem csendes levágás.

### 3. Revízió és egyidejű szerkesztés (FINAL 1.2 §5.1, AC-16)

1. `revision: u64` sávonként; minden módosító parancs `expected_revision: Option<u64>` paramétert fogad (hiányában a hívó explicit „bárhová” jelzést ad; alapértelmezés a **kötelező** megadás a külső belépéseknél: CLI, vezérlőcsatorna, MCP).
2. Eltérésnél a parancs `CONFLICT_STALE_REVISION` hibával elutasít (a hibakód angol, a felület fordít, mint az ADR-0016 `CONFLICT_STALE_VERSION`); semmi nem íródik. A hiba tartalmazza a hívó revízióját, az aktuálisat és a cue-szintű különbséglistát.
3. Feloldás három úton: (a) ellenőrzött újraalkalmazás, ha a mezőszintű változások nem érintik ugyanazt a cue-mezőt (ADR-0016 3. pont: különböző mezők összefésülhetők); (b) külön munkaváltozat; (c) kézi döntés. Kemény mezők (`review`, `edit_lock`, jóváhagyás) **fail-closed**: elavult revíziónál nem fésülődnek.
4. `ChangeEntry {op_id: UUIDv7, cue_uuid, mezők, szereplő, idő, base_revision, origin}`; az `op_id` idempotens ismétlést tesz lehetővé (ADR-0016 2. pont).
5. A BacklotHub/ADR-0016 és az AI-oldali projektverzió-ellenőrzés mintája azonos; a közös megvalósítás az F2 elején egyeztetendő a gazdával (R1.4), nem itt dől el.
6. Történeti revíziók: undo/redo és a projektfájl-szintű Auto-Save marad; a cue-szintű revíziótár az F2 feladata, korlátos.

### 4. Projektséma-emelés terve (AC-23)

- Új séma: `SCHEMA_VERSION` +1, egy új egylépéses migráció: a meglévő feliratsávokra alapértékeket tölt (`role=Normal`, `binding=Project`, üres `styles/extra`, `revision=0`, cue-onként `cue_uuid` generálás, `review=Draft`, `translation_state=NotApplicable`, `timing_state=Current`).
- Tartalom változatlan marad: a `text`, `start`, `duration`, `speaker`, `cue_id`, `settings`, `vtt_blocks` bájtra azonos.
- Régi build az újabb fájlt a meglévő „újabb séma” hibával utasítja el (nincs csendes csonkolás).
- Tesztek (F2 kapu): meglévő `.fcproj` golden fixture betöltés → mentés → újratöltés azonos tartalom; a `crates/golden/tests/legacy_project.rs` mintájára; migráció-fuzz `catch_unwind` alatt (R2.5); a `uuid` előállítás csak a migrációban, determinisztikus teszt-magvakkal.

### 5. Caption → Narration átadási szerződés (FINAL 1.2 §6, AC-17…AC-21)

Egy JSON-szerződés (`cfa4.caption-narration/1`), kérés és válasz. Mezőnevek a `Narration`/`tts.*` mezőihez igazítva, ahol van megfelelő:

**Kérés:** `request_id` (UUIDv7), `project_id`, `caption_doc` (sávazonosító), `caption_revision`, `cues[] {cue_uuid, text (jóváhagyott), language (BCP 47), speaker, window {start, duration: Tick}, time_base}`, `voice {ref, entitlement_ref?}`, `engine {id, model, settings}`, `cancel_id`, `retry_of?`.
**Válasz:** `request_id`, `status` (`accepted|rejected|failed|cancelled`), `error_code?`, `audio {asset_id, revision}`, `actual_duration`, `cue_mapping[] {cue_uuid, offset, duration}`, `timing_deviation[]`, `quality_report`, `loss_report`.

Szabályok:
- A kérés **rögzített** `caption_revision`-re hivatkozik; csak `review=Approved` szöveg indulhat (konfigurálható), az eredmény ahhoz visszaköthető (AC-17).
- Időtúllépés látható jelzés a cue-n (`timing_deviation`), a szöveg és az idővonal nem módosul magától (AC-18).
- Szövegváltozás után a régi narráció marad, `narration_stale=true` (AC-19).
- Hiányzó motor, kiesés, megszakítás: nincs automatikus szolgáltatóváltás és nincs részleges elfogadás; a hibakód és az állapot a válaszban (AC-20).
- Az átadási csomag visszanyitható; az `asset_id`/revízió feloldható, különben `unresolved` jelzés (AC-21).
- A CFA3 SDK/adatbázis/Temporal/HRB nem függőség (FINAL 1.2 §6 vége).

### 6. Nyitott kérdések (a tervet nem módosítják, jóváhagyáskor jelzendők)

1. **ADR 0006 AI-réteg jobsémája**: az `CFA4-AI_modules` repó nincs csatolva; az itteni ADR-0006 BacklotHub/PostgreSQL. A §5 mezőnevei ezért a meglévő `tts.*` / `Narration` kódhoz igazodnak, a jobséma-illesztés az F5 kapuja. Csatolhatom olvasásra?
2. **Cue-azonosító**: a javasolt `cue_uuid` új mező; a `Caption.id: ClipId` marad belső azonosító. Alternatíva: a `ClipId` stabillá tétele. Javaslat: külön `cue_uuid` (a ClipId a motorban újraszámozódhat).
3. **Napló korlátja** (10 000) és a `kötelező expected_revision` a külső belépéseknél: javaslat, az F2 kapuban mérendő.
4. KDENLIVE-PLAN KDN-26–33 tételek mezőigénye (QC-előbeállítás): ha új mezőt kérnek, a gazda egyeztet (R1.4).

### 7. F1 átvételi feltételek (a FINAL 1.2 F1-sorához)

- [ ] Az 5. és 6. fejezet mezői specifikálva (2., 5. pont)
- [ ] Projektséma-emelés terve és tesztterve (4. pont)
- [ ] Revízió-, review-állapotok, egyidejű szerkesztés (2.2, 3. pont)
- [ ] AC-16, AC-19, AC-20, AC-23 megvalósíthatóságának tesztje megtervezve
- [ ] Tulajdonosi jóváhagyás → F2 indulhat

Az F2 (motor: modellbővítés, ASS/SSA olvasó-író fuzzal, kiegészítő tár, veszteségjelentés, revízióellenőrzött parancsok) csak a jelen specifikáció jóváhagyása után indul (R1.1, R1.2).

## 17. F3 specifikáció: Qt6 felület és külön indítható feliratozó (2026-12-19)

**Állapot:** jóváhagyva (István, 2026-12-19)
**Dátum:** 2026-12-19 · **Alap:** FINAL 1.2 §10 (F3), F1 specifikáció (16. fejezet), D1, D5, AC-13–AC-15, AC-25, AC-26
**Belépési feltétel:** F2 (motor) kész: #630, #698, #820, #834, #936 beolvasztva, #978 (F2.5) Ready for review.

### 1. Mi van már (ellenőrizve a `main`-en, 2026-12-19)

- `python/cfa4_qt/panels/text.py` (882 sor): `TextPanel` három lappal: `TranscriptTab`, `CaptionsTab`, `GraphicsTab`.
- `python/cfa4_qt/panels/caption_properties.py` (134 sor): a feliratsáv tulajdonságai.
- A motorparancsok (`captions.*`, `text.inspect`) készek; az F2 óta van `captions.changes`, revíziók és `Format::Ass`.
- Nincs: az új modellmezők (stílusnév, réteg, szereplő, review-állapot, szó-időzítés) felülete, ASS/SSA megnyitás és veszteségjelentés a felületen, külön indítható feliratozó.
- Nem ellenőriztem még: a `test_text_panel` futását (F0 nyitott tétele), és hogy a `cfa4-cli serve` a videószerkesztő-projekt nélkül, feliratdokumentummal elindítható-e (az F3.0 lépés dönti el).

### 2. Lépések (egy lépés = egy PR, egy téma)

| Lépés | Tartalom | Átvételi feltétel |
|---|---|---|
| F3.0 | **Előfeltétel-ellenőrzés:** `test_text_panel` és a Qt-tesztek futtatása a jelenlegi `main`-en; a `cfa4-cli serve` indítása üres projekttel feliratszerkesztéshez; eredmény jelentésként a tervfájl fejezetében | Mért eredmény; ha a külön indítás motoroldali változást kér, az F3.5 előtt külön, jóváhagyott lépés |
| F3.1 | **Captions lap bővítése:** stílusnév és réteg oszlop, szereplő, review-állapot (Draft/Approved…), szerkesztészár; minden elem automatizálási azonosítóval (AC-25) | A meglévő `captions.*` parancsokon át; új parancs csak ha hiányzik; Qt-teszt az új oszlopokra |
| F3.2 | **Formátum megnyitás/mentés a felületen:** ASS/SSA beolvasás és írás a fájlpárbeszédből, a `losses` és a figyelmeztetések megjelenítése (AC-02); az átfedő események vágásának jelzése | Veszteségjelentés látható, nem csendes |
| F3.3 | **Stílusszerkesztő:** a sáv `NamedStyle` listája (betűtípus, méret, szín, igazítás, perem, margó), cue–stílus hozzárendelés | A stílus a motorban él, a felület csak parancsot hív (AC-14) |
| F3.4 | **Konfliktuskezelés a felületen:** a `CONFLICT_STALE_REVISION` hiba és a `captions.changes` lista megjelenítése, választás: újratöltés / saját változat megtartása (a kötelező `expectedRevision` a külső belépéseknél itt kapcsol be) | AC-16; a CLI/MCP kötelezővé tétele csak ezzel együtt |
| F3.5 | **Külön indítható Feliratozó (D1):** saját menübejegyzés, ikon, ablak és fájltársítás (`.ass .ssa .srt .vtt`), a videószerkesztő-projekt megnyitása nélkül; ugyanaz a motor, modell, parancsok és beállítások (VISION 2.7); indítás az ADR 0014 (`cfa4-launcher`) szerint, ha az AL-1 elkészült, addig a `cfa4` saját indítási módjával | AC-13, AC-14; a döntést (külön programfájl vagy `cfa4` indítási mód) az F3.0 eredménye után hozom ide jóváhagyásra |
| F3.6 | **Átadás oda-vissza:** a feliratozóból a CFA4-be és vissza egy lépésben, cue-azonosság (`cue_uuid`), stílus és revízió megőrzésével | AC-15 |
| F3.7 | **Paritás az örökölt feliratozóval:** tételes összevetés a `docs/captions.md` parancsaival és a `docs/qt-parity.md` sorával; az egui/örökölt felület törlése nem része (külön tulajdonosi jóváhagyás) | AC-26 |

Az i18n (R5.8): minden új felirat az `i18n/<nyelv>.tsv`-be kerül, csak a saját sorokkal (R1.10); a magyar nyelv hiánya nem blokkol kiadást (D4).

### 3. Nem része az F3-nak

NLE-kötés, vágáskövetés és QC (F4); ASR, fordítás, OCR, narráció (F5); karaoke és vizuális ASS-eszközök (F6); beágyazás és beégetés exportja (F7); a régi felület eltávolítása.

### 4. Kockázatok

- A Qt-tesztek jelenleg nem blokkolnak, és az F0 óta nem futtattam őket; az F3.0 ezt rögzíti, mielőtt UI-t építek.
- A külön indítás (F3.5) érintheti a közös indítót (ADR 0014, AL-1) vagy a `cfa4-cli serve`-t; átfedés esetén jelzem, és az érintett részen nem dolgozom tovább (R1.4).
- Új UI-munka Qt6/PySide6-ban készül (R5.7), az egui csak hibajavítást kap.

### 5. Döntés István számára

1. **Jóváhagyod ezt az F3 specifikációt** (lépéssorrend F3.0–F3.7)? A sorrendet ajánlom: előbb a CFA4-en belüli Captions lap (F3.1–F3.4), utána a külön indítás (F3.5), mert az előbbi nem függ az indítótól.
2. Ha a sorrendet cserélnéd (a külön indítható alkalmazás előre), jelezd; ez a terv szerint jóváhagyást igénylő módosítás (R1.2).

Nyitott PR-ok száma jelenleg 45 (R1.11, 30 fölött): az F3.0-t a jóváhagyásoddal indítom, mint a projekt már jóváhagyott fázisát.

## 18. F3.0 jelentés: előfeltétel-ellenőrzés (2026-12-19)

**Állapot:** jóváhagyva (István, 2026-12-19)
**Alap:** a tervfájl 17. fejezete (F3 specifikáció, F3.0 lépés), `main` 5d1e9936b + a #936 beolvasztása után.

### 1. Mért eredmények

| Ellenőrzés | Parancs | Eredmény |
|---|---|---|
| A valódi motor lefordul | `cargo build --release -p cfa4-cli` | rendben (8 perc 23 mp); az alsa-függőségek is fordulnak (a `libasound2-dev` az `apt-get update` után telepíthető volt) |
| Text panel Qt-teszt (az F0 nyitott tétele) | `pytest python/tests/test_qt_gui.py -k test_text_panel` a valódi motorral (`CFA4_ENGINE`) | **1 passed** |
| Felirat- és szövegpanel-tesztek | `-k "caption or text_ or subtitle"` | **17 passed** |
| Feliratozás videószerkesztő-projekt nélkül | `cfa4-cli run` üres projekttel: `file.import` egy `.ass` fájlra, majd `captions.export` `.ass`-be | az import új sorozatot és sávot hoz létre, 1 felirat, nincs figyelmeztetés; a kimenet a bemenettel szó szerint azonos stílussorral (félkövér, árnyék, igazítás, margó), `[Script Info]`-val és eseménnyel; `losses: []` |

### 2. Következtetések az F3 lépésekre

- **F3.5 (külön indítható Feliratozó):** a motor oldaláról nincs akadály. A feliratszerkesztés a `cfa4-cli serve` / `cfa4-cli run` motorral videóprojekt nélkül működik; az import maga hoz létre sorozatot. A külön program indítása tehát Qt-oldali és indítói (ADR 0014) feladat, motorváltoztatás nem kell. A programfájl-vagy-indítási-mód kérdésben (VISION 2.7) a döntést az F3.5 elején hozom elő. Az indító (ADR 0014, AL-1) még nincs meg: a `main`-en nincs `cfa4-launcher` crate, csak az ADR és a terv. Az F3.5 ezért az indító nélkül, a `cfa4` saját indítási módjával készülne, és később kerülne az indítóra.
- **F3.2 (ASS a felületen):** a motor a veszteséget és a figyelmeztetést a válaszban már adja (`losses`, `warnings`); a felületnek csak meg kell jelenítenie.
- Az `CFA4_ENGINE` környezeti változó a tesztekhez a motor útját adja meg; a tesztek a `target/release/cfa4-cli`-t is megtalálják, ha oda épül.

### 3. Ami nincs mérve

- A teljes `test_qt_gui.py` (295 teszt) nem futott le; csak a feliratot és szöveget érintő 17+1.
- Wayland/X11 és más Ubuntu-változatok (F8).
- Az `.ass` fájlok nagy mintán (valódi anime-feliratok) és az átfedő események viselkedése a felületen; a motor oldalán a mutációs fuzz-teszt lefut (AC-24).
- A külön indítás az ADR 0014 indítójával: az AL-1 nem készült el, ezért nem mérhető.

### 4. Döntés István számára

Nincs: az F3.1 a jóváhagyott specifikáció szerint indul. A jelentés jóváhagyását kérem a tervfájlba vitelhez (R1.14a).

## Változásnapló

| Dátum | Változás | Jóváhagyás |
|---|---|---|
| 2026-12-12 | 15. fejezet: az F0 audit jelentése (a jóváhagyott szöveg, változatlanul; csak a címsorszintek lettek eggyel mélyebbek) | István, 2026-12-12 |
| 2026-12-12 | 16. fejezet: az F1 specifikáció (a jóváhagyott szöveg, változatlanul; csak a címsorszintek lettek eggyel mélyebbek) | István, 2026-12-12 |
| 2026-12-19 | 17. fejezet: az F3 specifikáció (a jóváhagyott szöveg; a címsorszintek eggyel mélyebbek, az állapotsor „jóváhagyva”-ra változott) | István, 2026-12-19 |
| 2026-12-19 | 18. fejezet: az F3.0 jelentés (a jóváhagyott szöveg; a címsorszintek eggyel mélyebbek, az állapotsor „jóváhagyva”-ra változott) | István, 2026-12-19 |
