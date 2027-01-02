# DeckLink I/O: licenc, telepítés, tesztkörnyezet

**Terv:** [CFA4-DECKLINK-001 FINAL 1.0](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-DECKLINK-001-FINAL-1.0.md), F0.2 és F0.7. **Állapot:** F0.2 és F0.7 kész.
**Jelölés:** *Ellenőrizve* = nyilvános forrásból megnéztem; *Ellenőrizendő* = a referenciagépen vagy a Blackmagic hivatalos anyagából kell megerősíteni, addig nem épül rá döntés.

## 1. Licenc és telepítés (F0.2)

### 1.1 Mi a zárt és mi a nyílt

| Elem | Licenc | CFA4 viselkedése |
| --- | --- | --- |
| Desktop Video (illesztőprogram-modulok, `libDeckLinkAPI.so`, `libDeckLinkPreviewAPI.so`) | zárt, a Blackmagictől | a CFA4 **nem szállítja, nem tölti le, nem telepíti**; a felhasználó telepíti ([`licensing.md`](licensing.md) 4. pont, D1) |
| DeckLink SDK fejlécek (`DeckLinkAPI.h` és társai) | a fejléc a Blackmagic SDK-licencére (EULA) hivatkozik | lásd 1.2 |
| `cfa4-io-host` (a CFA4 saját kódja) | GPL-3.0-or-later + a GPL-3 7. pont szerinti kiegészítő engedély a futtatókönyvtár linkelésére | külön folyamat |

### 1.2 A fejlécek terjesztése (döntési javaslat)

*Ellenőrizve (nyilvános forrásokból):* a Debian által csomagolt `DeckLinkAPI.h` (2021-es változat) fejléce szerint a terjesztés akkor megengedett, ha a szoftver a Blackmagictől származik, és csak a Blackmagic SDK-licenc (EULA) alatt; a szerzői jogi közleményeknek minden példányban meg kell maradniuk. A régebbi (2014-es) fejlécváltozatok MIT-szerű szöveget tartalmaznak, EULA-hivatkozás nélkül (Qt és Chromium példányok). Az FFmpeg fejlesztői listáján (2019) egy hozzászóló azt idézte a Blackmagictől, hogy az EULA az SDK-hoz való hozzáférést szabályozza, az SDK terjesztését tiltja, a vele épített alkalmazásokra pedig megengedőbb feltételek vonatkoznak; ez másodkézből való állítás, nem a licencszöveg.

*Következtetés (R0.1, a szűkebb olvasat):* a fejlécek **nem kerülnek a repóba**. Amíg a hatályos EULA-szöveget a tulajdonos vagy egy jogi átnézés nem hagyja jóvá a vendorálásra, a build a `CFA4_DECKLINK_SDK_DIR` környezeti változóval a helyben letöltött SDK-ra mutat. A `decklink` cargo-feature nélkül a workspace fejlécek nélkül is fordul (a CI ezt építi). A tulajdonosi lépés: a letöltött SDK EULA-jának átnézése és döntés a vendorálásról (nyitott, nem blokkolja az F1a-t).

### 1.3 Célverzió és kompatibilitás

| Kérdés | Állapot |
| --- | --- |
| Desktop Video célverzió | a terv 16.x; a pontos kiadás és az Ubuntu 26.04 támogatása *ellenőrizendő* a Blackmagic letöltőoldaláról és a csomag README-jéből. A keresés nem talált nyilvános 16.x kiadási jegyzetet. |
| Ubuntu 26.04, kernel 7.0 és DKMS | *Ellenőrizendő a referenciagépen* (Ubuntu Studio 26.04, kernel 7.0.0-43-generic a reference-machine.md szerint): a Blackmagic modulja DKMS-sel épül; a nyilvános fórumszálak szerint a modul új kerneleknél többször nem épült (pl. 6.1, 6.14), és a Blackmagic a hivatalos tesztelést régi Ubuntu-kiadásokon jelezte. Feltételezés, hogy egy 7.0-s kernelen a modul egy kiadást késhet. |
| Kernelfrissítés utáni eltűnés | kockázat a tervben: a CFA4 felismeri, hogy nincs eszköz, érthető üzenetet ad, **nem nyúl a driverhez** |
| Eszközcsomópontok | *Ellenőrizendő:* `/dev/blackmagic/io*` (újabb) és `/dev/blackmagic*` (régebbi); a `ioHost` sandbox-profil (READY-V7) `capture_devices` listája mindkettőt kell tudjon felsorolni |

