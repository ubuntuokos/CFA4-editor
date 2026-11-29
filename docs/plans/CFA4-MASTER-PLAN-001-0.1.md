# CFA4-MASTER-PLAN-001 – A CFA4 terveinek újraelemzése és összevont terve

**Állapot:** TERVEZET 0.1, **jóváhagyásra vár** (`docs/coordination.md` §2.10, §2.11). Amíg a tulajdonos
nem hagyja jóvá, ez a dokumentum csak javaslat: egyetlen meglévő tervet, döntést vagy szabályt sem
módosít, és fejlesztést nem indít.
**Dátum:** 2026-11-29 · **Alap:** `main` @ `39beee18` · **Kérte:** István (ubuntuokos), a „CFA4 Skills”
projektszálban („elemezd újra a CFA4 terveit és készítsd el az új tervet”) · **Készítette:** Claude.

**Mi ez és mi nem:** ez egy **összevont áttekintő terv**. Megmondja, hol tart a CFA4 a `VISION.md`
céljaihoz képest, mely tervek készek, elavultak, ütköznek vagy hiányoznak, és milyen sorrendben
érdemes folytatni. A részletes munka továbbra is a meglévő, jóváhagyott területi tervekben él
(`docs/plans/*`); ez a terv nem írja felül őket, hanem sorba rendezi és összeköti őket. Ha bármi
ellentmond a `VISION.md`-nek, a `VISION.md` az irányadó.

---

## 0. Összefoglaló

1. **A Qt6-felület szinte kész.** A `docs/qt-parity.md` 80 sorából 77 ✅, 3 🟡 (1.9 valódi asztalok,
   1.10 AppImage/Flatpak valódi gépen, 5.5 GPU-s képút). A `VISION.md` 6. pontjának első prioritása
   tehát néhány kézi ellenőrzésre és egy GPU-feladatra szűkült. Erre épül a legtöbb „Qt6 után” ütemezett
   terv (SCE P1–P7, FFmpeg-háttér R1, feliratozó F0, élő stúdió S1c).
2. **A CFA4-nek még nincs egyetlen kiadása sem.** Az F9 kiadási döntés 2026-10-23 óta HOLD; GitHub-kiadás
   csak az FFmpeg-előfordításokról van (`ffmpeg-9.0.2-cfa4-1`, `ffmpeg-9.1-cfa4-1`). A legnagyobb hiány
   nem egy funkció, hanem az **első, telepíthető, bizonyítékkal igazolt alfa-kiadás**.
3. **A munka szétterül.** 152 nyitott PR (a §2.6 határa 30), 448 nyitott issue, ebből 332 „Gazda:” issue,
   és ezek közül kb. 277 csak olyan PR-ra hivatkozik, amely már nincs nyitva. 2026-11-15 óta 597
   merge commit került a `main`-be. A tempó nagy, de a nyitott lánc és a takarítatlan issue-lista már
   lassítja a gazdát és a tulajdonost.
4. **A `VISION.md` 6. pontjának sorrendje és a tényleges munka eltér.** A 4. pont új területei
   (konvertálás → feliratozás → hangszerkesztés → szinkron → publikálás → 2D → 3D/VFX) közül a
   konvertálásnak, a hangszerkesztőnek és a szinkronnak **nincs terve a repóban**, a publikálás terve
   repón kívül van. Közben sok munka megy olyan területekre, amelyek a 6. pontban nem szerepelnek
   külön (DCP/IMF, AMWA AS-xx, DVD/Blu-ray, BacklotHub, ritka kodekek), egyenként jóváhagyott tervek alapján.
5. **Az összefoglaló dokumentumok elavultak.** A `ROADMAP.md` utolsó átnézése 2026-10-10 (45 crate-et ír,
   ma 147 van), a `docs/roadmap.md` 2026-11-12, a `docs/gaps.md` 2026-11-21; mindhárom még a Premiere-paritás
   szemszögéből és az egui-korszak számaival ír, a `VISION.md` több-alkalmazásos céljáról alig.
