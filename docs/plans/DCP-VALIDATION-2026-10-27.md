# CFA4-DCP-VALIDATION-001
## Cinema DCP Validation & Delivery – megvalósítási terv

**Célprojekt:** ubuntuokos/CinemaFundArchitecture4  
**Referencia:** wolfgangw/backports – dcp_inspect  
**Platform:** Ubuntu 26.04 LTS és variánsai, Linux amd64  
**Architektúra:** Rust/Cargo + Qt6 + FFmpeg 9.0.2  
**Állapot:** Megvalósítási terv; nem végrehajtott fejlesztés  
**Verzió:** 1.0 – 2026-10-27

> **Repó-megjegyzés (2026-10-27):** a tulajdonos által beküldött terv változatlan szövege, hogy a
> `VISION.md` 2.6. pontja szerint a `main` ágon éljen. Az első szakasz auditjai:
> [DCP-00 képességaudit](../audit/DCP-00-CAPABILITY-AUDIT-2026-10-27.md),
> [DCP-01 forrás- és licencaudit](../audit/DCP-01-SOURCE-LICENSE-AUDIT-2026-10-27.md),
> fejlesztői környezet: [`docs/development/dcp-validation.md`](../development/dcp-validation.md).
> A DCP-02-től kezdődő fejlesztés az auditok tulajdonosi jóváhagyása után indul. Az upstream
> projekt nevét az `AGENTS.md` márkaszabálya miatt (`python/tests/test_independence.py`) az „upstream” szó helyettesíti.

---

# 1. Projektcél és hatókör

A CFA4 rendelkezzen saját, integrált DCP-ellenőrző és moziforgalmazási előkészítő alrendszerrel.

A rendszernek alkalmasnak kell lennie:

1. Meglévő DCP-csomagok betöltésére és elemzésére.
2. SMPTE és Interop DCP-formátumok ellenőrzésére.
3. A CFA4-ből exportált DCP-k automatikus ellenőrzésére, amennyiben a szükséges DCP-exportképesség rendelkezésre áll.
4. A DCP technikai, szerkezeti, tartalmi és biztonsági hibáinak kimutatására.
5. A hibák CFA4 Qt6 grafikus felületén történő megjelenítésére.
6. Javítható problémákhoz kontextusfüggő javítási műveletek biztosítására.
7. Strukturált, archiválható validációs jelentések előállítására.
8. A jövőbeni natív Rust-validációs motor fokozatos bevezetésére.

A teljes DCP-generálás, a KDM-kibocsátás és a moziszerverre történő kiszállítás külön képesség. Ezekkel integrációs pontokat kell kialakítani, de önmagukban nem részei a dcp_inspect átvételének.

# 2. Kötelező architekturális szabályok

- Az upstream (a CFA4 kiindulópontjául szolgáló, `NOTICE`-ban megnevezett projekt) eredeti forrását nem módosítjuk visszamenőleg.
- Minden fejlesztés kizárólag a CFA4-be kerül.
- A már meglévő CFA4-modulokat a fejlesztés előtt auditálni kell.
- A meglévő implementációt csak akkor szabad kiváltani, ha az új megoldás ellenőrzötten jobb vagy hiányzó képességet biztosít.
- A CFA4 elsődleges fejlesztési nyelve Rust.
- A natív asztali felület Qt6.
- A Ruby kizárólag izolált ellenőrzőmotorként, átmeneti vagy opcionális komponensként használható.
- Nem használható Conda vagy Mamba.
- Nem vezethető be Vercel-függőség.
- A meglévő FFmpeg 9.0.2 környezetet meg kell őrizni.
- CPU-only működés kötelező.
- GPU-gyorsítás csak opcionális lehet.
- Az alkalmazás nem változtathatja meg más multimédiás programok telepítését, függőségeit vagy működését.
- A rendszernek az internet elérése nélkül is képesnek kell lennie a helyi DCP-ellenőrzésre.
- A validációs motor alapértelmezésben csak olvasási jogosultságot kap a vizsgált médiára.
- A DCP eredeti állományait ellenőrzés közben megváltoztatni tilos.

# 3. Tervezett modularchitektúra

## 3.1. Logikai felépítés

```text
CFA4
│
├── Qt6 Desktop GUI
│   └── Cinema Delivery / DCP Validation
│       ├── DCP Browser
│       ├── Preflight Dashboard
│       ├── Composition Inspector
│       ├── Media Inspector
│       ├── Subtitle Inspector
│       ├── Audio Inspector
│       ├── Security Inspector
│       └── Validation Reports
│
├── CFA4 Rust Engine
│   └── Cinema Validation Service
│       ├── Job Manager
│       ├── Validation Profiles
│       ├── Result Normalizer
│       ├── Findings Engine
│       ├── Report Generator
│       └── Repair Action Controller
│
├── Validation Backends
│   ├── Native Rust Backend
│   └── Isolated dcp_inspect Backend
│
└── Existing CFA4 Services
    ├── MXF
    ├── Export
    ├── Codecs
    ├── Audio DSP
    ├── Captions
    ├── Timeline
    └── Media Browser
```

## 3.2. Tervezett Rust-crate-ek

Új modulok:

- `crates/dcp-validation/` – a fő validációs API és a vizsgálati szabályok.
- `crates/dcp-model/` – a DCP-adatmodell.
- `crates/dcp-inspect-adapter/` – a Ruby-motor illesztése.
- `crates/dcp-report/` – a jelentések előállítása.

A végleges könyvtárelhelyezést a meglévő workspace-konvenciók ellenőrzése után kell rögzíteni. A felsorolt könyvtárak tervezett, nem már létező állományok.

## 3.3. Egységes backend-interfész

A CFA4 különítse el az ellenőrzési szabályokat a konkrét ellenőrzőmotoroktól.

Javasolt logikai interfész:

```rust
pub trait DcpValidator {
    fn capabilities(&self) -> ValidatorCapabilities;

    fn validate(
        &self,
        request: ValidationRequest,
        control: ValidationControl,
    ) -> Result<ValidationReport, ValidationError>;
}
```

