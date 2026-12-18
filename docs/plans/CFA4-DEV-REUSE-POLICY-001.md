# CFA4-DEV-REUSE-POLICY-001
## Reuse First – Adapt Before Rebuild
### Külső forráskód, komponensek és runtime-ok jogszerű átvételének fejlesztési szabályzata

**Dokumentumazonosító:** CFA4-DEV-REUSE-POLICY-001  
**Verzió:** 1.0  
**Állapot:** Fejlesztési terv – jóváhagyásra előkészítve  
**Célrendszer:** CinemaFundArchitecture4 (CFA4)  
**Hatókör:** CFA4 fejlesztési szabályzat, technológiaértékelés, komponensintegráció és kiadási megfelelőség  
**Végrehajtási korlátozás:** Ez a dokumentum kizárólag terv. Nem engedélyez repository-módosítást, kódírást, telepítést, függőségfelvételt vagy éles integrációt.

**Kapcsolódó, kötelező dokumentumok (CFA4-editor):** [`docs/licensing.md`](../licensing.md) (a licencjog elsődleges forrása), [`docs/rules/platform.md`](../rules/platform.md), [`docs/rules/assets.md`](../rules/assets.md), [`docs/rules/never-crash.md`](../rules/never-crash.md), [`docs/excluded-technologies.md`](../excluded-technologies.md), [`docs/coordination.md`](../coordination.md), [`CFA4-RULE-PERF-GATE-001`](CFA4-RULE-PERF-GATE-001.md), [`CFA4-SECURITY-001`](CFA4-SECURITY-001.md), [`VISION.md`](../../VISION.md), [`AGENTS.md`](../../AGENTS.md).

---

## 1. Vezetői összefoglaló

A CFA4 fejlesztési módszertan egészítse ki a **Reuse First – Adapt Before Rebuild** elvvel. Új funkció vagy alrendszer tervezésekor a fejlesztőnek először meg kell vizsgálnia, hogy létezik-e olyan külső implementáció, könyvtár, teljes komponens vagy runtime, amely jogszerűen átvehető és a CFA4 követelményeihez illeszthető.

Ha megfelelő megoldás létezik, annak újrahasznosítása élvezzen elsőbbséget az újraírással szemben. Ez nem jelent automatikus átvételt: minden jelöltnek át kell mennie a licenc-, eredet-, biztonsági, architekturális, karbantarthatósági és tesztelési kapukon.

**Alapelv:** a CFA4 ne fejlesszen újra olyan működő képességet, amely megfelelő minőségben, jogszerűen és fenntarthatóan átvehető. A külső kód átvétele ugyanakkor nem írhatja felül a CFA4 architektúráját, platformkorlátait, biztonsági modelljét vagy minőségi követelményeit.

Ez a szabályzat a folyamatot írja le. A licencelési szabályokat nem duplikálja és nem módosítja: azok az irányadó [`docs/licensing.md`](../licensing.md) szerint érvényesek. Ellentmondás esetén a `docs/licensing.md`, a `docs/rules/*` és az `AGENTS.md` az irányadó.

## 2. Célok

1. A párhuzamos és szükségtelen újrafejlesztés csökkentése.
2. A már működő, tesztelt külső implementációk hasznosítása.
3. Teljes komponensek és runtime-ok átvételének szabályozott lehetővé tétele.
4. A jogi és licencelési kockázatok megelőzése.
5. A külső kód eredetének, verziójának és módosításainak visszakövethetősége.
6. A CFA4 hosszú távú karbantarthatóságának és kiadhatóságának megőrzése.
7. Annak biztosítása, hogy a kódátvétel illeszkedjen a CFA4 nyelvi és folyamatmodelljéhez (portolás alapértelmezés szerint, izolált folyamat, ahol az indokolt).

## 3. Hatókör és fogalmak

A szabályzat az alábbiakra vonatkozik:

- külső repository-ból átvett forráskódrészletek;
- teljes vagy részleges könyvtárak és csomagok;
- önálló alkalmazásként vagy szolgáltatásként integrált komponensek;
- teljes alrendszerek és runtime-ok;
- generált kód, sablonok, build- és fejlesztőeszközök;
- közvetlen és tranzitív függőségek;
- dokumentáció, modellek, adatállományok és egyéb nem kód jellegű artefaktumok, amennyiben azok a szoftverrel együtt kerülnek terjesztésre.

**Kódátvétel:** külső forráskód beemelése, másolása, módosítása vagy származékos változatának létrehozása.

**Függőségként használat:** külső komponens verziózott csomagként vagy könyvtárként történő felhasználása anélkül, hogy annak forrását szükségképpen a CFA4 repository-ba másolnák.

**Folyamat-/szolgáltatáshatárú integráció:** külső komponens külön folyamatként, szolgáltatásként vagy IPC/API interfészen keresztül történő futtatása. Ez önmagában nem szünteti meg a licencelési kötelezettségeket; a konkrét terjesztési és összekapcsolási modell jogi értékelése továbbra is szükséges.

**Runtime-átvétel:** egy külső projekt végrehajtási környezetének, életciklus-kezelésének és működési mechanizmusainak részleges vagy teljes adaptálása.

**Worker:** külön folyamatban, a CFA4 biztonsági rétege (CFA4-SECURITY-001) szerinti profilban futó komponens, amely a CFA4-gyel a worker-protokollon (CFA4-AI_modules ADR 0008) keresztül beszél.

## 4. A három átvételi szint

| Szint | Megnevezés | Példa | Kötelező értékelés |
|---|---|---|---|
| A | Kódrészlet / könyvtár | algoritmus, parser, codec-adapter | licenc, eredet, biztonság, teszt |
| B | Teljes komponens / alrendszer | médiafeldolgozó modul, agent-orchestrator | A szint + interfész, erőforrások, integrációs teszt |
| C | Teljes runtime | ütemező, workflow-runtime, agent-runtime | B szint + életciklus, izoláció, hibakezelés, frissítés és üzemeltetés |

Mindhárom szint engedélyezhető, ha az összes kötelező kapu teljesül. A magasabb szint nem jelent alacsonyabb ellenőrzési szigort.

## 5. Kötelező döntési sorrend: Reuse First

