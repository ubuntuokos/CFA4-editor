# CFA4-OPENUSD-SOURCEBUILD-001 – OpenUSD forrásbuild beszerzése (G-USD-1 „b” út) és a Pixar-repók leltára, 0.1

> **Állapot:** JÓVÁHAGYOTT RÉSZLETEZŐ MELLÉKLET (István, 2026-11-27 22:22, az [egyesített terv](CFA4-PIXAR-DONOR-001-EGYESITETT-1.1.md) 1.0-val; a döntések rögzítése ott, a 15. fejezetben; eltérésnél az egyesített terv az irányadó). Eredeti állapot: jóváhagyásra írt, PR nélküli .md. **Dokumentum-szintű terv; kódot, szkriptet, csomagolást nem indít.** Megvalósítás csak István jóváhagyása után (`docs/coordination.md` §2.10).
> **Dátum:** 2026-11-27 · **Kérte:** István (ubuntuokos) · **Döntés, amelyre épül:** a G-USD-1 kapunál a **(b)** út: forrásbuild az OpenUSD rögzített `v26.11.1` címkéből (commit-SHA), az upstream letöltő `build_usd.py` nélkül. Kiegészítés (István, 2026-11-27 20:47–20:48): a hivatalos forrás a **Pixar GitHub-szervezet** (`github.com/PixarAnimationStudios`); amit onnan átvehetünk, azt mind át akarjuk venni → 11. fejezet (leltár).
> **Alap:** [`CFA4-OPENUSD-3D-001`](CFA4-OPENUSD-3D-001-1.0.md) (1.1; §3 tények, §8, §11 G-USD-1) és [`CFA4-OPENUSD-3D-EXPORT-001`](CFA4-OPENUSD-3D-EXPORT-001-1.0.md) (U3b). Elolvasva: `VISION.md`, `docs/coordination.md`, `AGENTS.md`, `CLAUDE.md`. Repó-állapot: `main` @ `9f38bfea`.
> **Terjedelem:** csak a **G-USD-1 teljesítéséhez** kellő beszerzés és építés. A worker kódja, a C0 szerződés és az importer az **U2** dolga, nem e terv tárgya.

## 1. Eredmény röviden

1. **A minimális USD-mag csak egy külső függőséget kér: a oneTBB-t.** A `v26.11.1` forrásán kipróbáltam a konfigurálást (Python, imaging, MaterialX, tesztek, eszközök kikapcsolva): a CMake a TBB-nél áll meg, mást nem kér (2. fejezet). A Boost csak az OpenVDB-támogatáshoz kell (alapból ki); a Python nélküli build a generált sémafájlokat a fában készen találja. Így a „Boost/OpenSubdiv/MaterialX…” teljes lista **nem** kell a G-USD-1-hez; ezek külön, későbbi döntések.
2. A forrás a **Pixar-szervezet `OpenUSD` repójából** jön, a címke annotált és SSH-aláírású (`pixar-oss`); a commit `96c1989167d2aaab5bd34627f32a321a6b79866b`. Az aláírás kulcsát **nem tudtam hitelesíteni** (nincs megbízható publikus kulcs a kezemben): ez nyitott döntés (D-SB-4).
3. Letöltés csak **kifejezett, kézi** lépés, rögzített commit + saját SHA-256 ellenőrzéssel, a ffmpeg mintájára (`packaging/ffmpeg-version.env`); a `cargo`/CI/telepítés semmit nem tölt le.
4. Az USD **külön folyamatban** fut (a `workers/vdb` + `crates/vdb` mintájára: Landlock+seccomp indító, memória- és időkeret), mert az USD-fájl hostile bemenet, és a fában korábbi USDC-biztonsági hibák tesztje is szerepel (`testUsdUsdcBugGHSA02.cpp`).
5. A Pixar-repók leltára: **a teljes lista (10 repó) az [egyesített terv](CFA4-PIXAR-DONOR-001-EGYESITETT-1.1.md) 16. fejezetében** van (István listája, 22:26); az itteni 11. fejezet elavult sorai (OTIO, „egyéb”) helyett az a mérvadó. **Most átvenni javasolt: csak az OpenUSD** (a mag); a többi „később/nem”, indokkal.
6. Becslés: **kb. 12–18 munkanap ügynöki munka**, 6 fázisban (9. fejezet); a fordítási idő nincs mérve.

## 2. Mit olvastam / ellenőriztem, és mit nem

**Ellenőriztem (2026-11-27):**

