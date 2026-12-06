# CFA4-UNDO-STRUCTURE-SHARING-001 – Szerkezetmegosztó undo (terv, FINAL 1.0)

**Állapot:** FINAL 1.0 – JÓVÁHAGYOTT (István, 2026-11-29, kétszer megerősítve; a fejlesztés indulhat a §3 szerint): a §3 lépések és a §6 döntések a javaslat szerint elfogadva. Kód és PR nincs; a terv **nem kerül a repóba, nem megy PR-be**, csak ez az `.md` fájl marad a `plans/` mappában (István, 2026-11-29; ez felülírja a D6 javaslatát).
**Dátum:** 2026-11-29
**0. lépés kész (2026-11-29):** [`reports/UNDO-STRUCTURE-0-PROFIL-2026-11-29.md`](../reports/UNDO-STRUCTURE-0-PROFIL-2026-11-29.md). Release, #2035 ág: 2000 klipes `timeline.place items` 2,4 s (négyzetes); egy szerkezeti szerkesztés 2000 klipes sávon 3,7 ms ≈ 1,8 µs/klip, szinte csak a szekvencia mély klónja; `check()` 6 µs. A D2 küszöb (≤ 1 s, ≤ 5 ms/10 000 klip) **nem teljesül**. Következtetés: **A0 + B valószínű**; a felhős mérést a referenciagépen meg kell ismételni. A §1 korábbi „223 µs” mérése 16× alulbecslés volt (egyszerű klip). A 1. lépés (A0) a #2035 beolvasztására vár (gazda-issue #2036).
**Alap:** `CinemaFundArchitecture4` `main` @ `0d1891bb`; a `edit_group`-ot a #2035 PR ága (`bbd0b540`) szerint olvastam, mert az még nincs a `main`-ben.
**Hely:** tulajdonosi szabály szerint a terv `.md` fájlban van, nem PR-ban (a `docs/coordination.md` §2.11-től eltérő tulajdonosi döntés).
**Elolvasva:** `VISION.md`, `docs/coordination.md` (§2.8, §2.10, §2.11), `AGENTS.md` (§0 never crash, teljesítménykapu).

## 1. Kiindulás: mit mértek a #2035-ben, és mit jelent

A #2035 jegyzet (`CTX-C0-OOM-2000-KLIP`): a `timeline.place` `items`-szel 2000 klipnél OOM volt, mert az `edit_group` szerkesztésenként egy teljes pillanatképet tartott. A PR ezt javítja (2000 klip: 64 MB). Megmaradt: **az idő**, 2000 klip ≈ 11 s dev-buildben, négyzetes; a jegyzet szerint ez szerkezetmegosztó vagy delta-alapú undót kíván.

**Saját ellenőrzésem a kódon, ami árnyalja ezt:**

1. A doc-komment (`crates/engine/src/lib.rs:8`) „structural sharing of untouched items”-t állít, de ez **csak szekvencia-szinten igaz**. `ItemKind::Sequence(Arc<Sequence>)` (`crates/project/src/lib.rs:343`), és csak a `transcripts` is `Arc`. A `Project` többi része (`items: BTreeMap<ItemId, ProjectItem>`, `Bin`, `source_graphics`, `narrations`, `objects`…) mély másolat.
2. `Session::edit` (`lib.rs:997`) minden szerkesztésnél `(*self.project).clone()`-t csinál, majd a szerkesztett szekvenciát `Arc::make_mut` **mélyen klónozza**, mert az undo-pillanatkép még tartja. Tehát egy szerkesztés ára ≈ a szerkesztett szekvencia mérete (`Vec<Track>` → `Vec<TrackItem>` → `effects`, `markers`, `interchange`…).
3. Plusz klónok szerkesztésenként: `edit_sequence_as` (`lib.rs:1117`), `place_item` (`commands.rs:1245`), `multicam.rs:301`, `sequence_tools.rs:735` mind `Arc::new(p.clone())` pillanatképet készít a médiaidőtartam-lekérdezéshez.
4. Az `UndoMark` / `revert_to` az undo-bejegyzések `Arc<Project>` **pointer-azonosságára** épül (`Arc::as_ptr`, `lib.rs:1073`, `1081`). Bármely terv, amely az undo-bejegyzés alakját változtatja, ezt újra kell, hogy gondolja.
5. Az undo-verem belsejébe **75 fájl** nyúl közvetlenül (`history.undo`/`history.redo`: `clip_ops.rs`, `graphic_templates.rs`, `graphics.rs`, sok teszt), és a `history.limit` is több helyen írt (200).

