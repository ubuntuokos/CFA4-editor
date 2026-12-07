# BacklotHub – Nem funkcionális követelmények, Review CPU-only ellenőrzés, Workflow Engine helye (javaslat)

**Dátum:** 2026-11-02 · **Kérte:** István · **Állapot:** javaslat közös kidolgozásra; implementáció és PR nincs

Ez a dokumentum a BacklotHub-terv (CFA4-BACKLOTHUB-001, 1.1) elemzésének 4., 5. és 7. pontjára felel:

- **4.** a hiányzó nem funkcionális követelmények (NFR) javaslata, döntendő pontokkal;
- **5.** a Review/annotáció CPU-only ellenőrzésének helye a lépcsősorrendben és a kapukban;
- **7.** a Workflow Engine helye a 26 lépcsős sorrendben.

Jelölések: **[JAVASLAT]** = indokolt kiinduló érték, átbeszélés után elfogadható;
**[DÖNTENDŐ]** = tulajdonosi döntés kell, mert célt vagy terjedelmet változtat.
A konkrét számok kiinduló javaslatok, a 7. pont szerinti döntések után véglegesítendők.

Vizsgált források (`ubuntuokos/CinemaFundArchitecture4`, `main`, 2026-11-02): `VISION.md`, `AGENTS.md`,
`docs/coordination.md`, `docs/adr/ADR-F8-QT6-RUST-ENGINE-2026-10-23.md`, `docs/performance.md`,
`docs/project-files.md`, `docs/localization-parity.md`, `docs/qt-gui.md`, `python/cfa4_qt/i18n.py`,
`docs/architecture.md`, `docs/plans/SUBTITLE-STUDIO-PLAN-001-FINAL-1.2.md`, valamint a korábbi
[SQL/offline elemzés](CFA4-BACKLOTHUB-SQL-OFFLINE-ELEMZES-2026-11-02.md).

---

## 1. Összefoglaló

1. A CFA4-ben **már vannak** olyan rögzített nem funkcionális szabályok, amelyeket a BacklotHubnak át kell
   vennie, nem újra kitalálni: Ubuntu 26.04 LTS AMD64, minden grafikus változat Waylanden és X11-en,
   négy csomagformátum, GPL-3.0-or-later, „never crash”, atomikus mentés, helyreállítási napló,
   gyártófüggetlen gyorsítás CPU-s tartalékkal, „bizonyíték, nem állítás”, és **a Qt-felületben már
   van magyar nyelvi katalógus**. Ezekre a javaslat hivatkozik (2. fejezet).
2. Ami **hiányzik és a BacklotHubra jellemző**: célskála (adatméret, felhasználószám), teljesítménycélok,
   szerveres mentés és visszaállítás (RPO/RTO), Review-lejátszási célok CPU-n, hálózati biztonság,
   hosszú távú adatkivitel. Ezekre 14 csoportban, azonosítóval adok javaslatot (3. fejezet).
3. **Review CPU-only ellenőrzés:** a CFA4-ben **nincs „Media Services” terv**; a médiaképességek a
   Rust-motorban vannak, és az ADR F8 5. lépése (előnézet, hang, CPU-s tartalék) még **folyamatban**
   van, az A/V-szinkron nincs mérve. Javaslat: az ellenőrzés **három részre** bontva kerüljön a
   sorba, és a megvalósíthatósági mérés (V1) **már az Asset Management lépcső G1/G2 kapujánál**
   legyen kötelező, nem csak a Review előtt, mert a verzió- és proxymodell ettől függ (4. fejezet).
4. **Workflow Engine:** a Task Management elé, a Production Structure után (javasolt 4. lépcső),
   eseményfüggetlen állapotgép-magként; az eseményvezérelt részei akkor kapcsolhatók be, amikor a
   CFA4 Event Fabric elkészült. Az Event Fabricnak ma terve sincs a CFA4-ben (5. fejezet).
5. A munka közben **két ellentmondás** került elő a CFA4 rögzített irányával (6. fejezet): a Python
   üzleti logika és a „Rust a projekt- és médiaadat gazdája” elv, valamint a felhasználónak szóló
   hibaüzenetek nyelve.

---

## 2. A CFA4-ben már rögzített, átveendő nem funkcionális szabályok