Minden új, érdemi funkció esetén a fejlesztési terv tartalmazza a következő vizsgálatot:

1. **Meglévő CFA4-megoldás:** van-e már használható belső komponens?
2. **Külső megoldás felkutatása:** van-e aktívan karbantartott, megfelelő funkcionalitású projekt?
3. **Átvételi forma összehasonlítása:** forráskód-átvétel, függőség, külön folyamat vagy csak technológiai referencia?
4. **Licenc- és jogi vizsgálat:** jogszerű-e a kívánt felhasználás, módosítás és terjesztés a `docs/licensing.md` §3 szerint?
5. **Műszaki vizsgálat:** teljesíti-e a CFA4 platform-, architektúra- és minőségi követelményeit? Ha a technológia a [`docs/excluded-technologies.md`](../excluded-technologies.md) nyilvántartásában kizártként vagy nem preferáltként szerepel, a teljesítménykapu (CFA4-RULE-PERF-GATE-001) szerint kell eljárni: a kizárt technológia nem automatikusan tiltott donor, ha bizonyíthatóan nem rontja a CFA4 működését, teljesítményét, stabilitását vagy élményét; a licenc- és biztonsági követelmények változatlanul érvényesek.
6. **Teljes költség vizsgálata:** integráció, karbantartás, frissítés, biztonsági javítások és későbbi leválthatóság.
7. **Döntés:** átvenni, feltételekkel átvenni, referenciaként használni vagy elutasítani.

A vizsgálatot dokumentálni kell akkor is, ha a döntés az új fejlesztés. Nem szükséges minden apró kódrészlethez külön piackutatást végezni; a szabály az új funkciókhoz és érdemi alrendszerekhez kapcsolódó, arányos vizsgálatot követel meg.

## 6. Licencelési és jogi megfelelőségi szabályok

### 6.1. Nincs automatikus licencjóváhagyás

A licenc neve önmagában nem elegendő. Ellenőrizni kell:

- a ténylegesen felhasznált fájlok licencét (minden fájl fejlécét, mert egy projekt kevert licenceket használhat);
- a repository gyökérlicencét és az esetleges almappaszintű licenceket;
- a fájlfejléceket, szerzői jogi és NOTICE közleményeket;
- a függőségek és tranzitív függőségek licenceit;
- a modellek, súlyok, adatok, médiák, ikonok, betűtípusok és generált artefaktumok külön feltételeit;
- a szabadalmi, védjegy-, adatvédelmi és exportkorlátozásokat, ahol releváns;
- a tervezett felhasználást: belső fejlesztés, bináris terjesztés, forráskód-terjesztés, hálózati szolgáltatás vagy kereskedelmi felhasználás.

**Ismeretlen, hiányzó vagy ellentmondásos licenc esetén a kód nem vehető át és nem terjeszthető addig, amíg a jogosultságot hitelt érdemlően nem tisztázták.** A nyilvános GitHub-elérhetőség nem jelent automatikus felhasználási engedélyt.

### 6.2. Irányadó licenckezelési kategóriák

A táblázat a [`docs/licensing.md`](../licensing.md) §3 jelenlegi állapotának összefoglalója; jogi állásfoglalás helyett a `docs/licensing.md` és a hozzá tartozó tulajdonosi döntések az irányadók.

| Licenccsalád / licenc | Kezelés | Kötelező feltétel |
|---|---|---|
| MIT, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, 0BSD, BSL-1.0, Unicode, Unlicense, CC0 | Engedélyezett | Copyright- és licencszöveg megőrzése; BSD-3 esetén névhasználati korlátozás |
| Apache-2.0 | Engedélyezett | Licenc, NOTICE, módosítási jelölések és szabadalmi feltételek kezelése |
| GPL-3.0-only, GPL-3.0-or-later | Engedélyezett | Forrásmegjelölés, eredeti fejlécek, bejegyzés a `docs/licensing.md` §5 nyilvántartásába |
| GPL-2.0-or-later | Engedélyezett (GPL-3.0 alatt használva) | Fájlonkénti fejléc-ellenőrzés; forrásmegjelölés és nyilvántartás |
| LGPL-2.1-or-later, LGPL-3.0 | Engedélyezett | Linkelési, módosítási és terjesztési kötelezettségek kezelése; GNU-könyvtár esetén a licencszöveg csomagolása |
| MPL-2.0 | Engedélyezett | Az MPL-fájlok MPL alatt maradnak; a módosított MPL-fájlok forrásközlése |
| BSD-3-Clause-Clear (pl. LCEVCdec) | Engedélyezett, feltételekkel | A licenc megtartása a portolt fájlokon (GPL-3.0-kompatibilis); nincs szabadalmi engedély |
| AGPL-3.0 | A CFA4 saját kódjában és folyamatában tilos; külön letöltött, opcionális, homokozóban futó workerként engedélyezett (tulajdonosi döntés, 2026-11-22) | Nem kerülhet a CFA4 folyamatába, nem másolható és nem portolható a CFA4 kódjába, nem alapértelmezés; a worker és minden AGPL-es modell- vagy adatkészlet-komponens forrása vele együtt elérhető; a felület megnevezi a licencet; CFA4-saját crate függőségeként tilos (`deny.toml`) |
| GPL-2.0-only (pl. HandBrake, a Linux-kernel egyes részei) | Tilos | Külső programként hívás vagy saját újraimplementálás |
| GPL-kód GPL-inkompatibilis könyvtárakkal linkelve | Tilos | Nem terjeszthető; a kompatibilitást előbb tisztázni kell |
| Zárt (proprietary) kód, zárt plug-in | Tilos | Zárt kód és zárt plug-in soha nem kerül a CFA4-be. A CFA4 kódjában és csomagjában csak a két rögzített Blackmagic-eset kivétel: a BRAW-adapter és a DeckLink I/O host CFA4 GPL-3.0-or-later kód, a GPL-3.0 7. pontja szerinti kiegészítő engedéllyel kapcsolódik a felhasználó által telepített Blackmagic SDK-hoz/Desktop Video-hoz; a CFA4 nem szállítja, nem tölti le és nem telepíti azokat. Zárt plug-in nem töltődik be (ADR 0003 §4). A nem szállított fejlesztői eszközök külön sorban, külön folyamatként szabályozottak |
| Nem szállított, fejlesztői eszköz (pl. Elastic License 2.0 alatti Context Mode) | Csak a CFA4-DEV-CONTEXT-MODE-001 (D-CM1) feltételeivel, pilotként vagy fejlesztői segédként, külön folyamatban | A fejlesztői munkamenetben külön folyamatként fut; nem része egyetlen CFA4 csomagnak vagy kiadásnak sem; nem build-, teszt- vagy futásidejű függőség; pontos verzióhoz és hash-hez kötött; nem módosítható, nem terjeszthető, nem hosztolható szolgáltatásként; nem küld hálózati hívást és nem küld CFA4-adatot a gyártóhoz vagy annak bármely fiókjához vagy szolgáltatásához; egyetlen CFA4 kapu vagy bizonyíték sem függ tőle; a kódja, tesztje, promptja és szövege nem másolható, nem portolható és nem adaptálható át a CFA4-be |
| Creative Commons egyéb változatai | Kódhoz nem használható; eszköznél csak CC BY és CC BY-SA elfogadható | NC/ND licencű eszköz nem kerül be (`docs/rules/assets.md` §1) |
| Hiányzó / ismeretlen / egyedi licenc | STOP | Nincs átvétel a jogtisztázásig |