| Tény | Hogyan |
|---|---|
| `v26.11.1` → annotált címke `d3b468cc1f4ec9f7acf84df774fc4d3a776d03ea`, a mutatott commit `96c1989167d2aaab5bd34627f32a321a6b79866b`; a klón `HEAD`-je egyezik | `git ls-remote`, `git clone --depth 1 --branch v26.11.1`, `git rev-parse` |
| A címke tartalmaz SSH-aláírást; tagger: `pixar-oss`, 2026-10-21 | `git cat-file -p refs/tags/v26.11.1` (az aláírást **nem** hitelesítettem) |
| A `v26.11.0` commitja `5b3c21a1f20a77383fd6e7814ce6bde4e6c1895d` (csak összevetésül) | `git ls-remote` |
| Konfigurálás a minimális beállítással csak a TBB-t hiányolja (Threads rendben) | `cmake -G Ninja -DPXR_ENABLE_PYTHON_SUPPORT=OFF -DPXR_BUILD_IMAGING=OFF -DPXR_BUILD_USD_IMAGING=OFF -DPXR_BUILD_USDVIEW=OFF -DPXR_BUILD_TESTS=OFF -DPXR_BUILD_EXAMPLES=OFF -DPXR_BUILD_TUTORIALS=OFF -DPXR_BUILD_DOCUMENTATION=OFF -DPXR_ENABLE_MATERIALX_SUPPORT=OFF -DPXR_BUILD_USD_TOOLS=OFF -DPXR_BUILD_EXEC=OFF` |
| Boost csak `PXR_ENABLE_OPENVDB_SUPPORT` esetén; Python nélkül a Jinja2 sem kell; a sémák generált fájljai a fában vannak (`usdGeom/generatedSchema.*`) | `cmake/defaults/Packages.cmake`, `cmake/defaults/Options.cmake` olvasva |
| Pixar által tesztelt verziók: oneTBB 2021.12.0, OpenSubdiv 3.6.1, MaterialX 1.39.5, OpenVDB 12.1.1, Draco 1.5.6, Alembic 1.8.10, OpenEXR 3.3.6 (GCC 11.5, CMake 3.30) | `VERSIONS.md`, `build_scripts/build_usd.py` URL-jei (csak **olvastam**, nem futtattam) |
| A fában szállított harmadik fél kód: PEGTL v3.2.7 (MIT), RapidJSON (MIT, Tencent/Milo Yip), pxrLZ4 (BSD-2, Yann Collet), robin-map (MIT, Tessil), double-conversion (BSD-3, V8/Google), CLI11 2.3.1 (BSD-3, csak az eszközökhöz) | fejlécek és `README.md`-k olvasva; a licencek szövegét fájlonként még **nem** auditáltam |
| oneTBB `v2021.12.0` commit `9afd759b72c0c233cd5ea3c3c06b0894c9da9c54`; `v2022.3.0` commit `f1862f38f83568d96e814e469ab61f88336cc595` | `git ls-remote` az `oneapi-src/oneTBB`-n |
| Ubuntu 26.04 (`resolute`) oneTBB-csomagja: `2022.3.0-2`; (a 3D-terv 1.1 §3: nincs `openusd`/`usd-core` csomag) | Launchpad API |
| OpenSubdiv `v3_6_1` címke → commit `f26d0dedeaf846ea321865a527bb4489691c2f04` (annotált); legújabb címke `v3_8_0` → commit `1d90921ea32b9dcae31d30b907cbacefc0c616bf`; licenc: „Modified Apache 2.0” (csak a 6. szakasz, védjegyek, tér el) | `git ls-remote`, klón, `LICENSE.txt` olvasva |

**Nem csináltam / nem állítom:** nem fordítottam le az USD-t (nincs TBB a gépen, és fordítási idő sincs mérve); nem hitelesítettem a címke SSH-aláírását; nem scan-eltem fájlonként a licencfejléceket; nem mértem a telepített méretet; nem néztem meg a Flatpak/AppImage/deb csomagolást futtatva; a oneTBB, a PEGTL stb. licencszövegét nem vetettem össze az upstreammel; az USD és az Ubuntu 26.04-es GCC kompatibilitását nem próbáltam; a zlib-függés hiányát csak keresés (`grep`) támasztja alá a `base`, `sdf`, `usd` forrásain, a buildnél (`ldd`) kell igazolni; a Pixar-org teljes repólistáját nem sikerült lekérni (a GitHub API és az oldal nem elérhető ebből a környezetből).

## 3. Hivatalos forrás és eredetellenőrzés