| # | Szabály | Forrás | BacklotHub-következmény |
|---|---|---|---|
| C1 | Ubuntu 26.04 LTS, **csak AMD64**; minden grafikus változat, Wayland **és** X11 | `VISION.md` 2.2, 3.; `AGENTS.md` fejléc | Nincs Windows/macOS/ARM kliens és szerver sem |
| C2 | Csomagok: `.deb`, AppImage, Flatpak, `tar.gz`; telepítés/eltávolítás minden változaton ellenőrizve | `VISION.md` 3. | A G6 kiadási kapu tartalma |
| C3 | Külön indítható rész, egy CFA4: saját menübejegyzés, ikon, ablak, közös motor és beállítás | `VISION.md` 2.7 | A BacklotHub önálló alkalmazás **és** CFA4-munkaterület |
| C4 | **GPL-3.0-or-later**; AGPL, GPL-2.0-only kód és függőség tilos (`cargo deny`) | `VISION.md` 1.; `AGENTS.md` | A Kitsu/ReView/Ramses csak irányelv (megfelel a 3. pontbeli döntésnek) |
| C5 | **Never crash:** hibás bemenet, teli lemez, sérült fájl → kezelhető hiba, nincs adatvesztés; fuzz-tesztek | `AGENTS.md` §0 | Importereknél, szinkronnál, migrációnál kötelező |
| C6 | **Atomikus mentés** (temp → fsync → rename), helyreállítási napló 5 s-onként, autosave 5 percenként, max. 20 verzió | `docs/project-files.md` | Az egygépes RPO kiindulópontja (3.6) |
| C7 | **Gyártófüggetlen gyorsítás, mindig CPU-s tartalék** | `VISION.md` 2.4 | A CPU-only nem „csökkentett mód”, hanem kötelező, tesztelt út |
| C8 | **Bizonyíték, nem állítás:** kész az, amit teszt vagy gépes mérés igazol; a terhelést a mérés mellé kell írni | `VISION.md` 2.5; `docs/performance.md` | Minden NFR-célhoz mérési módszer tartozik |
| C9 | Minden művelet **parancs**, CLI-ről, vezérlőcsatornáról és MCP-ről is elérhető | `docs/architecture.md` 1–2.; Subtitle Studio AC-25 | A BacklotHub-műveletek is parancsok; ez adja a tesztelhetőséget |
| C10 | Időalap: `Tick` (254 016 000 000/s), `FrameRate::frame_at/tick_of`, NDF/DF timecode | `docs/architecture.md` | A képkockapontos megjegyzés alapja (3.5) |
| C11 | Qt-felület i18n: TSV-katalógusok, **magyar katalógus már van** (`python/cfa4_qt/i18n/`), hiányzó fordításnál angol szöveg, sosem hiba | `python/cfa4_qt/i18n.py`; `docs/qt-gui.md` | A magyar/angol követelmény a meglévő rendszerre épül |
| C12 | MI és adat alapvetően helyi, a felhasználó adatai nem hagyják el a gépet | `VISION.md` 2.3 | Hálózati módban: csak a helyi hálózat, felhő nincs (3.9) |
| C13 | Hálózat nélkül minden más működik; gépek közti kapcsolat mintája: párosítás, titkosított kapcsolat, ujjlenyomat | `docs/kdenlive-parity.md` K14, K18 | Szerver–kliens biztonság mintája (3.9) |

---

## 3. Javasolt nem funkcionális követelmények

### 3.1. Működési módok (minden további követelmény ezekre vonatkozik)

> **Döntés (István, 2026-11-02):** indulás csak egygépes módban (M1). Az M2 és az M3 igény szerint, később kerül bevezetésre; az M2/M3-ra vonatkozó követelmények (PLT-02, PLT-05, HW-04, PERF-06/07, BCK-03/04, SEC-01, AVAIL-02) addig tájékoztató jellegűek, de az M1 adatmodellje és műveletnaplója ne zárja ki őket.

| Mód | Leírás | Megjegyzés |
|---|---|---|
| **M1 – Egygépes** | Egy felhasználó, egy gép, **helyi PostgreSQL-példány** + műveletnapló (István, 2026-11-02: PostgreSQL egygépes módban is, hogy a többgépes bevezetés ne igényeljen újratervezést) | Az első lépcsők célmódja |
| **M2 – Kis csapat, helyi hálózat** | Egy BacklotHub-szerver (PostgreSQL) a LAN-on, kliensek helyi replikával | Az SQL/offline elemzés B iránya |
| **M3 – Nagyobb stúdió** | Több telephely vagy 50 felett egyidejű felhasználó | **[DÖNTENDŐ]** kell-e egyáltalán; javaslat: most nem cél, csak ne zárjuk ki |

### 3.2. Platform és telepítés (NFR-PLT)

> **M1-ben érvényes:** PLT-01, PLT-03, PLT-04 (a kliensplatformot a `VISION.md` rögzíti, működési módtól független). **Az M2 bevezetésekor dől el:** PLT-02 (szerverplatform), PLT-05 (kliens–szerver verziókezelés).

| ID | Követelmény | Státusz |
|---|---|---|
| PLT-01 | Kliens: C1–C3 szerint (Ubuntu 26.04 LTS AMD64, minden grafikus változat, Wayland+X11, négy csomagformátum) | átvett |
| PLT-02 | Szerver (M2): Ubuntu Server 26.04 LTS AMD64, `.deb` + systemd szolgáltatás; Flatpak/AppImage szerverre nem kell | [JAVASLAT] |
| PLT-03 | Minden modul (lépcső) **önállóan** telepíthető, frissíthető, visszaállítható az előző változatra és eltávolítható, adatvesztés nélkül (G6) | [JAVASLAT] |
| PLT-04 | Frissítés előtt automatikus adatbázismentés; a sémamigráció sikertelensége esetén automatikus visszaállás (a `.fcproj` „schema v1 backup” mintájára) | [JAVASLAT] |
| PLT-05 | Kliens és szerver eltérő verziója: a szerver legalább egy előző kliensverziót kiszolgál; inkompatibilitásnál a kliens csak olvasásra vált és ezt jelzi | [JAVASLAT] |

### 3.3. Hardver és CPU-only (NFR-HW)