A GPL- és AGPL-következmény a konkrét kódfelhasználástól, összekapcsolástól, módosítástól és terjesztési módtól függ. A külön folyamat vagy IPC-határ önmagában nem garantálja a licencelési elkülönülést; az AGPL-workerre vonatkozó fenti feltételek képezik a rögzített kivételt.

**Nincs fizetős rész** (tulajdonosi döntés, 2026-11-08): a CFA4 minden része ingyenes, GPL-3.0-or-later licencű és szabadon terjeszthető; nincs fizetős kiegészítő, LTS-ág, csomag, licenckulcs, vízjel vagy használati korlát. A CFA4 önkéntes adománnyal támogatható, amely semmilyen funkciót nem nyit meg. A szabályzat nem vezet be és nem feltételez fizetős modellt.

### 6.3. CFA4-terjesztési licenc

A CFA4 licence rögzített: **GPL-3.0-or-later** (`LICENSE`, `NOTICE`, [`docs/licensing.md`](../licensing.md) §1). Az upstream projekttől örökölt kód és eszközök az eredeti **MIT OR Apache-2.0** feltételek alatt is elérhetők maradnak; a `LICENSE-MIT`, `LICENSE-APACHE` és `NOTICE` fájlokat meg kell tartani, és a bennük lévő szerzői jogi sorokat nem szabad eltávolítani vagy lecserélni. A CFA4 logó külön licenc alatt áll (`LicenseRef-CFA4-Logo`), nem GPL.

Minden jelölt esetében kompatibilitási mátrixot kell készíteni a CFA4 terjesztési modelljéhez (GPL-3.0-or-later, upstream MIT/Apache megőrzéssel, a fenti kivételekkel). Ha egy adott komponens terjesztési vagy összekapcsolási módja nem tisztázott, az érintett átvétel jogi kapuja **BLOCKED**.

### 6.4. Eszközök, márkák és nem kód artefaktumok

A [`docs/rules/assets.md`](../rules/assets.md) szabályai korlátozás nélkül érvényesek minden átvett eszközre és nem kód artefaktumra:

- Adobe-eredetű ikon, kép, betűtípus, LUT, előbeállítás, sablon vagy média tilos, bármilyen formában (másolat, átrajzolás, újraszínezés is);
- minden eszköznek nyílt licencűnek kell lennie (MIT, Apache-2.0, BSD, ISC, zlib, SIL OFL, CC0, CC BY/CC BY-SA; NC/ND tilos), vagy a hozzájáruló saját munkájának kell lennie;
- minden eszköz mellé `X.attribution` sidecar és egy sor az [`ATTRIBUTION.md`](../../ATTRIBUTION.md)-ban kell; a `cargo xtask assets` ellenőrzi;
- az upstream márkanevek, logók és ikonok nem kerülhetnek vissza a CFA4-be (`python/tests/test_independence.py` védi);
- a CFA4 logó csak változatlanul használható, és nem terjesztett kódlicenc alatt áll.

## 7. Forrásproveniencia és auditálhatóság

Minden átvett külső elemhez rögzíteni kell:

- projekt és eredeti repository URL;
- szerző/szervezet, ha azonosítható;
- pontos tag, release és commit SHA;
- letöltés vagy átvétel dátuma;
- eredeti licenc és a licencfájl ellenőrzött másolata;
- fájlszintű licencek és copyright-jelölések;
- átvett fájlok vagy modulok jegyzéke;
- helyi módosítások és azok indoklása;
- upstream státusz és ismert karbantartási kockázatok;
- függőségi fa és SBOM-hivatkozás;
- teszt- és biztonsági ellenőrzések eredménye;
- jóváhagyó és döntésazonosító.

A verziót pontos commit SHA-val kell rögzíteni. Mozgó branch (`main`, `master`, `latest`) önmagában nem elfogadható reprodukálható forrásazonosítóként.

**A nyilvántartás a `docs/licensing.md` §5 „Reused code register”**: minden átvétel oda kerül be (egy sor forrásonként, fájlonként vagy könyvtáronként), **ugyanabban a commitban**, amely az átvett fájlokat hozzáadja, és a commit üzenete megnevezi a forrást és a revíziót. Az átvett fájlok eredeti copyright- és licencfejlécei megmaradnak; ahol az upstreamben nincs fejléc, ott a CFA4 írja be az eredetet, a szerzőt és a licencet. Az eszközök nyilvántartása az `ATTRIBUTION.md` és a sidecar-fájlok.

Az upstream eredeti szerzői jogi közleményeit nem szabad eltávolítani vagy CFA4-közleménnyel helyettesíteni. A CFA4 saját módosításait egyértelműen el kell különíteni.

## 8. Biztonsági és ellátásilánc-kapuk

Átvétel előtt – a komponens kockázatához igazodó mélységben – kötelező:

