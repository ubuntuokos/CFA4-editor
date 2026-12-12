# CFA4 Premiere `.prproj` import – megvalósítási terv

**Dátum:** 2026-11-29  
**Státusz:** a terv tulajdonos által jóváhagyva (2026-11-29, a D1–D6 döntésekkel és a H1–H9 kiegészítésekkel, D7–D9 elfogadva); a terv minden további módosítása után a munka a tulajdonos újabb jóváhagyásáig áll (`docs/coordination.md` §2.10)
**Gap:** [G2](../gaps.md#g2-premieres-prproj-cannot-be-opened), beta-milestone B2 ([roadmap](../roadmap.md#beta-milestones)), a roadmap „Current focus” 2. pontja  
**Előzmény:** [`HLS-ABR-WEBVTT-2026-11-15.md`](HLS-ABR-WEBVTT-2026-11-15.md) (A1–B3 kész, PR #2111…#2137, beolvasztásra vár)  
**Becslés:** 75–126 Opus 5.5 ügynök-óra a kiegészítésekkel (alap 65–110; a gaps.md 60–120 órájából)

## Miért ez a következő nagy feladat

A HLS/DASH exporttal a kiadási (delivery) oldal első nagy köre lezárult. Hogy mi jön logikusan utána,
azt a VISION.md §6 (prioritás), a `docs/roadmap.md` és a nyitott PR-ok együtt döntik el:

1. **`.prproj` megnyitása a beta egyetlen kimondott blokkolója.** A `docs/roadmap.md` szerint a beta
   feltétele a „ready for real work ≥ ~75%” **és** a `.prproj` megbízható megnyitása; az átváltó
   szerkesztők meglévő munkája ma mind e mögött áll. A fájlformátum-paritás sora 0% (`docs/file-format-parity.md`).
2. **Gazdátlan.** A kódban nincs `prproj` (`grep -ri prproj crates apps python docs/plans` nem talál semmit),
   a ~150 nyitott PR között sincs ilyen témájú. Nem ütközik más projekttel (AGENTS.md R1.3, R1.4).
3. **Illeszkedik a VISION-hoz:** a §6 3. pontja „Premiere-paritás folytatása”; a Premiere az első sor a
   §4 táblában. A munka a meglévő `cfa4-interchange` crate mintáját követi (az MLT/Kdenlive/Shotcut
   import az előzmény: csak import, jelentés arról, ami nem jött át).
4. **Nem a Qt6-átállás útjába áll.** A Qt6-befejezés (CFA4-QT6-FINISH-001) és a tőle függő tervek
   (SCE-001 P1–P7, FFMPEG-BACKEND-R1, Élő stúdió S1) más munkamenetek projektjei; ezekhez nem nyúlunk.
   Az új felület (import-párbeszéd, jelentés) csak a Qt6 GUI-ba kerül (VISION §2.1, AGENTS.md R5.7).

**Mérlegelt, de most nem javasolt alternatívák:**

| Alternatíva | Miért nem most |
|---|---|
| Qt6-paritás lezárása (4.2, 5.5, 1.9, 1.10 sor) | más projekt, a gazda és a tulajdonos kezében; a kézi asztali ellenőrzés emberi munka |
| Publikálás (videómegosztók) | a VISION §8 nyitott döntése: *mely videómegosztókra*; az előbeállítások és a közösségi export (`social.rs`) már megvannak, a feltöltés külön döntés kérdése |
| További kiadási formátumok (G13: AS-11, XDCAM, MP3) | a legnagyobbak (DVD, Blu-ray, DCP/IMF, MPEG-2) már mások projektjei; a maradék kisebb hatású, mint a beta-blokkoló |
| Hardveres gyorsítás, Qt UI-hűség | nagyobb, több projektre szétosztott; hardvert és kézi mérést igényel |

## Kiinduló állapot

| Terület | Ami megvan | Ami hiányzik |
|---|---|---|
| `crates/interchange` | EDL, FCP7 XML, FCPXML, OTIO, AAF, OMF, ALE, MLT (import only); `Format`, `detect()`, `import()`, `Report`, `merge_into()` | `Format::Prproj` |
| Engine | `file.importAaf` és társai (`crates/engine/src/commands.rs`) | `file.importPrproj` |
| Idő | `cfa4_time::Tick` = 254 016 000 000/s | a Premiere ticks-értékének igazolása fixture-rel (P0) |
| Függőség | `roxmltree` (XML), `flate2` a `Cargo.lock`-ban | a `flate2` közvetlen függése az interchange-ben, `cargo deny` ellenőrzéssel |
| Fixture | a tulajdonos gépén `plan/premiere/fixtures/cfa4_ref.prproj` (maintainer-local, gitignore) | a felhős munkamenet nem látja; a repóba **semmi** nem kerülhet a `plan/premiere/`-ből (R4.5) |

## Elv: tiszta szoba (clean-room)

- Csak a tulajdonos **saját készítésű** projektfájljait olvassuk (a mi saját médiánkkal), és a fájl
  szerkezetét ezekről olvassuk le. Adobe-alkalmazás tartalmát nem olvassuk, nem bontjuk szét (R4.6);
  Adobe-asset (sablon, preset, LUT, ikon) nem kerül a repóba (R4.1).
- A `.prproj` gzip-tömörített XML. Az objektumokat azonosítók kötik össze (`ObjectID`, `ObjectRef`,
  `ObjectURef`, `ObjectUID`), ezt a fixture-ökről és a leírásunkról tanuljuk, nem külső elemzőkódból.
- Jelentés (`Report`) minden el nem fogadott elemről; **nem támogatott funkció soha nem hiba**,
  csak jelentéssor (mint a többi importernél). Hibát (`Err`) csak az olvashatatlan fájl ad.
- Soha ne omoljon össze (R2): nincs `unwrap`/`expect`/`panic`, a kicsomagolt méret és a hivatkozás-
  mélység korlátos (tömörítési bomba, körkörös hivatkozás), minden szám ellenséges bemenet (R2.4).

## Feladatok

Egy feladat = egy ág = egy PR = egy „Gazda: …” issue, mint a HLS-terv esetében; a következő a
megelőző PR-ra épül, ha az még nyitott, és ezt a PR leírása kimondja (§2.1).

| # | Feladat | Tartalom | Átvétel (teszt) | Óra |
|---|---|---|---|---|
| **P0** | Fixture-ok és szerkezeti felmérés | **A tulajdonos kell hozzá** (D1). Kis projektek a Premiere-ben: üres sorozat; egy klip; több sáv; átúsztatás; marker; bin-ek; sebességváltás; Motion/Opacity/Volume kulcskockákkal. Rövid szerkezeti leírás `docs/` alá | a leírás minden állítása egy fixture-ből ellenőrizhető | 6–10 |
| **P1** | Olvasó és objektumgráf | `Format::Prproj`, `detect()` (gzip-azonosító + `<PremiereData`), kicsomagolás korláttal, `ObjectID`-térkép, ciklusvédelem; üres projekt → `Error::Empty` | proptest + hibás/csonka/bomba-fájlok; nincs panic | 10–15 |
| **P2** | Sorozatok, sávok, klipek | sorozat-beállítások (méret, képkocka-ráta, mintavétel), sávok, klipek, be/ki pontok, médiahivatkozások → `Imported`; idő ticks-ben | az importált idővonal egyezik a fixture-rel (kocka-pontosan) | 12–20 |
| **P3** | Bin-ek, címkék, markerek | mappaszerkezet (`BinId`), címkeszínek, klipnevek, sorozat- és klipmarkerek (fejezet, komment) | bin-fa és marker-szám egyezik | 6–10 |
| **P4** | Sebesség, átmenetek, hang | sebességváltás és visszafelé játszás, a gyakori átmenetek (átúsztatás, dip to black…) a CFA4 megfelelőjére; hangsáv-erősítés, némítás | klipenként összevetve; a nem támogatott átmenet jelentéssor | 10–18 |
| **P5** | Effektparaméterek | Motion, Opacity, Volume, Lumetri alap, kulcskockák és interpoláció → a CFA4 effektjei; minden más: jelentéssor az effekt nevével | paraméter-egyezés tesztek; a jelentés felsorolja a kimaradtat | 10–18 |
| **P6** | Parancs, CLI, Qt-felület | `file.importPrproj` (ID szerint hívható: UI, CLI, vezérlőcsatorna, MCP), `cfa4-cli`, Qt import-párbeszéd és **jelentés-ablak** (mit hoztunk át, mit nem), fordítás az `i18n/*.tsv`-ekbe (R5.8) | `python/tests/test_qt_gui.py` új sorok; a parancs megjelenik a menüben | 8–14 |
| **P7** | Keményítés és dokumentáció | mutációs fuzz (mint OTIO-3.1), nagy projekt teljesítménye, regressziós tesztek, `docs/file-format-parity.md`, `docs/gaps.md` G2, `ROADMAP.md`, `docs/roadmap.md` B2 sor frissítése, a kihagyott fizikai tesztek a `docs/development/deferred-physical-tests.md`-be (R1.15) | `cargo xtask ci` + tesztek zöldek; paritás-dokumentumok frissek | 5–9 |

Közös fájlokban (`lib.rs` `Format::ALL`, `i18n/*.tsv`, `docs/*-parity.md`, `Cargo.toml`, `Cargo.lock`)
csak a saját soraimat adom hozzá (R1.10). A render-leltár (`docs/audit/render-f0a/call-graph.*`) a
publikus API-változás után újragenerálandó.

## Nem része (későbbi, külön döntéssel)

- `.prproj` **export** („Selection as Premiere Project”); a gaps.md is „később”-nek jelöli.
- Premiere-effektek teljes katalógusa; a gyakoriakon túl jelentéssor.
- A Premiere-rel összevetett képminőség-mérés (G1, fidelity harness) – külön gap.
- Dinamikus linkelés After Effects-kompozíciókhoz, Productions (`.prodset`), megosztott projektek.

## Kockázatok

| Kockázat | Kezelés |
|---|---|
| A fixture a tulajdonos gépén van, a felhős munkamenet nem éri el | D1: a tulajdonos kis projekteket ad (vagy a távoli eszközön át, külön engedéllyel olvasható); addig a P0 áll |
| A formátum verziónként változik | P0 felméri a 2026-os (26.x) szerkezetet; régebbi verzió: legjobb tudás szerint, jelentéssel (D3) |
| Adobe-tartalom bekerül a repóba | a repóba csak szintetikus, kézzel írt minimális XML kerül, vagy a tulajdonos által kifejezetten jóváhagyott, saját anyagú fájl (D1) |
| Túl nagy PR-szám (R1.11: 30 fölött új témát csak kifejezett kérésre) | jelenleg ~150 nyitott PR; István „haladj logikusan tovább” kérése és e terv jóváhagyása együtt számít kifejezett kérésnek (D5) |
| Ütközés más importerrel a közös `lib.rs`-ben | csak a saját sorok; az interchange más PR-jait nem érintem |

## A CFA4 szabályai

GPL-3.0-or-later (R3.1); új függőség csak GPL-3-kompatibilis licenccel, `cargo deny check` zöld (R3.3);
minden idő `cfa4_time::Tick` (R5.10); Rust első; nincs `unsafe` (R2.3); a Qt-felület a `python/cfa4_qt/`-ben
(R5.7); fordítás csak `i18n/*.tsv`-be (R5.8); egy PR = egy téma (R1.6); a `main`-be nem olvasztok be,
a PR-t „Ready for review”-nak jelölöm, és „Gazda: …” issue-t nyitok (R1.7, R1.12).

## Tesztelés

Minden feladat a saját tesztjével együtt kerül be. Futtatás (R6.1): `cargo xtask ci`, majd
`cargo test --release -p cfa4-interchange -p cfa4-engine -p cfa4-cli` (a teljes munkaterület-teszt a
felhős környezet 2 órás határát meghaladja; a teljes futást a gazda indítja a `cfa4-full-validation`
címkével); Pythonnál `ruff`, `mypy`, `pytest`. A PR-bizonyíték a szűretlen napló (R6.3).

## Döntések (a tulajdonos 2026-11-29-én elfogadta, a terv ezekkel együtt jóváhagyva)

| # | Kérdés | Javaslat |
|---|---|---|
| **D1** | Honnan jönnek a fixture-ök? | A tulajdonos kis, saját médiás projekteket készít a P0-hoz. A repóba szintetikus, kézzel írt minimális `.prproj` kerül; az eredeti fájlok helyben maradnak, és egy opcionális teszt (a `CFA4_FONTS_DIR` mintájára) csak akkor fut, ha a mappa megvan |
| **D2** | Hatókör | Csak import (P0–P7); az export külön terv |
| **D3** | Mely Premiere-verziók? | Elsődlegesen Premiere Pro 2026 (26.x); régebbi verziók legjobb tudás szerint, jelentéssel |
| **D4** | Kicsomagolás | `flate2` közvetlenül az `cfa4-interchange`-ben (már a `Cargo.lock`-ban), korlátos kimenettel; saját inflate nem szükséges |
| **D5** | Mehet-e a munka a 30-nál több nyitott PR mellett (R1.11)? | Igen, a jóváhagyás kifejezett kérésnek számít; egy feladat egy PR, mint a HLS-tervnél |
| **D6** | Ez legyen-e a következő nagy feladat? | Igen (a javaslat elfogadva); ha mégis más (például Publikálás vagy Qt6-paritás), a terv ennek megfelelően cserélendő |

A P0 a tulajdonos által készített fixture-ökre vár (D1); P0 nélkül a P2-től nem lehet átvenni a lépéseket.

## Kiegészítések (hiánypótlás) – jóváhagyva (2026-11-29)

> Ez a szakasz István 2026-11-29-i „hiányokat pótolni kell” kérésére készült; a tulajdonos ugyanazon a napon jóváhagyta,
> és a H9 javaslatait (D7–D9) elfogadta. A kiegészítés a fenti terv része, a terv egésze jóváhagyott.

### H1. Médiahivatkozások és offline média (hiányzott a P2-ből)
- A Premiere abszolút és relatív útvonalat is tárol; az importált klip médiája a `Link Media` meglévő logikáját
  használja (ujjlenyomat, mappa-átképezés), nem új relink-kód.
- A hiányzó fájl **offline média** lesz (saját slate), jelentéssel; az import nem bukik el miatta.
- Átvétel: teszt hiányzó, áthelyezett és Unicode-útvonalú médiával (lásd `tests/file_urls.rs` elve).

### H2. Szerkezeti elemek, amelyek nem szerepeltek a feladatlistán
| Elem | Kezelés | Lépés |
|---|---|---|
| beágyazott sorozat (nested) | a meglévő `nest` modellre képezve; mélységkorlát | P2 |
| almásolat (subclip), mester-klip | `Make Subclip` megfelelőre | P3 |
| módosító réteg (adjustment layer) | a CFA4 adjustment layerére | P5 |
| multicam, szinkronizált klipek | első körben jelentéssor, nem átvétel | P4 jelentés |
| feliratsávok (captions) | a `CaptionTrack`-re, ha a fixture-ben van; különben jelentés | P3 |
| grafikai klipek, Essential Graphics | jelentéssor (a nem támogatott marad rés/slate) | P5 jelentés |
| üres sávok, zárolt és némított sávok | sávállapot átvétele | P2 |

### H3. Jelentés (Report) pontos szerkezete
Minden jelentéssor: típus (info/warn), elem neve, a sorozat és a klip azonosítója, ok. A Qt jelentés-ablak
szűrhető, másolható, és a parancs ugyanezt adja vissza JSON-ként (UI, CLI, MCP ugyanazt látja).
Automation-azonosítók: `import.prproj.report`, `import.prproj.reportFilter` (VISION: minden widget ügynökvezérelhető).

### H4. Folyamat, teljesítmény, megszakítás
- Nagy projekt (több száz sorozat, százezres objektumszám): célérték P7-ben mérve a referenciagépen
  (`docs/development/reference-machine.md`), nem becsült szám.
- Az import háttérszálon fut, `catch_unwind` alatt (R2.5), folyamatjelzővel és megszakítással; félbeszakítás
  után a projekt változatlan marad (atomi összefésülés, `merge_into`).
- Kicsomagolt méret felső korlátja és objektumszám-korlát konfigurálható konstans, a korlát túllépése jelentés + hiba.

### H5. Biztonság
- `roxmltree` nem old fel külső entitást; ezt a P1 tesztelje (XXE-minta, milliárd-nevető/entitás-bomba).
- Médiaútvonalból a import soha nem olvas fájlt, csak a meglévő relink kérdezi le, a felhasználó mappáin belül.
- A projektfájl tartalma adat, nem utasítás; script- vagy plugin-hivatkozást nem hajtunk végre.

### H6. Verziómátrix és kompatibilitás
A P0 rögzíti, mely Premiere-verzió(k)ból készültek a fixture-ök (a fájl saját verziómezője alapján). Ismeretlen
vagy újabb verzió: import legjobb tudás szerint, `warn` sorral a verzióról. A mátrix a `docs/file-format-parity.md`-be kerül.

### H7. Tesztek, amelyek hiányoztak
- Keresztformátum-ellenőrzés: ugyanaz a sorozat FCP7 XML-ként exportálva Premiere-ből és `.prproj`-ként importálva
  azonos idővonalat adjon (a meglévő FCP7 import az orákulum), eltérés = hiba vagy jelentéssor.
- Visszafelé kompatibilitás: az importált projekt `.fcproj`-ként menthető, újranyitható (alpha-kapu).
- Parancs szerződés: `file.importPrproj` paraméterei és hibaüzenetei dokumentálva az `engine` parancslistában.

### H8. Dokumentáció és a feladatlista módosításai
- P2 kiegészül H1-gyel és a sávállapottal; P3 a subclip-pel és a feliratokkal; P4 a multicam jelentéssel;
  P6 a H3 szerinti jelentés-ablakkal és automation-id-kkel; P7 a H4 teljesítménymérésével és a H7 tesztjeivel.
- A becslés a kiegészítésekkel: **+10–16 óra**, összesen **75–126 óra** (a gaps.md 60–120 órás sávjának felső széle fölött; ha ez
  nem elfogadható, a multicam, a feliratok és a módosító réteg kihagyható a P5-ből jelentéssorral, ez –6–8 óra).

### H9. Döntések (elfogadva 2026-11-29, a javaslatok szerint)
| # | Kérdés | Javaslat |
|---|---|---|
| **D7** | A H2 táblázat elemei a P2–P5-be kerüljenek, vagy külön P8 lépésbe? | A P2–P5-be, kivéve a multicam (jelentéssor) |
| **D8** | Kell-e külön teljesítménycél (pl. 500 sorozat X másodperc alatt)? | Igen, de értéket csak a P7 mérése után rögzítünk, a referenciagépen |
| **D9** | Az offline média slate-je a meglévő legyen, vagy külön „prproj hiányzik” jelzés? | A meglévő slate, a jelentésben a pontos ok |