**Új mérés (ebben a munkamenetben, felhős gép, 4 mag, `--release`, csak a `cfa4-project` crate):** 1 szekvencia, 1 videosáv, N egyszerű klip (nincs effekt, 656 bájtos `TrackItem`), `Project::clone` + `make_mut` a szekvencián:

| N klip | egy szerkesztés ára | csak `Project::clone` (szekvencia megosztva) |
|---|---|---|
| 200 | 12 µs | 0,26 µs |
| 2000 | 223 µs | 0,29 µs |
| 10 000 | 1,16 ms | 0,26 µs |

(A mérőprogram a munkamenet scratchpadjén van, nem része a repónak; a kódja kérésre a tervhez csatolható.)

**Következtetés:** a szekvencia-klón lineáris, és release-ben 2000 klipnél 2000 szerkesztés ≈ 0,45 s, nem 11 s. A 11 s (dev-build, valódi klipek effektekkel) tehát **nem magyarázható csak az undo-klónnal**. A további gyanúsítottak (nem mértem, nem találgatok róluk): a szerkesztési algebra O(N) átfedés-keresése klipenként, a `Sequence::check()` minden szerkesztés után (`lib.rs:1127`), a 3. pont plusz `Project` klónjai (a médiaelemek mély klónja, nagy projektnél), a dev-profil. **Ezért a terv 0. lépése profilozás, és a szerkezet-átalakítás csak az eredmény után indulhat.**

## 2. Megközelítések

### A0 – Tranzakciós csoport (nem undo-szerkezet, hanem szerkesztési mód)
Az `edit_group` belsejében a szerkesztések a munkapéldányon helyben dolgoznak (`Arc::make_mut`, a csoport elején egyszer klónozva), nem klónozzák újra a projektet. Az undo-lépés a csoport elején elmentett állapot, mint ma. A 3. pont négy felesleges pillanatkép-klónja csoporton belül kivehető (a médiaidő-lekérdezés a csoport eleji állapotból vagy a munkapéldányból).
- **Előny:** kicsi, helyi (`lib.rs` + 4 hívóhely), az undo API és a `history.undo` 75 fájlja érintetlen, a #2035 `group_base` logikájára épül. A négyzetes tömeges parancsok (`timeline.place items`, feliratimport, DCP-import, kreditek) lineárisra esnek.
- **Hátrány / kockázat:** az `edit` jelenlegi garanciája, hogy hiba esetén az adott szerkesztés **semmit sem változtat**. Helyben szerkesztve egy félbehagyott closure részleges változást hagyhat. A mai csoportok (pl. `place_items`) hibánál az egész csoportot visszagörgetik (`?`), így ott ez biztonságos; de egy csoport, amely elnyel egy belső hibát és folytatja, eltérne. Ezért kell egy átvizsgálás a 11 `edit_group` hívóhelyen, és tulajdonosi döntés (D3). Egyedi szerkesztésre (csoporton kívül) nem hat.
- **Nem old meg:** az egyedi szerkesztés lineáris árát nagy szekvencián (10 000 klip: ≈ 1,2 ms release, egyszerű klippel).

### B – Perzisztens (megosztott) adatszerkezet: `Arc<Track>` / `Arc<TrackItem>` vagy `imbl`/`rpds` vektor
A `Sequence.video_tracks`/`audio_tracks` elemei `Arc<Track>`, és/vagy a `Track.items` `Vec<Arc<TrackItem>>` (vagy perzisztens vektor). Egy szerkesztés csak a módosított sávot/klipeket klónozza; az undo-pillanatkép a többivel osztozik. A `Project.items` (médiaelemek) `Arc<ProjectItem>` lehet.
- **Előny:** egyedi szerkesztés ára O(módosított rész) (perzisztens vektornál O(log N)); az undo memóriája is a változással arányos, nem a projekttel. A `UndoMark` pointer-azonossága megmarad (a `Project` Arc-ja továbbra is egyedi).
- **Hátrány / kockázat:** nagy API-érintés. `video_tracks`/`audio_tracks` **1347 előfordulás 241 fájlban**, a `.items` mutáló hívásai (`push`/`insert`/`remove`/`retain`/`sort`/`iter_mut`/indexelés) **586 helyen**. Az `iter_mut()` minden megosztott elemre klónt kényszerítene (ciklus, amely csak néhány elemet módosít, mégis mindet klónozná), ezért a forró hívóhelyeket át kell nézni. A perzisztens vektor nem ad szeletet (`&[T]`), `sort`/`binary_search`/`windows` kevésbé kézre esik. `serde`-kompatibilitás (a projektfájl-formátum nem változhat) tesztelendő. Új függőség (`imbl`/`rpds`: MPL-2.0; GPL-3.0-kompatibilis, de `cargo deny check licenses` és a `docs/licensing.md` szerinti ellenőrzés szükséges, ezt **nem** ellenőriztem). Az `Arc<TrackItem>` változat függőség nélküli.
- **Mikor éri meg:** ha a 0. lépés szerint a klón valóban a szűk keresztmetszet, vagy a sima (nem csoportos) szerkesztés késleltetése nagy projekten nem fér a küszöbbe (D2).