1. forrás és kiadási artefaktum eredetének ellenőrzése;
2. ismert sérülékenységek vizsgálata (a meglévő eszközökkel: `cargo deny check advisories`, OSV-Scanner);
3. közvetlen és tranzitív függőségek vizsgálata (`cargo deny check licenses sources bans`, `deny.toml`);
4. elavult, elhagyott vagy kompromittálódott függőségek kockázatértékelése;
5. build- és telepítési szkriptek ellenőrzése;
6. hálózati kommunikáció, telemetria és adatküldés feltérképezése;
7. fájl-, folyamat-, eszköz- és hálózati jogosultságok vizsgálata;
8. titkok, tokenek, kulcsok és hitelesítő adatok kezelésének ellenőrzése;
9. sandbox/folyamatizoláció szükségességének meghatározása a CFA4 biztonsági rétege (CFA4-SECURITY-001: `cfa4-sandbox`, Landlock és seccomp szerinti folyamatprofilok, `cfa4-fetch` letöltő) szerint;
10. SBOM frissítése vagy a kiadási lánc meglévő SBOM-jának hivatkozása (CycloneDX-leltár, a csomagban lévő `THIRD-PARTY-LICENSES.txt`, `python/cfa4_devtools/sbom.py`, `python/cfa4_devtools/third_party_licenses.py`, `packaging/usd-sbom.cdx.json`, `python/tests/test_sbom.py`); új SBOM-automatizálás nem része a szabályzatnak.

Külső komponens nem kaphat automatikusan széles fájlrendszer-, hálózati, shell-, GPU- vagy felhasználói jogosultságot. A jogosultságokat a szükséges minimumra kell korlátozni; kockázatos komponens a bonyolultabb, elszigetelt folyamatmodellbe (worker, külső program, `cfa4-media-host`) kerül.

Ismert, kihasználható kritikus sérülékenység, gyanús adatküldés, beépített titok, ellenőrizetlen bináris vagy nem megbízható buildfolyamat esetén az átvétel **BLOCKED**, amíg a kockázatot meg nem szüntették és újra nem ellenőrizték.

## 9. CFA4 architekturális és platformkövetelmények

A külső kód átvétele nem változtatja meg a CFA4 rögzített alapelveit ([`VISION.md`](../../VISION.md) §2–3, [`docs/rules/platform.md`](../rules/platform.md)):

- Linux-only célplatform, kizárólag x86_64 / AMD64 (`x86_64-unknown-linux-gnu`); más architektúrákra és operációs rendszerekre build- vagy kiadási munkafolyamat nem kerül be;
- minden grafikus Ubuntu-változat támogatott 26.04 LTS-en (Ubuntu, Kubuntu, Ubuntu Studio, Xubuntu, Lubuntu, Ubuntu Budgie, Ubuntu Cinnamon, Edubuntu, Ubuntu Kylin), Wayland és X11 alatt is; a referenciagép Ubuntu Studio 26.04;
- Qt6 kötelező a CFA4 grafikus felületén (Qt6 Widgets + PySide6); a saját Rust médiamotor az alap;
- Rust az elsődleges fejlesztési nyelv (lásd 9.1);
- **PostgreSQL** az elsődleges adatbázis, de csak a szolgáltatások alatt (BacklotHub, TaskStore, Media Intelligence: ADR-0006, `crates/store`); második adatbázismotor nem vezethető be (EX-041: SQLite, redb kizárva). A szerkesztő maga fájlalapú és offline-first (`.fcproj`), a szerkesztőben nincs adatbázis;
- helyi-first AI-működés és felhasználói kontroll;
- modell letöltése/telepítése nem történhet a felhasználó jóváhagyása nélkül (a letöltés a `cfa4-fetch` izolált folyamatán keresztül történik);
- nincs automatikus, felhasználó által nem engedélyezett külső adatfeltöltés;
- nincs kötelező külső vagy felhőszolgáltatás-függőség; felhőszolgáltatás kivétel csak kifejezett felhasználói engedéllyel és tulajdonosi döntéssel;
- gyártófüggetlen gyorsítás: NVIDIA-specifikus út (NVDEC/NVENC/CUDA) csak gyártófüggetlen párja (VA-API, Vulkan, NPU, ahol van) vagy CPU-tartalék mellett;
- médiahátterek: saját Rust-motor, mellette az FFmpeg (a `packaging/ffmpeg-version.env` `CFA4_FFMPEG_MIN_VERSION` értéke szerint) és a rendszer-GStreamer (opcionális, elszigetelt CFA4-runtime csak szükség esetén), az automatikus útválasztó (ADR 0004/0005) szerint;
- a CFA4 modulhatárok, auditálhatóság és biztonsági kapuk megőrzendők;
- minden CFA4 kiadás GPL-3.0-or-later, upstream MIT/Apache közleményekkel; nincs fizetős rész, nincs zárt kódmodul.

### 9.1. Programozási nyelv és portolás

**Az átvett kódot alapértelmezés szerint Rustra portoljuk** (tulajdonosi döntés, 2026-11-03; [`docs/rules/platform.md`](../rules/platform.md)). A port az átvétel része, nem külön opció.

Az eredeti nyelv (C++, Python stb.) csak akkor maradhat meg, ha mindkettő igaz:

- a port aránytalanul sok időt venne igénybe;
- a komponens nem lassítja a CFA4-et: a lejátszás, a keresés, a felület válaszideje, az export és az indulás a referenciagépen mérve nem lassul, miközben a komponens fut.

Ebben az esetben a komponens a szerkesztő folyamatán kívül fut, felügyelt workerként vagy külső programként, Rust-interfész mögött (a worker-protokoll: CFA4-AI_modules ADR 0008; a biztonsági profil: CFA4-SECURITY-001), így egy összeomlása hiba, nem CFA4-összeomlás. A portolás vagy az eredeti nyelv megtartása melletti indokot a komponenst behozó terv vagy ADR rögzíti. A licencszabályok (fejléc, `docs/licensing.md` §5 sor) ugyanúgy érvényesek.

A nem-Rust komponensekre a [`docs/rules/platform.md`](../rules/platform.md) többi szabálya változatlanul érvényes: never crash, licenc, média-backend útvonalválasztó (`cfa4-route`), gyártófüggetlenség és a `cfa4-restricted-extras` modell. Egy nagy komponens átmenetileg maradhat eredeti nyelvén, és későbbi kiadásban Rustra írható.