6. **Javaslat röviden:** öt fázis. **F0 rendrakás** (1 hét) → **F1 Qt6 lezárása és az egui eltávolítása**
   → **F2 első alfa-kiadás** → **F3 új területek a VISION sorrendjében** → **F4 mélység és paritás**,
   közben szigorú párhuzamos-munka korláttal a többi sávon (8. fejezet). A döntési pontok a 9. fejezetben.

---

## 1. Források és módszer

Elolvasva (a `main` @ `39beee18` állapotán): `VISION.md`, `AGENTS.md` (CFA4-szakasz), `CLAUDE.md`,
`docs/coordination.md`, `ROADMAP.md`, `docs/roadmap.md`, `docs/gaps.md` (fejezetcímek), `docs/qt-parity.md`,
`docs/plans/CFA4-QT6-FINISH-001.md`, `docs/audit/README.md`, `docs/audit/F9-RELEASE-DECISION-2026-10-23.md`,
a `docs/plans/` 107 fájljának állapotsora és a `docs/plans/backlothub/` 32 fájlja (létezés), valamint a
GitHubon az összes nyitott PR (152) és issue (448) címe, a nyitott PR-ok közül a terv- és ADR-fájlokat
módosítók fájllistája.

**Korlátok (ezek miatt egyes pontok „ellenőrizendő” jelölést kapnak):**

- A `plan/` mappa (karbantartói, helyi) ebben a munkamenetben nem elérhető.
- A `CFA4-AI_modules` és a `CFA4-sdk` repó ebben a munkamenetben nem olvasható; az MI-tervek
  (ADR 0008, ACS, MM-F1) állapota ezért csak a CFA4 repóbeli hivatkozásokból látszik.
- A „Gazda:” issue-k elavultságát a cím alapján becsültem (a címben hivatkozott PR-ok közül egy sincs
  nyitva). Lezárás előtt egyenként ellenőrizni kell (F0.1).
- A publikálási ellenőrző terve Claude-dokumentumban van (repón kívül), tartalmát itt nem dolgoztam fel.

---

## 2. Helyzetkép számokban (2026-11-29)

| Mérőszám | Érték | Forrás |
|---|---|---|
| Crate-ek | 147 | `ls crates` |
| Tervfájlok | 107 (`docs/plans/`) + 32 (`docs/plans/backlothub/`) | `ls` |
| ADR-ek a `main`-ben | 16 számozott (0001–0016) + 5 egyéb (F8, F10, 2 vázlat, render-index) | `docs/adr/` |
| Nyitott PR | 152 (17 piszkozat, 7 Dependabot) | GitHub |
| Nyitott issue | 448: 332 „Gazda:”, 116 egyéb (kodek- és formátum-utómunka) | GitHub |
| „Gazda:” issue, amelynek egyik hivatkozott PR-ja sincs nyitva | ~277 (becslés, F0.1) | GitHub, cím alapján |
| Merge commit a `main`-ben 2026-11-15 óta / 2026-11-22 óta | 597 / 450 | `git log --merges` |
| Qt6-paritás | 80 sor: 77 ✅, 3 🟡 | `docs/qt-parity.md` |
| CFA4-kiadás | nincs (F9: HOLD) | `docs/audit/F9-*`, GitHub releases |

---

## 3. A `VISION.md` céljai és a mai állapot