> **M1-ben érvényes:** HW-01 (CPU-only), HW-02 (minimális kliens), HW-03 (CPU-only referenciagép), HW-05 (memória). **Az M2 bevezetésekor dől el:** HW-04 (szerver). A HW-02 és HW-03 M1-ben is döntendő (nyitott kérdések #7, #8).

| ID | Követelmény | Státusz |
|---|---|---|
| HW-01 | **Minden funkció működik dedikált GPU nélkül** (`--hw off` mellett is); a GPU/NPU csak gyorsít (C7) | átvett |
| HW-02 | **Minimális kliens:** 4 mag / 8 szál vagy 8 mag (legalább 8 hardverszál) AMD64, **16 GB RAM**, SSD, integrált grafika; ezen minden nem-Review modul teljesíti a 3.4 céljait | **Eldöntve** (István, 2026-11-02) |
| HW-03 | **CPU-only tesztgép = a minimális kliens (HW-02) mása** István gépén (Dell Precision Tower 7910, 2 × Intel Xeon E5-2696 v4 @ 2,20 GHz, 88 szál, 2 NUMA-csomópont, 512 GiB RAM, RTX A1000 kijelzőre + RTX A4000 számításra, Ubuntu Studio 26.04, Wayland; CPU-only méréskor mindkét GPU elrejtve). A Broadwell-magok egyenként gyengébbek egy mai kliens magjainál, így a szimuláció a biztonságos irányba téved. **Meglévő CFA4-megoldásra épül:** a `CFA4-AI_modules` `scripts/dev/run-minspec.sh` burkolója (ADR-0006: „a fejlesztőgép 512 GB-os RAM-ja elfedné a memórianyomásból eredő hibákat”; `systemd-run` MemoryMax + MemorySwapMax=0 + `taskset`). Szükséges bővítése (külön PR abban a repóban): (1) `CFA4_REF_VENDOR=none` CPU-only mód GPU nélkül (GPU-k elrejtése, `--hw off`, szoftveres Vulkan/Qt-megjelenítés); (2) magválasztás HT-párokkal (`CFA4_MIN_CPULIST`), mert a mai `taskset -c 0-7` 88 szálas gépen 8 külön fizikai magot ad, nem 4 magot / 8 szálat. Paraméterek: `CFA4_MIN_RAM=16G`, 4 mag + HT-pár egy NUMA-csomóponton. A G6 telepítési/eltávolítási próbához emellett „CFA4-MIN” KVM-VM (8 vCPU rögzítve, 16 GB, GPU-átadás nélkül, Kubuntu 26.04). Minden mérési jegyzőkönyv rögzíti a gazdagép CPU-típusát (`lscpu`), a rögzített magokat és a terhelést (C8) | **Eldöntve** (István Claude-ra bízta, 2026-11-02) |
| HW-04 | **Szerver (M2):** 4 mag, 16 GB RAM, SSD, 25 egyidejű felhasználóig; a médiatár nem a szerver lemeze (File Services) | [JAVASLAT] |
| HW-05 | A BacklotHub kliens memóriája média nélkül **≤ 1 GB RSS** a 3.4 célskálán; Review közben a motor saját `FRAME_BUDGET` (1 GiB) kerete érvényes | [JAVASLAT] |

Indoklás a HW-02/03-hoz: a `docs/performance.md` mérései szerint 8 mag / 16 szálas CPU-n a saját
dekóderek 1080p AV1-et 37–98 fps-sel, 1080p VP9-et valós időben felül dekódolnak, a 2160p viszont
határeset (AV1 2160p ~25 fps). Ez alapozza meg, hogy a CPU-only Review célja **1080p proxy**, nem 4K eredeti (3.5).

### 3.4. Célskála: adatméret és felhasználószám (NFR-SCALE)

| ID | Követelmény (egy produkcióra, ha nincs más jelölve) | Státusz |
|---|---|---|
| SC-01 | M1 (egygépes): **évi 52 produkció**; az archívum méretét a felhasználó megőrzési döntése adja, egyszerre legfeljebb 52 aktív. M2/M3: bevezetéskor dől el | **Eldöntve** az évi 52 (István, 2026-11-02); az archív/aktív szám javaslat |
| SC-02 | Nincs rögzített produkciós méret és nincs beépített korlát (csak a lemez). Helyette két mérési profil: **S** (500 snitt, 5 000 feladat, 20 000 verzió) és **L** (5 000 snitt, 100 000 feladat, 500 000 verzió). A CFA4-MIN gépen S-en minden 3.5-ös cél teljesül, L-en a gép használható marad (célok legfeljebb 2×), összeomlás és adatvesztés nélkül | **Eldöntve** (István, 2026-11-02) |
| SC-03 | Auditesemények: **≥ 50 millió** szerverenként, törlés nélkül (4.25: nem törölhető), lekérdezhetően | [JAVASLAT] |
| SC-04 | Felhasználók: M1 = 1; M2 = **≤ 100 nevesített, ≤ 25 egyidejű**; M3 = később | [DÖNTENDŐ] |
| SC-05 | Az adatbázis **nem tárol médiát** (csak hivatkozást és ujjlenyomatot); szerveroldali adatbázisméret-keret ≤ 50 GB a fenti skálán | [JAVASLAT] |
| SC-06 | A teljesítménycélokat (3.5) a **2× célskálán** is mérni kell, hogy legyen tartalék | [JAVASLAT] |

Indoklás: a SC-02 egy közepes nemzetközi VFX-filmhez és egy 8–10 részes sorozatévadhoz méretezett;
a magyar piacon a legtöbb produkció ennek töredéke, így ez biztonságos felső cél. Ha István kisebb
célt ad (pl. reklám- és rövidfilm-fókusz), a 3.5 céljai olcsóbban teljesíthetők.

### 3.5. Teljesítmény (NFR-PERF) és Review-lejátszás (NFR-REV)

Minden érték a **CPU-only referenciagépen** (HW-03), a SC-02 célskálán, p95-ben mérve, a mérés
alatti terheléssel együtt rögzítve (C8).

| ID | Követelmény | Cél | Státusz |
|---|---|---|---|
| PERF-01 | Alkalmazásindítás hidegen, a legutóbbi produkcióval | ≤ 3 s | [JAVASLAT] |
| PERF-02 | Helyi interakció (kijelölés, szerkesztés mentése, nézetváltás) | ≤ 100 ms | [JAVASLAT] |
| PERF-03 | 10 000 soros lista vagy fa megnyitása, görgetése (virtualizált nézet) | ≤ 1 s nyitás, 60 Hz görgetés | [JAVASLAT] |
| PERF-04 | Keresés és összetett szűrés egy produkción belül | ≤ 500 ms | [JAVASLAT] |
| PERF-05 | Alap Dashboard frissítése | ≤ 2 s | [JAVASLAT] |
| PERF-06 | Változás megjelenése a többi kliensen LAN-on (M2) | ≤ 2 s | [JAVASLAT] |
| PERF-07 | Visszakapcsolás utáni szinkron 1 000 offline művelettel | ≤ 30 s, ütközések listázva | [JAVASLAT] |
| PERF-08 | Publikálási tranzakció metaadat-része (fájlmásolás nélkül) | ≤ 2 s | [JAVASLAT] |
| REV-01 | **1080p proxy** lejátszása 23,976/24/25/29,97/30 fps-sel, valós időben, **eldobott képkocka nélkül** | 0 eldobott kocka 10 perc alatt | [JAVASLAT] |
| REV-02 | 2160p eredeti: képkockánkénti léptetés és állókép-annotáció; valós idejű lejátszás CPU-n **nem** követelmény (proxy kell) | léptetés ≤ 250 ms | **Eldöntve** (István, 2026-11-06) |
| REV-03 | **Képkockapontosság:** a megjegyzés a verzió azonosítójához, a képkocka sorszámához és a `Tick` időhöz kötött; oda-vissza konverzió minden támogatott fps-en (DF is) eltérés nélkül | 0 kocka eltérés, property-teszt | [JAVASLAT] |
| REV-04 | Ugrás tetszőleges képkockára (1080p proxy) | ≤ 250 ms | [JAVASLAT] |
| REV-05 | A/V-szinkron lejátszás közben | ≤ ±1 képkocka | [JAVASLAT] |
| REV-06 | Annotáció (rajz, jelölés) mentése és megjelenése más kliensen | ≤ 100 ms helyben, ≤ 2 s LAN | [JAVASLAT] |
| REV-07 | Két verzió egymás melletti / váltott összehasonlítása 1080p proxyval | valós időben, szinkron léptetés | **Eldöntve** (István, 2026-11-06) |
| REV-08 | Hiányzó vagy hibás proxy: kezelhető hiba és felajánlott proxykészítés, nem összeomlás (C5) | – | átvett |

### 3.6. Mentés és visszaállítás (NFR-BCK)

| ID | Követelmény | Cél | Státusz |
|---|---|---|---|
| BCK-01 | **M1 összeomlás után:** a PostgreSQL WAL-ja és a műveletnapló alapján az utolsó véglegesített műveletek visszaállnak | **RPO ≤ 5 s**, RTO ≤ 1 perc (újraindítás) | [JAVASLAT] |
| BCK-02 | **M1 lemezhiba:** napi automatikus mentés külön kötetre/eszközre, 14 napi + 8 heti megőrzés | RPO ≤ 24 h, RTO ≤ 30 perc | **Eldöntve** (István, 2026-11-06) |
| BCK-03 | **M2 szerver:** folyamatos WAL-archiválás + napi teljes mentés; időpontra visszaállítás (PITR) | **RPO ≤ 15 perc**, **RTO ≤ 2 óra** | [DÖNTENDŐ] |
| BCK-04 | M2-ben a kliensek helyi műveletnaplója másodlagos védelem: szerver-visszaállítás után a még fel nem töltött műveletek idempotensen újrajátszhatók | – | [JAVASLAT] |
| BCK-05 | Minden mentés ellenőrzőösszeggel; a visszaállítás egy produkcióra is működik (nem csak teljes szerverre) | – | [JAVASLAT] |
| BCK-06 | **Visszaállítási próba** a G6 kapu része: üres gépre visszaállítás, majd adategyezés-ellenőrzés | lépcsőnként egyszer | [JAVASLAT] |
| BCK-07 | Az auditnapló és a jóváhagyások a mentés részei, visszaállítás után is láncban ellenőrizhetők (SEC-04) | – | [JAVASLAT] |

Megjegyzés: a mentés **csak metaadat**. A médiafájlok mentése a File Services (és a stúdió
tárolója) feladata; a BacklotHub csak azt ellenőrzi, hogy a hivatkozott fájl ujjlenyomata egyezik-e.
**Döntés (István, 2026-11-06, #14):** a médiatár RPO/RTO-ja a File Services tervébe kerül.

### 3.7. Adatintegritás és offline működés (NFR-DATA, NFR-AVAIL)

| ID | Követelmény | Státusz |
|---|---|---|
| DATA-01 | Tranzakció közbeni összeomlás, teli lemez, áramszünet: nincs részleges írás, nincs elveszett jóváhagyott művelet (C5, C6) | átvett |
| DATA-02 | Stabil azonosítók kliensoldalon generálva (UUIDv7), offline is ütközésmentesen | [JAVASLAT] |
| DATA-03 | Csendes felülírás nincs: konfliktus esetén a rekordtípus szabálya dönt (SQL/offline elemzés 5.B) | [JAVASLAT] |
| DATA-04 | Sémamigráció előre és (egy verzióval) visszafelé; minden migráció tesztje valós méretű adaton (SC-02) | [JAVASLAT] |
| AVAIL-01 | Internet nélkül minden alapfunkció működik (2.14, K18) | átvett |
| AVAIL-02 | Szerver kiesésekor (M2) a kliensek helyben dolgoznak tovább; az online-only műveletek (jóváhagyás, publikálás, átadás) „függő kérelem”-ként rögzíthetők | [DÖNTENDŐ] (SQL/offline elemzés 6.3) |
| AVAIL-03 | Egy közös CFA4-szolgáltatás kiesése csak az attól függő funkciót tiltja le, látható jelzéssel; a többi működik | [JAVASLAT] |

### 3.8. Nyelv és területi beállítások (NFR-I18N)

| ID | Követelmény | Státusz |
|---|---|---|
| I18N-01 | A teljes felület **magyarul és angolul**, az első lépcsőtől; a meglévő Qt-katalógusrendszerre épül (C11) | [JAVASLAT] |
| I18N-02 | Teszt bukik, ha egy BacklotHub-felületi szövegnek nincs magyar vagy angol bejegyzése (a mai spanyol/kínai lefedettségi tesztek mintájára) | [JAVASLAT] |
| I18N-03 | Alapnyelv: a rendszer nyelve; magyar rendszeren magyar, egyébként angol. Felhasználónként átállítható | [JAVASLAT] |
| I18N-04 | Dátum, idő, szám, pénznem a felhasználó területi beállítása szerint (`hu_HU`: 2026. 11. 02., szóköz ezreselválasztó, tizedesvessző); időzónák helyesen kezelve (UTC-ben tárolva) | [JAVASLAT] |
| I18N-05 | **Magyar ábécérend** (cs, dz, dzs, gy, ly, ny, sz, ty, zs, ékezetek) rendezésnél és keresésnél; ékezet-független keresés kapcsolható | [JAVASLAT] |
| I18N-06 | **Pénznemek:** a felhasználó regisztrációs országának pénzneme az alapértelmezett (ISO 4217, minden pénznem támogatott); referenciapénznem Európában EUR, máshol szükség szerint USD; minden összeg pénznemmel és árfolyam-dátummal tárolva. Árfolyamok: automatikus napi letöltés nyilvános forrásból (EKB referenciaárfolyamok, EUR-alapú; USD-keresztárfolyam ugyanebből), felhasználói adat nem megy ki; internet nélkül a legutóbb letöltött árfolyam érvényes, dátummal jelölve; kézi felülírás lehetséges. Az első indításkor a beállítás látható, kikapcsolható (#29) | **Eldöntve** (István, 2026-11-02) |
| I18N-07 | A produkciós tartalom (nevek, leírások) bármely nyelvű UTF-8 szöveg; a felület nyelvétől független | [JAVASLAT] |
| I18N-08 | Napló, protokoll, CLI/MCP angol marad (CFA4-szabály), **a felhasználónak szóló hibaüzenet viszont fordított** – lásd 6.2 | **Eldöntve** (István, 2026-11-02): fordított felületi hibaüzenet hibakód alapján, angol napló |
| I18N-09 | További nyelvek (pl. német) ugyanazzal a katalógussal, kiadási feltétel nélkül | [JAVASLAT] |

### 3.9. Biztonság és adatvédelem (NFR-SEC)

| ID | Követelmény | Státusz |
|---|---|---|
| SEC-01 | Kliens–szerver forgalom csak titkosítva (TLS 1.3), párosítással és ujjlenyomat-ellenőrzéssel (K14 mintája) | [JAVASLAT] |
| SEC-02 | Adat nem hagyja el a gépet/helyi hálózatot a felhasználó kifejezett engedélye nélkül (C12); nincs telemetria | átvett |
| SEC-03 | Hitelesítési titkok az operációs rendszer kulcstárában (Secret Service/KWallet), nem fájlban | [JAVASLAT] |
| SEC-04 | Auditnapló csak hozzáfűzhető, **hash-lánccal** védett, így a manipuláció kimutatható | [JAVASLAT] |
| SEC-05 | Nyugalmi titkosítás: **kapcsolható** | **Eldöntve** (István, 2026-11-02) |
| SEC-06 | GDPR: Cast/Crew személyes adatainál adatkör-minimalizálás, hozzáférési jog szerinti elrejtés, kérésre törlés/anonimizálás úgy, hogy az audit lánc ép marad | [JAVASLAT] |
| SEC-07 | Minden kritikus művelet szerveroldali jogosultság-ellenőrzése, közvetlen API-hívásra is (12.5) | átvett a tervből |

### 3.10. Akadálymentesség és felület (NFR-UX)

| ID | Követelmény | Státusz |
|---|---|---|
| UX-01 | Teljes billentyűzetes kezelhetőség; minden művelet parancs, gyorsbillentyűvel (C9) | [JAVASLAT] |
| UX-02 | Sötét, világos, nagy kontrasztú téma (5.1); kontraszt legalább WCAG 2.1 AA | [JAVASLAT] |
| UX-03 | Képernyőolvasó: Qt Accessibility (AT-SPI) nevek és szerepek a vezérlőkön | [JAVASLAT] |
| UX-04 | 125–200%-os méretezés, 1366×768-tól 4K-ig használható elrendezés | [JAVASLAT] |

### 3.11. Karbantarthatóság, tesztelhetőség, üzemeltetés (NFR-OPS)

| ID | Követelmény | Státusz |
|---|---|---|
| OPS-01 | „Never crash” szabályok (C5) a BacklotHub Rust- és Python-kódjára is; importerekre fuzz-teszt | átvett |
| OPS-02 | Minden BacklotHub-művelet parancs: CLI, vezérlőcsatorna, MCP; a Qt-vezérlőkön automatizálási azonosító | átvett (C9) |
| OPS-03 | Teljesítménymérés gépi úton (`cargo xtask bench`-mintára), eredmény a repóban; a 3.5 célok regressziója kiadási akadály | [JAVASLAT] |
| OPS-04 | Diagnosztikai csomag egy kattintással (napló, verziók, beállítások, személyes adat nélkül) | [JAVASLAT] |
| OPS-05 | Naplórotáció, korlátos lemezhasználat; teli lemeznél kezelhető hiba | [JAVASLAT] |

### 3.12. Hosszú távú adatmegőrzés és hordozhatóság (NFR-PORT)

| ID | Követelmény | Státusz |
|---|---|---|
| PORT-01 | Teljes produkció kivitele nyílt, dokumentált formátumba (JSON + séma, CSV táblák), visszaolvasható | [JAVASLAT] |
| PORT-02 | Archívum: a megőrzési időt és módot a felhasználó dönti el (beállítható, automatikus törlés csak a felhasználó kifejezett jóváhagyásával); amíg megvan, az archívum megnyitható és visszaállítható marad; a sémaverzió és a migráció biztosítja, hogy régi archívum új verzióval is megnyíljon | **Eldöntve** (István, 2026-11-02) |
| PORT-03 | Szerkesztési adatok (vágási lista) cseréje OTIO-n keresztül, a meglévő CFA4 OTIO-terv szerint | [JAVASLAT] |

### 3.13. Licenc és függőség (NFR-LIC)

| ID | Követelmény | Státusz |
|---|---|---|
| LIC-01 | Minden függőség GPL-3.0-kompatibilis, `cargo deny` és Python-oldali licencellenőrzés a CI-ban | átvett (C4) |
| LIC-02 | PostgreSQL (PostgreSQL License) és a Python-meghajtó licence ellenőrizve, a reused-code regiszterben rögzítve | [JAVASLAT] |

---

## 4. Review CPU-only ellenőrzés helye (5. pont)

### 4.1. Tények

- A BacklotHub-terv a Review lejátszását és a médiafeldolgozást a **„CFA4 Media Services”**-re bízza (4.8, 11.).
  **Ilyen nevű szolgáltatásnak a CFA4-ben nincs terve** (keresés: `media services`, `event fabric` – nincs találat).
- A tényleges képesség a **Rust-motorban** van: saját dekóderek, automatikus útválasztó (ADR 0004/0005),
  `Tick`-pontos időalap, proxyk, képkockaszerver, CPU-s tartalék.
- Az ADR F8 **5. lépése** (előnézet, hang, GPU, CPU-s tartalék a Qt-felületen) **IN PROGRESS**:
  „A/V sync and hardware not yet measured”. A Qt-előnézetre tehát ma nem lehet Review-t építeni.
- A tegnapi döntés szerint nem létező szolgáltatásra nem épülhet modul; ha van terve, előbb azt kell
  megvalósítani. A Media Services esetében **terv sincs**, tehát előbb meg kell tervezni.

### 4.2. Miért nem elég a Review lépcső előtt ellenőrizni

A Review-ra a lejátszhatóság csak a felszínen tartozik. Valójában az **Asset Management** lépcsőben
dől el a verziómodell: mire hivatkozik egy Version (eredeti, review-proxy, képsorozat), milyen
proxyformátum és felbontás a szabvány, és ezt a **Publisher** profiljai állítják elő. Ha a CPU-only
mérés csak a Review előtt derül ki rossznak (pl. a választott proxykodek CPU-n nem játszható valós
időben), akkor már kész lépcsők adatmodelljét és publikálási profilját kell visszamenőleg módosítani.

### 4.3. Javasolt elhelyezés: három ellenőrzés

| # | Ellenőrzés | Hová kerül | Belépési feltétel | Kimenet |
|---|---|---|---|---|
| **V0** | **Media Services meghatározása** (eldöntve, #22: a Rust-motor felületeinek kiajánlása; ADR 0007, CFA4 PR #514; fázisok MS-0…MS-4): ADR arról, hogy a „CFA4 Media Services” a Rust-motor médiafelületeinek szolgáltatásként való kiajánlása (dekódolás, proxykészítés, képkockaszerver, időalap), vagy külön szolgáltatás. Ez CFA4-közös döntés, nem BacklotHub-döntés | Az **Asset Management** lépcső **G2** kapuja előtt kötelező | – | Elfogadott ADR, a szolgáltatás terve |
| **V1** | **CPU-only megvalósíthatósági mérés** a meglévő motorral, a CPU-only referenciagépen (HW-03): REV-01, REV-03, REV-04, REV-05 mérése 1080p proxy-jelöltekkel (`cargo xtask bench --hw off` mintára); a proxyformátum kiválasztása | Az **Asset Management** lépcső **G1/G2** kapuja | Az ADR F8 5. lépése elfogadva (Qt-előnézet, CPU-s tartalék mérve) | Rögzített proxyszabvány a verziómodellhez; mérési jegyzőkönyv |
| **V2** | **Review elfogadási tesztje:** a teljes NFR-REV (REV-01…08) a BacklotHub Review felületén, CPU-only és GPU-s gépen is | A **Review és Approval** lépcső **G5** kapuja | A Media Services a V0 szerint **megvalósítva** (külön, a Review előtti előfeltétel) | G5 jegyzőkönyv |

Ha a V1 negatív (a CPU-only cél nem tartható), a választás István döntése: kisebb proxyfelbontás
(pl. 720p), vagy a REV-01 enyhítése, **mielőtt** az Asset és Publisher lépcső elindul. Ez olcsóbb,
mint a Review előtt észrevenni.

**Indoklás röviden:** a V1 azért nem a Review előtt van, mert a verzió- és proxymodell két lépcsővel
korábban rögzül; azért nem az elején (Foundation), mert az ADR F8 5. lépése nélkül a Qt-oldali mérés
nem lenne érvényes, és az első lépcsők (Production Management, Structure) médiát nem érintenek.

---

## 5. A Workflow Engine helye (7. pont)

### 5.1. Függőségek

- **Tőle függ:** Task Management (feladatstátuszok állapotgépe, függőségek), Review és Approval
  (jóváhagyási ágak, többkörös review), Publisher (státuszátmenetek), Delivery, TimeTracker-jóváhagyás.
- **Ő függ:** Production Structure (mire vonatkozik az állapotgép), Audit Trail (minden átmenet
  naplózott), Identity/Permissions (ki léptethet), és az eseményvezérelt részeinél az **Event Fabric**.
- Az **Event Fabricnak a CFA4-ben nincs terve.** A motorban csak folyamaton belüli események vannak
  (`ProjectChanged`, `Toast`…, `docs/architecture.md` 4.) és parancsok; alkalmazások közti eseménybusz nincs.

### 5.2. Javaslat

A Workflow Engine a **Production Structure után, a Task Management előtt** álljon (javasolt 4. lépcső),
két részre bontott képességgel, de egy modulként:

1. **Mag (a lépcső tartalma):** verziózott állapotgépek, feltételes átmenetek, jogosultsághoz kötött
   lépések, jóváhagyási ágak, határidőszabályok kiértékelése. Szinkron, determinisztikus, a
   parancsokból és a műveletnaplóból (SQL/offline elemzés, B irány) dolgozik, **nem igényel Event Fabricot**.
   Így nem épül nem létező szolgáltatásra.
2. **Eseményvezérelt bővítés** (automatikus feladatkiosztás eseményre, értesítések, más CFA4-alkalmazások
   eseményei): csak az **Event Fabric megvalósítása után** kapcsolható be, a Notification Center lépcsővel
   együtt. Ehhez az Event Fabricot előbb CFA4-közös szolgáltatásként meg kell tervezni és létre kell hozni.

**Döntés (István, 2026-11-02, #19): elfogadva.** Az eredeti kérdés: elfogadható-e, hogy a Workflow Engine egy lépcsőben a magot adja, és az eseményvezérelt
része később, az Event Fabric elkészülte után kerül be? Ha nem, akkor az Event Fabric tervezése és
megvalósítása a 4. lépcső előfeltétele lesz, ami a Task Managementet is kitolja.

### 5.3. Lépcsősor (elfogadva, István, 2026-11-02)

A 26 modul függőségi sorrendje, a közös szolgáltatások előfeltételként jelölve. A CPU-only
ellenőrzések (V0–V2) és a Workflow Engine helye ebben látszik.

| Lépcső | Modul | Előfeltétel (közös CFA4-szolgáltatás vagy korábbi lépcső) | Megjegyzés |
|---|---|---|---|
| 1 | Audit Trail | Logging/Audit (CFA4), műveletnapló | Minden későbbi változás ide fut (2.11) |
| 2 | Production Management | Identity/Permissions (CFA4) | |
| 3 | Production Structure | 2 | |
| **4** | **Workflow Engine (mag)** | 1, 3 | 5.2 szerint |
| 5 | Task Management | 4 | |
| 6 | Production Dashboard (alap) | 5 | |
| 7 | Search | Universal Search (CFA4), ha van terve | |
| 8 | Asset Management | File Services (CFA4); **V0 + V1 a G1/G2-n** | Itt rögzül a verzió- és proxymodell |
| 9 | Workfiles | 8 | |
| 10 | Publisher | 8, 9 | Review-proxy profil a V1 szerint |
| 11 | Loader | 10 | |
| 11a | DCC Integration Host (terv F5) | 11 | Külön lépcső, nem modul (#20, eldöntve) |
| 12 | Notification Center | **Event Fabric** (CFA4; terve: CFA4-EVENT-FABRIC-001 1.0, jóváhagyva 2026-11-02; legalább EF-R1 részkiadás, lásd K-25); a Workflow Engine eseményvezérelt része itt kapcsol be | |
| 13 | Review és Approval | **Media Services megvalósítva** (V0 alapján); 4, 10; **V2 a G5-ön** | |
| 14 | Document Management | File Services | |
| 15 | Resource Planning | 5 | |
| 16 | TimeTracker | 5, 4 | |
| 17 | Production Calendar | 5 | |
| 18 | Crew Management | 2 | |
| 19 | Cast Management | 3 | |
| 20 | Location Management | 3 | |
| 21 | Equipment Management | 15 | |
| 22 | Script Breakdown | 3, 19, 20 | |
| 23 | Shooting Schedule | 17–22 | |
| 24 | Budget Tracking | 15, 23 | |
| 25 | Delivery Management | 10, 13 | |
| 26 | Archive | File Services; minden adatmodell véglegesítve | |

Megjegyzés: a terv F5 „DCC Integration Host” fázisa nem szerepel a 26 modul között (4.1–4.26).
**Döntés (István, 2026-11-02, #20):** külön lépcső a Loader után (11a).

---

## 6. Ellentmondások a CFA4 rögzített irányával (VISION.md szerint jelzendő)

> **Döntés a 6.1-hez (István, 2026-11-02):** Python vagy Rust: komponensenként az a nyelv, amelyben a megbízható működés ésszerűbben garantálható; ha ez a Python, abban kell megírni. A nyelvválasztás indoklása a G2 kapu része. A Python-kódra is vonatkozik a never-crash elv (kezelt kivételek, nincs adatvesztés). A CFA4 `AGENTS.md` mai szövege (Python csak eszközökre és Qt-felületre) ezzel bővül; ennek átvezetése külön PR a `main`-be.

1. **Python üzleti logika vs. „Rust a projekt- és médiaadat gazdája”.** Az ADR F8 eredménye: „Qt6 is the
   chosen future UI, Rust owns media and project data”; az `AGENTS.md` szerint a Python fejlesztői
   eszközökre és a külön Qt6/PySide6-felületre engedélyezett. A BacklotHub-terv 5.2 pontja viszont az
   üzleti logikát Pythonban írná. Ez nem feltétlenül ütközés (a BacklotHub nem médiaadat), de
   **tulajdonosi pontosítás kell**: a produkciós adatmodell gazdája Rust vagy Python legyen?
   A választás az NFR-PERF, a never-crash szabály és a tesztelés módját is érinti.
2. **Hibaüzenetek nyelve.** A CFA4-ben „engine error messages … stay English”. A BacklotHub magyar
   felhasználóinak szóló hibaüzeneteknek magyarul kell megjelenniük (I18N-08). Javaslat: a motor
   angol hibakódot és szöveget ad, a felület a hibakód alapján fordít; a napló angol marad.

---

## 7. Döntendő pontok összesítve (javaslattal)

| # | Kérdés | Javaslat |
|---|---|---|
| D1 | Kell-e M3 (több telephely / 50+ egyidejű felhasználó)? | Most nem cél, csak ne zárjuk ki |
| D2 | Minimális kliensgép (HW-02) | 4 mag / 8 szál, 8 GB RAM, SSD |
| D3 | CPU-only referenciagép (HW-03) | 8 mag / 16 szál, 16 GB, GPU nélkül; konkrét gépet István jelöl ki |
| D4 | Célskála (SC-01, SC-02, SC-04) | 50 produkció, 5 000 snitt / 100 000 feladat / 500 000 verzió, 100 nevesített / 25 egyidejű felhasználó |
| D5 | 4K eredeti CPU-n (REV-02) | Csak léptetés és állókép, lejátszás proxyval |
| D6 | Verzió-összehasonlítás (REV-07) | Igen, 1080p proxyval |
| D7 | M1 lemezhiba-mentés (BCK-02) | Napi, RPO ≤ 24 h, RTO ≤ 30 perc |
| D8 | M2 szerver (BCK-03) | RPO ≤ 15 perc, RTO ≤ 2 óra |
| D9 | Médiatár RPO/RTO helye | A File Services tervében |
| D10 | Offline online-only műveletek (AVAIL-02) | Függő kérelemként rögzíthetők, érvény csak szerveroldali ellenőrzés után |
| D11 | Pénznemek (I18N-06) | HUF + EUR, bővíthető |
| D12 | Hibaüzenetek nyelve (I18N-08, 6.2) | Hibakód alapján fordított felület, angol napló |
| D13 | Nyugalmi titkosítás (SEC-05) | Szerveren igen, kliensen kapcsolható |
| D14 | Archív megőrzési idő (PORT-02) | 10 év |
| D15 | Workflow Engine kettébontott képessége (5.2) | Mag a 4. lépcsőben, eseményvezérelt rész az Event Fabric után |
| D16 | DCC Integration Host külön lépcső? | Külön lépcső a Loader után |
| D17 | Az üzleti logika gazdája (6.1) | Tulajdonosi pontosítás kell; javaslat: adatmodell és szinkron Rustban, integrációk és adapterek Pythonban |

**Javasolt következő lépés, ha kéred:** a döntések után ebből `CFA4-BACKLOTHUB-REQUIREMENTS-001.md`
NFR-fejezete, valamint két közös CFA4-tervjavaslat: a Media Services ADR (V0) és az Event Fabric terv.