### 1.4 Telepítési együttélés

1. A Desktop Video telepítése a felhasználó feladata (a Blackmagic csomagjából); a CFA4 telepítője nem érint hozzá.
2. A CFA4 az indításkor `dlopen`-nel keresi a `libDeckLinkAPI.so`-t **az `ioHost` folyamatban**; ha hiányzik, az eszközlista üres és az ok („Desktop Video nincs telepítve", „a modul nem töltődött be") a Beállítások ▸ Biztonság és az I/O panel szövegében látszik. A szerkesztő folyamatába a könyvtár soha nem töltődik.
3. (Megszűnt: a Flatpak nem része a terjesztésnek, 2026-12-29.) Korábbi megjegyzés: a Desktop Video illesztőprogramja és a `/dev/blackmagic*` csomópontok a gazdarendszeren vannak. A sandboxolt futtatás csak akkor lát DeckLink-et, ha a csomag megkapja a `--device=all` jogot és a gazda `libDeckLinkAPI.so`-ját; ezt *ellenőrizendő* a csomagolás fázisában (F7/F8), addig a DeckLink támogatott módja a natív csomag.
4. Együttélés az ST 2110-zal: az IP-kártyák (D13) a DeckLink SDK-n át is kezelhetők, de az ST 2110 területe nem igényel Blackmagic szoftvert, és nem függhet tőle.
5. Egy kártyát egyszerre egy folyamat használ: a Desktop Video Setup vagy más alkalmazás foglalhatja az eszközt, ilyenkor `device_busy` jellegű hibát jelzünk (az adapterprotokoll `device_busy` kódja), nem veszünk át semmit erőszakkal.

### 1.5 Nyitott, tulajdonosi lépések az F0.2-ből

| # | Mit | Kinek | Blokkol-e |
| --- | --- | --- | --- |
| 1 | A letöltött SDK EULA-jának átnézése, döntés a fejlécek vendorálásáról | tulajdonos | nem (F1a), az F1b-től a feature-es build előtt kell |
| 2 | A Desktop Video 16.x kiadás és az Ubuntu 26.04 / kernel 7.0 DKMS-build ellenőrzése a referenciagépen | tulajdonos (hardver) | nem (F1a), az F1b-t igen |

## 2. Tesztkörnyezet (F0.7)

A hardver nélküli munka (F1a) mock eszközzel megy a CI-ben; ez a rész a hardveres mérés környezetét írja le, hogy az F1b-ben ne kelljen újratervezni.

### 2.1 Hardver (D8)

| Tétel | Javaslat | Megjegyzés |
| --- | --- | --- |
| Fő kártya | kétirányú 12G-SDI, referencia-bemenettel, 12 bites RGB és HDR-metaadat, 8K Pro osztály | a referenciagép PCIe-bővítőhelyén |
| Második kártya | olcsó, egybemenetes | a többeszközös teszthez (két eszköz egy folyamatban, külön gyűrűvel) |
| Jelgenerátor | SDI-jelgenerátor vagy egy második DeckLink kimenete | ismert tesztkép (színsávok, ramp, időkód-minta) és ismert ANC |
| Referencia-szinkronjel | tri-level vagy black burst generátor | a referencia-bemenet és a külső szinkron méréséhez |
| Kábelezés | BNC, rövid és hosszú (a 12G hosszkorlátjának teszteléséhez) | |
| Hurok | a kártya kimenete a saját bemenetére (loopback) | a két irányú teszt alapja |

### 2.2 A kártya elhelyezése (NUMA)

A referenciagép két NUMA-csomópontos (2 × Xeon E5-2696 v4). A kártyát olyan PCIe-hídra kell tenni, amelyik azon a csomóponton van, ahol az `ioHost` és a `cfa4-ingest` fut; a PCIe-hely a `lspci -vv` és a `/sys/bus/pci/devices/*/numa_node` fájlból olvasható. Mérendő: az átvitel eldobott képkockák nélkül egy órán át a helyes és a rossz csomóponton is, a különbség a `docs/development/reference-machine.md` mérési szabályai szerint rögzítve. A mérés előtt a gép tiszta állapotú, a mérés közben más terhelés nincs.