A `ValidationControl` biztosítja a megszakítási és előrehaladási mechanizmusok átadását. A hosszú műveleteket aszinkron munkakezelő hajtja végre, nem a Qt fő szálán.

A backendeknek azonos jelentésformátumot kell előállítaniuk.

# 4. Funkcionális megvalósítási katalógus

## DCP-F01 – DCP-felfedezés

- DCP-k keresése könyvtárstruktúrában.
- Több DCP egyidejű azonosítása.
- ASSETMAP és ASSETMAP.xml felismerése.
- DCP-gyökérkönyvtár ellenőrzése.
- Hiányzó állományok azonosítása.
- Szimbolikus linkek biztonságos kezelése.
- Önálló DCP és többcsomagos asset-store vizsgálat.

## DCP-F02 – ASSETMAP-validáció

- XML-sémavalidáció.
- Asset-azonosítók ellenőrzése.
- Duplikált asset-azonosítók felismerése.
- Állományhivatkozások ellenőrzése.
- Fájlelérhetőség ellenőrzése.
- Az ismert, de még nem implementált AssetMap-funkciók külön jelzése.

## DCP-F03 – PKL-validáció

- Packing List XML-ellenőrzés.
- Asset ID és típus egyeztetése.
- Fájlméret-ellenőrzés.
- Hash-ellenőrzés.
- PKL és ASSETMAP konzisztenciája.
- Többszörösen deklarált állományok kezelése.
- Hiányzó vagy hibás PKL-bejegyzések felismerése.

## DCP-F04 – CPL-validáció

- Composition Playlist XML-ellenőrzése.
- CPL-azonosítók vizsgálata.
- Reel-azonosítók vizsgálata.
- Reel-sorrend ellenőrzése.
- EntryPoint, Duration és IntrinsicDuration vizsgálata.
- Kép-, hang- és feliratsávok időbeli összhangjának ellenőrzése.
- Rational frame-rate értékek pontos összehasonlítása.
- Hiányzó vagy hibás erőforrás-hivatkozások felismerése.

## DCP-F05 – SMPTE és Interop profilok

- SMPTE/Interop csomagok felismerése.
- Profilfüggő validáció.
- Külön szabályazonosítók.
- Profilfüggő kompatibilitási jelentések.
- Nem támogatott kiterjesztések explicit jelzése.
- Az alkalmazott szabványverziók dokumentálása.

## DCP-F06 – MXF-validáció

- MXF-fejlécek elemzése.
- Track-azonosítók vizsgálata.
- Essence típusának ellenőrzése.
- Frame-rate és időtartam ellenőrzése.
- Kép- és hangsávok műszaki összevetése.
- MXF-metaadatok és CPL-deklarációk egyeztetése.
- A meglévő CFA4 MXF-képességek újrahasznosítása.

## DCP-F07 – JPEG2000-validáció

- JPEG2000 codestream-fejlécek vizsgálata.
- Cinema profile követelmények ellenőrzése.
- SIZ-paraméterek vizsgálata.
- Képméretek összevetése az MXF-adatokkal.
- Tile-struktúra ellenőrzése.
- Komponensprecizitás vizsgálata.
- Progression és coding paraméterek ellenőrzése.
- Tile-part határok és hosszadatok ellenőrzése.
- Nem támogatott bitstream-részletek külön kimutatása.

A teljes JPEG2000 dekódolás és pixelpontos képellenőrzés nem keverhető össze a codestream szerkezeti validációjával.

## DCP-F08 – Képformátumok és képkockasebesség

- Natív felbontás ellenőrzése.
- Képarány és ScreenAspectRatio egyeztetése.
- Stereoscopic frame-rate szabályok vizsgálata.
- Az alkalmazott SMPTE/Interop profilok frame-rate követelményeinek ellenőrzése.
- A nem szabványos sebességek megkülönböztetése az opcionális profiloktól.
- Figyelmeztetés a célmozival kapcsolatos kompatibilitási kockázatokra.

## DCP-F09 – Audio-validáció

- PCM-formátum ellenőrzése.
- Mintavételezési frekvencia és bitmélység.
- Csatornaszám.
- MCA metaadatok.
- Hangsávok időtartama.
- Hiányzó hangsávok.
- Reel-határok hangfolytonossága.
- Csatorna-hozzárendelések.
- Nem értelmezhető csatornakiosztások jelzése.

## DCP-F10 – Loudness-ellenőrzés

- EBU R128 mérés.
- Integrált LUFS.
- Loudness range.
- True peak.
- Teljes kompozícióra vonatkozó mérés.
- Reel-sorrend és vágási tartomány figyelembevétele.
- A nem programszintű csatornák megfelelő elkülönítése.
- Mérési eredmények tárolása.

Az elfogadási küszöböket külön exportprofilhoz kell kötni. Nem szabad egyetlen általános LUFS-értéket minden mozis tartalomra kötelezőnek tekinteni.

## DCP-F11 – IAB/Atmos-validáció

- IAB-essence azonosítása.
- IAFrame struktúra vizsgálata.
- Object és bed definíciók.
- AudioData referenciák.
- Objektumazonosítók.
- Strukturális konzisztencia.
- Az ellenőrzött és nem ellenőrzött részek külön kimutatása.

A teljes objektumalapú hangrenderelés későbbi, külön implementációs feladat.

## DCP-F12 – Feliratellenőrzés

- Interop DCSubtitle.
- SMPTE timed text.
- XML-sémavalidáció.
- Felirat-időzítés.
- Fade-in és fade-out időtartamok.
- Reel-határok.
- Szövegblokkok sorrendje.
- Betűkészlet-hivatkozások.
- Szükséges glyph-ek megléte.
- PNG-feliraterőforrások.
- Hiányzó feliraterőforrások.
- Felirat és CPL közötti összhang.
- A tényleges feliratmegjelenítés validációjának elkülönítése a szerkezeti ellenőrzéstől.