- **Forrás:** `https://github.com/PixarAnimationStudios/OpenUSD`, címke `v26.11.1`, commit `96c1989167d2aaab5bd34627f32a321a6b79866b` (István 2026-11-27: a Pixar-szervezet a hivatalos forrás).
- **Rögzítés (javasolt `packaging/usd-version.env`, a `packaging/ffmpeg-version.env` mintájára, sima `KULCS=ÉRTÉK` sorok):** `CFA4_USD_VERSION`, `CFA4_USD_GIT_TAG`, `CFA4_USD_GIT_COMMIT`, `CFA4_USD_SOURCE_SHA256`. A SHA-256 a rögzített commit **tömörítetlen `git archive --format=tar` kimenetéé** (a GitHub-tarballok bájtazonossága nem garantált; a git-archive tar a commitból determinisztikus, a tömörítést nem pecsételjük). A git SHA-1 mellé azért kell saját SHA-256.
- **Ellenőrzési lánc a rögzítéskor (S1):** (1) a címke → commit hozzárendelés; (2) a címke aláírása a Pixar által közzétett kulccsal (D-SB-4); (3) az archívum SHA-256-ja kétszer, két külön klónból azonos; (4) a `LICENSE.txt`/`NOTICE.txt` SHA-256-ja a pin-fájlban; (5) a GitHub Security Advisories oldalon a kiadásra ismert hibák ellenőrzése (az eredmény a pin mellé kerül).
- **Frissítés:** csak új pin = új terv-verzió/PR, nem automatikus (nincs Dependabot, nincs `latest`). Biztonsági javításnál gyorsított út: a D-SB-6 szerint.

## 4. Függőségek – a minimális U2-konfiguráció

Cél: **csak a stage-beolvasás** (USDA/USDC/USDZ, rétegek, referenciák, variánsok; usdGeom, usdSkel, usdShade-hivatkozás, usdMedia). Nincs megjelenítés, Python, eszközparancs.

**CMake-beállítások (javaslat, S1-ben igazolandó):** `-DCMAKE_BUILD_TYPE=Release -DPXR_ENABLE_PYTHON_SUPPORT=OFF -DPXR_BUILD_IMAGING=OFF -DPXR_BUILD_USD_IMAGING=OFF -DPXR_BUILD_USDVIEW=OFF -DPXR_BUILD_TESTS=OFF -DPXR_BUILD_EXAMPLES=OFF -DPXR_BUILD_TUTORIALS=OFF -DPXR_BUILD_DOCUMENTATION=OFF -DPXR_BUILD_USD_TOOLS=OFF -DPXR_BUILD_EXEC=OFF -DPXR_ENABLE_MATERIALX_SUPPORT=OFF -DPXR_ENABLE_OPENVDB_SUPPORT=OFF -DPXR_ENABLE_PTEX_SUPPORT=OFF -DPXR_ENABLE_OSL_SUPPORT=OFF -DPXR_ENABLE_GL_SUPPORT=OFF -DPXR_ENABLE_VULKAN_SUPPORT=OFF` (+ a `PXR_BUILD_USD_VALIDATION` eldöntése; monolitikus vagy osztott könyvtár: S1 mérés dönt, `PXR_BUILD_MONOLITHIC`).

| Függőség | Szükséges? | Rögzített verzió / forrás | Licenc | Megjegyzés |
|---|---|---|---|---|
| **oneTBB** | **igen** (egyetlen külső) | **A:** `v2021.12.0`, `9afd759b72c0c233cd5ea3c3c06b0894c9da9c54`, `oneapi-src/oneTBB` (Pixar tesztelt); **B:** Ubuntu 26.04 `libtbb-dev` 2022.3.0-2 (Pixar nem tesztelte) | Apache-2.0 (az upstream `LICENSE.txt`-ből még ellenőrizendő) | Döntés: D-SB-2. Ajánlás: A (saját forrásbuild, a csomagban együtt), mert a reprodukálhatóság és a tesztelt verzió erre szól |
| Threads/glibc/libstdc++/libgcc | rendszer | Ubuntu 26.04 | GPL/LGPL + kivételek (rendszer) | nem csomagoljuk |
| Fordító, CMake, Ninja | építési eszköz | rögzített verzió a BUILDINFO-ban | – | nem kerül a termékbe |
| PEGTL 3.2.7, RapidJSON, pxrLZ4, robin-map, double-conversion | a fában, nem külön függőség | a `v26.11.1` commitjával | MIT / MIT / BSD-2 / MIT / BSD-3 | az audit fájlonként; a licencszövegek a csomagba (NOTICE) |
| CLI11 2.3.1 | csak ha eszközök bekapcsolva | – | BSD-3 | kikapcsolva |
| **Boost** | **nem** (csak OpenVDB-támogatással) | – | BSL-1.0 | így a „Boost-lista” elmarad |
| Python, Jinja2, PySide | nem | – | – | nincs `usdGenSchema`/Python-modul; a generált sémák a fában vannak |
| zlib | nem találtam hivatkozást; build után `ldd`-vel igazolandó | – | – | ha mégis kell: rendszer-zlib |
| OpenSubdiv, OpenImageIO, OpenColorIO, OpenEXR, Imath, Ptex, Embree, Alembic, Draco, OpenVDB, MaterialX, OSL, Vulkan/GL, Qt | nem (imaging/opcionális) | – | – | 11. fejezet: később/nem |