### C – Delta-alapú undo (inverz-javítás vagy diff)
Az undo-lépés nem pillanatkép, hanem a változás inverze: vagy parancsonként kézzel írt inverz (a „command” minta), vagy automatikus diff a szerkesztés előtti és utáni `Sequence` között.
- **Előny:** a legkisebb undo-memória, a legtöbb kontroll.
- **Hátrány / kockázat:** a legnagyobb átírás. Kézi inverz: 118 `.edit(`, 152 `.edit_sequence(`, 6 `.edit_sequence_as(`, 9 `.edit_merged(` hívóhely, mindegyiknél inverz, és minden hiba **adatvesztés** a visszavonásban (`AGENTS.md` §0). Automatikus diff: csak megosztott szerkezettel (B) olcsó, nélküle a diff maga is O(N). A `history.undo` 75 fájlja, a `UndoMark`, a `revert_to`, az „előtte állapot” tárolása (`group_base`), a History panel mind átíródik. **Nem javaslom** külön lépésként; ha kell, B-re épülő automatikus diffként.

### Összevetés

| | A0 | B (Arc / perzisztens) | C (delta) |
|---|---|---|---|
| Tömeges parancs ideje | lineáris | lineáris | lineáris |
| Egyedi szerkesztés, 10k klip | változatlan | ~O(1)–O(log N) | ~O(változás) |
| Undo memória | változatlan (pillanatkép, de nincs közbenső) | a változással arányos | a változással arányos |
| API / tesztérintés | kicsi | nagy (241 fájl) | a legnagyobb |
| Adatvesztés-kockázat | kicsi (átvizsgálandó) | közepes | magas |

## 3. Javasolt lépések (jóváhagyás után)

0. **Profil a javítatlan okról** (nincs szerkezeti változás): a #2035 `timeline.place items` 2000 klipre release-ben, `perf`/időzítő a következőkre: `Session::edit` klón, `make_mut` klón, `Sequence::check()`, szerkesztési algebra, a 4 plusz pillanatkép-klón. Mérőszám: ms/szerkesztés N = 200 / 2000 / 10 000 klipnél, valódi klipekkel (effekttel, kulcskockákkal), a referenciagépen (`docs/development/reference-machine.md`), a felhős eredmény mellett. Eredmény: jegyzőkönyv, ami eldönti az A0/B arányt.
1. **A0** (ha a profil a tömeges úton a klónt/pillanatképet mutatja): tranzakciós csoport + a 4 felesleges pillanatkép megszüntetése; átvizsgálás a 11 `edit_group` hívóhelyen; teszt: hibás belső szerkesztés a csoportban → teljes visszagörgetés, panic-ág (`catch_unwind`), beágyazott csoport, `UndoMark`/`revert_to` változatlan. Visszagörgetési regressziós teszt kötelező (`AGENTS.md` §0).
2. **Újramérés** ugyanazzal a mérőszámmal. Ha a döntési küszöb (D2) teljesül, a terv itt lezárul.
3. **B első fele** (csak ha kell): `Arc<Track>` a `Sequence`-ben, majd `Project.items` → `Arc<ProjectItem>`; mérés után a `Track.items` → `Vec<Arc<TrackItem>>`. Lépésenként külön PR, minden lépés zöld állapot (`cargo xtask ci` + a teljes teszt), a `main`-ben mérhető nyereséggel.
4. **C** csak külön, újabb tervvel.

A 0. lépés (profil) folyamatban: a mérés jegyzőkönyve külön `.md` a `reports/` alatt.

Minden lépés: új ág a friss `main`-ből, egy PR = egy téma, kész PR „Ready for review”, „Gazda: …” issue a beolvasztandó PR-okkal; a beolvasztás a gazda dolga. Fejlesztés csak a terv jóváhagyása után indul (`docs/coordination.md` §2.10), és tervmódosításnál megáll.

## 4. Kockázatok