A CFA4-en belüli, folyamatban futó kódra a szokásos szabályok érvényesek: tiszta Rust, `unsafe` nélkül (kivétel a `crates/platform` FFI), rétegzés (`cargo xtask layers`).

### 9.2. Integrációs formák

Az alábbi sorrend nem merev előírás; a legkisebb kockázatú, fenntartható megoldást kell választani:

1. stabil, jól körülhatárolt könyvtár/API;
2. verziózott, különálló komponens;
3. helyi IPC-n vagy szabályozott API-n (worker-protokoll) keresztüli szolgáltatás;
4. forráskód közvetlen átvétele és CFA4-adaptációja (portolással vagy indokolt eredeti nyelven);
5. teljes runtime átvétele, ha az életciklus és a belső architektúra ezt indokolja.

A választást a licenc, a biztonság, a teljesítmény, a frissíthetőség és a hibahatárok alapján kell megindokolni, és rögzíteni a tervben vagy ADR-ben. Ha a technológia a kizárt technológiák nyilvántartásában szerepel, a teljesítménykapu (CFA4-RULE-PERF-GATE-001) és a nyilvántartás szabályai is érvényesek; a kapu a licenc- és biztonsági korlátokat nem oldja fel. A kizárt technológia nem automatikusan tiltott donor: ha a referenciagépen végzett mérés szerint az integráció nem rontja a CFA4 működését, teljesítményét, stabilitását vagy felhasználói élményét, a teljesítménykapu szerint átvehető; a licenc- és biztonsági követelmények (6. és 8. pont) változatlanul érvényesek. A nyilvántartás EX-kódjait (pl. EX-041) a `python3 scripts/ci/check_excluded_technologies.py` ellenőrzi, és minden új terv, amely technológiát zár ki vagy von be, a nyilvántartásra hivatkozik és azt ugyanabban a PR-ban frissíti.

### 9.3. A CFA4 tárolói és az átvétel helye

A CFA4 fő tárolója a **`ubuntuokos/CFA4-editor`**. A többi tároló szorosan kapcsolódik hozzá, önálló felelősséggel:

| Tároló | Mire való | Átvételi megjegyzés |
|---|---|---|
| `ubuntuokos/CFA4-editor` | A fő tároló: a CFA4 alkalmazás, a Rust médiamotor, a Qt6 felület, a fejlesztési szabályok (`AGENTS.md`, `docs/rules/*`) és a licencpolitika (`docs/licensing.md`). | A szabályzat és a `docs/licensing.md` §5 átvételi nyilvántartás itt él. Az ide átvett kódra ez a szabályzat közvetlenül vonatkozik. |
| `ubuntuokos/CFA4-AI_modules` | AI-fejlesztések (MI-feldolgozó réteg, modellek, AI-workerek; ADR 0008). | Az AI-workerek a worker-protokollon (CFA4-sdk) és a CFA4 biztonsági rétege szerinti profilban futnak; a licenc- és eredetkövetelmények ugyanúgy érvényesek. |
| `ubuntuokos/CFA4-sdk` | Az SDK-fájlok: worker-protokoll, sémák, kliens-könyvtárak. | Saját licenc (MIT OR Apache-2.0): GPL-es CFA4-kód nem kerülhet bele; ha az editor kódjából kellene átvenni, frissen kell megírni (`docs/coordination.md` §3c). A protokoll- és séma-módosítás új verzión keresztül történik. |
| `ubuntuokos/CFA--ffmpeg` | Az FFmpeg előre fordított csomagjainak tárolója, hogy ne kelljen minden alkalommal fordítani, és mindig a legfrissebb, engedélyezett FFmpeg álljon rendelkezésre. | A verziót és a hash-eket a `packaging/ffmpeg-version.env` rögzíti; az FFmpeg-kód átvétele továbbra is a `LICENSE` és a fájlfejlécek ellenőrzésével, a forrásmegjelöléssel történik. |
| `ubuntuokos/CFA4-private` | A nem terjeszthető szabványok fejlesztés közbeni tárolására (pl. `standards/smpte/`). | A benne lévő szabványos szöveg, táblázat vagy XSD szerzői jogvédett anyag: nyilvános tárolóba, PR-ba, issue-ba vagy idézetként nem kerülhet; a publikus kód csak a szabvány számára és szakaszára hivatkozik. Az innen átvett bármilyen elem nem terjeszthető, amíg a jogosultság nincs tisztázva (**STOP**). |
| `ubuntuokos/CFA4-Codecs` | A kodekek fejlesztése. | A kodekek alapból nyilvános specifikációból készülnek; engedélyezett licencű implementáció portolása a `docs/licensing.md` §3 és a §5 nyilvántartás szerint történik. |
| `ubuntuokos/CFA4-mlt` | Az MLT motor legfrissebb változatának tárolója. | Az MLT-átvétel a `docs/licensing.md` §3 fájlonkénti ellenőrzésével és a §5 nyilvántartásával történik; a verziót commit SHA-val kell rögzíteni. |
| `ubuntuokos/CFA4-Plans` | A CFA4 terveinek privát tárolója. | A tervek ezentúl ide kerülnek, és nem kell minden tárolóban meglegyenek. A meglévő tervek a helyükön maradnak, és másolatuk a CFA4-Plans tárolóba kerül. Saját beolvasztási gazdával működik. |

**Minden tárolónak saját beolvasztási gazdája van.** Egy fejlesztő a saját PR-jában nem nyúl másik tároló fájljaihoz; a másik tárolót érintő változást ott kell kérni és elvégezni, az ottani szabályok szerint. Ha egy változás több tárolót érint, a függést a PR leírásában kell jelölni, és a tárolók gazdái egyeztetnek (lásd `docs/coordination.md` §3c és `AGENTS.md`). A gazda szerepe és a `main` védelme tárolónként a `docs/coordination.md` szerint érvényes.