**Következmény az U2-re:** MaterialX nélkül az anyaghálózat nem értelmezett: a jelentésben „unsupported” (nincs csendes veszteség, a 3D-terv U1-A1/U2-A1 szerint); az OpenVDB-mezők (`usdVol`) a CFA4 saját `crates/vdb` útján maradnak. A zárt hálózatú, offline build a TBB és az USD forrásával megoldható; semmi más nem kell.

## 5. Eredet- és licencaudit

1. **OpenUSD:** *Tomorrow Open Source Technology License 1.0* (TOST-1.0); az Apache-2.0-tól csak a 6. szakasz (védjegyek) tér el (`LICENSE.txt` elolvasva a klónban; a `NOTICE.txt` „Pixar” szerzői jogi sor). A 3D-terv §11 1. pontja: elfogadva **az U2 indításáig**; **a GPL-3.0-or-later kompatibilitás ellenőrzése a G-USD-1 kapuja** → SB-G7 (a tulajdonos hagyja jóvá). Mivel az USD külön folyamatban fut (nem a CFA4-folyamatba linkelt kód), a szétosztás az Apache-szerű feltételekkel jár: licenc- és NOTICE-szövegek a csomagban.
2. **Harmadik fél a fában és a oneTBB:** fájlonkénti fejlécellenőrzés, licenctábla (`docs/licensing.md` §5 „reused code register” új sorai, mert bináris szállítunk; az `AGENTS.md` szerint a fejlécek megmaradnak). Eszköz választása (licencszkenner) az S2-ben, a licencét ellenőrizve; a `cargo deny` itt nem alkalmazható (nem Rust), ezért **külön audit-fájl** készül: `docs/audits/` vagy `docs/plans/CFA4-OPENUSD-SOURCEBUILD-001-AUDIT.md` (hely: D-SB-7).
3. **Eredet:** minden szállított bináris bájt visszavezethető a rögzített forrásra: BUILDINFO (commitok, SHA-256-ok, fordító, CMake-flagek, build-azonosító), SBOM (SPDX vagy CycloneDX; formátum S2).
4. **Tiltott:** a PyPI `usd-core` kerék (a (a) út) e tervben nem szerepel; DNEG-fork nincs (D7); nincs előre épített, ismeretlen eredetű bináris.
5. **Eszközök/szkriptek:** az upstream `build_usd.py`-t nem futtatjuk (letöltő), csak olvastuk a verzió- és URL-lista miatt.

## 6. Offline, rögzített forrásletöltés – nincs automatikus letöltés

- **Szabály:** a CFA4 `cargo`-, teszt-, CI- és telepítési lépése **nem tölt le USD-forrást**. A letöltés külön, kézzel indított szkript (javasolt név: `scripts/dev/fetch-usd-source.sh`; a `fetch-ffmpeg.sh` mintájára): kiírja, mit és honnan tölt, `--yes` nélkül nem indul, a rögzített commitot húzza (`git fetch --depth 1 origin <commit>`), ellenőrzi a SHA-256-ot, és a `target/third-party/` (gitignorált) alá teszi; eltérésnél hibával megáll és nem használja.
- **Offline mód:** a felhasználó/gazda előre letöltheti az archívumot, és a szkript `--from-tarball FILE` kapcsolóval csak ellenőriz; hálózat nélkül is fut.
- **Tükör (opció, D-SB-3):** CFA4-saját, SHA-256-tal rögzített forrásarchívum GitHub-kiadásban (mint a ffmpeg-prebuilt), hogy a build ne függjön a Pixar-repó elérhetőségétől. A repóba **nem** commitoljuk a forrást (≈13 000 fájl; `AGENTS.md`: nagy bináris/külső tartalom nem a repóba).
- **oneTBB:** ugyanígy (`CFA4_ONETBB_*` sorok a pin-fájlban), ha az A út (saját build) megy.

## 7. Reprodukálható build

- **Szkript:** `scripts/dev/build-usd.sh` (javaslat), a `build-ffmpeg.sh` mintájára; rögzített prefix `/opt/cfa4/usd-26.11.1` (RUNPATH `$ORIGIN`, hogy a csomag áthelyezhető legyen), csak Linux x86_64 (`AGENTS.md`). A `workers/vdb` mintájára a worker CMake-ja `workers/usd/` alatt az **U2-ben** készül, nem itt.
- **Determinizmus:** `SOURCE_DATE_EPOCH` = a commit ideje, `-ffile-prefix-map`, `LC_ALL=C`, rögzített fordító- és CMake-verzió (a BUILDINFO-ban), sorrendfüggetlen fájllista, `strip` rögzített kapcsolókkal.
- **Bizonyíték (SB-G3):** két egymás utáni, tiszta könyvtárból indított build **bájtazonos** telepített fájlokat ad (hash-lista); ha nem sikerül teljesen, a különbség okát és a kivétellistát rögzítjük (nem csendes engedmény).
- **CI:** csak kézi indításra (`workflow_dispatch`) vagy címkére, mint a teljes validáció (`AGENTS.md`); a gyorsítótár-kulcs a pin-fájlból. Előre épített, SHA-256-tal rögzített artefakt (a ffmpeg-prebuilt mintájára) **később**, ha az építési idő indokolja (D-SB-3).
- **Kockázat:** a Pixar GCC 11.5-tel tesztel, az Ubuntu 26.04 újabb GCC-t ad: figyelmeztetés-hibák/ODR-problémák az S1-ben derülnek ki; javítás csak CFA4-oldali fordítási kapcsolóval (az upstream forrást **nem** patch-eljük; ha patch kell, az külön döntés + a reused-code register).