| VISION-terület | Állapot | Meglévő terv(ek) | Értékelés |
|---|---|---|---|
| **Qt6-felület** (6. pont, 1.) | 77/80 ✅ | `CFA4-QT6-FINISH-001` FINAL 1.4, ADR F8 | Lezárás előtt; a Q2, Q4.3 és Q5 van hátra |
| **Minden Ubuntu-változat** (6. pont, 2.) | CI-ben Xvfb + weston; valódi asztal még nincs | QT6-FINISH Q2 (első kör: KDE Plasma, Wayland + X11) | A tulajdonos kézi ellenőrzésére vár |
| **Vágás, Premiere-paritás** (6. pont, 3.) | széles (~86% breadth), a mélység ~56% (2026-10-10-i becslés) | `docs/gaps.md`, `docs/roadmap.md` B1–B7 | A számok elavultak; újramérés kell (G7 `cargo xtask parity` már létezik) |
| **Konvertálás** (Shutter Encoder, Videomass) | motor: export, sor, presetek, router megvan; **önálló kötegelt konvertáló munkaterület nincs** | ADR 0003 (források), ADR 0005 (háttérmotorok) | **Hiányzik a területi terv** |
| **Feliratozás** (Subtitle Edit) | caption-formátumok, Text panel megvan; feliratozó munkaterület nincs | `SUBTITLE-STUDIO-PLAN-001` FINAL 1.2 (D2: F0 a Qt6 után azonnal) | Indítható, amint az F1 kész |
| **Hangszerkesztés** (Audacity) | keverő, effektek, loudness megvan; hullámforma-szerkesztő munkaterület nincs | – | **Hiányzik a területi terv** |
| **Szinkronizálás** | TTS (Kokoro), átirat megvan; láncolt szinkron-munkafolyamat nincs | – | **Hiányzik a területi terv** |
| **Publikálás** | HLS/DASH export megvan; feltöltés, platformprofilok nincsenek | publikálási ellenőrző terve (Claude-dokumentum, repón kívül; P1: YouTube, Shorts, TikTok; P2: Reels, Facebook, X, LinkedIn, Kwai, podcast/broadcast; szüneteltetve a régiós platformdöntésig) | **A terv nincs a repóban** (§2.11 megsértése); VISION 8. pontja szerint nyitott döntés |
| **2D animáció** (Krita) | – | `CFA4-LINEART-001` (két lépcső, 2026-11-11) | Terv van, ütemezés nincs |
| **3D/VFX** | VFX-alapok, `cfa4-expr`, OpenUSD-előkészítés folyik | `CFA4-VFX-001` (jóváhagyott), `CFA4-OPENUSD-3D-001-0.1`, `CFA4-POINTCLOUD-001-0.1`, `CFA4-ARF-001-0.1`, `CFA4-EFFECTCHAIN-001-0.1`, `CFA4-VFX-CATALOG-001-0.1` | Öt terven „MÓDOSÍTÁS JÓVÁHAGYÁSRA VÁR” jelölés (4.3); a VISION 8. pontja szerint a mélység nyitott döntés |
| **Élő adás** (OBS-képességek) | S0, S1a, S1b kész; S1c (Qt6-munkaterület) a Qt6 után | `CFA4-LIVE-STUDIO-001` 1.5, ST 2110 1.1 | Rendben (D7a); a VISION 6. pontjának szövege a D7a-t még nem tükrözi |
| **MI** (helyi) | Whisper, Kokoro, Silero VAD, MI-mag (`cfa4-mi`), feladatsor | `CFA4-MEDIA-INTELLIGENCE-001` FINAL 2.0, `CFA4-AI-ORCHESTRATION-F2-001`, AI_modules ADR 0008 | Az AI_modules repót nem láttam (1. fejezet) |

---

## 4. A tervek állapota

### 4.1. Kész vagy lezárható

- `CFA4-RENDER-INTEGRATION-PLAN-001`: saját állapotsora szerint „LEFEDETT” (2026-11-21).
- `CFA4-ADAPTIVE-CAPABILITY-001-OSSZEVETES.md`: „LEZÁRVA” (2026-11-13).
- `CFA4-SMART-CUT-RENDER-R1`: a WP-09 validációs jelentés kész; az R2 viszi tovább.
- `CFA4-QT6-FINISH-001` Q1, Q1b (4.2, 4.14): a sorok ✅-ok, ezek a fázisok lezárhatók.
- A Qt6 előtti ADR F8 2–6. lépései a qt-parity szerint teljesültek; csak a 7. (csomagolás) van hátra.

**Javaslat:** a kész terveknél az állapotsorba „LEZÁRVA, ÉÉÉÉ-HH-NN” kerüljön, hogy a következő
munkamenet ne vegye fel újra (F0.4).