**A tervek tárolása (tulajdonosi döntés):** a CFA4 tervei ezentúl a `ubuntuokos/CFA4-Plans` tárolóba kerülnek, és nem kell minden tárolóban külön `docs/plans` másolatot tartani. A meglévő tervek maradnak a helyükön, és egy másolatuk a `CFA4-Plans` tárolóba kerül (a `CFA4-editor` és a `CFA4-AI_modules` jelenlegi tervei is). Az új tervek már közvetlenül a `CFA4-Plans` tárolóban készülnek, a saját beolvasztási gazdája alatt; a tárolók dokumentumai a `CFA4-Plans` megfelelő tervére hivatkoznak.

Az átvétel nyilvántartása a cél tároló szerint történik: a CFA4-editorban a `docs/licensing.md` §5 (kód) és az `ATTRIBUTION.md` (eszköz); a többi tárolóban a helyi szabályok szerint, de a licenc-, eredet- és biztonsági követelmények ugyanazok.

## 10. Runtime-átvétel külön követelményei

Teljes runtime vagy jelentős alrendszer (például agent- vagy workflow-runtime) átvétele esetén külön vizsgálandó:

- inicializálás és leállítás;
- feladat- és erőforrás-életciklus;
- állapotgép és állapot-helyreállítás;
- konkurencia, ütemezés és megszakítás;
- timeout, retry, backoff és idempotencia;
- hibaizoláció és összeomláskezelés;
- naplózás, audit és diagnosztika;
- konfiguráció és titokkezelés;
- jogosultsági modell;
- plugin- és bővítési mechanizmus;
- frissítés és verziókompatibilitás;
- erőforráskorlátok és túlterhelés-kezelés;
- offline működés és hálózat nélküli viselkedés;
- tesztelhetőség és determinisztikus reprodukálhatóság.

A runtime nem kerülhet a CFA4 vezérlése fölé. A CFA4-nek kell meghatároznia a feladatindítás, jóváhagyás, leállítás, erőforráskorlát, naplózás és felhasználói engedélyezés szabályait. A runtime külön folyamatban, a CFA4 biztonsági rétege (CFA4-SECURITY-001) szerinti profillal és a worker-protokollon (CFA4-AI_modules ADR 0008) keresztül kapcsolódik; a hálózati és adatküldési viselkedése a helyi-first elvhez igazodik.

## 11. Karbantarthatóság és upstream-stratégia

Minden átvett komponenshez meg kell határozni:

- upstream projekt aktivitása és karbantartási állapota;
- kiadási és biztonsági javítási gyakoriság;
- kompatibilitási és API-stabilitási kockázat;
- helyi módosítások mennyisége;
- upstream változások visszavezethetősége;
- felelős karbantartási szerepkör;
- támogatási időszak és kiváltási lehetőség.

**Előnyben részesítendő** a minimális helyi patch-készlet és az upstreamhez visszavezethető módosítás. Ha a CFA4-nek tartósan jelentős saját forkot kell fenntartania, ezt külön karbantartási költségként kell elfogadni.

Elhagyott vagy alacsony aktivitású projekt nem automatikusan kizárt, de csak akkor vehető át, ha a biztonsági, licencelési és karbantartási kockázat dokumentáltan kezelhető.

## 12. Kötelező átvételi adatlap

Minden érdemi külső komponenshez az alábbi adatlapot kell kitölteni. A kitöltött adat a `docs/licensing.md` §5 nyilvántartásába (kód) vagy az `ATTRIBUTION.md`-ba (eszköz) kerül; az adatlap a terv vagy ADR melléklete lehet.

| Mező | Kötelező tartalom |
|---|---|
| CFA4-azonosító | Egyedi döntés-/komponensazonosító |
| Projekt | Név és rövid funkció |
| Forrás | Eredeti repository URL |
| Verzió | Release/tag és commit SHA |
| Licenc | SPDX azonosító(k), fájlszintű kivételek |
| Átvételi forma | Kód / függőség / külön folyamat / runtime |
| Átvett tartalom | Modulok, fájlok, artefaktumok |
| Függőségek | Közvetlen és tranzitív lista |
| Biztonság | Vizsgálati eredmény és nyitott kockázatok |
| Architektúra | CFA4-interfész és adatfolyam |
| Erőforrás | CPU, RAM, GPU, VRAM, tárhely |
| Offline működés | Hálózati igény és adatküldés |
| Karbantartás | Upstream állapot, patch-stratégia |
| Tesztelés | Tesztek és eredmények |
| Licenckötelezettségek | NOTICE, forrásközlés, relinkelés stb. |
| Döntés | ACCEPT / CONDITIONAL / REJECT / BLOCKED |
| Jóváhagyás | Felelős és dátum |

## 13. Döntési állapotok és STOP-szabályok

| Állapot | Jelentés | További lépés |
|---|---|---|
| ACCEPT | Minden kötelező kapu teljesült | Integráció külön jóváhagyás alapján |
| CONDITIONAL | Meghatározott feltételekkel elfogadható | Csak a feltételek teljesítése után integrálható |
| REJECT | A megoldás nem megfelelő | Másik megoldás vagy saját fejlesztés vizsgálata |
| BLOCKED | Hiányzó bizonyíték vagy tisztázatlan kockázat | STOP; nincs átvétel vagy terjesztés |

**BLOCKER = STOP.** Licencbizonytalanság, hiányzó eredetigazolás, nem tisztázott terjesztési kötelezettség, kritikus biztonsági hiba vagy architekturális konfliktus esetén az integráció nem folytatható.

A „CONDITIONAL” nem jelent ideiglenes engedélyt a kiadásra. A feltételeket bizonyíthatóan teljesíteni kell.

## 14. Tesztelési és elfogadási kritériumok

A komponens csak akkor fogadható el, ha az alkalmazandó kritériumok teljesülnek:

### 14.1. Jogi és eredet
- [ ] A ténylegesen átvett fájlok licencét azonosították (fájlonkénti fejléc-ellenőrzés).
- [ ] A CFA4 terjesztési modelljével (GPL-3.0-or-later) való kompatibilitást dokumentálták.
- [ ] Minden szükséges copyright-, LICENSE- és NOTICE-közlemény megőrzött.
- [ ] A forrás repository, verzió és commit SHA rögzített.
- [ ] A függőségek licencei ellenőrzöttek (`cargo deny check licenses sources bans`).
- [ ] Nincs tisztázatlan proprietary, modell-, adat- vagy médiahasználati feltétel.
- [ ] Kód esetén a `docs/licensing.md` §5 nyilvántartás sora ugyanabban a commitban elkészült; eszköz esetén az `.attribution` sidecar és az `ATTRIBUTION.md` sor megvan.