## 8. Csomagolási hatás (deb / AppImage / Flatpak / tar.gz)

*Mérés nincs; a méret az S1-ben mérendő (nem találok ki számot).*

| Formátum | Javaslat |
|---|---|
| **.deb** | külön, **opcionális** csomag (`cfa4-usd-worker`, a főcsomag `Recommends`-e): `/opt/cfa4/usd-26.11.1/` + a worker; a főcsomag mérete nem nő; a TBB vagy együtt (A), vagy `Depends: libtbb12` (B). A licencek `/usr/share/doc/cfa4-usd-worker/copyright`-ban |
| **AppImage / tar.gz** | az USD- és TBB-könyvtárak a csomagban, `$ORIGIN` RUNPATH, a `stage-ffmpeg.sh` mintájára egy `stage-usd.sh`; a licencfájlok és a BUILDINFO benne |
| **Flatpak** | az USD önálló modul a manifestben, **forrás SHA-256-tal** (offline-barát, a `packaging/linux/flatpak-sources.py` mintájára); a Flatpak-építés hálózat nélkül, rögzített forrásból fut |
| **Mindegyik** | `packaging/linux/test_*` mintájú teszt: megvannak a licencfájlok; nincs Python/GL/Boost függés (`ldd`); a worker a CFA4-folyamattól külön van |

**Következmény:** a nem-USD felhasználó nem fizet méretben; a telepítő nem tölt le semmit. A `crates/sandbox` Landlock-profilja a worker mappáját engedi olvasásra.

## 9. USD-worker külön folyamatban (U2-hez kötött tervezési feltételek)

A G-USD-1 itt csak a **feltételeket** rögzíti; a megvalósítás az U2.
1. A `workers/vdb` + `crates/vdb` mintája: egy parancs = egy folyamat; indító (Landlock + seccomp), `RLIMIT_AS` memóriakeret, időkeret, minden hiba `Err`; a host `unsafe`-mentes (`AGENTS.md` §0.3).
2. A render-terv **C0 szerződésén** megy (nincs saját protokoll; U2 előfeltétele a C0 is, ez e terv G-kapuján kívül van).
3. **Plugin-betöltés zárolása:** csak a saját telepítési könyvtár `plugInfo.json`-jai (`PXR_PLUGINPATH_NAME` rögzítve), nincs Python, nincs egyéni `ArResolver`/fájlformátum-bővítmény; az USD alap fájl-feloldója a hálózatot nem használja, és a sandbox sem ad hálózatot.
4. **Fájlhozzáférés:** olvasás csak a megnyitott fájl és az elérési útja alatti mappa; a mappán kívülre mutató referencia „feloldhatatlan” jelentés (U2-A1); írás csak a kimeneti mappa.
5. CPU-only, GPU-könyvtár nélkül (a build ezt eleve nem hozza).
6. Mérés: a lejátszási/render-képidő a worker futása közben nem változik (referenciagép; fizikai teszt → `docs/development/deferred-physical-tests.md` sor, ha a tulajdonos kihagyja).

## 10. Fuzz- és biztonsági kapu

- **SB-G6 (a G-USD-1 része):** egy **próba-worker** (a valódi USD-könyvtárral, az U2 előtt) a következőket teljesíti: (1) mutációs fuzz (csonkolás, bitbillentés, hibás méretek) USDA/USDC/USDZ magokkal, a `workers/vdb` 7 500-fájlos kapujának mintájára (`CFA4_USD_FUZZ_ITERS`), a host sosem paníkol/fagy, a worker összeomlása `Err`; (2) memóriakeret-túllépés és időtúllépés `Err`; (3) a Landlock-profil tesztelve (nincs hálózat, nincs idegen fájl, nincs másik program); (4) rekurzív/ciklikus referencia és mély réteghierarchia korlátozva (`AGENTS.md` §0.5); (5) a fuzzer-találatok regressziós tesztek.
- **Lefedettség-vezérelt fuzz (libFuzzer/AFL++):** az S5 opció, külön döntéssel (a `workers/vdb` ilyet még nem használ; a licenc és a telepítés ellenőrzendő, nincs kiválasztva).
- **Hibakövetés:** a kiadás ismert biztonsági hibái (Pixar GitHub Security Advisories) a pin mellé kerülnek; frissítési eljárás D-SB-6.