- **Rossz ok kezelése:** ha a szerkezetet alakítjuk át, de a lassúság az algebrában vagy a `check()`-ben van, nagy kockázattal, nyereség nélkül dolgoztunk. Ezért a 0. lépés.
- **Visszavonás helyessége:** az undo adatvesztés-érzékeny (`AGENTS.md` §0). Minden változtatáshoz regressziós teszt, amely a változtatás előtt elbukott volna.
- **`UndoMark` pointer-azonosság** (`lib.rs:1073`): B-nél megmarad, C-nél cserélendő.
- **Memória visszatartása:** megosztott szerkezetnél egy hosszú undo-előzmény (200 lépés, `History.limit`) a megosztott elemeket életben tartja; a „csoporton kívüli 200 lépés” memóriaplafon (a #2035 jegyzet 2. pontja) **nincs mérve**, a 0. lépésbe felveszem.
- **Közös fájlok** (`Cargo.toml`, `Cargo.lock`): új függőség (B, perzisztens vektor) a `coordination.md` §2.5 szerint csak a saját sorral.
- **Projektfájl-formátum:** a `serde` alak nem változhat; régi projektek megnyílnak (teszt: meglévő fixture-ök).
- **Átfedés más projektekkel:** a motor (`crates/engine`) több projektet érint; B/C előtt a `docs/coordination.md` §2.8 szerinti jelzés a gazdának.

## 5. Hatás a meglévő API-ra és tesztekre

- **A0:** publikus API nem változik; `Session::edit_group` jelentése azonos. Tesztek: `place_items_tests`, `history_tests`, a csoportot használó tesztek; új: lásd 1. lépés.
- **B:** a `Sequence`/`Track` mezőtípusai változnak: a `video_tracks`/`audio_tracks` hívók (241 fájl) és a mutáló `.items` hívók (586 hely) érintettek; a legtöbbje `Deref` miatt fordul, de a mutációk `Arc::make_mut` hívást kérnek. A `cfa4-project` crate publikus típusai változnak, ezért az L0–L4 rétegzés (`cargo xtask layers`) és a függő crate-ek (`ui-egui`, `automation`, `export`) mind fordítandók.
- **C:** a `history.undo` 75 fájlja, a History panel (`history.list` ma csak címkéket ad), `revert_to`.
- Egyik változat sem érinti a vezérlőcsatorna / MCP / CLI parancsazonosítóit.

## 6. Döntések (mind a javaslat szerint elfogadva, István, 2026-11-29; D6: nincs PR, a terv `.md` marad)

| # | Döntés | Elfogadott ajánlás (döntés) |
|---|---|---|
| D1 | A **0. lépés** (profil) jóváhagyása, és hogy a szerkezeti munka csak utána indul? | Igen. A mostani adatok szerint a klón release-ben nem magyarázza a 11 s-ot. |
| D2 | **Küszöb**: mikor elég? Pl. `timeline.place items` 2000 klip ≤ 1 s release-ben a referenciagépen, és egy egyedi szerkesztés 10 000 klipes szekvencián ≤ 5 ms. | Ezt vagy saját számot kérem; a küszöb nélkül nem dönthető el, kell-e B. |
| D3 | **A0 szemantika**: csoporton belül a hibás szerkesztés ne legyen önállóan visszagörgetve (az egész csoport igen)? | Igen, a 11 hívóhely átvizsgálásával; ha egy hívóhely elnyeli a hibát, ott marad a mai módszer. |
| D4 | **B függőség**: `Arc<TrackItem>` (nincs új függőség) vagy perzisztens vektor (`imbl`/`rpds`, MPL-2.0, ellenőrzés kell)? | `Arc`-alapú először; perzisztens vektor csak ha a mérés kéri. |
| D5 | **C (delta)** kimarad a tervből? | Igen, külön terv, ha egyszer kell. |
| D6 | A terv **repóba kerülése**. | ELDÖNTVE: nem kerül repóba, nincs PR; a terv csak `.md` a `plans/` alatt. |
| D7 | Projekt-hovatartozás: új projekt/azonosító, vagy a CONTEXT-MODE-001 C-sorozatának része (a #2035 oda tartozik)? Ez dönti el, melyik terv ad jóváhagyást a fejlesztéshez (§2.10). | Új, saját projekt, mert a motor-undo nem a Context Mode része. |

## 7. Nyitott, nem ellenőrzött

- A 11 s dev-buildben mért idő bontása (1. pont): nincs profil, a terv nem állítja, hogy a klón az ok.
- A klipenkénti valódi méret effektekkel, kulcskockákkal: a mérésem egyszerű klippel készült, tehát alsó becslés.
- `imbl`/`rpds` licenc- és `cargo deny` státusza.
- A #2035 `group_base` logika a `main`-ben még nincs benne; az A0 a #2035 beolvasztására épül (egy PR = egy téma, nem építünk nyitott PR-ra, `coordination.md` §2.1).