### 14.2. Biztonság
- [ ] A függőségi és sérülékenységvizsgálat dokumentált (advisory-k, OSV-Scanner, Semgrep ahol releváns).
- [ ] A build- és telepítési folyamat ellenőrzött.
- [ ] A hálózati és telemetria-viselkedés ismert.
- [ ] A jogosultságok a szükséges minimumra korlátozottak; a folyamatprofil vagy izoláció a CFA4-SECURITY-001 szerint meghatározott.
- [ ] Az SBOM frissült vagy a kiadási lánc meglévő SBOM-ja hivatkozza (CycloneDX, `THIRD-PARTY-LICENSES.txt`, `python/cfa4_devtools/sbom.py`, `python/cfa4_devtools/third_party_licenses.py`, `packaging/usd-sbom.cdx.json`, `python/tests/test_sbom.py`).
- [ ] Nincs nyitott, elfogadhatatlan kritikus kockázat.

### 14.3. Műszaki
- [ ] Ubuntu 26.04/amd64 célkörnyezeten buildelhető és futtatható.
- [ ] A Qt6 GUI-követelményt nem kerüli meg.
- [ ] Az adatbázis-stratégiával kompatibilis: a szerkesztő fájlalapú (`.fcproj`), a szolgáltatások PostgreSQL-t használnak; második adatbázismotor nem jelenik meg.
- [ ] A portolás vagy az eredeti nyelv megtartása dokumentált (9.1), és a non-Rust komponens a szerkesztő folyamatán kívül fut, mérve nem lassít.
- [ ] Az offline/helyi működési elv teljesül, vagy a kivétel kifejezetten jóváhagyott.
- [ ] A CPU-, RAM-, GPU-, VRAM- és tárhelyigény mért vagy megbízhatóan becsült.
- [ ] A hiba- és leállítási viselkedés tesztelt (never crash, §0).

### 14.4. Minőség és fenntarthatóság
- [ ] Az upstream állapot és a frissítési stratégia ismert.
- [ ] A helyi patch-ek dokumentáltak.
- [ ] A komponens tesztjei sikeresek.
- [ ] A CFA4-integrációs tesztek sikeresek.
- [ ] A regressziós tesztek nem mutatnak elfogadhatatlan hibát.
- [ ] A komponens eltávolítható vagy lecserélhető aránytalan rendszerátalakítás nélkül.

A konkrét tesztparancsokat, mérési küszöböket és CI-ellenőrzéseket az adott komponens tervében kell meghatározni; ez a szabályzat nem állítja, hogy ezek a komponensre már léteznek vagy lefutottak. A repó szintjén létező ellenőrzések (14.2, 14.4 és 16. pont) a `cargo deny`, a `cargo xtask ci`, a kiadási kapu és a biztonsági munkafolyamat szerint futnak.

## 15. Kiadási megfelelőség

Minden CFA4-kiadási csomaghoz biztosítani kell az alkalmazandó harmadik féltől származó licenceket és közleményeket. A kiadási folyamat ellenőrzi (a meglévő kiadási lánc eszközeivel: `scripts/release/verify_cfa4_packages.py`, `scripts/ci/check-package-docs.sh`, `python/cfa4_devtools/release_gate.py`, `python/cfa4_devtools/sbom.py`, `python/cfa4_devtools/third_party_licenses.py`, `packaging/usd-sbom.cdx.json`, `python/tests/test_sbom.py`):

- a beépített komponensek és függőségek jegyzékét;
- az SPDX-alapú licencazonosítókat;
- a LICENSE és NOTICE fájlok jelenlétét;
- a módosított fájlokra vonatkozó jelöléseket;
- a forráskód-hozzáférési vagy relinkelési kötelezettségeket;
- az SBOM és a build artefaktumok összerendelhetőségét;
- a kiadási csomagban szereplő modellek, súlyok és egyéb nem kód artefaktumok külön feltételeit.

Kiadás nem történhet, ha bármely kötelező licenckötelezettség teljesítése nem bizonyított.

## 16. Javasolt bevezetési folyamat

A szabályzat bevezetése fokozatos legyen:

**F0 – Szabályzat elfogadása**
- A Reuse First elv felvétele a CFA4 fejlesztési szabályai közé.
- A CFA4 licenc- és terjesztési modellje már rögzített (GPL-3.0-or-later, upstream MIT/Apache; nincs fizetős rész); ennek hivatkozása.
- Felelősségi és jóváhagyási rend kijelölése.

**F1 – Átvételi nyilvántartás és sablon**
- Komponens-adatlap és döntési státusz bevezetése; a meglévő `docs/licensing.md` §5 nyilvántartásra és az `ATTRIBUTION.md`-ra építve.
- Forrás- és commitazonosítás kötelezővé tétele (a gyakorlat már ez).
- Licenc- és függőségi nyilvántartás: meglévő (`docs/licensing.md`, `ATTRIBUTION.md`, `deny.toml`).

**F2 – Automatizált ellenőrzési kapuk**
- A meglévő kapuk használata: `cargo deny check licenses sources bans advisories`, Semgrep és OSV-Scanner (`.github/workflows/cfa4-security.yml`, `ci-linux.yml`, `cfa4-gate.yml`), `cargo xtask assets`, `cargo xtask ci`, CycloneDX SBOM és `THIRD-PARTY-LICENSES.txt`, `python/cfa4_devtools/release_gate.py`, `scripts/ci/check_excluded_technologies.py`, `python/tests/test_independence.py`.
- Új automatizálás csak külön tervvel és jóváhagyással; a CI csak a ténylegesen konfigurált és validált szabályokat érvényesítse.

**F3 – Pilot**
- Egy alacsony vagy közepes kockázatú, jól körülhatárolt komponens kiválasztása.
- A teljes átvételi folyamat kipróbálása.
- A dokumentáció és kapuk javítása a tapasztalatok alapján.

**F4 – Általános alkalmazás**
- Az új funkciótervekben Reuse First vizsgálat.
- A korábban elfogadott külső komponensek nyilvántartása.
- Kiadás előtti licenc- és SBOM-ellenőrzés.