## DCP-F13 – ISDCF elnevezések

- ContentTitleText feldolgozása.
- ISDCF-regiszteren alapuló mezőfelismerés.
- Formátum és felbontás.
- Frame-rate állítások.
- OV/VF megjelölések.
- Verzió- és nyelvjelölések.
- Az elnevezésből következtethető és a bizonyított műszaki tulajdonságok összevetése.
- Elnevezési javaslat előállítása a CFA4 exportbeállításai alapján.

A név önmagában nem igazolja a tényleges fájltartalmat.

## DCP-F14 – Digitális aláírások

- CPL-aláírás ellenőrzése.
- PKL-aláírás ellenőrzése.
- Kriptográfiai érvényesség.
- Aláírói identitás.
- Tanúsítványlánc szerkezete.
- Certificate role és CommonName ellenőrzés.
- Content Signer szerepkörök.
- Hiányzó aláírások profilfüggő minősítése.
- Külső bizalmi státusz elkülönítése a kriptográfiai ellenőrzéstől.

## DCP-F15 – KDM-kapcsolódás

Első fázis:

- A titkosított tartalom felismerése.
- KeyId-hivatkozások megjelenítése.
- Nem dekódolható essence megjelölése.
- A KDM-ellenőrzés hiányának egyértelmű jelzése.

Későbbi, külön engedélyezendő fázis:

- KDM/XML ellenőrzés.
- Érvényességi intervallum.
- Célkészülék és tanúsítvány összerendelése.
- KeyId és CPL kapcsolatának ellenőrzése.
- Biztonságos kulcskezelési interfész.

A KDM-integrációhoz nem szabad a titkosítási kulcsokat általános logfájlba vagy hibajelentésbe írni.

## DCP-F16 – Composition Markers

- Standard markerek felismerése.
- Reel-pozíciók.
- Összesített kompozíciós időpontok.
- Duplikált markerek.
- Érvénytelen sorrendek.
- Credits és kompozícióhatár-jelölések.
- A CFA4 idővonaljelölőivel történő megfeleltetés.

## DCP-F17 – Integritásvizsgálat

- Fájlméretek.
- Hash-értékek.
- Hiányzó assetek.
- Hibás assetek.
- PKL és CPL hivatkozások.
- Több PKL-ben szereplő azonos assetek.
- Részleges ellenőrzések jelentése.
- Megszakított vizsgálatok állapotának megőrzése.

## DCP-F18 – Jelentésgenerálás

Kötelező formátumok:

- JSON – géppel feldolgozható.
- Markdown – fejlesztői és auditdokumentáció.
- HTML – emberi olvasásra alkalmas.

A PDF-export külön jelentésmegjelenítő útvonalon is megvalósítható.

A jelentéseknek tartalmazniuk kell:

- Ellenőrzési profil.
- Ellenőrzőmotor és verzió.
- Ellenőrzött DCP azonosítója.
- CPL/PKL/ASSETMAP azonosítók.
- Ellenőrzött assetek.
- Hibák.
- Figyelmeztetések.
- Nem végrehajtott vizsgálatok.
- Az egyes eredmények bizonyítékai.
- Összesített eredmény.
- Az ellenőrzés időpontja.

## DCP-F19 – CFA4 GUI

Önálló Qt6-felület:

**Cinema Delivery → DCP Validation**

Fő képernyőrészek:

1. DCP Browser.
2. Package Tree.
3. Composition Overview.
4. Findings.
5. Audio / Video / Subtitle részletes adatok.
6. Security / Certificates.
7. Validation Profile Selector.
8. Report Export.

Minden hiba mellett megjelenjen a hiba pontos helye, az ellenőrzési szabály azonosítója és a javításhoz szükséges információ.

## DCP-F20 – CFA4 exportintegráció

- DCP-előkészítési ellenőrzés export előtt.
- Végleges csomag validációja export után.
- Állapot visszajelzése az Export Manager számára.
- Sikertelen validáció esetén hibajelentés.
- A korábbi érvényes exportok megőrzése.
- Javítás után új validáció.
- Nem támogatott exportfunkciók explicit kezelése.

A validáció megléte nem igazolja automatikusan, hogy a CFA4 már teljes DCP-generáló rendszerrel rendelkezik.

## DCP-F21 – Javítási műveletek

A CFA4 különböztesse meg:

- Automatikusan javítható projekt-metaadat.
- Újraexportálással javítható tartalom.
- Felhasználói döntést igénylő eltérés.
- Külső eszközt vagy tanúsítványt igénylő probléma.
- Nem támogatott ellenőrzés.

Automatikus módosítás kizárólag a CFA4 saját projektadatain vagy felhasználó által jóváhagyott munkapéldányon történhet.

Az eredeti DCP közvetlen módosítása nem lehet alapértelmezett.

# 5. Validációs profilok

A következő profilok szükségesek:

| Profil | Cél |
|---|---|
| Quick Scan | Gyors szerkezeti ellenőrzés |
| Full Integrity | Teljes fájlhash és kapcsolati ellenőrzés |
| SMPTE Cinema | SMPTE-profilfüggő szabályok |
| Interop Cinema | Interop-profilfüggő szabályok |
| Subtitle & Accessibility | Felirat és kapcsolódó erőforrások |
| Audio Quality | Hangadatok és loudness |
| Security | Aláírások és tanúsítványok |
| Delivery Preflight | Export utáni összetett ellenőrzés |

A profilok szabálykészlete verziózott és bővíthető legyen.

A `Quick Scan` nem kaphat teljes integritást igazoló eredményt, ha például a fájlok tartalmi hash-ellenőrzése kimaradt.

# 6. Ellenőrzési eredmények modellje

Kötelező eredményállapotok:

- PASS – ellenőrzés sikeres.
- FAIL – igazolt hiba.
- WARNING – figyelmeztetés.
- SKIPPED – szándékosan kihagyott vizsgálat.
- UNCHECKED – nem volt megvizsgálható.
- NOT_APPLICABLE – nem vonatkozik a csomagra.
- INTERRUPTED – megszakított ellenőrzés.

