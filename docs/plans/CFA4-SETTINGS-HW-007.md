# CFA4-SETTINGS-HW-007 – GPU Unlock adatlap (kártyánkénti státusz, figyelőlista)

**Állapot:** FINAL 1.0 – a tulajdonos 2026-11-29-én jóváhagyta; a D1–D5 a javaslat szerint. A terv minden
további módosítása után a munka a tulajdonos újabb jóváhagyásáig áll
([`docs/coordination.md`](../coordination.md) §2.10).
**Dátum:** 2026-11-29 (véglegesítve 2026-11-29) · **Tulajdonos:** ubuntuokos · **Projekt:** „CFA4 hardver beállítása”.
**Előzmény:** menüterv [`CFA4-SETTINGS-MENU-001.md`](CFA4-SETTINGS-MENU-001.md) „Ütemezés” 4. szakasz
(GPU Unlock adatlap, figyelőlista, root nélkül); régi root-terv
[`CFA4-SETTINGS-ROOT-001-2026-10-26.md`](CFA4-SETTINGS-ROOT-001-2026-10-26.md) „Komponensek és
kompatibilitási státuszok”; [`CFA4-SETTINGS-HW-003.md`](CFA4-SETTINGS-HW-003.md) D6 (a GPU Unlock külön
tervben jön) és ADR-0017 6–7. pont (gyártóhoz kötött komponens csak opcionális; GPL-2.0-only komponenst a
CFA4 nem tartalmaz és nem terjeszt).
**Feltétel:** a HW-003 lánc (#1932, #1933, #1936, #1939), mert az adatlap a Gyorsítók és a
Rendszerbeállítások (root) oldalra kerül.

## 1. Cél és határok

A Beállítások ▸ Hardver és eszközök oldalain minden felismert NVIDIA GPU-nál látszódjon, hogy a GPU Unlock
(FP16/BF16/TF32 tensor-sebesség feloldása GeForce kártyákon) **erre a kártyára** milyen bizonyítékkal
érhető el, honnan, milyen licenccel és milyen kockázattal. Ugyanitt egy figyelőlista mutatja a nem
telepíthető kutatási projekteket (Blackwell vGPU).

**Része:** kártyatábla egy rögzített upstream-pillanatképből, státusz-szabályok, megjelenítés a Qt6
Beállításokban, a `hardware.inventory` kiegészítése, frissítő fejlesztői szkript, tesztek.

**Nem része:** telepítő, DKMS, initramfs, GRUB, bármilyen root-lépés (a menüterv szerint az 5. szakasz
után, külön terv, ha a helyi MI ténylegesen használ FP16/BF16 tensorszámítást és van támogatott
tesztkártya); upstream kód vagy firmware a repóban; letöltés futás közben; egui.

## 2. Források (rögzített pillanatkép, 2026-11-29)

A github.com elérése ebben a környezetben 2026-11-29-én működött (git klón); a táblát ezekből
állítottam össze. A webes kártyalisták nem források, mert lemaradnak a repó mögött.

| Upstream | Commit | Verzió | Licenc | Mit ad |
|---|---|---|---|---|
| [Zagitta/gpu-unlock](https://github.com/Zagitta/gpu-unlock) | `7eb51bccae0a0b7e599e084d971170e9a1e82d0c` (2026-10-28) | 2.0.0 | GPL-2.0-only (modul), NVIDIA firmware saját feltételekkel | Az eredeti projekt. PCI-lista: `kernel/gpu_unlock/recipes.c` (Turing, Ampere, Ada). README: Ampere „Stable, 100+ user reports”, Ada és Turing „Experimental”, Blackwell „Not supported”. |
| [JustAResearcher/gpu-unlock-ada](https://github.com/JustAResearcher/gpu-unlock-ada) | `d28c485418c3d9d034cd4bac19200bc33dd3453b` (2026-10-25) | 1.1.1 | GPL-2.0-only | Ada-fork. RTX 4090 (`2684`) kártyánkénti, párosított stock/unlocked mérésekkel; a többi Ada-azonosító csak saját kísérleti kapcsolóval és pontos PCI-címmel engedett (`main.c` `experimental_ids`). GA107 RTX 3050 6GB (`2584`) egy kártyán. |
| [bird/vgpu-unlock-blackwell](https://github.com/bird/vgpu-unlock-blackwell) | `22d2b112e20981565d543b74745c8c02bf4e8960` (2026-03-31) | – | MIT | Kutatás, RTX 5090 vGPU: „Hardware-blocked” (a GSP-firmware a kiégetett VF PRIV regisztereknél leáll). |
| [olealgoritme/blackwell-vgpu-unlock](https://github.com/olealgoritme/blackwell-vgpu-unlock) | `984ade9f53623721c5850f0ce96331351e1040d3` (2026-07-18) | – | MIT (szkriptek); NVIDIA vGPU-meghajtó szükséges | **Új a régi root-terv óta.** RTX 5090 RTX PRO 6000-nek álcázva: egy Linux-vendégben CUDA működik; grafika, több vGPU, Windows-vendég és a gazdagép asztala közben nem. |
| [pciutils/pciids](https://github.com/pciutils/pciids) | `7b6197832f81cf2a4ce0709b6dca304e1473b83c` (2026.11.27) | – | GPL-2.0-or-later / BSD-3 | Kártyanevek a PCI-azonosítókhoz (csak megjelenítés). |

**Licenc:** a CFA4 tábla csak tényeket tartalmaz (PCI-azonosító, kártyanév, státusz, forrás-hivatkozás),
upstream kódot nem. A frissítő szkript fejlesztéskor olvassa az upstream fájlokat, de semmit nem másol a
repóba. Ez megfelel az AGENTS.md CFA4-szakaszának (GPL-2.0-only kód nem vehető át) és az ADR-0017 7.
pontjának.

## 3. Státuszok és szabályok

A státusz neve és jelentése a régi root-tervé; a szabály most pontos, hogy a táblát gép generálhassa.
A döntést mindig a pontos `10de:xxxx` PCI-azonosító hozza; ami nincs a listán, az „nem támogatott”.

| Státusz (felirat a menüben) | Szabály | Mit mutat a menü |
|---|---|---|
| **Upstream mérés** (mért) | Az upstream az adott PCI-azonosítóra közöl párosított stock/unlocked mérést, és kísérleti kapcsoló nélkül engedi. | Zöld jelölés, upstream mérés hivatkozással. |
| **Jelentett** | A kártya modellneve szerepel az upstream „stabil” listáján (felhasználói jelentések), vagy egy kártyás jelentés van, kísérleti kapcsoló nélkül. | Sárga jelölés, „felhasználói jelentések alapján”. |
| **Kísérleti** | Az upstream csak saját kísérleti kapcsolóval és pontos PCI-címmel engedi. | Narancs jelölés, a kapcsoló neve, figyelmeztetés. |
| **Teszteletlen** | A modul elfogadja az azonosítót, de nincs mérés vagy jelentés rá (mérnöki minta, foglalt azonosító, CMP-bányászkártya, Turing „Experimental” felirattal). | Narancs jelölés, „a modul elfogadja, bizonyíték nincs”. |
| **Nem támogatott** | Nincs egyik upstream listáján sem (RTX A-sorozat, adatközponti kártyák, Blackwell, ismeretlen azonosító). | Szürke, indoklással. |
| **Figyelőlista** | Nem telepíthető kutatási projekt (Blackwell vGPU). | Csak leírás és hivatkozás. |

A laptop-GPU-k (Mobile, Max-Q, Laptop) a státuszuk mellé külön figyelmeztetést kapnak: az upstream szerint
az unlock elveszhet, ha a gép üresjáratban lekapcsolja a GPU-t.

## 4. A kártyatábla (pillanatkép)

Összesen 88 azonosító: 1 upstream mérés, 32 jelentett, 16 kísérleti, 39 teszteletlen. A teljes, soronkénti
tábla (azonosító, név, chip, forrás, státusz, bizonyíték) a megvalósításkor a Rust-modulba kerül; itt
csoportosítva szerepel.

| Státusz | Chip | PCI-azonosítók (`10de:`) | Forrás |
|---|---|---|---|
| Upstream mérés | AD102 | `2684` RTX 4090 | Ada-fork (több párosított mérés, 4 meghajtóverzió) |
| Jelentett | GA102 | `2203` 3090 Ti, `2204` 3090, `2206` 3080, `2207` 3070 Ti, `2208` 3080 Ti, `220a` 3080 12GB, `2216` 3080 LHR | Zagitta |
| Jelentett | GA103 | `2414` 3060 Ti | Zagitta |
| Jelentett | GA104 | `2482` 3070 Ti, `2484` 3070, `2486` 3060 Ti, `2487` 3060, `2488` 3070 LHR, `2489` 3060 Ti LHR, `248c` 3070 Ti, `248d` 3070, `248e` 3060 Ti, `24c7` 3060 8GB, `24c8` 3070 GDDR6X, `24c9` 3060 Ti GDDR6X | Zagitta |
| Jelentett (laptop) | GA104M | `249c` 3080 Mobile, `249d` 3070 Mobile, `24dc` 3080 Mobile, `24dd` 3070 Mobile | Zagitta |
| Jelentett | GA106 | `2501` 3060, `2503` 3060, `2504` 3060 LHR, `2507` 3050, `2508` 3050 OEM, `2509` 3060 12GB Rev. 2, `2544` 3060 | Zagitta |
| Jelentett | GA107 | `2584` 3050 6GB (egy kártya) | Ada-fork |
| Kísérleti | AD102 | `2685` 4090 D (`rtx4090d_experimental`), `2689` 4070 Ti SUPER (`rtx4070tis_ad102_experimental`) | Ada-fork |
| Kísérleti | AD103 | `2702` 4080 SUPER, `2705` 4070 Ti SUPER, `2709` 4070 (`ad103_experimental`); `2704` 4080 (`rtx4080_experimental`) | Ada-fork |
| Kísérleti (laptop) | AD103M | `2757` 4090 Laptop (`ad103m_experimental`) | Ada-fork |
| Kísérleti | AD104 | `2782` 4070 Ti, `2783` 4070 SUPER, `2786` 4070 (`ad104_experimental`) | Ada-fork |
| Kísérleti | AD106 | `2803` 4060 Ti, `2805` 4060 Ti 16GB (`ad106_experimental`) | Ada-fork |
| Kísérleti | AD107 | `2882` 4060; laptop: `28a0`, `28e0` 4060 Mobile, `28e1` 4050 Mobile (`ad107_experimental`) | Ada-fork |
| Teszteletlen | TU102/104/106 | `1e03`, `1e04`, `1e07`, `1e2d`, `1e2e`, `1e81`, `1e82`, `1e84`, `1e87`, `1e89`, `1ec2`, `1ec7`, `1f02`, `1f03`, `1f06`, `1f07`, `1f08`, `1f42`, `1f47` (RTX 2060–2080 Ti, Titan RTX) | Zagitta („Experimental”, mérés nélkül) |
| Teszteletlen | GA102 | `2200` (név nélkül), `2205` 3080 Ti 20GB (nem került boltba), `220d` CMP 90HX, `222b`, `222f` (mérnöki minták) | Zagitta |
| Teszteletlen | GA104 | `2480`, `24c0` (fejlesztői azonosítók), `2483` (név nélkül), `248a` CMP 70HX, `24ac`, `24ad`, `24af`, `24bf` (mérnöki minták) | Zagitta |
| Teszteletlen (laptop) | GA104M | `249f`, `24a4`, `24df` (név nélkül), `24a0`, `24e0` 3070 Ti Laptop | Zagitta |
| Teszteletlen | GA106 | `2505` (név nélkül), `252f` (mérnöki minta) | Zagitta |
| **Nem támogatott** | – | minden más, köztük a referenciagép kártyái: `25b0` RTX A1000, `24b0` RTX A4000; Blackwell (`2b85` RTX 5090 stb.) | – |

**A referenciagépen** ([`reference-machine.md`](../development/reference-machine.md)) mindkét kártya „nem
támogatott”: az RTX A-sorozat gyárilag teljes tensor-sebességű, így a GPU Unlocknak ott nincs is mit
feloldania. A menü ezt így is írja ki, hogy ne tűnjön hibának.

**Figyelőlista:**

| Projekt | Kártya | Állapot a pillanatképben | Menüfelirat |
|---|---|---|---|
| bird/vgpu-unlock-blackwell | RTX 5090 (`2b85`) | „Hardware-blocked”, 2026-03-31 óta nem változott | „Hardveresen blokkolt” |
| olealgoritme/blackwell-vgpu-unlock | RTX 5090 (`2b85`) | Egy Linux-vendégben CUDA működik; grafika, több vGPU, Windows nem; NVIDIA vGPU-meghajtó és -licenc kell | „Részben működik, nem telepíthető” (D4) |

## 5. Megjelenítés a Qt6 Beállításokban

- **Gyorsítók (GPU / NPU):** minden NVIDIA GPU részleteiben egy sor: „GPU Unlock: <státusz>”, a laptop-
  figyelmeztetés, és egy hivatkozás a Rendszerbeállítások oldal adatlapjára. Nem NVIDIA eszköznél nincs sor.
- **Rendszerbeállítások (root):** új, csak olvasható „GPU Unlock (tájékoztatás)” szakasz a komponenslista
  alatt: a gépen felismert NVIDIA kártyák státusza, forrás és commit, licenc, a pillanatkép dátuma, a
  figyelőlista, és az upstream telepítési leírás linkje. Gomb nincs; a szakasz kiírja: „A CFA4 ezt nem
  telepíti. Rendszerindítást módosító, csak NVIDIA-s, GPL-2.0-only kernelmodul.”
- Automatizálási azonosítók: `settings.accelerators.gpuUnlock.<eszköz>`, `settings.system.gpuUnlock`,
  `settings.system.gpuUnlock.watchlist`.
- Fordítás: angol forrásszöveg, magyar és a többi meglévő nyelv, a korábbi oldalak szerint.

## 6. Megvalósítás

| # | Lépés | Fájlok | Átvétel |
|---|---|---|---|
| L1 | **Adat és motor:** `cfa4-route` új `gpu_unlock` modulja: statikus tábla (azonosító, státusz, forrás, kapcsoló, laptop-jelző), pillanatkép-metaadat (commitok, dátum), `lookup(vendor, device)`. A `hardware.inventory` minden NVIDIA eszköznél `gpuUnlock` mezőt ad; a `cfa4-cli hardware` kiírja. Frissítő szkript: `python/cfa4_devtools/gpu_unlock_snapshot.py` a megadott commitokról klónoz, és újragenerálja a Rust-táblát; futás közben semmi nem tölt le. | `crates/route/src/gpu_unlock.rs`, `apps/cfa4-cli/src/serve.rs`, `python/cfa4_devtools/` | Rust-tesztek: `25b0` és `24b0` → nem támogatott; `2684` → upstream mérés; `2705` → kísérleti, `ad103_experimental`; `2204` → jelentett; `1e04` → teszteletlen; `28e1` → laptop-jelző; `2b85` → nem támogatott + figyelőlista; ismeretlen → nem támogatott; nem NVIDIA → nincs mező. A szkript tesztje: a generált tábla bájtra egyezik a commitolttal. |
| L2 | **Qt6:** a Gyorsítók sor és a Rendszerbeállítások szakasz (5. pont), fordítások, `docs/settings-menu.md`, képernyőképek. | `python/cfa4_qt/panels/settings_hardware.py`, `settings_system.py`, `i18n/` | Python-tesztek hamis inventoryval minden státuszra; régi motor (`gpuUnlock` nélkül) esetén a sor és a szakasz nem jelenik meg; képernyőkép a referenciagép „nem támogatott” ágáról. |

Két PR, egymásra épülve, a HW-003…HW-006 lánc tetejére. Root-művelet egyikben sincs. Kész után Ready for
review, és felveszem a #1940 Gazda issue-ba.

## 7. Döntések, amiket kérek

| # | Kérdés | Javaslat |
|---|---|---|
| D1 | Megfelelnek-e a 3. pont szabályai (különösen: a modellnév szerinti „stabil” lista csak „jelentett”, mert az upstream mérése nem PCI-azonosítóhoz kötött)? | Igen. Így „upstream mérés” csak ott áll, ahol a mérés pontosan arra az azonosítóra vonatkozik. |
| D2 | Ada-kártyáknál melyik upstreamet mutassuk? A Zagitta 2.0.0 már maga is tartalmazza az Ada-azonosítókat „Experimental” felirattal, kapcsoló nélkül; az Ada-fork kártyánkénti kapcsolóval és bizonyítékkal. | Ada-fork az Ada-kártyákhoz, Zagitta az Ampere- és Turing-kártyákhoz: az Ada-forknál van kártyánkénti bizonyíték és védőkapcsoló. |
| D3 | Hol legyen az adatlap? | A Rendszerbeállítások (root) oldalon (ott lesz később a telepítő), a Gyorsítók oldalon csak egy sor és hivatkozás. |
| D4 | A 2026-07-es olealgoritme-projekt miatt maradjon-e a Blackwell vGPU felirata „hardveresen blokkolt”? | Nem: két sor a figyelőlistán, a bird-projekt „hardveresen blokkolt”, az olealgoritme-projekt „részben működik, nem telepíthető”, mert NVIDIA vGPU-meghajtót és -licencet igényel. |
| D5 | Milyen gyakran frissüljön a pillanatkép? | Kézzel, a szkripttel, amikor egy upstream új verziót ad ki; minden frissítés külön PR, a forrás-commitokkal. |