## 11. A Pixar-repók leltára (István: „amit a Pixartól átvehetünk, azt mind vegyük át”)

**Elv:** átvétel = rögzített forrás (címke + commit-SHA + saját SHA-256), kézi letöltés, nincs automatikus letöltés, külön fordítás/csomag; **csak olyat veszünk át, amelynek van jóváhagyott CFA4-terve** (különben holt súly és bővülő audit-felület). A „mind” így: **mind a leltárban**, és minden tételnél kimondott „most / később / nem”.

**ELAVULT (1.1-ben felváltva az egyesített terv 16. fejezete; az OTIO-sor téves: az OTIO nincs a Pixar-szervezet listáján):** **Korlát (az akkori állapot):** a szervezet teljes repólistáját **nem tudtam beolvasni** (a GitHub-API-hívás és az oldalletöltés ebből a környezetből nem elérhető: scope-tiltás, illetve 403). Git-eléréssel igazoltam, hogy létezik és olvasható: OpenUSD, OpenSubdiv, OpenTimelineIO, OpenUSD-proposals, ruby-jss. Egyéb, esetleg létező repókat nem találgatok. Teljes lista: István beillesztheti az org oldalát, vagy a gazda/tulajdonos engedélyezheti a lekérdezést; a hiányzó sorokat 0.2-ben pótolom.

| Repó | Cél / haszon a CFA4-nek | Licenc (GPL-3 kompatibilitás) | Rögzített címke + commit | Átvétel módja | Javaslat |
|---|---|---|---|---|---|
| **OpenUSD** | 3D-jelenet csere (U2/U3b), USD-beolvasás | TOST-1.0 (Apache-2.0 + módosított 6. szakasz); Apache-2.0 GPL-3-kompatibilis, a 6. szakasz jóváhagyása SB-G7 | `v26.11.1` / `96c1989167d2aaab5bd34627f32a321a6b79866b` | rögzített forrás, minimális mag (4. fejezet) | **MOST** (e terv tárgya) |
| **OpenSubdiv** | felosztott felület (Catmull-Clark) kiértékelése: subdiv-hálók élethű tesszellálása előnézethez/exporthoz; az USD imaging is ezt kéri | „Modified Apache 2.0” (csak 6. szakasz, védjegyek): Apache-szerű, GPL-3-kompatibilis, jóváhagyás SB-G7-tel együtt | **USD-tesztelt:** `v3_6_1` / `f26d0dedeaf846ea321865a527bb4489691c2f04`; **legújabb:** `v3_8_0` / `1d90921ea32b9dcae31d30b907cbacefc0c616bf` (az USD 26.11.1 `3.6…<4`-et kér) | rögzített forrás, csak ha kell | **KÉSŐBB:** a G-USD-1-hez nem kell (imaging kikapcsolva). U2 után, ha a subdiv-hálók beolvasása igényli: az U2 először a vezérlőhálót + „subdiv” jelzőt adja jelentéssel; a pin a 3.6.1 (az USD-vel tesztelt), a 3.8.0 csak külön mérés után |
| **OpenTimelineIO** | az idővonal-csere (OTIO/AAF) | Apache-2.0 *(memóriából; nem ellenőriztem)*; az útvonal a Pixar-szervezet alatt olvasható, az aktuális gazdája nincs ellenőrizve | a legújabb címkék: `v0.18.1` / `44236713c1db295a6ffc66189ae98dbdfd0cb9c4` (lekérdezve; az olvasott `main`-ágra és a licencre nincs igazolásom) | **nem e terv:** a CFA4-nek van terve: [`OTIO-INTEGRATION-2026-10-24.md`](OTIO-INTEGRATION-2026-10-24.md) (nem olvastam e tervhez) | **NEM itt:** a meglévő OTIO-terv dönt, nincs második beszerzési út |
| **OpenUSD-proposals** | az USD jövőbeli sémái (pl. fizikai világítás, pont-példányosítás) mint **dokumentáció**; nincs futtatható kód | nincs ellenőrizve | – | csak olvasási hivatkozás | **NEM** (kód nincs; a javaslatok nem kiadott szabványok) |
| **ruby-jss** | Jamf Pro API (Ruby): az USD-hez/médiához nem kapcsolódik | nincs ellenőrizve | – | – | **NEM** (nincs CFA4-célja) |
| *egyéb* | nincs lista | – | – | – | 0.2: a teljes org-lista után |