A fázisok végrehajtása külön fejlesztési jóváhagyást igényel. A dokumentum elfogadása önmagában nem indítja el a repository vagy a CI módosítását.

## 17. Felelősségi rend

A következő felelősségi szerepköröket kell kijelölni; konkrét személy vagy automatikus jóváhagyó nincs előre feltételezve:

- **Komponensgazda:** a műszaki értékelés, integrációs terv és karbantartás felelőse.
- **Licencfelelős:** licencazonosítás, kompatibilitási mátrix és kötelezettségek ellenőrzése.
- **Biztonsági felülvizsgáló:** forrás, függőségek, jogosultságok és sérülékenységek ellenőrzése.
- **Architektúra-jóváhagyó:** CFA4-kompatibilitás és rendszerhatások jóváhagyása.
- **Kiadásfelelős:** a kiadási csomag licenc- és SBOM-megfelelőségének ellenőrzése.

Egy személy több szerepet is betölthet, de a jogi és biztonsági kapu eredményét dokumentálni kell. Különleges vagy bizonytalan licencjogi kérdés esetén megfelelő szellemi tulajdonjogi szakértő bevonása szükséges.

## 18. Nem célok és tiltások

A szabályzat nem engedélyezi:

- licenc nélküli nyilvános kód automatikus átvételét;
- licenc- vagy copyright-közlemény eltávolítását;
- harmadik fél kódjának CFA4-saját fejlesztésként való feltüntetését;
- a licencmegfelelőség pusztán repository-szintű feltételezését fájlszintű ellenőrzés nélkül;
- ismeretlen binárisok ellenőrzés nélküli beemelését;
- külső komponensek automatikus telepítését vagy hálózati adatküldését;
- a CFA4 platform- és architekturális követelményeinek külső projekthez igazítását külön jóváhagyás nélkül;
- **AGPL-3.0 kód vagy modell beemelését a CFA4 kódjába vagy folyamatába** (csak a 6.2 szerinti opcionális, izolált worker lehet);
- **GPL-2.0-only kód átvételét**, vagy zárt kód/plug-in beemelését a 6.2 szerinti kivételeken kívül;
- **átvett kód eredeti nyelvén tartását indoklás és mérés nélkül** (a portolás alapértelmezés, 9.1);
- **kizárt vagy nem preferált technológia használatát a teljesítménykapu és a kizárt technológiák nyilvántartása nélkül**;
- a külső projekt teljes runtime-jának átvételét pusztán azért, mert az technikailag működik;
- a tervezési jóváhagyás végrehajtási engedélyként történő értelmezését.

## 19. Mérhető eredményességi mutatók

A bevezetés után – valós mérési adatok alapján – követhető:

- újrafejlesztéssel elkerült fejlesztési munka;
- integrációra fordított idő;
- átvett komponensek és runtime-ok száma;
- upstream patch-ek visszavezethetősége;
- licencellenőrzésen fennakadt jelöltek aránya;
- biztonsági hibák és függőségi kockázatok;
- karbantartási ráfordítás;
- regressziós hibák;
- komponenscsere és eltávolítás költsége.

Előzetes százalékos gyorsulási ígéret nem adható. A pilot során rögzített kiinduló és utólagos mérési adatok alapján lehet tényleges fejlesztési gyorsulást megállapítani.

## 20. Jóváhagyási és végrehajtási határ

A dokumentum elfogadása a fejlesztési módszertanra vonatkozó elvi szabályt hagyhat jóvá. Nem jelenti automatikusan:

- a CFA4 repository módosítását;
- új külső kód vagy függőség beemelését;
- meglévő komponens lecserélését;
- build- vagy CI-folyamat módosítását;
- telepítést, futtatást vagy kiadást;
- bármely konkrét külső projekt licencének jóváhagyását.

Minden konkrét komponens vagy runtime átvételéhez külön, azonosítható műszaki és licencelési döntés szükséges.

---

## 21. Fejlesztői végrehajtási utasítás

**Feladat:** a CFA4 fejlesztési szabályzatának kiegészítése a `Reuse First – Adapt Before Rebuild` elvvel, a jelen dokumentum szerint.

**Kötelező végrehajtási sorrend:**
1. A jelenlegi CFA4 fejlesztési szabályzat és repository-licenc tényleges állapotának felmérése.
2. Az esetleges ellentmondások és hiányzó döntések jelentése; feltételezések helyett `BLOCKED` jelölés.
3. A szabályzat beillesztésére javasolt pontos dokumentumhely és módosítási diff elkészítése.
4. A licencelési, biztonsági és architekturális kapuk leképezése a CFA4 meglévő folyamataira.
5. A módosítás és az esetleges automatizálás külön végrehajtási tervének bemutatása.
6. A végrehajtás csak külön, kifejezett jóváhagyás után kezdhető meg.

**Korlát:** ez a megbízás tervezési és előkészítési feladat. Kódot írni, repository-t módosítani, függőséget felvenni, telepíteni, buildelni, tesztet futtatni vagy kiadást készíteni nem szabad.

## 22. Hivatkozási alapok

A végrehajtás során az aktuális, hivatalos licencszövegeket és szabványdokumentációkat kell ellenőrizni. Kiinduló források:

- SPDX License List: https://spdx.org/licenses/
- SPDX Specification: https://spdx.github.io/spdx-spec/
- Open Source Initiative – Licenses: https://opensource.org/licenses
- Apache License 2.0: https://www.apache.org/licenses/LICENSE-2.0
- GNU GPL FAQ: https://www.gnu.org/licenses/gpl-faq.html
- GNU Licenses: https://www.gnu.org/licenses/
- Mozilla Public License 2.0: https://www.mozilla.org/en-US/MPL/2.0/
- CycloneDX SBOM: https://cyclonedx.org/
- SPDX SBOM: https://spdx.dev/

A hivatkozások tájékoztató kiindulópontok; konkrét átvétel előtt a licenc adott verziójának teljes szövegét és a tényleges felhasználási módot kell vizsgálni.

---

**Dokumentum vége**  
**CFA4-DEV-REUSE-POLICY-001 – 1.0**