Az egész csomagra vonatkozó összesítés külön mező legyen.

A `PASS` csak meghatározott profilra és annak teljes, kötelező ellenőrzési halmazára érvényes.

A hiányos vizsgálat nem minősíthető automatikusan hibátlannak.

# 7. dcp_inspect illesztése

## 7.1. Kezdeti backend

A Ruby-alapú ellenőrzőmotor külön folyamatként működjön.

Alapfunkciók:

- Elérhetőségvizsgálat.
- Verzióazonosítás.
- Folyamatindítás.
- Kilépési kód feldolgozása.
- Strukturált JSON fogadása.
- Időkorlát.
- Felhasználói megszakítás.
- Ideiglenes állományok biztonságos kezelése.
- Szabályozott erőforrás-felhasználás.

A CFA4 Qt6-felülete semmilyen Ruby-függőséget ne tartalmazzon közvetlenül.

## 7.2. Függőségek

Auditálandó:

- Ruby-runtime.
- Nokogiri/libxml2.
- TTFunk.
- OpenSSL.
- asdcplib.
- FFmpeg 9.0.2.
- Az EBU R128 és astats szűrők.
- fd/fdfind opcionális fájlfelfedezéshez.
- XSD-katalógusok.

A szükséges programok verzióit és tényleges futásidejű kapcsolatait külön ellenőrizni kell.

## 7.3. Kompatibilitás

- A CFA4 saját telepítési prefixet vagy izolált erőforrás-elhelyezést használjon.
- Más rendszerszintű Ruby-alkalmazások csomagjait ne módosítsa.
- Ne írjon globális GEM-környezetbe a felhasználó külön engedélye nélkül.
- A feldolgozás működjön Linux amd64 alatt.
- A szükséges erőforrásokat a .deb, Flatpak és AppImage csomagolási módszerhez külön kell összeállítani.
- A Flatpak-sandbox jogosultságait dokumentálni kell.

# 8. Natív Rust-migráció

A natív Rust-megvalósítás modulonként történjen.

Javasolt sorrend:

1. DCP-felfedezés és fájlkezelés.
2. ASSETMAP/PKL/CPL adatmodell.
3. XML- és XSD-validáció.
4. Assetkapcsolatok és integritásvizsgálat.
5. MXF-metaadatok ellenőrzése.
6. Reel- és idővonal-validáció.
7. JPEG2000 szerkezeti ellenőrzés.
8. Hang- és feliratintegráció.
9. ISDCF és ContentTitleText.
10. Digitális aláírások és tanúsítványok.
11. IAB-ellenőrzés.
12. Teljes profilparitási tesztelés.

Minden átállított funkció esetén azonos tesztcsomagon kell összevetni:

- A referencia dcp_inspect eredményét.
- A CFA4 natív Rust eredményét.
- Az alkalmazott szabványt.
- A felismert hibákat.
- A kihagyott vizsgálatokat.

A régi backend csak akkor kapcsolható ki egy funkciónál, ha a natív helyettesítés elfogadási tesztjei sikeresek.

# 9. Biztonság

A DCP-k külső eredetű, potenciálisan hibás vagy rosszindulatú állományokat tartalmazhatnak.

Kötelező védelmek:

- Olvasásra korlátozott bemeneti hozzáférés.
- Kimenet elkülönítése a DCP könyvtárától.
- Fájlelőfordulási és méretkorlátok.
- XML-entitáskezelési védelem.
- XML bomb és túlzott erőforrás-igény elleni védelem.
- Elérésiút-normalizálás.
- Symlink- és útvonalkitörés elleni védelem.
- Külső folyamatok argumentumainak biztonságos kezelése.
- Erőforráslimitek.
- Ideiglenes állományok törlése.
- Titkos anyagok és tanúsítványadatok védelme.
- A hibásan formázott médiától függetlenül stabil Qt6-felület.

A Ruby-folyamatot nem szabad emelt rendszerjogosultsággal futtatni.

# 10. Licenc- és eredetellenőrzés

A fejlesztés előtt:

1. Rögzíteni kell a referencia Git-commitot.
2. Ellenőrizni kell minden átvenni kívánt fájl licencét.
3. Ellenőrizni kell az XSD-k eredetét és terjesztési feltételeit.
4. Azonosítani kell a külön licencű komponenseket.
5. Dokumentálni kell a harmadik féltől származó függőségeket.
6. El kell készíteni a csomagonkénti licencegyeztetést.

A `backports` fő forrásában GPL-licencfájl található, továbbá elkülönített, más feltételekkel rendelkező komponens is szerepel.

A CFA4-ben történő közvetlen forráskód-átvétel csak a licencellenőrzés után engedélyezhető.

# 11. Fejlesztési munkacsomagok

| ID | Munkacsomag | Kötelező eredmény |
|---|---|---|
| DCP-00 | CFA4 képességaudit | Meglévő és hiányzó funkciók leltára |
| DCP-01 | Forrás- és licencaudit | Jóváhagyható függőségi jegyzék |
| DCP-02 | DCP-adatmodell | Rust modellek és szerializáció |
| DCP-03 | Backend-interfész | Egységes Rust validation API |
| DCP-04 | Ruby-adapter | Izolált dcp_inspect futtatás |
| DCP-05 | Alapvető DCP-validáció | ASSETMAP, PKL, CPL, assetek |
| DCP-06 | MXF/JPEG2000-integráció | Kép- és médiavizsgálat |
| DCP-07 | Hang/IAB-integráció | PCM, loudness, IAB |
| DCP-08 | Felirat-integráció | Interop/SMPTE subtitle validation |
| DCP-09 | ISDCF-integráció | Elnevezési állítások ellenőrzése |
| DCP-10 | Biztonsági validáció | Aláírások és tanúsítványok |
| DCP-11 | Profilkezelés | Verziózott szabálykészletek |
| DCP-12 | Qt6-felület | Teljes DCP Validation panel |
| DCP-13 | Exportintegráció | Preflight és postflight |
| DCP-14 | Javítási vezérlő | Kontrollált javítási javaslatok |
| DCP-15 | Jelentésgenerálás | JSON/Markdown/HTML |
| DCP-16 | Teszt- és referenciaadatok | Pozitív és negatív DCP-fixture-ök |
| DCP-17 | Rust-paritás | Natív funkciók összehasonlítása |
| DCP-18 | Linux-csomagolás | .deb/Flatpak/AppImage ellenőrzése |
| DCP-19 | Release Gate | Integrált átvételi tesztcsomag |