**Nem Pixar-repó, de a láncban van:** oneTBB (Intel/oneAPI, Apache-2.0) – lásd 4. fejezet; OpenVDB/MaterialX/OpenEXR/OpenColorIO/OpenImageIO az **ASWF** projektjei, nem a Pixaré, és a CFA4-ben külön terveik vannak ([ADR 0003](../adr/ADR-0003-aswf-and-conversion-sources.md)); itt nem vesszük át őket.

## 12. A G-USD-1 teljesítéséhez lezárandó kapuk

| Kapu | Tartalom | Bizonyíték |
|---|---|---|
| **SB-G1** | a forrás rögzítve és ellenőrizve (címke, commit, aláírás, SHA-256) | `packaging/usd-version.env`, az ellenőrzési napló |
| **SB-G2** | licenc- és eredetaudit kész (a 4. fejezet minden tétele, harmadik fél fejlécek) | audit-fájl, reused-code register sorok, SBOM |
| **SB-G3** | reprodukálható build: két build bájtazonos | hash-lista, BUILDINFO |
| **SB-G4** | minimális konfiguráció épül, csak TBB + rendszer-könyvtárak a függőség | `ldd`, a CMake-napló |
| **SB-G5** | csomagolási próba: deb/AppImage/Flatpak/tar.gz szárazon összerakható, licencek benne, főcsomag mérete nem nő | a teszt, mért méretek |
| **SB-G6** | sandbox + fuzz kapu a próba-workeren (10. fejezet) | futtatási napló, regressziós tesztek |
| **SB-G7** | a tulajdonos jóváhagyja: a TOST-1.0 6. szakasza és a GPL-3.0-or-later kompatibilitás (OpenUSD és OpenSubdiv) | István döntése |
| **SB-G8** | nincs automatikus letöltés: a `cargo`/CI/telepítő hálózat nélkül fut | teszt/átnézés |
| **SB-G9** | képidő-mérés a referenciagépen a worker mellett | mérés, vagy a `deferred-physical-tests.md` sora |

A G-USD-1 akkor teljesül, ha az SB-G1…G8 zárt, az SB-G9 mért vagy a szabály szerint feljegyzett, és István a **(b)** utat auditáltnak fogadja el. Az U2 többi feltétele (render C0, U2-A1…A5) változatlan.

## 13. Fázisok és becslés

*Munkanap = egy ügynöki munkamenet munkanapja, becslés, nem mérés. A fordítási idő nincs mérve (a gép: 4 mag).*

| Fázis | Tartalom | Kapu | Becslés |
|---|---|---|---|
| **S0** | e terv | István jóváhagyása | – |
| **S1** | forrás-rögzítés (pin-fájl, `fetch-usd-source.sh`), TBB-pin, minimális build kipróbálása, méret- és időmérés, GCC-kompatibilitás | SB-G1, SB-G4 | 2–3 nap |
| **S2** | licenc- és eredetaudit, SBOM, reused-code register | SB-G2 | 2–3 nap |
| **S3** | reprodukálható build-szkript, BUILDINFO, kézi CI | SB-G3 | 2–3 nap |
| **S4** | csomagolási próba (deb, AppImage, Flatpak, tar.gz), tesztek | SB-G5, SB-G8 | 3–4 nap |
| **S5** | próba-worker + sandbox + fuzz kapu | SB-G6 | 3–4 nap |
| **S6** | zárójelentés, G-USD-1 kérelem, SB-G7/G9 | SB-G7, SB-G9, István | 1 nap |

Összesen **13–18 nap**. Minden fázis külön PR-ban, egy témával, egy PR-lánc nélkül (`coordination.md` §2.1, §2.2); a PR „Ready for review”, beolvasztás nincs, a beolvasztandókról „Gazda:” issue készül. A fázisok sorrendjének/feltételeinek módosítása újra jóváhagyást kér (§2.10).

## 14. Kockázatok