### 4.2. Elavult

| Dokumentum | Mi elavult | Javaslat |
|---|---|---|
| `ROADMAP.md` | 2026-10-10-i átnézés; 45 crate, 2 520 teszt, 268 PR; az egui a fő felület; csak a Premiere-paritás | Rövid „hol tartunk” oldal, amely erre a tervre és a területi tervekre mutat; a Premiere-számok egy dimenzióként maradnak (F0.5) |
| `docs/roadmap.md` | „Current focus” a B1–B7-re épül; a „Qt 6 után” táblában csak SCE és FFmpeg-R1 szerepel, holott az SCE P2a már folyik (jóváhagyva 2026-11-28) | A fókusz e terv F1–F3 fázisaira cserélve (F0.5) |
| `docs/gaps.md` | Premiere-szemszög; nem tud a Qt6-ról, a kiadás hiányáról és a VISION új területeiről | A rangsor kiegészítése a G-kiadás és a VISION-területek soraival (F0.5) |
| `docs/audit/README.md` (tartalomjegyzék) | Több újabb terv hiányzik belőle (pl. `CFA4-QT6-FINISH-001`, `CFA4-RULE-PERF-GATE-001`, `CFA4-NVDEC-CUARRAY-001`) | Kiegészítés (F0.5) |
| `SUBTITLE-STUDIO-PLAN-001-FINAL-1.1.md` | Az 1.2 váltotta fel | Állapotsorba „FELVÁLTVA: FINAL 1.2” (F0.4), nem törlés |
| `CFA4-TITLE-CREDITS-001-1.0.md` | Az 1.1 mellette van | Ugyanígy jelölni |
| `CFA4-FFMPEG-BACKEND-R1.md` és `…-R1-2026-10-27.md` | Két fájl ugyanarról; az egyik állapotkódos követő, a másik „javasolt terv” | Megjelölni, melyik az irányadó |
| `CFA4-ADAPTIVE-CAPABILITY-001-OSSZEVETES.md` és `…-osszevetes.md` | Két fájl, csak kis- és nagybetűben tér el a nevük, a tartalmuk különbözik (kis-nagybetűre érzéketlen fájlrendszeren ütközik) | Egy maradjon irányadónak, a másik átnevezve „felváltva” jelöléssel |
| `F9-RELEASE-DECISION` | 2026-10-23, újraellenőrzés 2026-11-08 óta nincs | Újraellenőrzés az F2 elején |

### 4.3. Jóváhagyásra váró tervmódosítások (a §2.10 szerint az érintett munka áll)