## Végrehajtási sorrend

**Első szakasz – Alapozás**

DCP-00 → DCP-01 → DCP-02 → DCP-03 → DCP-04

**Második szakasz – Ellenőrzési képességek**

DCP-05 → DCP-06 → DCP-07 → DCP-08 → DCP-09 → DCP-10

Az egyes, egymástól független ellenőrző modulok párhuzamosan is fejleszthetők, miután a közös adatmodell és eredményinterfész stabil.

**Harmadik szakasz – CFA4-integráció**

DCP-11 → DCP-12 → DCP-13 → DCP-14 → DCP-15

**Negyedik szakasz – Validáció és kiadás**

DCP-16 → DCP-17 → DCP-18 → DCP-19

A tesztadatok előállítását már az első szakaszban el kell kezdeni. A táblázat a fő fejlesztési sorrendet, nem a tesztelés legkorábbi kezdőpontját jelöli.

# 12. Tesztelési terv

Kötelező tesztesetek:

- Érvényes SMPTE DCP.
- Érvényes Interop DCP.
- Hibás ASSETMAP.
- Hiányzó PKL.
- Hibás CPL-referencia.
- Sérült XML.
- Hiányzó MXF.
- Hibás hash.
- Hibás reel-időtartam.
- Eltérő képkockasebesség.
- Érvénytelen JPEG2000-fejléc.
- Hiányzó hangtartalom.
- Hibás csatornák.
- Hibás felirat-időzítés.
- Hiányzó font.
- Hibás PNG-feliraterőforrás.
- Érvénytelen digitális aláírás.
- Hibás tanúsítványidentitás.
- Titkosított DCP.
- Több CPL-t tartalmazó csomag.
- Több PKL-t tartalmazó csomag.
- Duplikált assetek.
- Megszakított ellenőrzés.
- Nagyméretű DCP.
- Hibás fájlelérési utak.
- Jogosultsági hibák.
- Sérült vagy szándékosan manipulált bemenet.

A működésellenőrzésnek a következőket is tartalmaznia kell:

- Qt6 GUI-paritás.
- CLI-paritás.
- CPU-only futtatás.
- Offline működés.
- Csomagolási tesztek.
- Erőforrásszivárgás-vizsgálat.
- Host-alkalmazásokkal való együttélés.
- Ismert eredményű DCP-fixture-ökön végrehajtott regressziós teszt.

# 13. CI/CD és kiadási feltételek

A CFA4 GitHub Actions rendszeréhez új, elkülönített DCP-validation workflow szükséges.

A CI ellenőrizze:

- Rust build és clippy.
- Unit tesztek.
- Integrációs tesztek.
- JSON-séma megfelelősége.
- XSD-katalógus ellenőrzése.
- Referenciamotor paritása.
- Hibás médiára vonatkozó negatív tesztek.
- Linux-csomagolási ellenőrzés.
- Licenc- és függőségi megfelelőség.
- Nem várt külső állományírás hiánya.

A fejlesztési PR csak akkor egyesíthető, ha a kapcsolódó kötelező tesztek sikeresek.

A DCP-funkciók hibája nem eredményezheti a CFA4 meglévő videószerkesztő funkcióinak regresszióját.

# 14. Átvételi kritériumok

A teljes DCP Validation integráció akkor tekinthető megvalósítottnak, ha:

1. A CFA4 önálló DCP Validation menüponttal rendelkezik.
2. A Qt6-felületről DCP-csomag betölthető.
3. SMPTE és Interop csomagok vizsgálhatók.
4. Az ellenőrzések eredménye strukturáltan megjelenik.
5. Az ASSETMAP, PKL, CPL és MXF kapcsolatellenőrzések működnek.
6. A hang-, kép-, felirat- és biztonsági vizsgálatok dokumentált lefedettséggel rendelkeznek.
7. A nem ellenőrzött tulajdonságok nem jelennek meg sikeres validációként.
8. Az eredmények exportálhatók.
9. Az ellenőrzések megszakíthatók.
10. Az eredeti DCP-állományok változatlanok maradnak.
11. A Linux telepítőcsomagok kezelik a szükséges függőségeket.
12. Nem történik globális host-függőségmódosítás.
13. A CI és regressziós tesztek sikeresek.
14. A licencmegfelelőség dokumentált.
15. A natív Rust és a referenciamotor közötti eltérések dokumentáltak.
16. Az alkalmazott validációs profil és szabványverzió visszakereshető.

# 15. Kockázatok és blokkolók

| Kockázat | Kötelező kezelés |
|---|---|
| GPL és egyéb licencek | Forrásszintű megfelelőségi audit |
| Ruby runtime | Izolált futtatás és csomagolás |
| XSD-kompatibilitás | Sématesztek és verziókövetés |
| Eltérő DCP-profilok | Profilfüggő szabályok |
| Nagy fájlméretek | Streamelt ellenőrzés |
| Hiányos JPEG2000-validáció | Lefedettség külön jelentése |
| Titkosított tartalom | UNCHECKED és KDM-korlátok |
| IAB-részleges lefedettség | Strukturális vizsgálat elkülönítése |
| Qt6-felület blokkolása | Aszinkron munkakezelés |
| MXF-funkciók duplikációja | Meglévő CFA4-modulok auditja |
| Harmadik fél függőségei | Rögzített verziók, izoláció |
| Hibás automatikus javítás | Csak jóváhagyott munkapéldány módosítható |