### 2.3 A tesztek rétegei

| Réteg | Mi | Hol fut | Mikor |
| --- | --- | --- | --- |
| 1. Mock | `cfa4-capture` mock eszköz, szintetikus képkockák, ANC és időkód | CI | F1a-tól |
| 2. Hurokteszt | kimenet → bemenet ugyanazon a kártyán; bitazonos oda-vissza (v210, 10 bit) és az időkód, ANC átjutása | referenciagép | F1b |
| 3. Jelgenerátoros | ismert jel a bemenetre: formátumfelismerés, színtér- és HDR-metaadat, jelvesztés és visszatérés | referenciagép | F1b–F2 |
| 4. Szinkron | külső referencia rá- és lekapcsolása: a `Genlock`-állapot és a lock-idő; PTP ST 2110-es területtel közös óra | referenciagép | F4 |
| 5. Hosszú futás | egy órás felvétel eldobott képkocka nélkül; majd 8 órás tartóteszt | referenciagép | F3 |
| 6. Hibaterhelés | kábel kihúzása, kártya letiltása, driver eltávolítása futás közben; az `ioHost` összeomlása | referenciagép | F1b |

### 2.4 Elfogadási mérőszámok és rögzítés

Minden hardveres mérés eredménye a `docs/development/reference-machine.md` mérési szabályai szerint kerül rögzítésre: gép, kernel, Desktop Video verzió, kártya, firmware, a futás hossza, az eldobott képkockák száma, a CPU- és memóriahasználat, az `ioHost` újraindításainak száma. Kihagyott fizikai teszt (nincs kártya, nincs jelgenerátor) sort kap a [`docs/development/deferred-physical-tests.md`](development/deferred-physical-tests.md)-ben (R1.15).

### 2.5 Nyitott tételek

| # | Mit | Kinek |
| --- | --- | --- |
| 1 | A kártya megvásárlása és beszerelése (D8), a PCIe-hely kiválasztása | tulajdonos |
| 2 | Jelgenerátor és referencia-szinkronjel beszerzése vagy kölcsönzése | tulajdonos |

## 3. A DeckLink-réteg fordítása és tesztelése (F1b.1–F1b.3, F1b.8)

| Mit | Hogyan |
| --- | --- |
| Alapértelmezett build | `cargo build -p cfa4-io-host`: SDK-fejléc nélkül is fordul; a DeckLink-szolgáltató `NotInstalled` (telepítési útmutatóval), az eszközlista üres. Ez kerül a CI-be |
| Tesztek (CI és helyben) | `cargo test -p cfa4-decklink -p cfa4-io -p cfa4-io-host -p cfa4-capture`: a C++ shim a forgatókönyv-vezérelt `fake` háttérrel fut (nincs SDK, nincs hardver), a felügyelő shell-szkript hosttal és a valódi `cfa4-io-host` bináris ellen is próbálva |
| Valódi SDK | `CFA4_DECKLINK_SDK_DIR=/út/az/SDK-hoz cargo build -p cfa4-io-host --features decklink` (a könyvtár, amelyben a `DeckLinkAPI.h` van, vagy ennek `include` / `Linux/include` alkönyvtára; a fejlécek nem kerülnek a repóba, 1.2) |
| Mit nem fordít a CI | `crates/decklink/shim/sdk_backend.cpp`: SDK nélkül nem fordítható. **Az F1b.4 előtt a referenciagépen le kell fordítani és ki kell próbálni** (1.5, 1. sor); amíg ez nem történt meg, nincs bizonyíték arra, hogy az SDK-ághoz tartozó kód fordul |
| Még nincs | eszközfelderítés és hot-plug (`IDeckLinkDiscovery`), módtámogatás, a bemenet gyűrűhöz kötése, és az `ioHost` sandbox-profil alkalmazása a hostban (F1b.4–F1b.7, F1b.9; kártyához kötött) |

## 4. ANC, feliratok és AFD (F3)

A hardver nélküli rész: a kártya nélkül, a mock eszközzel és a `cfa4-anc` tesztvektoraival ellenőrizhető.

### 4.1 Mi hova kerül