| Terv | Mi vár | Megjegyzés |
|---|---|---|
| `CFA4-VFX-CATALOG-001-0.1` | MÓD-1 | `CFA4-DNEG-VFX-EGYEZTETES-001` K-1, K-6, D-1 |
| `CFA4-EFFECTCHAIN-001-0.1` | MÓD-2 | K-2, K-10, D-2 |
| `CFA4-ARF-001-0.1` | MÓD-3 | K-3, K-7, K-9, D-3 |
| `CFA4-OPENUSD-3D-001-0.1` | MÓD-6 | K-3, K-4, K-5, D-4; **közben nyitott fejlesztési PR-ok:** #1552, #1578, #1608, #1785, #1787 (ellenőrizendő, hogy a MÓD-6 érinti-e őket) |
| `CFA4-POINTCLOUD-001-0.1` | MÓD-7 | K-3, K-7, D-3 |
| `CFA4-QT6-UI-ELEMZES-001-0.1` | a D-Q1…D-Q3-on kívüli rész | |
| `CFA4-SETTINGS-HW-005`, `-006` | TERVEZET 0.1 (#2000, #2002) | A G–K PR-ok már nyitva vannak rájuk építve (#2005, #2013, #2038, #2046, #2052): ellenőrizendő, hogy a fejlesztés jóváhagyott terv alapján fut-e |
| `CFA4-EXCLUSION-REGISTER-001` | #2010, döntési listával | |

### 4.4. Ütközések

1. **ADR-számütközés: két „ADR 0017”.** A #1932 `ADR-0017-rendszerszintu-komponensek.md`-t, a #1997
   `ADR-0017-context-budget.md`-t hoz. Javaslat: a korábbi PR (#1932) kapja a 0017-et, a #1997 a 0018-at;
   a sorszámot a gazda rögzíti beolvasztáskor (F0.3). Hosszabb távon: ADR-szám csak beolvasztáskor
   kerüljön a fájlnévbe, vagy egy `docs/adr/README.md` foglalási tábla.
2. **Nyitott PR-ok száma és a §2.6.** A szabály szerint 30 nyitott PR fölött új téma csak tulajdonosi
   kérésre indul; ma 152 van. A gyakorlatban szinte minden új téma tulajdonosi kérésre indul, így a
   határ nem fékez. Javaslat a 9. fejezetben (D3).
3. **Gyártófüggetlenség (VISION 2.4) a GPU-munkában.** Sok nyitott PR NVIDIA-specifikus (NVENC 13.1,
   NVDEC CUarray, GPU-INTEROP P1–P5). A `CFA4-GPU-INTEROP-001` terv maga is megnevezi a VA-API
   `vaExportSurfaceHandle` → DMA-BUF → wgpu utat mint gyártófüggetlen párt. Javaslat: a qt-parity 5.5
   sor csak akkor legyen ✅, ha a gyártófüggetlen (VA-API / Vulkan) út is kész és mérve van, nem csak
   az NVDEC-es (F1.3).
4. **A VISION 6. pontja és a tényleges munka.** A 4. pont sorrendje (konvertálás → feliratozás → …)
   ma nem vezérli a munkát; a kiadási formátumok (DCP, IMF, AMWA AS-02/03/07/10/11/12, DVD, Blu-ray)
   és a háttérrendszerek (BacklotHub, PostgreSQL-réteg, feladatsor) kapják a legtöbb PR-t. Ezek
   egyenként jóváhagyottak, tehát nem szabálysértés, de a VISION szerinti sorrendet nem követik.
   Ennek feloldása a tulajdonos döntése (D2).
5. **Terv repón kívül.** A publikálási ellenőrző terve Claude-dokumentumban van; a §2.11 szerint
   változatlan tartalommal a `docs/plans/` alá kell kerülnie (F0.6).

### 4.5. Hiányzó tervek

| Hiányzó terv | Miért kell | Javasolt azonosító |
|---|---|---|
| Kötegelt konvertáló (Shutter Encoder / Videomass képességei) | VISION 4. és 6. pont: a négy új terület közül az első | `CFA4-CONVERT-001` |
| Hangszerkesztő munkaterület (Audacity képességei) | VISION 4. pont | `CFA4-AUDIO-EDITOR-001` |
| Szinkron-munkafolyamat (átirat → fordítás → helyi hang → időzítés) | VISION 4. és 5. pont | `CFA4-DUBBING-001` |
| Publikálás (feltöltés + ellenőrző) | VISION 4. pont, 8. pont nyitott döntés | a meglévő terv átvitele, majd `CFA4-PUBLISH-001` |
| Első alfa-kiadás (mit tartalmaz, mi a kapu, hogyan mérjük) | Bizonyíték-elv (VISION 2.5), F9 HOLD feloldása | `CFA4-RELEASE-ALPHA-001` |
| Backlog-higiénia (issue- és PR-takarítás menete, WIP-korlát) | 4.4/2. pont | e terv F0 fázisa elég, külön terv nem kell |

---

## 5. Javasolt fázisok

Minden fázis végén van átvételi feltétel. A fázisok egymás után jönnek; a 8. fejezet sávjai közben
korlátozottan futhatnak.

### F0 – Rendrakás (kb. 1 hét)

Csak dokumentáció és gazda-munka, kódváltozás nincs.

1. **„Gazda:” issue-k takarítása.** Egy csak olvasó szkript listázza azokat a „Gazda:” issue-kat,
   amelyek minden hivatkozott PR-ja beolvadt vagy lezárult (ma kb. 277 jelölt). A listát a tulajdonos
   egyben jóváhagyja, a lezárást a gazda végzi `state_reason: completed`-del. Fejlesztő munkamenet
   nem zár le más issue-t.
2. **Nyitott PR-ok osztályozása.** A 152 PR négy csoportba: (a) kész, beolvasztható (köteg-PR-ba);
   (b) ütközik, frissítendő a saját munkamenetének; (c) 2026-11-20 előtti, gazdátlan (pl. #858,
   #886, #1091–#1094, #1124, #1125, #1167, #1173, #1287, #1330, #1452): a tulajdonos dönt, folytatja vagy
   lezárja; (d) piszkozat. Cél: 30 alá vinni a nyitott PR-ok számát.
3. **ADR 0017 ütközés** feloldása (4.4/1).
4. **Terv-állapotok rendbetétele:** a 4.1 kész és a 4.2 felváltott tervek állapotsorának frissítése
   (egy PR, csak állapotsorok).
5. **Összefoglaló dokumentumok frissítése:** `ROADMAP.md`, `docs/roadmap.md`, `docs/gaps.md`,
   `docs/audit/README.md` (4.2), e terv jóváhagyott változata alapján.
6. **A publikálási ellenőrző terv átvitele** változatlan tartalommal a `docs/plans/` alá (§2.11).
7. **Döntések a 4.3 jóváhagyásra váró módosításairól** (a tulajdonos).

**Átvétel:** a nyitott PR-ok száma ≤ 30; az elavult „Gazda:” issue-k lezárva; egy ADR-szám egy fájl;
a `ROADMAP.md` erre a tervre mutat; a 4.3 tételei eldöntve vagy tudatosan elhalasztva.

### F1 – A Qt6 lezárása és az egui eltávolítása

A `CFA4-QT6-FINISH-001` Q2, Q4.3 és Q5 fázisa, változatlanul; ez a terv csak a sorrendet rögzíti.

1. **1.9 – valódi asztal:** a Q2 ellenőrzőlistája a referenciagépen (Ubuntu Studio / KDE Plasma,
   Wayland és X11). Ez a tulajdonos kézi tesztje; a talált hibák külön PR-okban.
2. **1.10 – csomagok:** megépített AppImage és Flatpak ellenőrzése valódi Ubuntu 26.04 asztalon.
3. **5.5 – GPU-s képút:** a GPU-INTEROP lánc (#1999, #2032, #2037, #2071, #2081, #2083) beolvasztása
   sorrendben, **és** a VA-API DMA-BUF gyártófüggetlen pár (4.4/3), mérve a referenciagépen.
4. **Q5 – egui eltávolítása:** mindhárom sor ✅ után a tulajdonos kifejezett jóváhagyása, amely az
   ADR F8-ba kerül; utána `crates/ui-egui` és `apps/cfa4` eltávolítása a Q5 szerint.

**Átvétel:** a qt-parity mind a 80 sora ✅; az ADR F8-ban a tulajdonos jóváhagyása; az egui törölve.
**Ez a kapu oldja fel** a „Qt6 után” ütemezett terveket: SCE P1–P7, FFmpeg-háttér R1, feliratozó F0,
élő stúdió S1c, OpenFX/ASWF A2–A4 lépései.

### F2 – Első alfa-kiadás (`0.1.0-alpha`)

1. **`CFA4-RELEASE-ALPHA-001` terv** (új, jóváhagyandó): mi kerül bele (a Qt6-szerkesztő és az alfa-kapu
   hat munkafolyamata), mi marad rejtve vagy kísérleti kapcsoló mögött, és milyen bizonyíték kell.
2. **Az F9-kapuk újraellenőrzése** a mostani `main`-en: négy csomag (.deb, AppImage, Flatpak, tar.gz)
   ugyanarról a commitról, SHA256SUMS, tiszta telepítés és eltávolítás Kubuntu 26.04-en, függőség-audit.
3. **Az alfa-kapu megismétlése Ubuntu 26.04-en** (a `docs/roadmap.md` szerint macOS-en futott utoljára).
4. **Kiadás** a tulajdonos jóváhagyásával: GitHub-kiadás, előzetesként jelölve. Adománylink igen,
   fizetős elem nem (VISION 1. pont).

**Átvétel:** letölthető, telepíthető és eltávolítható CFA4-alfa, a kapuk bizonyítékával.

### F3 – Új területek a `VISION.md` 6. pontjának sorrendjében

Mindegyik terület: előbb terv (tulajdonosi jóváhagyással), utána fejlesztés. Egyszerre legfeljebb
**két** terület van fejlesztés alatt (D4).

| Sorrend | Terület | Kiinduló terv | Első lépés |
|---|---|---|---|
| 1 | Konvertálás | **új**: `CFA4-CONVERT-001` | felmérés: mi van meg a motorban (export, sor, router, presetek), mi kell a Shutter Encoder / Videomass képességeiből; a VISION 2. pont 7. alapelve szerint külön is indítható rész |
| 2 | Feliratozás | `SUBTITLE-STUDIO-PLAN-001` FINAL 1.2 | F0 indítása (a D2 szerint az F1 után azonnal) |
| 3 | Hangszerkesztés | **új**: `CFA4-AUDIO-EDITOR-001` | felmérés a meglévő keverő- és DSP-kódra építve |
| 4 | Szinkron | **új**: `CFA4-DUBBING-001` | a feliratozó és a TTS/átirat láncára épül |
| 5 | Publikálás | a meglévő ellenőrző-terv (F0.6) + `CFA4-PUBLISH-001` | a régiós platformlista tulajdonosi döntése (VISION 8. pont) |
| 6 | 2D animáció | `CFA4-LINEART-001` | ütemezés a jóváhagyott két lépcső szerint |
| 7 | 3D/VFX | `CFA4-VFX-001` + a 4.3 módosításai | a mélység döntése (VISION 8. pont) |

Az élő stúdió (S1c és tovább) a saját terve szerint halad, a D7a-val; ebbe a sorba nem kell beállítani.

### F4 – Mélység és paritás

A Premiere-paritás (B1–B7: `.prproj` import, 10 bites / 4:2:2 kameraanyag, fidelity-mérés, UI-hűség),
a Kdenlive-, Shotcut- és Venturi-paritás, a GPU-effektek és a lokalizáció. A számokat előbb újra kell
mérni (`cargo xtask parity`, G7), mert a `ROADMAP.md` becslései 2026-10-10-iek.

---

## 6. Ami nem változik

- A `VISION.md`, az `AGENTS.md` és a `docs/coordination.md` minden szabálya.
- Minden jóváhagyott területi terv tartalma és döntései. Ez a terv csak sorrendet és WIP-korlátot javasol;
  ha egy terv saját ütemezését érinti, az a 9. fejezet döntésével és a terv saját módosításával történik.
- A gazda szerepe: csak a tulajdonos hívására dolgozik, egyedül ő olvaszt be.

---

## 7. Kockázatok

| Kockázat | Hatás | Kezelés |
|---|---|---|
| A nyitott PR-ok tovább nőnek | ütközések, elavuló ágak, gazda-túlterhelés | F0.2, D3 (WIP-korlát) |
| Az 1.9 és 1.10 kézi tesztje csúszik | az egész F1–F3 lánc áll | a Q2 segédszkriptje rövidíti; a tulajdonos időpontot jelöl ki |
| Az egui eltávolítása rejtett függőséget tör | build- vagy tesztkiesés | Q5 szerint, `test_no_egui.py` és teljes CI |
| A kiadás licenc- vagy szabadalmi kérdésen akad el | F2 csúszik | `cfa4-restricted-extras` modell, `docs/licensing.md` §7; korai függőség-audit |
| Az új területi tervek túl nagyok | lassú indulás | mindegyik F0-felméréssel és szűk első lépcsővel indul |

---

## 8. Párhuzamos sávok és korlátjuk (javaslat)

Ezek a sávok a fázisok mellett is futhatnak, de **projektenként legfeljebb 3 nyitott PR**-ral (D3), és
a 30-as összhatár (§2.6) betartásával.

| Sáv | Mi fut tovább | Korlát az F2 kiadásig |
|---|---|---|
| Kodek-háttérlista (CB) | a jóváhagyott heti 2 tétel (2027-08-15-ig) | marad, de nyitott PR-ból egyszerre legfeljebb 3 |
| Kiadási formátumok (DCP/IMF, AMWA, DVD, Blu-ray, SCE) | a már nyitott láncok befejezése | új alfunkció csak a kiadás után (D5) |
| Hardveres gyorsítás | GPU-INTEROP (F1.3), NVENC/NVDEC 13.1 | NVIDIA-specifikus új funkció csak gyártófüggetlen párral (VISION 2.4) |
| BacklotHub, PostgreSQL-réteg, feladatsor | a jóváhagyott lépcsők | WIP-korlát |
| MI (`cfa4-mi`, orchestration, AI_modules) | a jóváhagyott fázisok | WIP-korlát |
| Élő stúdió | a motor- és hostoldal (D7a) | WIP-korlát |
| Biztonság (SECURITY-001), fuzz | folyamatosan | nincs korlát (az AGENTS.md §0 előbbre való) |
| Fejlesztői infrastruktúra (CTX, DEV-CONTEXT-MODE, SkillEvaluator) | a jóváhagyott fázisok | WIP-korlát |

---

## 9. Döntési pontok a tulajdonosnak

| # | Kérdés | Javaslat |
|---|---|---|
| D1 | Elfogadod-e ezt a tervet összevont, irányadó sorrendként (a VISION alatt, a területi tervek felett)? | igen |
| D2 | A VISION 6. pontjának sorrendje vezesse-e a munkát a kiadásig, és a kiadási formátumok (DCP, AMWA, DVD, Blu-ray) új alfunkciói várjanak-e az F2 utánig? | igen |
| D3 | Legyen-e projektenként legfeljebb 3 nyitott PR, és a 30-as összhatár fölött csak a már nyitott láncok folytatódjanak? | igen |
| D4 | Egyszerre legfeljebb két új VISION-terület legyen fejlesztés alatt (F3)? | igen |
| D5 | Az első alfa-kiadás az F1 után közvetlenül jöjjön, a meglévő képességekkel, mielőtt új területek indulnak? | igen |
| D6 | Az ADR 0017 ütközésnél a #1932 maradjon 0017, a #1997 legyen 0018? | igen |
| D7 | Lezárhatók-e egy jóváhagyással azok a „Gazda:” issue-k, amelyek minden PR-ja beolvadt vagy lezárult (F0.1 listája alapján)? | igen |
| D8 | A három hiányzó területi tervet (konvertálás, hangszerkesztő, szinkron) e sorrendben kérjük-e meg, egy-egy külön munkamenetben? | igen, a konvertálással kezdve |
| D9 | A publikálási ellenőrző tervét átvigyük-e most a repóba (szüneteltetett állapotjelzéssel), a régiós döntés előtt? | igen |

---

## 10. Ha jóváhagyod: a következő lépések

1. Ez a fájl FINAL 1.0 lesz (állapotsor és a döntések rögzítése), a `docs/audit/README.md`-be bekerül.
2. F0 elindul: a takarítólista (F0.1) és a PR-osztályozás (F0.2) elkészül, a gazdának „Gazda:” issue-ban.
3. A `ROADMAP.md` és a `docs/roadmap.md` frissítése külön PR-ban (F0.5).
4. A publikálási terv átvitele külön PR-ban (F0.6), ha a D9 igen.
5. A hiányzó területi tervek megrendelése a D8 szerint.

## Változásnapló

| Dátum | Változat | Változás |
|---|---|---|
| 2026-11-29 | 0.1 | Első tervezet: helyzetkép, tervállapotok, ütközések, hiányok, F0–F4 fázisok, D1–D9 |