# 16. Végleges architekturális döntés

A CFA4 a `wolfgangw/backports` projektet referencia-ellenőrzőmotorként és lehetséges ideiglenes backendként használja.

A végleges cél egy natív, CFA4-be integrált DCP Validation Service, amely:

- A CFA4 saját Rust-motorjához kapcsolódik.
- A meglévő MXF-, audio-, felirat- és exportképességeket használja.
- Qt6 grafikus kezelőfelületet biztosít.
- Offline, Linux amd64 rendszeren működik.
- Nem avatkozik be a host alkalmazásaiba.
- Elkülönített validációs profilokkal működik.
- Reprodukálható és auditálható eredményeket szolgáltat.
- Megőrzi a kompatibilitást a CFA4 további fejlesztéseivel.

**A terv megvalósítása kizárólag a CinemaFundArchitecture4 projektet érinti. Az upstream változatlan marad.**

**Végállapot:** egyetlen CFA4-be integrált Cinema DCP Validation & Delivery alrendszer, egységes adatmodellel, GUI-val, ellenőrzőmotorral, riportálással és automatizált validációs tesztekkel.


# 17. DCP-22/23 javaslat (jóváhagyva 2026-11-25; a tervfájlba vezetve 2026-12-12)

> A DCP-22/23 javaslat eredeti, tulajdonosi jóváhagyással elfogadott szövege, változatlanul (a státusz-fejlécek kivételével). Megvalósítási állapot: DCP-22 (#1855), DCP-23 (#1863), DCP-22b DCP.AM.007 (#1888) beolvasztva.

# DCP-22 javaslat: a DCP Validation ablak csomagnézetei (F19 lezárása)

Állapot: **jóváhagyásra vár**. Implementáció nem indult. Ez a terv nem kerül PR-ba.
Dátum: 2026-11-25. Alap: `main` f7b2a361.

## 1. Hol tartunk

A `docs/plans/DCP-VALIDATION-2026-10-27.md` §11 mind a 19 munkacsomagja (DCP-01…DCP-19) beolvasztva,
plusz DCP-20 (#1746) és DCP-21 (#1756). A `docs/development/dcp-acceptance.md` 16 átvételi pontjából
10 Met, 6 Partly, egyik sem Not met. A nyitott DCP-PR csak az egymástól független DCPOMATIC (#1173) projekté,
ahhoz nem nyúlunk.

Ami a terv szerint **még hiányzik**:

| Hiány | Forrás | Méret | Tőlünk függ? |
|---|---|---|---|
| F19: DCP Browser, Package Tree, Composition Overview, Audio/Video/Subtitle részletek, Security/Certificates oldal. Ma csak Findings + Rules + Report fül van (`python/cfa4_qt/panels/dcp_validation.py`, 421 sor) | terv F19, DCP-12 "Not done" | közepes | igen |
| Qt "Save HTML" gomb (az engine tudja: `dcp.validate.save` html) | DCP-15 "Not done" | kicsi | igen (fordítási katalógus kell) |
| F21: javítások *alkalmazása* (ma csak javaslat: `dcp.repair.plan`) | DCP-14 "Not done" | nagy, kockázatos | tervjóváhagyás kell |
| F15 2. fázis: KDM/XML-ellenőrzés | terv F15 | nagy | külön engedély kell |
| Valódi dcp_inspect-paritás | DCP-17 | kicsi | nem: Ubuntu 26.04 gép kell |
| Elveszett PKL/CPL az asset map-ban nélkül: ma nem lesz finding | DCP-20 megjegyzés | kicsi | István döntése |
| Titkosított / több CPL / nagy DCP / jogosultság tesztek | acceptance "Not covered" | változó | részben (titkosítottat István kihagyta) |

## 2. Javaslat: DCP-22 és DCP-23

**Miért ez a logikus lépés:** az átvételi pont 1–2 ("önálló menüpont, a Qt6 felületről betölthető") formailag Met,
de az F19 maga a felhasználói felület fő értéke: a hibát a csomagban kell látni, nem csak listában. Minden
motorfunkció kész, ami a nézetekhez kell (`cfa4-dcp` olvasó, markerek, aláírás-ellenőrzés), tehát nincs
új szabvány- vagy tartalomkockázat, és az egész visszafordítható, csak olvasó funkció. Az F21 alkalmazása
ezzel szemben a "az eredeti DCP nem módosítható" elvet érinti, ezért külön jóváhagyott terv kell, nem ez.

### DCP-22: motor, csak olvasó csomagmodell (egy PR)

- Új parancs: `dcp.package.info {root}` (és `dcp.package.info` a parancslistába, automation-id, serde állapot).
  Csak olvas, nem ír fájlt, nem módosítja a csomagot, nem futtat külső programot.
- Válasz (JSON, séma `cfa4-dcp-package/1`): ASSETMAP/PKL/CPL fa (azonosítók, fájlméret, útvonal, melyik PKL
  melyik asseteket sorolja fel); kompozíciók: reelek, időtartamok, képkockasebesség, markerek (a már meglévő
  `DCP.MARK.001` adataiból); asset-tulajdonságok (kép: méret/képkockasebesség; hang: csatorna/mintavétel;
  felirat: nyelv); biztonság: aláírás jelenléte, tanúsítványlánc szerkezete, titkosított trackek KeyId-vel
  (kulcsanyag soha, F15 1. fázis szerint).
- Nagy csomagon streamelt, megszakítható, a validációs jobbal azonos job-modellel.
- Tesztek: a DCP-16 fixture-mátrix csomagján (SMPTE) és az Interop teszten; üres/sérült root hibaüzenettel.

### DCP-23: Qt6 oldalak (egy PR, a DCP-22 beolvasztása után)

- Új fülek a meglévő ablakban: **Package** (fa), **Composition**, **Security**, **Details** (audio/video/subtitle).
- Findings sorra kattintva a fa a hiba pontos helyére ugrik (a finding `location` mezője alapján).
- Qt "Save HTML…" gomb.
- Új feliratok a fordítási katalógusban (`i18n/*.tsv`, csak saját sorok).
- Qt tesztek a meglévő mintára; képernyőkép `cfa4-qt --smoke --screenshot` móddal.

Mindkét PR: friss `main`-ből, külön ág, "Ready for review" + a leírásban "kész", nem olvasztom be. Gazda issue
(#626 mintájára) mindkettőhöz.

## 3. Mit nem tartalmaz

F21 javítások alkalmazása, KDM/XML-ellenőrzés, a valódi motor-paritás futtatása, titkosított DCP-fixture.
Ezek külön jóváhagyás után következhetnek (lásd 4.).

## 4. Döntések (István)

1. **Jóváhagyod a DCP-22 + DCP-23 sorrendet?** (ajánlott: igen)
2. **Elveszett PKL/CPL** (a csomagban van, de az ASSETMAP nem sorolja fel): legyen WARNING finding?
   Ajánlás: igen, `DCP.AM.00x` új szabályként a DCP-22 mellé külön, kis PR-ban. Ha nem, marad a dokumentált állapot.
3. **Mi legyen a következő nagy téma a DCP-23 után?** Ajánlás: F21 (javítás alkalmazása, kizárólag jóváhagyott
   munkapéldányon) saját tervvel, ezt a tervet is .md-ben, jóváhagyásra írnám meg.

## 5. Kockázatok

| Kockázat | Kezelés |
|---|---|
| Qt GUI tesztek nem blokkolnak a CI-ben (`docs/coordination.md` §3.4) | képernyőkép és tesztek mellékelve, nem csak "zöld" |
| `i18n/*.tsv` közös fájl | csak saját sorok |
| Nagy DCP, lassú fa | streamelt, megszakítható, lusta betöltés |
| Titkosított tartalom | csak KeyId megjelenítés, kulcs sosem logba |


# 18. DCP-F21 terv: javítások alkalmazása (jóváhagyva 2026-11-25, módosítva és jóváhagyva 2026-11-27; a tervfájlba vezetve 2026-12-12)

> Az F21 terv eredeti és módosított szövege, változatlanul (a státusz-fejlécek kivételével). Az érvényes a 2026-11-27-i módosítás (másolat + napló + újraexport); az eredeti §2–3 (`dcp.repair.apply`) szándékosan nem valósult meg. Megvalósítás: DCP-24 (#1899), DCP-25 (#1903), DCP-26 (#2012).

# DCP-F21 terv: javítások alkalmazása (DCP-24…)

Állapot: **sorrend jóváhagyva (2026-11-25, István), a pontos-másolat szabállyal bővítve**. A DCP-24 a #1855 és a DCP-23 után indul; a munkapéldányos javítás továbbra sincs benne. Ez a terv nem kerül PR-ba.
Dátum: 2026-11-25. Előzmény: DCP-14 (`dcp.repair.plan`, csak javaslatok), a terv §9 és F21.

## 1. Alapelv (a tervből, nem változik)

- Automatikus módosítás **kizárólag** a CFA4 saját projektadatain vagy egy **felhasználó által jóváhagyott
  munkapéldányon** történhet.
- Az eredeti DCP közvetlen módosítása **soha nem alapértelmezett**, és ebben a tervben nincs is rá út.
- Minden javítás után új validáció fut; a javítás eredménye a jelentésben visszakereshető.

## 1/b. Visszakövethető pontos példány (István 2026-11-25: mindig legyen pontos, visszakövethető példány)

Minden javítás előtt, kivétel nélkül:
- a javítás előtti állapotról **pontos másolat** készül: a projekt mentett példánya, a csomagról pedig **manifest**
  (minden fájl útvonala, mérete és SHA-1/SHA-256 értéke), amely bizonyítja, hogy a csomag a javítás után byte-azonos;
- a másolat és a manifest a jelentés mellé kerül (a csomagon kívül), nem íródik felül és nem törlődik automatikusan;
- **javítási napló** (`cfa4-dcp-repair-log/1`): mikor, melyik szabály, melyik javaslat, mit változtatott, a másolat azonosítója,
  a javítás előtti és utáni validációs jelentés azonosítója; a napló a jelentésből visszakereshető;
- visszaállítás: a pontos másolatból a javítás előtti állapot visszaállítható (projekt: undo + a mentett példány).

Ez a DCP-24 átvételi feltétele: a tesztek bizonyítják, hogy a másolat azonos az eredetivel, a napló teljes, és a
csomag manifestje javítás előtt és után egyezik.

## 2. Mit lehet ténylegesen javítani és hol

A DCP-14 öt osztálya közül csak kettőnél van értelme automatikus lépésnek:

| Osztály | Alkalmazható? | Hogyan |
|---|---|---|
| `projectMetadata` (ISDCF név, markerek) | **Igen, a CFA4 projektjén** | A javítás a *projektet* módosítja (cím, nyelv, konténer, szekvencia-marker), a DCP-t nem. Utána újraexport és validáció. |
| `reexport` (hibás tartalom) | Nem módosítás, hanem **újraexport-javaslat** | Gomb: újrasorba állít egy exportot (`export.queue.retry`) új csomagnévvel, a régi csomag és jelentése megmarad. |
| `userDecision` | Nem | Marad javaslat, a döntés az emberé. |
| `externalTool` | Nem | Marad javaslat. |
| `unsupported` | Nem | Nincs mit javítani. |

Munkapéldányos javítás (a tervben "jóváhagyott munkapéldány") **nem része** ennek a tervnek: ahhoz külön döntés kell,
hogy melyik szabály javítható egy másolaton (pl. XML-metaadat), és hogy az eredmény mennyire "DCP-t módosító".
Javaslat: csak akkor, ha István külön kéri.

## 3. Csomagok

**DCP-24, motor: `dcp.repair.apply`** (egy PR)
- Paraméter: `root`, `proposal` (index vagy szabályazonosító), `confirm: true` kötelező (nélküle csak szimuláció, `dryRun`).
- Csak `projectMetadata` javaslatra: kiszámolja a projektváltozást, `dryRun`-ban megmutatja, megerősítéssel a szokásos
  parancsokon át alkalmazza (undo-zható, "everything is a command"), semmit nem ír a csomagba.
- Nem támogatott osztályra érthető hibát ad, nem csendben nem csinál semmit.
- Tesztek: dry run nem változtat; megerősített javítás után a projekt változott és a csomag byte-azonos;
  nem támogatott osztály elutasítva; undo visszaállít.

**DCP-25, újraexport-javaslat** (egy PR)
- `dcp.repair.reexport {root}`: új csomagnévvel sorba állít egy exportot a *jelenlegi* projektből, `dcpValidate`-tel.
  A régi csomag és jelentése érintetlen. Teszt: a régi csomag byte-azonos, az új validált.

**DCP-26, Qt** (egy PR, a DCP-23 után)
- A Findings sor mellett "Repair…" párbeszéd: mit változtatna (dry run), megerősítés, eredmény (új validáció).
- Új feliratok a katalógusban, csak saját sorok.

## 4. Nem tartalmaz

Az eredeti DCP bármilyen módosítását, titkosított/aláírt csomag javítását (az aláírás érvénytelenedne),
tanúsítvány-/KDM-műveleteket, munkapéldányos XML-javítást.

## 5. Kockázatok

| Kockázat | Kezelés |
|---|---|
| Hibás javítás elrontja a projektet | `dryRun` alapértelmezett, megerősítés kötelező, undo |
| A javítás "elfedi" a hibát | minden javítás után új validáció, a jelentés rögzíti a javítást |
| Összeütközés az export projekttel | csak a meglévő parancsokat hívja, `crates/export`-hoz nem nyúl |

## 6. Döntések (István)

1. Jóváhagyod a DCP-24 → 25 → 26 sorrendet, **az eredeti DCP érintése nélkül**? (ajánlott: igen)
2. Kell-e egyáltalán munkapéldányos javítás? (ajánlott: most nem)


---

# MÓDOSÍTÁS (2026-11-27): a terv §2–3 helyett, István döntése szerint ("másolat + napló + újraexport")

Ok: a CFA4 exportja az FFOC/LFOC markereket és az ISDCF csomagnevet maga írja (`crates/export/src/dcp_out.rs`,
`dcp_isdcf_name`), a projektben nincs szerkeszthető érték, amelyet a DCP.MARK.001 vagy DCP.NAME.001 figyelmeztetés miatt
át lehetne írni. Ezért **nincs** `dcp.repair.apply` projektszerkesztéssel. Az eredeti DCP-hez továbbra sem nyúlunk.

## DCP-24: pontos másolat, manifest, javítási napló (motor, egy PR)

- `dcp.snapshot {root, dest}`: a csomag **byte-azonos másolata** a csomagon kívüli `dest` mappába (soha nem a csomagba),
  mellé `manifest.json` (`cfa4-dcp-manifest/1`): minden fájl relatív útja, mérete, SHA-256 és SHA-1 értéke, mtime-ja,
  a másolat időpontja, a CFA4 verziója. Meglévő `dest` nem íródik felül (hiba, nem csendes felülírás).
- `dcp.manifest.verify {root, manifest}`: a csomag egyezik-e a manifesttel (fájlonként `same` / `changed` / `missing` / `extra`),
  így bizonyítható, hogy a csomag javítás előtt és után byte-azonos.
- Javítási napló `cfa4-dcp-repair-log/1` (csak hozzáfűzős JSON-sorok, a csomagon kívül, a jelentés mellett): időpont, szabály,
  javaslat osztálya, művelet (`snapshot`, `reexport`), a másolat azonosítója (manifest SHA-256), a javítás előtti és utáni
  jelentés azonosítója (jelentés SHA-256), eredmény.
- Tesztek: a másolat a manifest szerint azonos; módosított/hiányzó/extra fájl felismerve; `dest` a csomagon belül elutasítva;
  meglévő `dest` elutasítva; a napló hozzáfűzős és teljes; a csomag a művelet után byte-azonos.

## DCP-25: újraexport új csomagnévvel (motor, egy PR, a DCP-24 után)

- `dcp.repair.reexport {root, path?}`: **előbb snapshot** (DCP-24), aztán a jelenlegi projektből új export a sorba, új csomagnévvel
  (`<név>_r2`, `_r3`, … a meglévők mellé, soha nem ugyanoda), `dcpValidate`-tel; a régi csomag és jelentése érintetlen.
  A napló rögzíti a régi és az új csomagot és jelentést. Ha nincs megnyitott projekt, érthető hibát ad.
- Tesztek: a régi csomag byte-azonos (manifest), az új validált és új nevű, a napló két bejegyzése.

## DCP-26 (Qt) 
"Repair…" párbeszéd a Findings fülön: snapshot + újraexport gomb a mentés helyének és az új névnek a megmutatásával,
megerősítéssel. Csak a DCP-24/25 és a DCP-23 beolvadása után.

## Döntés (István)
Jóváhagyod a fenti pontos tartalmat (DCP-24: snapshot/manifest/napló, DCP-25: újraexport), mielőtt elkezdem a DCP-24-et?


# Változásnapló

| Dátum | Változás | Jóváhagyás |
|---|---|---|
| 2026-12-12 | A 17. (DCP-22/23) és 18. (DCP-F21) fejezet felvéve a tervfájlba (a korábbi tárolóból hiányzott); tartalmuk változatlan. A 8–9. állapotjelentés-pont (DCP-22 tanúsítványlánc-nézet, DCP-23 Details fül és Findings-sorról fára ugrás) fejlesztése jóváhagyva. | István, 2026-12-12: „jóváhagyom véglegesítsd és mehet a fejlesztésük” |