| # | Kockázat | Hatás | Enyhítés |
|---|---|---|---|
| R1 | a oneTBB 2021.12 saját build és az Ubuntu 2022.3 csomag eltér; az USD-t a Pixar a 2021.12-vel teszteli | futási/ABI-hiba, ha a 2022.x-et választjuk | ajánlás: A (saját, tesztelt pin); a 2022.3 csak külön méréssel (D-SB-2) |
| R2 | az újabb GCC más figyelmeztetéseket/hibákat ad, mint a Pixar GCC 11.5-e | az S1 csúszik | CFA4-oldali fordítási kapcsolók; az upstream forrást nem patch-eljük |
| R3 | a címke-aláírás nem hitelesíthető | az eredetben csak a GitHub bizalma marad | D-SB-4: a kulcs ujjlenyomata Pistvántól/a Pixar közleményéből; addig a commit-SHA + saját SHA-256 az egyetlen horgony |
| R4 | az USD-parser sebezhetőségei (a fában GHSA-regressziós teszt van) | a CFA4-folyamat kompromittálása | külön folyamat, Landlock+seccomp, memória/idő keret, fuzz kapu, frissítési eljárás |
| R5 | a reprodukálhatóság nem teljes (a fordító/linker beágyaz időt, utat) | SB-G3 nem teljesül | prefix-map, `SOURCE_DATE_EPOCH`, kivétellista indoklással |
| R6 | a fordítás hosszú (nincs mérve), a CI-ben költséges | lassú visszajelzés | kézi CI; előre épített, hash-rögzített artefakt később |
| R7 | licenc: a TOST-1.0 6. szakasza és a GPL-3 kompatibilitás jogi értelmezése | G-USD-1 nem zárható | SB-G7: tulajdonosi döntés; a Pixar-védjegyeket nem használjuk, a nevet csak a licenc szerinti eredetjelzésre |
| R8 | a letöltött forrás hostile/hamis | beépített rossz kód | commit + SHA-256 + a letöltött fa csak külön könyvtárban, interpreter nem fut belőle (`-I`) |
| R9 | ~~az OTIO és a Pixar-szervezet repóinak státusza téves~~ | lezárva: a teljes lista megvan, az OTIO nem Pixar-repó | egyesített terv 16. fejezet |

## 15. Döntések (István)

| # | Kérdés | Ajánlás |
|---|---|---|
| **D-SB-1** | A minimális konfiguráció (4. fejezet) elfogadása: csak a oneTBB külső függőség | igen; a Boost/OpenSubdiv/MaterialX stb. a 11. fejezet szerint később, külön döntéssel |
| **D-SB-2** | oneTBB: A) saját, rögzített forrásbuild (`v2021.12.0`) vagy B) Ubuntu `libtbb-dev` 2022.3.0 | A |
| **D-SB-3** | CFA4-saját forrástükör és későbbi előre épített artefakt (SHA-256-tal) | forrástükör igen (opció), előre épített csak az S3 után, ha kell |
| **D-SB-4** | A címke-aláírás hitelesítése: István megadja/jóváhagyja a Pixar aláíró kulcs ujjlenyomatát | igen; addig „nem hitelesített” jelzéssel megy a pin |
| **D-SB-5** | Csomagolás: külön opcionális `cfa4-usd-worker` csomag (deb), saját modul (Flatpak) | igen |
| **D-SB-6** | Frissítési eljárás: csak új pin-PR; biztonsági javításnál gyorsított út | igen |
| **D-SB-7** | Az audit-fájl helye (`docs/plans/…-AUDIT.md` vagy `docs/audits/`) | `docs/plans/` (István szabálya: minden terv/audit ott) |
| **D-SB-8** | A Pixar-repók: most csak az OpenUSD; OpenSubdiv később; a többi nem; a teljes org-lista pótlása | igen |

## 16. Viszony más tervekhez

| Terv | Viszony |
|---|---|
| [`CFA4-OPENUSD-3D-001`](CFA4-OPENUSD-3D-001-1.0.md) | e terv a §7/§8 G-USD-1 **(b)** útját részletezi; a fázisok, kapuk és a §11 döntései nem változnak |
| [`CFA4-OPENUSD-3D-EXPORT-001`](CFA4-OPENUSD-3D-EXPORT-001-1.0.md) | az USD-export (U3b) az U2-től és e tervtől függ |
| `CFA4-RENDER-INTEGRATION-PLAN-001` | a worker C0 szerződése (U2) |
| `CFA4-SECURITY-001` | `crates/sandbox` profil; a fuzz-kapu itt kapcsolódik |
| `CFA4-DNEG-TECHNOLOGY-ADAPTATION-001` (N1, `workers/vdb`) | a külön-folyamatos worker mintája |
| [`OTIO-INTEGRATION-2026-10-24.md`](OTIO-INTEGRATION-2026-10-24.md) | az OTIO ott dől el, nem itt |

**Szabályfeszültség, amelyet jelzek:** a `docs/coordination.md` §2.11 szerint a terv a repóba PR-rel kerül. István szabálya (2026-11-27) szerint a tervet előbb **PR nélkül, .md fájlként** hagyja jóvá; a fájl a `docs/plans/` névtérben készült, de nincs commitolva/pusholva. Jóváhagyás után István utasítására kerülhet PR-be („Ready for review”, beolvasztás nélkül, „Gazda:” issue).

## 17. Változásnapló

| Verzió | Dátum | Változás |
|---|---|---|
| 0.1 | 2026-11-27 | Első javaslat: forrásbuild-beszerzési terv a G-USD-1 (b) úthoz, minimális USD-konfiguráció (csak oneTBB), eredet- és licencaudit, offline rögzített forrás, reprodukálható build, csomagolás, worker és fuzz-kapu, Pixar-repók leltára, kapuk, fázisok, kockázatok, döntések. |