| Tartalom | Hol | Megjegyzés |
| --- | --- | --- |
| ST 291 csomag, paritás, ellenőrzőösszeg, v210 VANC-sor | `cfa4-anc` (`st291`, `v210`) | sérült csomag (paritás, összeg, hossz) a `faults` listában, nincs összeomlás |
| ST 334 feliratcsomag (DID 61h, SDID 01h) → felirat, MCC | `cfa4-captions::anc` | a CDP-k változatlanul kerülnek az MCC-be |
| AFD és bar data (ST 2016-3: DID 41h, SDID 05h, 8 adatszó) | `cfa4-afd::anc` | írás szigorú, olvasás a fenntartott szavakra elnéző és számol |
| AFD-sáv (változáspontok, számlálók) | `cfa4-afd::AfdTrack` | legfeljebb 65 536 változáspont, felette `truncated` |

### 4.2 Oldalfájlok a felvétel mellett

A `cfa4-ingest-capture` a felvétel lezárása után, a médiafájl neve alapján, atomikusan (ideiglenes név, majd átnevezés) írja:

- `<név>.afd.json` (`cfa4-afd-track/1`): képkockaszám, képfrekvencia, változáspontok (az AFD-bájt és az öt bar data bájt; csomag nélküli szakasz külön állapot), számlálók. Ha a jelben nem volt AFD, nincs fájl.
- `<név>.mcc`: a jelben érkezett feliratcsomagok (CEA-608 és CEA-708) változatlanul; az MCC csak 24, 25, 29,97, 50 és 59,94 Hz-en értelmezett, más képfrekvencián a jelentés `lost` sort kap.

A `RecordReport.preserved` az `afd-sidecar` és a `captions-sidecar` nevet adja; ha az oldalfájl nem írható, a `lost` listában `afd_sidecar` vagy `captions_sidecar` sor jelzi, és nem marad félig írt fájl.

A felvett MXF fájl maga is viszi az ANC-t (ST 436), ezért az MXF-ből a felirat a meglévő „MXF ANC captions” importtal is bekerül feliratsávként; az MCC az önálló, szerkesztőprogramtól független másolat.

### 4.3 Az AFD a klipen és a felületen (F3.4.4–F3.4.6)

A médiafájl importálásakor (`file.import`) a motor megkeresi a fájl melletti `<név>.afd.json` oldalfájlt (a névszabály a felvételé: a médiafájl neve `afd.json` kiterjesztéssel), és a klip metaadatába az **`AFD`** mezőt írja:

- Az érték tömör és nyelvfüggetlen: a kódok az első előfordulásuk sorrendjében, legfeljebb négy (utána `…`), majd a kódolt képarány. Például `10 · 16:9`, `10/8/10 · 16:9`. A bar data és a képkockánkénti sáv nem kerül a mezőbe; az oldalfájl a teljes adat.
- A mező **csak olvasó**: a Metadata panel nem szerkeszthetőként listázza, a `metadata.set` elutasítja (`read-only`), akkor is, ha a klipnek nincs ilyen mezője. A többi mező szerkesztése változatlan.
- Nincs oldalfájl, nincs benne csomag, az oldalfájl sérült, ismeretlen sémaverziójú vagy 8 MiB-nál nagyobb: nincs mező, az import többi része változatlan. A régi projektek is változatlanok; a mező a projekttel együtt mentődik és töltődik.
- Az import és a mező egyetlen visszavonási lépés („Import …”).
- A Qt6 Info panel az `AFD:` sort a Video és Codec sorok után mutatja, ha a mező van.

Az AFD-t a program **nem alkalmazza a képre** (nincs vágás vagy keretezés az `active_image` szerint), és a renderelt export nem viszi tovább; az AFD szerkesztése, MXF/MOV-beágyazása és más forrásból érkező AFD olvasása külön terv tárgya (CFA4-DECKLINK-001 12.4).

### 4.4 Ami még nincs meg (az F3 többi része)

Az ATC időkód (F3.4b), az ST 2038 (F3.5), a kimeneti visszaírás (F3.6) és a kártya ANC-API-ja (F3.2, az F1b után) külön munka. A valódi hurokteszt (ismert AFD-sorozat a kártya kimenetén és bemenetén) hardvert kér; az F1b.9 szkriptjével készül, addig a `docs/development/deferred-physical-tests.md` sora tartja (R1.15).
