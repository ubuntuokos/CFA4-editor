# CFA4-SHADERS-001 – a CFA4 Shaders projekt terve

**Állapot:** fut – az 5. fejezet (hátralék H1–H8, T0) jóváhagyva, tulajdonos, 2026-12-12 („Mehet mind, ebben a sorrendben”; „jóváhagyom véglegesítsd és mehet a fejlesztés”). A 6. fejezet (shader-pack téma, SP1–SP2) jóváhagyva, tulajdonos, 2026-12-13 („jóváhagyom véglegesítsd és mehet a fejlesztés”).
**Projekt:** CFA4 Shaders – shader-, glitch-, datamosh- és effektértékelések és megvalósításuk (nem AI; az AI-ötletek a `docs/gaps.md` G12-be kerülnek).

Ez a fájl a projekt egyetlen tervfájlja (`AGENTS.md` R1.14b). Az 1–4. fejezet a korábbi négy tervfájl változatlan
tartalma (`CINEMA-SHADER-PACK-2026-10-26.md`, `GLITCH-EFFECT-REVIEW-2026-10-26.md`, `DATAMOSH-2026-11-15.md`,
`SHADERS-REPO-REVIEWS-2026-12-06.md`), csak a címszintek kerültek eggyel lejjebb.

## Fejezetek

1. Cinema Shader Pack funkciók – megvalósítási terv (2026-10-26)
2. Glitch-effect repók – értékelés (2026-10-26)
3. Valódi datamosh – terv (2026-11-15)
4. Repó-értékelések összefoglalója (2026-12-06)
5. Hátralék és folytatás (2026-12-12)
6. Shader-pack téma: a Cinema Shader Pack-funkciók bővítése (2026-12-13)
7. Cinema Shader Pack – frissítés-ellenőrzés (2026-12-13)
8. Változásnapló

## 1. Cinema Shader Pack funkciók a CFA4-ben – megvalósítási terv

Oct 26, 2026 · @Horváth H. István

### Összefoglaló

A javaslat: három új, saját kódú sztereó 3D effekt kerüljön a CFA4-be (Szemcsere, Sztereó → 2D, Sztereó parallaxis). A szemüveggel nézhető anaglif változatok kimaradnak. A Cinema Shader Pack 29 shaderéből 6 funkciója már megvan a CFA4-ben, 6-ot ez a három effekt fed le, a 8 anaglif shader kimarad, a maradék 9 pedig kiváltható, későbbre hagyható vagy lejátszási feladat.

- A Cinema Shader Pack kódja licencproblémák miatt nem másolható; csak a nyilvános matematika alapján, tiszta szobás módszerrel lehet újraírni.
- Az új effektek a meglévő `FxOp` mintát követik: CPU-s referencia, WGSL compute shader és paritásteszt.
- A becsült munka három effekt-PR és egy záró PR, nagyjából egy hét fejlesztés; az első PR a közös alap és a Szemcsere lehet.

### Licenc

A Cinema Shader Pack kódja nem vehető át a CFA4-be, mert a licence többet tilt, mint amit a GPL-3.0 megenged.

- A pack licence megtiltja bármely rész eladását és a reklámot, és ezek a feltételek a beépítő projektre is érvényesek maradnak. A GPL-3.0 7. pontja tiltja az ilyen további korlátozásokat, így a kettő nem fér össze.
- A CFA4 `docs/licensing.md` szabályzata szerint az ilyen kódot nem lehet átvenni; a megoldás az újraírás. A CFA4 fizetős részei (támogatás, kész csomagok) is ütnének az eladási tilalóval.

**Tiszta szobás szabály a megvalósításhoz:**

1. A HLSL fájlokat nem nyitjuk meg fejlesztés közben, és nem másolunk belőlük sem kódot, sem konstanst.
2. A funkciót a pack README-jében szereplő egysoros leírás alapján határozzuk meg.
3. A matematikát nyilvános forrásból vesszük (pl. Rec. 709 luma, bilineáris mintavétel), és a forrást a kód kommentjében megnevezzük.
4. Az új fájlok `GPL-3.0-or-later` SPDX fejlécet kapnak; a `docs/licensing.md` átvételi nyilvántartása üres marad, mert nincs átvett kód.

### Shaderenkénti leképezés

A 29 shaderből 6-nak már van megfelelője, 6-ot három új effekt fed le, a 8 anaglif shader kimarad, 9 pedig kiváltható, későbbre hagyható vagy lejátszási feladat.

| Cinema Shader Pack shader | Állapot a CFA4-ben | CFA4 megfelelő vagy teendő |
| --- | --- | --- |
| Gamma correction | Megvan | Gamma Correction effekt |
| HDR to SDR, HDR to SDR (vibrant) | Megvan | Automatikus BT.2390 tónusleépezés (`crates/color/src/transform.rs`) |
| HDR to SDR (S-Log) | Megvan | Log bemeneti színtér + tónusleépezés |
| Screen file (6 pontos geometria) | Részben megvan | Corner Pin (4 pont); a 6 pontos változat későbbi bővítés |
| Reframe | Megvan | Reframe / Auto Reframe |
| Flip eyes – OU/SBS (2 db) | Új effekt | **Szemcsere** |
| 3D to 2D – OU/SBS (2 db) | Új effekt | **Sztereó → 2D** |
| Parallax – OU/SBS (2 db) | Új effekt | **Sztereó parallaxis** |
| Anaglyph 3D – OU/SBS → piros-kék, piros-cián, piros-zöld, trioszkopikus (8 db) | Kihagyva | Szemüveggel nézhető, nem kell |
| Bottomizer | Kiváltható | Transform / Position egy preset-tel |
| Black bar filler | Utólag | Henger alakú torzítás; inkább vetítési eszköz |
| Spot correction | Utólag | Vászonfoltok javítása; vetítési eszköz |
| Dual projector convergence – OU/SBS (2 db) | Nem szerkesztői | Két projektor illesztése lejátszáskor |
| ScreenXizer – Cinerama/Cubemap (2 db) | Nem szerkesztői | Három vásznas vetítés |
| HDR to SDR + overexposure | Nem szerkesztői | Két projektoros HDR, SBS kimenettel |
| Resolution demo | Nem szükséges | Bemutató minta, nem effekt |

A „Nem szerkesztői” sorok a vetítő hardverhez igazodnak, nem a filmhez; ezeket a lejátszóban (pl. mpv GLSL shaderrel) érdemes megoldani, nem a CFA4 effektjei között.

### Hol kell módosítani a CFA4-ben

Egy új effekt öt helyen jelenik meg; a felület magától készül a paraméterdefiníciókból, külön UI-kód nem kell.

| Réteg | Fájl | Teendő |
| --- | --- | --- |
| Effektkatalógus (L1) | `crates/project/src/effect.rs`, `crates/project/src/effect/vfx.rs` | Új `video(...)` definíciók egy új „Stereoscopic 3D” kategóriában; a `frame_layout` választó (`FRAME_LAYOUTS`) újrahasználható az OU/SBS megadására |
| CPU referencia | `crates/render/src/gpufx.rs` | Új `FxOp` változatok, `eval` (paraméterek kiolvasása, korlátozása), `apply` (pixelművelet), `gpu_ok` |
| GPU shader | `crates/gpu/src/fx.wgsl`, `crates/gpu/src/fx.rs` | Új `OP_*` kódok (32-től), a `color_op`/fő ág kiegészítése, a `step(...)` paraméterbecsomagolás |
| Tesztek | `crates/gpu/src/fx_tests.rs`, `crates/render/src/vfx/tests.rs` | CPU–GPU paritásteszt, regressziós tesztek ellenséges értékekre |
| Fordítások | `crates/ui-egui/src/i18n/*.tsv` | Az effekt- és paraméternevek a meglévő nyelvekre |

A rétegszabály (`cargo xtask layers`) miatt az effektlogika nem függhet az egui-tól, ezért minden a `render` és `gpu` crate-be kerül. A Qt-felületen az új effektek akkor jelennek meg, amikor a Qt-port eljut az effektpanelig.

### Az új effektek

Mindhárom effekt OU (fent-lent) vagy SBS (egymás mellett) sztereó képet kap, és ugyanazzal a „Frame Layout” választóval adja meg az elrendezést, mint a VR-effektek. A számolás lineáris fényben, premultiplikált RGBA-n történik, ahogy a többi `FxOp`-nál.

**Közös mintavétel:** a kimenet (u, v) pontjához a bal szem SBS-nél a (u/2, v), a jobb a (0,5 + u/2, v) pontból jön; OU-nál (u, v/2) és (u, 0,5 + v/2). A mintavétel bilineáris, a meglévő `sample_bilinear` függvénnyel.

#### 1. Szemcsere

Felcseréli a bal és jobb nézetet. Egyetlen paramétere a Frame Layout. Ez tiszta pixelmásolás, mintavétel nélkül, így a CPU és a GPU eredménye bitre azonos.

#### 2. Sztereó → 2D

Az egyik nézetet megtartja, és teljes képméretre nyújtja.

| Paraméter | Értékek | Alapérték |
| --- | --- | --- |
| Frame Layout | Over/Under, Side by Side | Over/Under |
| Megtartott szem | bal, jobb | bal |

A „Fél-SBS/fél-OU” forrásnál a nyújtás helyreállítja a képarányt. Teljes szélességű SBS-nél a sorozat képméretét kell felére venni; ezt a leírásban jelezni kell.

#### 3. Sztereó parallaxis

A két nézetet ellentétes irányba tolja vízszintesen, hogy a kép a vászon elé vagy mögé kerüljön.

| Paraméter | Értékek | Alapérték |
| --- | --- | --- |
| Frame Layout | Over/Under, Side by Side | Over/Under |
| Eltolás | −50 … +50, a nézet szélességének ezrelékében, kulcskockázható | 0 |
| Szélek | átlátszó, szélső pixel ismétlése | átlátszó |

A bal nézet +d/2, a jobb −d/2 képpontot mozdul, és mindkét eltolás a saját nézetén belül marad, nem csúszik át a másikba. Az eltolás ezrelékben van megadva, ezért előnézeti felbontáson és exportban ugyanaz.

**Biztonság (AGENTS.md §0):** minden paraméter `eval`-ban korlátozva, nem véges értéknél `gpu_ok` hamis, páratlan vagy nulla képméretnél nincs osztás nullával vagy túlindexelés, `unwrap` és `[i]` indexelés nélkül.

### Tesztelés és minőségkapuk

Minden effekt akkor kész, ha a CPU és a GPU ugyanazt adja, és a CFA4 összes kapuja zöld.

- **Paritásteszt** (`crates/gpu/src/fx_tests.rs`): ugyanaz a tesztkép mindkét úton, csatornánkénti eltérés a meglévő tűrésen belül; a Szemcserénél pontos egyezés.
- **Ismert kimenet:** színes sávos OU/SBS tesztképen ellenőrizni, hogy kétszeri szemcsere az eredetit adja; és hogy 0 parallaxis változatlan képet ad.
- **Ellenséges értékek:** NaN és végtelen paraméter, 1×1 és páratlan méretű kép, szélső eltolás; egyik sem okozhat pánikot.
- **Tesztképek** ffmpeg-gel generálva a `target/fixtures/` mappába, média nem kerül a repóba.
- **Kapuk commit előtt:** `cargo xtask ci` (fmt, clippy `-D warnings`, `cargo test --workspace`, `xtask layers`, `xtask assets`, `xtask wasm`).
- **Vizuális ellenőrzés:** `cargo run -p cfa4 -- --control 9876`, majd `ui.screenshot` a vezérlőcsatornán.

### Ütemezés, kockázatok, nyitott kérdések

Három egymásra épülő effekt-PR és egy záró PR, mindegyik egy feladatazonosítóval, ahogy a CFA4 commitszabálya kéri. A becslések durvák, a kódbázis ismerete alapján.

1. **S1 – Közös alap és Szemcsere** (kb. 1 nap): „Stereoscopic 3D” kategória, közös nézetkezelő segédfüggvények CPU-n és WGSL-ben, Szemcsere effekt tesztekkel.
2. **S2 – Sztereó → 2D** (kb. 1 nap): bilineáris nyújtás, paritásteszt.
3. **S3 – Sztereó parallaxis** (1–2 nap): kulcskockázható eltolás, szélkezelés.
4. **Fordítások és dokumentáció** (kb. 1 nap): i18n TSV-k, `docs/gaps.md` frissítése.

**A döntések után hozzáadva:**

1. **S4 – 6 pontos geometriakorrekció** (2–3 nap): új effekt a Corner Pin mellé, a négy sarok mellett a felső és alsó él közepével, hajlított vásznakhoz. Saját kód: két kvadratikus Bézier-él közötti leképezés, CPU + WGSL, paritásteszt.
2. **S5 – Lejátszási shaderek mpv-hez** (3–5 nap): a CFA4-en kívül, külön mappában (pl. `packaging/mpv-shaders/`) saját GLSL user shaderek két projektor illesztéséhez, fekete sáv kitöltéshez, foltkorrekcióhoz és a háromvásznas torzításhoz. Ezek nem szerkesztőeffektek, a vetítéskor futnak.

**Kockázatok:**

- A `fx.wgsl` egyetlen nagy shader; az új ágak növelik a fordítási időt. Ha ez gond, a sztereó effektek külön `stereo.wgsl` pass-t kaphatnak, a `lut.wgsl` mintájára.
- A Qt-felület még nincs kész; addig az effektek az egui felületen, a CLI-n és a vezérlőcsatornán érhetők el.

**Nyitott kérdések:**

- [x] Kell-e a lejátszási oldali shadereknek (projektorkonvergencia, ScreenXizer) külön megoldás, pl. mpv-hez írt saját GLSL shaderek? Igen, kell (S5).
- [x] Kell-e a 6 pontos geometriakorrekció (Screen file) a Corner Pin mellé? Igen, kell (S4).
- [x] Melyik mérföldkővel induljunk, ha a terv elfogadásra kerül? Döntés: S1, folyamatban.

## 2. Glitch-effect repók a CFA4-hez

CFA4 · külső effektforrások · 2026-10-26

A [github.com/topics/glitch-effect](https://github.com/topics/glitch-effect?o=asc) téma mind a 86 repóját átnéztem: a GitHub keresés 86 találatot adott, mindet egy oldalon lekértem, 82-nek elolvastam a README-jét (4-nek nincs), a licencet a GitHub metaadataiból vettem, a legjobb jelölteknél a forrást és a harmadik féltől származó kódról szóló közleményeket is megnéztem. Az értékelés szempontja a CFA4 GPL-3.0-or-later licence, a Rust CPU-s effektmotor (`crates/render/src/vfx`, `transitions`) és a már meglévő effektek.

**86** repó · **9** kód átvehető · **30** csak ötlet · **45** nem releváns · **2** kerülendő

#### Mi van már meg a CFA4-ben, és mi hiányzik

**Megvan:** `rgb_split`, `vr_digital_glitch` (sáveltolás, színszétválás, scanline), a `glitch` és `vhs_damage` átmenet, `mosaic` (csak négyzetes), `noise`, `wave_warp`, `turbulent_displace`, `posterize_time`, `echo`, `kaleidoscope` (csak átmenetként), `typewriter`/`text_animator`.

**Hiányzik (a kódban nincs találat):** pixel sort, datamosh, bit crush / ordered dither, palettás dither (CGA, Game Boy), halftone, makroblokk-glitch, scanline jitter / tile jitter / screen jump, databend (JPEG-hiba imitáció), VHS mint önálló effekt (nem átmenet), slit scan, scramble/decode szövegeffekt, nem négyzetes pixelize formák (hatszög, kör, LED).

### Rangsor

#### 1. [koupypavel/glitchESP](https://github.com/koupypavel/glitchESP)

*MIT · C99 · kód átvehető · 22 effekt*

- **Tartalom:** ESP32 glitch-kamera, de az effektek platformfüggetlen, tiszta C-ben vannak: channel shift, scanline smear, bit crush (4×4 Bayer dither), blocks (makroblokk), wave, pixel sort, tracers, hue drift, kaleido, diffraction, drift, breathe, VHS, slit scan, databend, palette (7 paletta), squint, Van Gogh, dream, starburst, light trails, neon.
- **Miért ez az első:** A szerkezete szinte egy az egyben illik a CFA4-hez: minden effekt egy `apply()` függvény és egy paramétertábla, a véletlen seedelt és visszajátszható (seed, frame, salt), a pixel sort számlálós rendezés rekurzió nélkül, statikus pufferekkel. Ez közel áll a CFA4 „never crash” és determinisztikus renderelési szabályaihoz.
- **Licenc:** MIT, a THIRD_PARTY_NOTICES szerint az effektkódban nincs idegen kód (csak ötletek: ASDFPixelSort). C→Rust fordítással átvehető, MIT-fejléccel és regiszterbejegyzéssel.
- **Újdonság a CFA4-nek:** pixel sort, bit crush, blocks, databend, palette dither, VHS effekt, diffraction, light trails, starburst, neon. A channel shift, wave és drift már nagyrészt megvan.

#### 2. [QianMo/X-PostProcessing-Library](https://github.com/QianMo/X-PostProcessing-Library)

*MIT · HLSL (Unity) · kód átvehető · 3 569 ★*

- **Tartalom:** 17 glitch shader: Image Block v1–v4, Line Block, Analog Noise, Digital Stripe, RGB Split v1–v5, Scan Line Jitter, Screen Jump, Screen Shake, Tile Jitter, Wave Jitter. Mellette 9 pixelize forma (quad, LED, leaf, circle, diamond, sector, triangle, hexagon, hexagon grid), Sobel/Roberts/Scharr neon élkeresés, old TV vignetta, bleach bypass, technicolor.
- **Technológia:** Rövid, egyfázisú fragment shaderek; HLSL→WGSL vagy Rust CPU-ra gond nélkül átírhatók.
- **Licenc:** MIT („Copyright (C) 2020 QianMo”). Egyes shaderek a keijiro/KinoGlitch-re hivatkoznak; átvétel előtt azt a licencet is ellenőrizni kell.
- **Újdonság a CFA4-nek:** scanline/tile/wave jitter, screen jump, image block, a pixelize formák és a neon élkeresés. Az RGB split már megvan.

#### 3. Pixel sorting csoport

*MIT / EUPL-1.2 · kód átvehető*

- **Repók:** [Akascape/Pixelort](https://github.com/Akascape/Pixelort) (a satyarth/pixelsort 6 módja: random, edges, threshold, waves, file, none; maszk, szög), [RusticFlare/pixel-sorter](https://github.com/RusticFlare/pixel-sorter) (minták: vonal, kör, szinusz), [h43lb1t0/PixelSorter](https://github.com/h43lb1t0/PixelSorter) (maszkos), [PixelsorterApp](https://github.com/h43lb1t0/PixelsorterApp) (EUPL-1.2, GPL-3-mal kompatibilis).
- **Javaslat:** Egy „Pixel Sort” effekt a CFA4-ben: intervallum-módok a satyarth-féle logika szerint, rendezés a glitchESP számlálós rendezésével, maszk a CFA4 meglévő maszkrendszeréből. A CFA4-ben jelenleg nincs pixel sort.

#### 4. [supermosh](https://github.com/supermosh/supermosh.github.io) + [Datamosher-Pro](https://github.com/Akascape/Datamosher-Pro)

*GPL-3.0 / MIT · TS + ffmpeg.wasm / Python · ötlet, nagy munka*

- **Tartalom:** Valódi datamosh: I-frame-ek eldobása, P-frame-ek ismétlése, mozgásvektorok átvitele. A supermosh böngészőben csinálja ffmpeg.wasm-mal és mp4box-szal; a Datamosher-Pro 30+ módot ad ffmpeg-szkriptekkel.
- **CFA4-illeszkedés:** A supermosh GPL-3.0, tehát licencben rendben van, de ffmpeg-re épül, amit a CFA4 nem linkelhet. A CFA4 saját H.264 dekóderével viszont valódi datamosh készülhet (rossz referenciaképből dekódolás). Ez a leglátványosabb hiányzó glitch, de a legtöbb munka is.

#### 5. [robertdevore/scramble-decode](https://github.com/robertdevore/scramble-decode)

*MIT · JS · kód átvehető*

- **Tartalom:** Két szövegeffekt: scramble-decode (a szöveg balról jobbra áll össze zajkarakterekből) és glitch-pop (néhány vízszintes rántás és ferdítés). Minden frame a progress tiszta, seedelt függvénye.
- **CFA4-illeszkedés:** Pontosan ez kell a Tick-pontos, scrubolható szöveganimátorhoz. Kicsi, könnyen portolható. Rokon ötlet: [xfetch-cli/effects](https://github.com/xfetch-cli/effects) (Rust, MIT, decrypt/glitch).

#### 6. [TotallyNotChase/glitch-this](https://github.com/TotallyNotChase/glitch-this)

*MIT · Python · kód átvehető · 1 794 ★*

- **Tartalom:** ImageGlitcher-szerű algoritmus: vízszintes sáveltolás, csatornaeltolás, színeltolás, scanline, 0.1–10 közötti intenzitás, seed.
- **CFA4-illeszkedés:** Nagyrészt lefedi a `vr_digital_glitch` és a `glitch` átmenet. Hasznos, ha kell egy egygombos, nem VR-es „Glitch” videóeffekt.

#### 7. VHS/CRT kisebbek

*MIT / WTFPL · részben ötlet*

- **Repók:** [unity-vhs-screen-effect](https://github.com/fmihalcioiu/unity-vhs-screen-effect) (MIT, egy URP shader: RGB split, vándorló scanline, glitch-sáv, posterize), [UstymUkhman/video-glitch](https://github.com/UstymUkhman/video-glitch) (WTFPL, three.js shaderek; a shaderfájlokat nem tudtam egyenként megnyitni), [smyrgeorge/pyeffects](https://github.com/smyrgeorge/pyeffects) (MIT: Glitch, Pop Art duotone+halftone, Pixelate). Licenc nélküli ötletforrás: [non-npc/Video-Glitcher](https://github.com/non-npc/Video-Glitcher) (VHS tracking failure, vertical sync roll, TV reception, CMYK halftone).

#### Kizárva vagy óvatosan

- **naughtyduk/glitchGL:** kereskedelmi használatra fizetős kettős licenc, kód nem vehető át.
- **GPL-2.0 repók** (Glitch-FX-Processing, random-art, Repeatorus): a CFA4 nem vehet át GPL-2.0-only kódot, legfeljebb ötletet.
- **Licenc nélküli repók** (pl. Video-Glitcher, firaja/glitch, opkna/pxs, SlideToGlitch): csak ötletként.
- **blimpish-appendicitis915/GESTURE-FX:** véletlen nevű fiók, egy másik repó README-je letöltés-gombokkal átírva. Tipikus kártevő-csali, ne töltsd le.
- **Hang:** a quamplex/entropictron (GPL-3.0, C++) stutter/bitcrusher hangeffektje licencben kompatibilis, ha a CFA4 hang-glitchet is kapna.

### Mind a 86 repó

A sorrend a GitHub keresés sorrendje (csillag szerint). A licenc a GitHub metaadata; „nincs” = nincs LICENSE fájl.

| # | Repó | ★ | Nyelv | Licenc | Értékelés | Tartalom és CFA4-illeszkedés |
|---|---|---|---|---|---|---|
| 1 | [QianMo/X-PostProcessing-Library](https://github.com/QianMo/X-PostProcessing-Library) | 3569 | C# | MIT | Kód átvehető | Unity HLSL utófeldolgozó könyvtár: 17 glitch shader (Image/Line Block, Digital Stripe, Scan Line Jitter, Tile/Wave Jitter, Screen Jump, RGB Split v1–5), 9 pixelize forma, neon élkeresés, old TV vignetta. HLSL→WGSL könnyen átírható. |
| 2 | [TotallyNotChase/glitch-this](https://github.com/TotallyNotChase/glitch-this) | 1794 | Python | MIT | Kód átvehető | Python lib + CLI: ImageGlitcher-szerű sávos eltolás, csatornaeltolás, scanline, 0.1–10 intenzitás, seed. Rövid, jól portolható algoritmus. |
| 3 | [7PH/powerglitch](https://github.com/7PH/powerglitch) | 1498 | TypeScript | MIT | Nem releváns | CSS-animációs DOM-glitch weboldalakra, nem pixel-feldolgozás. |
| 4 | [Akascape/Datamosher-Pro](https://github.com/Akascape/Datamosher-Pro) | 479 | Python | MIT | Csak ötlet | Python GUI 30+ datamosh móddal, ffmpeg-re és külső szkriptekre épül; az ingyenes forrás egy zip a releases alatt. A módlista jó ötletforrás. |
| 5 | [supermosh/supermosh.github.io](https://github.com/supermosh/supermosh.github.io) | 379 | TypeScript | GPL-3.0 | Csak ötlet | Böngészős datamosh-szerkesztő (TS + ffmpeg.wasm + mp4box): valódi bitstream-szintű mosh. GPL-3.0, tehát licencben kompatibilis, de TS/ffmpeg, a CFA4-ben saját dekóderrel kell megírni. |
| 6 | [kherel/flutter_fun](https://github.com/kherel/flutter_fun) | 228 | Dart | nincs | Nem releváns | Flutter UI-kísérletek, egy glitch demóval; nincs licenc. |
| 7 | [7PH/react-powerglitch](https://github.com/7PH/react-powerglitch) | 164 | TypeScript | MIT | Nem releváns | A powerglitch React-csomagolója. |
| 8 | [metaory/glitcher-app](https://github.com/metaory/glitcher-app) | 112 | JavaScript | MIT | Csak ötlet | Szöveg/kép animált glitch SVG/WebM/GIF exporttal (MIT); SVG-szűrő alapú. |
| 9 | [naughtyduk/glitchGL](https://github.com/naughtyduk/glitchGL) | 99 | JavaScript | egyedi/ismeretlen | Kerülendő | WebGL glitch/CRT/pixelation, de kettős licenc: kereskedelmi használat fizetős. Kód nem vehető át. |
| 10 | [alexadam/glitch-studio](https://github.com/alexadam/glitch-studio) | 91 | JavaScript | MIT | Csak ötlet | PNG/JPEG kodek-paraméterek élő megbontása (databending). Ötlet: a CFA4 saját PNG/JPEG kódjával valódi codec-glitch. |
| 11 | [RusticFlare/pixel-sorter](https://github.com/RusticFlare/pixel-sorter) | 83 | Kotlin | MIT | Kód átvehető | Kotlin CLI pixel sorting mintákkal (lines, circles, sine stb.), satyarth/pixelsort ihlette. MIT. |
| 12 | [Akascape/FF-Dissolve-Glitch](https://github.com/Akascape/FF-Dissolve-Glitch) | 76 | Python | MIT | Csak ötlet | ffmpeg minterpolate-trükk GUI-val (mozgásinterpolációs glitch). Ötlet: optikai folyam hibáztatása. |
| 13 | [Akascape/Pixelort](https://github.com/Akascape/Pixelort) | 67 | Python | MIT | Kód átvehető | Pixel sorting GUI (satyarth/pixelsort, MIT): 6 mód (random, edges, threshold, waves, file, none), maszk, szög. |
| 14 | [venam/glitching_images](https://github.com/venam/glitching_images) | 55 | Python | nincs | Csak ötlet | Szkriptek és linkgyűjtemény a képglitchről; nincs licenc. |
| 15 | [sakalx/react-glitch-effect](https://github.com/sakalx/react-glitch-effect) | 54 | JavaScript | MIT | Nem releváns | React CSS/SVG komponensek (squiggly, clip). |
| 16 | [madlitch/MadPixelSort-Legacy](https://github.com/madlitch/MadPixelSort-Legacy) | 44 | Java | egyedi/ismeretlen | Csak ötlet | Processing pixel sort; licenc nem azonosítható (NOASSERTION). |
| 17 | [Akascape/Pure-Glitch](https://github.com/Akascape/Pure-Glitch) | 39 | Python | MIT | Csak ötlet | Bájtszintű képkorrupció GUI (tobloef/glitch-tool alapján). MIT. |
| 18 | [irshu355/Android-Glitch-Text-Effect](https://github.com/irshu355/Android-Glitch-Text-Effect) | 38 | Java | Apache-2.0 | Nem releváns | Android szövegnézet-rétegek eltolása. |
| 19 | [anartisticengineer/Glitch-FX-Processing-Version](https://github.com/anartisticengineer/Glitch-FX-Processing-Version) | 25 | Processing | GPL-2.0 | Csak ötlet | Processing: scramble, scanlines, warp, pixel burn, JPG degrade. GPL-2.0, ezért kód nem vehető át, csak ötlet. |
| 20 | [alexadam/random-art](https://github.com/alexadam/random-art) | 25 | JavaScript | GPL-2.0 | Nem releváns | Generatív absztrakt művészet, GPL-2.0. |
| 21 | [NyashniyVladya/RenPyGlitchs](https://github.com/NyashniyVladya/RenPyGlitchs) | 23 | Ren'Py | GPL-3.0 | Csak ötlet | Ren'Py glitch osztály (sávos eltolás), GPL-3.0. Kicsi, egyszerű. |
| 22 | [shubhamvernekar/SlideToGlitch](https://github.com/shubhamvernekar/SlideToGlitch) | 18 | Java | nincs | Csak ötlet | JPEG bájttömb-korrupció Androidon (snorpey/jpg-glitch ihlette); nincs licenc. |
| 23 | [Rashidov21/image-to-gif-glitch-effect-python](https://github.com/Rashidov21/image-to-gif-glitch-effect-python) | 18 | HTML | nincs | Nem releváns | Nincs README és licenc; egyszerű GIF-glitch. |
| 24 | [schollz/glitchlets](https://github.com/schollz/glitchlets) | 14 | Lua | MIT | Nem releváns | Audio glitch monome norns-ra (Lua). |
| 25 | [quamplex/entropictron](https://github.com/quamplex/entropictron) | 13 | C++ | GPL-3.0 | Csak ötlet | Audio: memória-glitch/stutter, bitcrusher, random gate (C++, GPL-3.0). Hangeffektnek kompatibilis, nem videó. |
| 26 | [Madhav52/CSS-Glitch-Effects](https://github.com/Madhav52/CSS-Glitch-Effects) | 12 | CSS | nincs | Nem releváns | CSS szöveganimáció. |
| 27 | [turborium/SortingPixels](https://github.com/turborium/SortingPixels) | 11 | Pascal | MIT | Csak ötlet | Lazarus/Pascal pixel sort (ASDFPixelSort ihlette), MIT. |
| 28 | [UstymUkhman/video-glitch](https://github.com/UstymUkhman/video-glitch) | 7 | JavaScript | WTFPL | Kód átvehető | WebGL/three.js videó-glitch shaderek, WTFPL (megengedő). A shaderfájlokat nem tudtam egyenként megnyitni. |
| 29 | [Amey-Thakur/GESTURE-FX](https://github.com/Amey-Thakur/GESTURE-FX) | 6 | TypeScript | MIT | Csak ötlet | Kézmozdulattal vezérelt kamera-effektek; cartoon shader bilaterális szűrővel. MIT. Glitch-része kicsi. |
| 30 | [kyu-suke/f_glitch](https://github.com/kyu-suke/f_glitch) | 6 | Dart | BSD-3-Clause | Nem releváns | Flutter kép-glitch widget (BSD-3), elavult. |
| 31 | [hsr88/cyber-toast-js](https://github.com/hsr88/cyber-toast-js) | 6 | JavaScript | nincs | Nem releváns | Értesítés-könyvtár glitch animációval. |
| 32 | [h43lb1t0/PixelsorterApp](https://github.com/h43lb1t0/PixelsorterApp) | 5 | C# | EUPL-1.2 | Csak ötlet | .NET MAUI pixel sort app (EUPL-1.2, ami GPL-3-mal kompatibilis); a mag egy külön C# lib. |
| 33 | [Saganaki22/Grids](https://github.com/Saganaki22/Grids) | 5 | HTML | MIT | Csak ötlet | Rácsalapú fotóeffektek böngészőben (kaleidoszkóp, tükör, cellánkénti örvény). MIT. |
| 34 | [Ivan-Corporation/glitch-text](https://github.com/Ivan-Corporation/glitch-text) | 4 | SCSS | MIT | Nem releváns | React szöveg-glitch. |
| 35 | [xfetch-cli/effects](https://github.com/xfetch-cli/effects) | 4 | Rust | MIT | Csak ötlet | Rust terminál-intro effektek (decrypt, glitch: scrambled flicker, sávok, kiesett sorok). MIT, szövegszintű. |
| 36 | [kirilenkobm/gleitzsch_legacy](https://github.com/kirilenkobm/gleitzsch_legacy) | 4 | Python | MIT | Csak ötlet | Képet MP3-ként tömörít és vissza (lame), így glitchel. MIT. Különleges ötlet, külső lame-mel. |
| 37 | [simdott/Repeatorus](https://github.com/simdott/Repeatorus) | 4 | C | GPL-2.0 | Nem releváns | LV2 audio stutter, GPL-2.0. |
| 38 | [simondemeule/Corruptor](https://github.com/simondemeule/Corruptor) | 3 | Java | egyedi/ismeretlen | Csak ötlet | Bitenkénti fájlkorrupció valószínűséggel és seeddel; licenc nem azonosítható. |
| 39 | [nicknamedelta/glitch-effect](https://github.com/nicknamedelta/glitch-effect) | 3 | SCSS | GPL-3.0 | Nem releváns | SCSS tanulmány. |
| 40 | [CandidDeer/poltergeist](https://github.com/CandidDeer/poltergeist) | 3 | CSS | nincs | Nem releváns | CSS glitch oldal. |
| 41 | [el-gringo-alto/audio-glitch](https://github.com/el-gringo-alto/audio-glitch) | 3 | Python | MIT | Csak ötlet | Sonification: kép audióeffekten át (sox). MIT. |
| 42 | [smyrgeorge/pyeffects](https://github.com/smyrgeorge/pyeffects) | 3 | Python | MIT | Kód átvehető | Python fotóeffektek videóanimációval: Glitch (csatorna, sávok, speckle, scanline), Pop Art (duotone+halftone), Night, Pixelate. MIT. |
| 43 | [Akascape/SuperModulation-Support](https://github.com/Akascape/SuperModulation-Support) | 2 | – | nincs | Nem releváns | Zárt alkalmazás support-repója. |
| 44 | [vihanpereraux/Spotify-Cover-Generator](https://github.com/vihanpereraux/Spotify-Cover-Generator) | 2 | HTML | MIT | Nem releváns | Borítógenerátor glitch-canvas libbel. |
| 45 | [KouseiMusic/Kawn](https://github.com/KouseiMusic/Kawn) | 2 | – | nincs | Nem releváns | Zárt macOS audio plugin. |
| 46 | [elangosaravanan21/GlitchTextView](https://github.com/elangosaravanan21/GlitchTextView) | 2 | Java | nincs | Nem releváns | Android szövegnézet. |
| 47 | [westerovs/Glitch.js](https://github.com/westerovs/Glitch.js) | 2 | JavaScript | nincs | Csak ötlet | Canvas: kép sávokra vágva szinuszosan animálva; nincs licenc. |
| 48 | [JlaPrs/glitch-text-effect](https://github.com/JlaPrs/glitch-text-effect) | 2 | JavaScript | GPL-3.0 | Nem releváns | SCSS szöveg-glitch. |
| 49 | [Super-Chama/WinXpGlitchTrail.js](https://github.com/Super-Chama/WinXpGlitchTrail.js) | 2 | JavaScript | nincs | Csak ötlet | Windows XP-s 'húzott ablak' nyom-effekt; nincs licenc. Ötlet: frame-trail. |
| 50 | [Isonimus/glitch-js](https://github.com/Isonimus/glitch-js) | 2 | TypeScript | MIT | Csak ötlet | TS DOM-glitch: RGB split, slice, scramble, CRT, hologram; SVG-szűrők. MIT. |
| 51 | [anartisticengineer/GlitchFX2](https://github.com/anartisticengineer/GlitchFX2) | 2 | Python | MIT | Csak ötlet | OpenCV Python glitch-szűrők (WIP). MIT. |
| 52 | [koupypavel/glitchESP](https://github.com/koupypavel/glitchESP) | 2 | C | MIT | Kód átvehető | ESP32 glitch-kamera, 22 effekt tiszta C99-ben, seedelt, ismételhető RNG-vel. Pixel sort, bit crush, blocks, databend, VHS, slit scan, palette dither, tracers, diffraction stb. MIT, harmadik féltől származó effektkód nincs benne. |
| 53 | [neomiannay/Vapor-Wave](https://github.com/neomiannay/Vapor-Wave) | 1 | JavaScript | nincs | Nem releváns | Three.js demo, nincs README és licenc. |
| 54 | [fmihalcioiu/unity-vhs-screen-effect](https://github.com/fmihalcioiu/unity-vhs-screen-effect) | 1 | ShaderLab | MIT | Kód átvehető | Egyetlen URP shader: RGB split, vándorló scanline, glitch-sáv, posterize. MIT, kicsi. |
| 55 | [ChaoticByte/glitch](https://github.com/ChaoticByte/glitch) | 1 | Python | MIT | Csak ötlet | Pillow-alapú pixel_sort, pixel_smear, channel_offset, led_screen. MIT, archivált. |
| 56 | [TythonSK/GameJam-TUKE2025](https://github.com/TythonSK/GameJam-TUKE2025) | 1 | C# | nincs | Nem releváns | Unity játék. |
| 57 | [Scayar/ScayCute](https://github.com/Scayar/ScayCute) | 1 | JavaScript | MIT | Nem releváns | Prank weboldal. |
| 58 | [h43lb1t0/PixelSorter](https://github.com/h43lb1t0/PixelSorter) | 1 | Python | MIT | Csak ötlet | Python pixel sort YOLOv8 szegmentációs maszkkal. MIT. |
| 59 | [ItsWanheda/SystemBreach-Preloader](https://github.com/ItsWanheda/SystemBreach-Preloader) | 1 | – | MIT | Nem releváns | CSS preloader. |
| 60 | [howard-dominic/RealityBender](https://github.com/howard-dominic/RealityBender) | 1 | – | MIT | Nem releváns | Terminál 'illúzió' CLI. |
| 61 | [non-npc/Video-Glitcher](https://github.com/non-npc/Video-Glitcher) | 1 | Python | nincs | Csak ötlet | Videószerkesztő 21 glitch-eseménnyel (VHS tracking failure, vertical sync roll, TV reception, CMYK halftone...). Nincs licenc, csak ötlet. |
| 62 | [fedekotek/Ascii-ui](https://github.com/fedekotek/Ascii-ui) | 1 | JavaScript | MIT | Nem releváns | ASCII design system. |
| 63 | [gitmylo/ImageCorruptor](https://github.com/gitmylo/ImageCorruptor) | 1 | C# | nincs | Nem releváns | Nincs README és licenc. |
| 64 | [PinedaVictor/Glitch-Landing-Page](https://github.com/PinedaVictor/Glitch-Landing-Page) | 1 | TypeScript | MIT | Nem releváns | React landing oldal. |
| 65 | [dinoy-raj/glitch_text](https://github.com/dinoy-raj/glitch_text) | 0 | C++ | MIT | Nem releváns | Flutter szöveg. |
| 66 | [robertdevore/scramble-decode](https://github.com/robertdevore/scramble-decode) | 0 | JavaScript | MIT | Kód átvehető | Determinisztikus scramble-decode és glitch-pop szövegeffekt, minden frame a progress tiszta függvénye. MIT, jól illik a CFA4 Tick-pontos szöveganimátoraihoz. |
| 67 | [SharkyRawr/pyglitch](https://github.com/SharkyRawr/pyglitch) | 0 | Python | egyedi/ismeretlen | Nem releváns | JPEG-glitch kísérlet, üres, archivált. |
| 68 | [Golobro/js-rgb-text-glitch](https://github.com/Golobro/js-rgb-text-glitch) | 0 | CSS | nincs | Nem releváns | CSS RGB szöveg. |
| 69 | [dnlzrgz/ascii-donut-pygame](https://github.com/dnlzrgz/ascii-donut-pygame) | 0 | Python | nincs | Nem releváns | ASCII fánk. |
| 70 | [ivgtr/glitch-image-web](https://github.com/ivgtr/glitch-image-web) | 0 | TypeScript | nincs | Csak ötlet | Egérrel festett R/G/B csatorna-sáveltolás. A README MIT-et ír, de LICENSE fájl nincs. |
| 71 | [webmaeistro/glitch-react-three-fiber-react-spring-bjerkcrew](https://github.com/webmaeistro/glitch-react-three-fiber-react-spring-bjerkcrew) | 0 | JavaScript | nincs | Nem releváns | Galéria-demo. |
| 72 | [stinmark/portfolio](https://github.com/stinmark/portfolio) | 0 | Svelte | nincs | Nem releváns | Portfólió. |
| 73 | [Jawsled/Pixelsort-GUI](https://github.com/Jawsled/Pixelsort-GUI) | 0 | Python | nincs | Nem releváns | Qt GUI a satyarth/pixelsort köré, saját algoritmus nélkül. |
| 74 | [remiblaze/FracturixRaw](https://github.com/remiblaze/FracturixRaw) | 0 | – | egyedi/ismeretlen | Nem releváns | Zárt audio plugin. |
| 75 | [remiblaze/ScatteritRaw](https://github.com/remiblaze/ScatteritRaw) | 0 | – | egyedi/ismeretlen | Nem releváns | Zárt audio plugin. |
| 76 | [erx4nz/Waf-Interface](https://github.com/erx4nz/Waf-Interface) | 0 | CSS | MIT | Nem releváns | WAF hibaoldal. |
| 77 | [MRThugh/ghostprint](https://github.com/MRThugh/ghostprint) | 0 | Python | MIT | Nem releváns | Python terminál-effektek. |
| 78 | [vonderklaas/glitch-effect](https://github.com/vonderklaas/glitch-effect) | 0 | CSS | nincs | Nem releváns | CSS keyframes. |
| 79 | [k1lgor/team-roaster](https://github.com/k1lgor/team-roaster) | 0 | SCSS | MIT | Nem releváns | Vue oldal. |
| 80 | [zaheers-dev-Lab/cybernetic-project](https://github.com/zaheers-dev-Lab/cybernetic-project) | 0 | HTML | MIT | Nem releváns | Weboldal. |
| 81 | [firaja/glitch](https://github.com/firaja/glitch) | 0 | HTML | nincs | Csak ötlet | Böngészős kép-glitch: kromatikus aberráció, VHS, scanline, zaj. Nincs licenc. |
| 82 | [opkna/pxs](https://github.com/opkna/pxs) | 0 | TypeScript | nincs | Csak ötlet | Pixel sort böngészőben WASM-mal (Go); nincs licenc. |
| 83 | [sumedhmhatre01/cyberpunk-login](https://github.com/sumedhmhatre01/cyberpunk-login) | 0 | CSS | MIT | Nem releváns | Login oldal. |
| 84 | [Wojtekb30/Image-noise-generator](https://github.com/Wojtekb30/Image-noise-generator) | 0 | Python | GPL-3.0 | Nem releváns | Zajgenerátor képre, GPL-3.0; a CFA4 noise effektje ezt lefedi. |
| 85 | [HMWCS/cyberpunk-nginx-landing](https://github.com/HMWCS/cyberpunk-nginx-landing) | 0 | CSS | MIT | Nem releváns | NGINX landing. |
| 86 | [blimpish-appendicitis915/GESTURE-FX](https://github.com/blimpish-appendicitis915/GESTURE-FX) | 0 | TypeScript | MIT | Kerülendő | Gyanús másolat: véletlen nevű fiók, a #29 GESTURE-FX README-je letöltés-gombokkal átírva. Tipikus kártevő-csali, ne töltsd le. |

## 3. Valódi datamosh a CFA4-ben – terv

Nov 14, 2026 · @Horváth H. István

### Összefoglaló

A javaslat: a CFA4 kapjon valódi, kodekszintű datamosh-t a saját H.264 kódolójával és dekóderével, egy **Datamosh** átmenetként és egy **Datamosh Bloom** effektként. Ez a glitch-értékelés utolsó, még hiányzó nem-AI tétele (4. hely: supermosh, Datamosher-Pro); ffmpeg nem kell hozzá.

- Valódi datamosh: a B klip mozgásvektorai és maradékjelei az A klip utolsó képét „húzzák szét”, mert a dekóder a B I-képkockája helyett az A képéből indul. Pixeleffekttel ez nem utánozható hitelesen.
- Minden forrásra működik, nem csak H.264-re: a CFA4 a két klip érintett képkockáit a saját `cfa4-h264enc` kódolójával újrakódolja (csak P-képkockák), és a saját `cfa4-h264` dekóderrel bontja ki.
- Becslés: öt lépés (DM0–DM4), kb. 6–9 munkanap. A kodek-crate-ekhez nem kell nyúlni: a trükk a csomagok sorrendjében van, nem a dekóderben.

**Döntés kell:** jóváhagyod-e a tervet így, és melyik mappába kerüljön (javaslat: Video Transitions ▸ Grunge & Distort és Video Effects ▸ Glitch).

### Működés

A datamosh az I-képkocka eltávolítása: a dekóder a B klip P-képkockáit egy idegen referenciaképre, az A klip utolsó képére alkalmazza. A CFA4-ben ez a kódoló és a dekóder módosítása nélkül megoldható.

1. A renderelő elkéri az átmenet tartományának képkockáit: A utolsó képét és B első *n* képét (B₀ … Bₙ), ugyanúgy, ahogy bármely átmenet.
2. B₀ … Bₙ kódolása a `cfa4-h264enc`-kel: IDR + csak P-képkockák (`bframes = 0`, `scenecut = false`, `keyint` > *n*, rögzített QP). A QP a „Maradék” paraméterből jön: alacsony QP-nél B többet átvesz, magasnál a mozgás dominál.
3. Ugyanazzal a beállítással egy másik kódoló az A utolsó képét kódolja egyetlen IDR-ként. Az SPS/PPS a két kódolóban azonos, és mindkét IDR `frame_num` értéke 0.
4. A dekóder ezt kapja: A IDR-je, majd B P-képkockái (P₁ … Pₙ). A P₁ az „előző IDR-re” hivatkozik, ami most A képe: A pixeljei B mozgásával mozdulnak, és B részletei fokozatosan beszivarognak.
5. A dekódolt képek RGBA-ra konvertálva lesznek az átmenet kimenetei, a végén áttűnéssel a tiszta B-be, hogy p = 1-nél pontosan B legyen.

A **Bloom** ugyanez egyetlen klipen: egy kiválasztott P-képkocka csomagja *k*-szor ismétlődik a folyamban, így ugyanaz a mozgás „kiváztatja” a képet (a klasszikus „P-frame duplication”). A `frame_num`-ot a csomag átírása nélkül úgy tartjuk helyesen, hogy minden ismétléshez újrakódolunk ugyanabból a képpárból (képkocka *t*-1 → *t*), és a dekódolt eredményt visszavezetjük referenciaként.

### Felület és menü

Mindkét elem az Effects panelről és így a CFA4 menüjéből is elérhető, a meglevő adatvezérelt fa szerint; külön UI-kód nem kell.

| Elem | Hely | Paraméterek |
| --- | --- | --- |
| Datamosh (átmenet) | Video Transitions ▸ Grunge & Distort | Maradék (QP, %), Mozgáserősítés (%, a P-képkockák ismétlése), Visszaállás (a végső áttűnés hossza, %), Blokkméret-előnézet (kódolási felbontás: ½, ¼) |
| Datamosh Bloom (effekt) | Video Effects ▸ Glitch | Kezdőkép (idő), Ismétlés (képkocka), Maradék (%), Feloldás (az eredeti kép visszatérése) |

A kódolás lassú (képkockánként egy teljes H.264 kódolás és dekódolás), ezért az eredmény a meglevő képkocka-gyorsítótárba kerül, a lejátszásban pedig az előnézeti felbontáson fut. Ezt a referenciagépen mérjük: a lejátszás és az export képidői más klipeknél nem változhatnak.

### Érintett crate-ek és szabályok

A munka a `cfa4-render` (L3) crate-ben és a projektdefiníciókban történik; a `cfa4-h264` és `cfa4-h264enc` (L0) változatlanul, függőségként kerül be, ami a rétegszabály szerint megengedett.

- `crates/project`: átmenet- és effektdefiníciók, `CFA4_OWN_TRANSITIONS`, mappa.
- `crates/render/src/transitions/mosh.rs` (új) és `crates/render/src/vfx/mosh.rs` (új): RGBA ↔ YUV 4:2:0 átalakítás, a két kódoló és a dekóder vezérlése, a csomagsorrend.
- `i18n/*.tsv`: a nevek és paraméterek mind a 32 nyelven.
- **Never crash (AGENTS.md §0):** minden kódoló- és dekóderhiba `Result`; hiba esetén az átmenet sima áttűnésre, az effekt az eredeti képre esik vissza, és a hibát naplózza. Páratlan és apró képméretnél párosra kiegészítés, a memória a képkockák számával korlátozva.
- **Licenc:** saját kód, a supermosh (GPL-3.0) és a Datamosher-Pro (MIT) csak ötletforrás, kódot nem veszünk át; az ffmpeg nem kell.
- **CodeRabbit:** nem kell, mert kodek-crate nem változik (docs/coordination.md §2.9).

### Lépések, tesztek, kockázatok

Minden lépés külön PR friss main-ből, egymás után.

1. **DM0 – bizonyítás** (1 nap): teszt a `cfa4-render`-ben, hogy az „idegen IDR + B P-képkockái” folyam a saját dekóderrel hiba nélkül dekódol, és az eredmény A-hoz közelebb indul, mint B-hez. Ha a kódoló SPS/PPS-e a két példányban nem azonos, itt derül ki.
2. **DM1 – Datamosh átmenet** (2–3 nap): definíció, render, gyorsítótár, a meglevő átmenet-tulajdonságtesztek (p = 0 pontosan A, p = 1 pontosan B, determinisztikus, NaN-mentes) és golden ujjlenyomat.
3. **DM2 – Datamosh Bloom effekt** (2 nap): ismétlés, feloldás, ellenséges paraméterek tesztje.
4. **DM3 – fordítások és dokumentáció** (½ nap): 32 katalógus, `docs/gaps.md` frissítése.
5. **DM4 – mérés** (½–1 nap): képidők a referenciagépen 1080p-n, előnézeti és teljes felbontáson.

**Kockázatok:**

- A kódoló még a P-képkockákban is választhat intra makroblokkot, ez „tisztább” moshot ad. Ha zavaró, a kódolónak egy „intra tiltása P-ben” kapcsoló kellene; ez már kodek-crate változás, ezért külön döntést kérnék rá.
- Sebesség: 1080p-n képkockánként több száz ms lehet; a gyorsítótár és az előnézeti felbontás kezeli.

**Nyitott kérdések:**

- [ ] Jóváhagyod-e a tervet így (DM0–DM4)?
- [ ] Megfelel-e a hely: Grunge & Distort (átmenet) és Glitch (effekt)?

## 4. CFA4 Shaders – repó-értékelések összefoglalója (2026-10-26 – 11-13)

**Állapot:** tervezet, jóváhagyásra (R1.14a). Jóváhagyás után változatlanul a CFA4-editor `docs/plans/` alá kerül.
**Miért:** az eredeti értékelések a régi tárolóhoz kötött artifactokban és munkajegyzetekben vannak. Ez az összefoglaló rögzíti, mit néztünk át, mi lett a döntés, és mi került be a CFA4-be. Ellenőrizve a CFA4-editor `main`-jén (`f57c0347`, 2026-12-06).
**Közös szabályok** (tulajdonosi döntések, 2026-10-26): minden effekt a menüből (Effects panel) érhető el; az AI-alapú ötletek az AI-tervbe kerülnek (`docs/gaps.md` G12), a nem-AI tételek sorban elkészülnek; idegen kódot csak GPL-3-kompatibilis licenccel, egyébként tiszta szobás újraírással.

Külön fejezetben: Cinema Shader Pack (1. fejezet), glitch-effect (2. fejezet), datamosh (3. fejezet).

### 1. Áttekintés

| Forrás | Mit néztünk | Döntés | Ami bekerült a CFA4-be | AI-tétel (G12) |
|---|---|---|---|---|
| VoidXH/Cinema-Shader-Pack | 29 MPC-HC HLSL shader | licence nem GPL-kompatibilis: tiszta szobás újraírás; anaglif kimarad | S1–S5: Szemcsere, Sztereó → 2D, Sztereó parallaxis, Six-Point Pin, 4 mpv GLSL shader (`packaging/mpv-shaders/`) | – |
| github.com/topics/glitch-effect | 86 repó | saját Glitch-csomag (glitchESP, X-PostProcessing alapján), valódi datamosh saját H.264-gyel | bit crush, blocks, databend, VHS, scanline és tile jitter (CPU + WGSL), Scramble szövegeffekt, alakos Pixelate, Datamosh átmenet, Datamosh Bloom, „Clean Blocks” kapcsoló | alanyra maszkolt glitch, ütemre szinkron glitch |
| github.com/topics/visual-effects | a 20 kiemelt repó | „Creative Looks” csomag saját kóddal (noisemaker, vfx-js ötletek alapján) | Film Grain, Halftone, Dither, CRT, Oil Paint (Kuwahara), Pixel Sort | – |
| github.com/topics/explainer-videos | 26 repó | easing-, kamera- és papíreffektek saját kóddal (lumina, papercut-explainer ötletek) | easing presetek, Film Gate, Particles, Keyhole és Burn Away átmenet, olvashatósági ellenőrzés, Camera Shake, Rack Focus, Spotlight preset, Tear Away és Stamp Cut átmenet | karaoke szókiemelés (Word Highlight) |
| github.com/topics/marketing-video | 22 repó | nincs átvehető kód, csak munkafolyamat-ötletek | ütem-markerek, közösségi safe zone-ok, közösségi kimeneti csomag, Auto Reframe parancs, kiadás előtti ellenőrzés, tömeges változatok táblázatból, szöveganimátorok (`docs/marketing-tools.md`) | promó első vágás, AI-átnézés, felvételválogatás, generált B-roll, állókép-animálás |
| EffectsSDK/video-effects-sdk-web | zárt, fizetős web-SDK | semmi nem vehető át, csak ötletek | Skin Smoothing, Low Light, Auto Color/Contrast/Levels, Temporal Denoise, PiP-sarok és Split Screen presetek | portré-világítás, átlátszó/képernyő háttér, arckövető Auto Reframe, 3D avatar, SGZ low light |
| Dathinel/rodaje-transiciones | 45 CC0 átmenet-preset | csak paraméterpresetek hasznosak | átlós Slide, negatív zoomos Motion Camera, Grunge Feather | – |
| zzkt/slitscan | GPL-3.0 Racket + ffmpeg szkript | nincs átvehető algoritmus, natív újraírás | Slit Scan effekt (Video Effects ▸ Time) | – |
| mdaemon-technologies/video-effects | LGPL-2.1 böngészős háttérelmosás | a lényeg a szegmentáló modell | – | háttérelmosás/-csere (Robust Video Matting, MODNet) |
| Anil-matcha/Video-to-Audio-API | licenc nélküli, zárt felhős API | semmi nem vehető át; a háttérmodell (MMAudio) súlyai CC BY-NC | – | AI foley, parkolva (CFA4-AI_modules `docs/plans/CFA4-AI-FOLEY-MMAUDIO-2026-10-26.md`) |

### 2. Kerülendő források (mindegyik értékelésből)

- Licenc miatt: glitchGL (fizetős kettős licenc), GPL-2.0-only repók, licenc nélküli repók (csak ötletnek), noisemaker `tunnel` effektje (CC BY-NC-SA), VisionDepth3D (zárt EULA), Remotion (fizetős céges licenc), jeffs_math_explainer_videos (licenc-kiegészítés).
- Biztonság miatt (valószínű kártevő-csali): blimpish-appendicitis915/GESTURE-FX, Vyond-Opti-Community repók, Westleighinauspicious5506/agent-skill-remotion-motion-graphics, creekperfumerhike/VideoScribe-Pro.

### 3. Állapot

Mindegyik értékelés nem-AI tétele bent van a `main`-ben, és a menüből elérhető (`crates/project/src/effect.rs`: `every_effect_is_in_a_folder_the_effects_panel_shows`). Nyitott csak az AI-terv (G12) és a halasztott fizikai teszt (DM4, `docs/development/deferred-physical-tests.md`).

### Jóváhagyásra

- Megfelel-e így, és kerülhet-e változatlanul a CFA4-editor `docs/plans/` alá? (Jóváhagyva 2026-12-06; most a 4. fejezet.)

## 5. CFA4 Shaders – hátralék és javasolt folytatás (2026-12-12)

**Állapot:** jóváhagyva, tulajdonos, 2026-12-12 („Mehet mind, ebben a sorrendben”; „jóváhagyom véglegesítsd és mehet a fejlesztés”).
**Ellenőrizve:** CFA4-editor `main` `fc879c54` (2026-12-12), `crates/project/src/effect.rs`, `effect/vfx.rs`, `vtransition.rs`, `packaging/mpv-shaders/`.

### 1. A jóváhagyott tervek állapota: kész

A projekt négy terve (`docs/plans/CINEMA-SHADER-PACK-2026-10-26.md`, `GLITCH-EFFECT-REVIEW-2026-10-26.md`,
`DATAMOSH-2026-11-15.md`, `SHADERS-REPO-REVIEWS-2026-12-06.md`) minden **jóváhagyott** tétele a `main`-ben van, és a menüből
(Effects panel) elérhető; a Qt6 GUI Effects panelje a motor katalógusából épül, így ott is megjelennek.

- Cinema Shader Pack S1–S5: Swap Eyes, Stereo to 2D, Stereo Parallax, Six-Point Pin, 4 mpv GLSL shader.
- Glitch: Bit Crush, Block Glitch, Databend, VHS, Scan Line Jitter, Tile Jitter (CPU + WGSL), Pixelate alakokkal, Scramble szövegeffekt, Datamosh átmenet, Datamosh Bloom, Clean Blocks.
- Creative Looks, explainer-, marketing-, EffectsSDK-, rodaje-, slitscan-tételek: mind bent.
- Nyitott: DM4 referenciagépes mérés (már a halasztott fizikai tesztek listáján).

### 2. Hátralék: az értékelésekben „újdonságként” felsorolt, de még nem választott tételek

Ezek az értékelésekben szerepeltek, de az akkori döntés („saját Glitch-csomag”, „Creative Looks”) nem vette fel őket. A
„semmi nem maradhat ki” szabály (2026-11-13) szerint most pótolnám őket. Mindegyik nem AI-alapú, saját kód (MIT-forrásnál
port fejléccel és átvett-kód sorral, licenc nélküli forrásnál csak ötlet, tiszta szobás újraírás), CPU-referencia + WGSL +
paritásteszt, 32 nyelvű i18n, menüből elérhető. Egy sor = egy PR, friss `main`-ből, ebben a sorrendben.

| # | Tétel | Effektek | Menühely | Forrás (licenc) |
|---|---|---|---|---|
| H1 | Glitch II | Screen Jump, Wave Jitter, Line Block, Analog Noise, Digital Stripe | Video Effects ▸ Glitch | X-PostProcessing-Library (MIT); a KinoGlitch-re hivatkozó shadereknél annak licencét előbb ellenőrzöm |
| H2 | Analóg TV-hibák | Vertical Sync Roll, TV Reception (szellemkép + zaj), Old TV (vignetta, zaj, villódzás) | Video Effects ▸ Glitch | Video-Glitcher (licenc nélküli: csak ötlet), XPL Old TV (MIT) |
| H3 | Fényeffektek | Starburst, Diffraction, Light Trails, Neon (élre ültetett izzás), Hue Drift | Video Effects ▸ Creative Looks | glitchESP (MIT) |
| H4 | Egygombos effektek | Glitch (videóeffekt: sáveltolás + csatornaeltolás + scanline, seed), Kaleidoscope (videóeffekt; most csak átmenet) | Glitch / Distort | glitch-this (MIT), saját |
| H5 | Színeffektek | Duotone, Gradient Map, Night Vision | Creative Looks | vfx-js (MIT), pyeffects Pop Art (MIT), UnityVisualizations (Apache-2.0) |
| H6 | Glitch Pop szövegeffekt | a Scramble mellé a szöveganimátorba: rövid vízszintes rántás és ferdítés, seedelt | Text animátor | scramble-decode (MIT) |
| H7 | Hang-glitch | Stutter, Bitcrusher hangeffekt | Audio Effects ▸ (új „Glitch” mappa) | entropictron (GPL-3.0, csak ötlet; saját kód) |
| H8 | Bottomizer preset | Transform-preset: a kép alulra igazítva, felül hely a feliratnak | Presets | Cinema Shader Pack „kiváltható” sora |

**Nem javaslom külön** (a meglévő effekt lefedi, ezt a forráskód újbóli megnyitása nélkül, a nevek alapján ítélem meg):
glitchESP Tracers (≈ Echo), Dream (≈ Glow Blur), Breathe / Squint / Van Gogh (≈ Transform-animáció, Blur, Oil Paint);
XPL Screen Shake (≈ Camera Shake), Image Block (≈ Block Glitch), Neon élkeresés (≈ Find Edges + Edge Glow), Bleach
Bypass (megvan), Technicolor (≈ Lumetri preset). Ha ezek közül valamelyiket mégis külön effektként kéred, H3/H5-be teszem.

### 3. Rend és szabályok

- **Tervfájl (R1.14b, #522):** a négy tervfájl „összevonandó”. Javaslat: egy projektfájl, `docs/plans/CFA4-SHADERS-001.md`
  (új projektsor, ehhez kell a jóváhagyásod), fejezetei a négy régi terv változatlanul + ez a hátralék + Változásnapló;
  a régi fájlok törlődnek a jegyzékből. Ez az első PR (T0), csak doksi.
- **Ütközés:** az FFmpeg 9.1 kodekszál fájljait (`crates/ffmpeg`, kodek crate-ek) nem érintem. A közös fájlokba
  (`effect.rs`, `vfx.rs`, `fx.wgsl`, `i18n/*.tsv`) csak saját sorokat adok, egymás után, nem párhuzamosan.
- **Nyitott PR-ok:** most 77 nyitott PR van (R1.11 küszöb: 30); a munkát a kifejezett kérésedre indítanám.
- **Fizikai teszt:** a referenciagépes teljesítménymérést (1080p/4K, CPU és GPU) minden tételnél a
  `docs/development/deferred-physical-tests.md` listára veszem.
- Minden PR kész állapotban „Ready for review”, a leírásban „kész, beolvasztásra vár”, és „Gazda: …” issue.

### Jóváhagyásra

1. Mehet-e a H1–H8 sor ebben a sorrendben (vagy mit hagyjak ki / tegyek előre)?
2. Mehet-e a T0: a négy terv összevonása az új `CFA4-SHADERS-001.md` projektfájlba?

## 6. Shader-pack téma: a Cinema Shader Pack-funkciók bővítése (2026-12-13)

**Kérés (István, 2026-12-13):** a <https://github.com/topics/shader-pack> repói közül azok kiválasztása, amelyekkel a
Cinema Shader Pack képességei, funkciói érdemben bővíthetők, és terv hozzá.

### 1. Kiindulópont

- **Cinema Shader Pack upstream:** 2024-04-27 óta nincs változás (fej `37a0b0c`, egyetlen ág, címke és kiadás nincs,
  licenc változatlan). Az 1. fejezet S1–S5 munkája érvényes, nem kell módosítani.
- **A Cinema Shader Pack-funkciókör a CFA4-ben:** sztereó 3D (Swap Eyes, Stereo to 2D, Stereo Parallax), geometria
  (Corner Pin, Six-Point Pin), HDR → SDR (csak a színkezelés automatikus BT.2390 tónusleképezése), Gamma, Reframe,
  vetítési mpv shaderek (projektorkonvergencia, fekete sáv kitöltés, foltkorrekció, ScreenXizer), Bottomizer (H8).
- **Hiány a csomaghoz képest:** a Cinema Shader Packnak négy HDR → SDR változata van (alap, „vibrant”, túlexponálás,
  S-Log), a CFA4-ben csak egy, nem választható görbe van, és nincs önálló, klipre tehető tónusleképező effekt. A
  vetítési oldalon nincs élesítés, amely felskálázott (2K → 4K) képnél nem csenget és nem vág le.

### 2. A téma 13 repója

A GitHub keresés (`topic:shader-pack`) 13 repót ad. Szinte mind Minecraft-játékshader; a legtöbb effektjük mélységi
pufferre (depth), normálra vagy a játék fényforrásaira épül, ami videón nincs. Csak a kép alapján dolgozó
utófeldolgozó lépések vihetők át.

| # | Repó | Licenc | Mi ez | Döntés |
|---|---|---|---|---|
| 1 | [Salt-555/SaltVanillaPlusShader](https://github.com/Salt-555/SaltVanillaPlusShader) | MIT | WGSL, Horizon; ACES- és AgX-tónusgörbe | **Felhasználva (SP1):** az ACES-illesztés ötlete. Az AgX-polinom forrása („Minimal AgX”) bizonytalan licencű, nem vesszük át |
| 2 | [stealer0002/lumora](https://github.com/stealer0002/lumora) | MIT | WGSL, Horizon; puha filmes görbe: csatornánkénti és világosság szerinti leképezés keverése (színtartó csúcsfények) | **Felhasználva (SP1):** port fejléccel és átvett-kód sorral |
| 3 | [Perdume/meridian-shaders](https://github.com/Perdume/meridian-shaders) | MIT | WGSL, Horizon; kontrasztadaptív élesítés (AMD CAS ötlete), ACES, színhőmérséklet, vignetta, szemcse | **Felhasználva (SP2):** az adaptív élesítés. A többi megvan a CFA4-ben |
| 4 | [hildlabs/horizon-shaders](https://github.com/hildlabs/horizon-shaders) | MIT | WGSL, Horizon; bloom, napsugarak, lencsecsillogás, vignetta | Nem kell: Glow, Volumetric Rays, Lens Flare, Glint, Vignette megvan; a napsugár mélységet használ |
| 5 | [VEKIIXX/KEFS-SIMPLICITY-SHADER](https://github.com/VEKIIXX/KEFS-SIMPLICITY-SHADER) | saját („Licença Aberta…”), nem szabványos | WGSL; körvonal, grade | Kizárva: bizonytalan licenc (R4.3), a körvonal mélységre épül |
| 6 | [Stink-O/orbital-laser](https://github.com/Stink-O/orbital-laser) | MIT | játékmod, világtorzító shaderek | Nem releváns: a torzítások a játék geometriáját mozgatják, nem a képet |
| 7 | [d0mkaaa/solstice](https://github.com/d0mkaaa/solstice) | „All rights reserved” | GLSL, OptiFine/Iris | Kizárva: zárt (R3.2) |
| 8 | [Eldeston/ESTN-Shaders](https://github.com/Eldeston/ESTN-Shaders) | GPL-3.0-or-later | HLSL, Bedrock; ég, csillagok, víz | Nem releváns: világrenderelés, nem képfeldolgozás |
| 9 | [Maseshi/Comoji](https://github.com/Maseshi/Comoji) | MIT | Bedrock erőforráscsomag | Nem releváns |
| 10 | [DZXH-TX/LocaleSmith](https://github.com/DZXH-TX/LocaleSmith) | Apache-2.0 | MI-alapú modfordító (Windows) | Nem releváns (és MI) |
| 11 | [StitchPatronStation/Minecraft-Shader-Pack-Mod-Loader](https://github.com/StitchPatronStation/Minecraft-Shader-Pack-Mod-Loader) | nincs | Windows-indító | Kerülendő: licenc nélküli, bináris telepítő jellegű |
| 12 | [noombook/MINECRAFT-SHADERS-Free](https://github.com/noombook/MINECRAFT-SHADERS-Free) | nincs | „automatikus telepítő” | Kerülendő: licenc nélküli telepítő, gyanús |
| 13 | [IntersectScholar/Forever-Skies-…](https://github.com/IntersectScholar/Forever-Skies-Shader-Pack-Speedrun-Timer-Camera-Control-Fram) | nincs | játékidőzítő | Kerülendő: licenc nélküli, nem releváns |

**Ami végig nem vihető át videóra:** árnyék, SSAO/GTAO, globális megvilágítás, mélységélesség és mozgási elmosás
mélységből, TAA, köd, víz, felhők. A CFA4-ben már meglévő megfelelők miatt nem javaslom: bloom (Glow), napsugár
(Volumetric Rays), lencsecsillogás (Lens Flare, Glint), vignetta, filmszemcse, színhőmérséklet, kromatikus aberráció
(RGB Split), éjszakai kék eltolás (Lumetri „Day for night” preset), FXAA (videón nincs lépcsős él).

### 3. Javasolt tételek

Mindegyik saját kód, CPU-referencia + WGSL + paritásteszt, 32 nyelvű i18n, menüből elérhető, egy tétel = egy PR friss
`main`-ből, „Ready for review” + „Gazda: …” issue. MIT-forrásból portolt résznél megmarad a fejléc, és ugyanabban a
commitban sor kerül az átvett-kód nyilvántartásba (R3.1).

#### SP1 – Tone Map (HDR → SDR) effekt

- **Menü:** Video Effects ▸ Color Correction ▸ Tone Map. Effektazonosító: `tone_map` (`CFA4_OWN`).
- **Mit tud:** a klipre tehető, választható görbéjű tónusleképezés, a Cinema Shader Pack HDR → SDR változatainak
  megfelelője:
  - *Curve:* BT.2390 (a meglévő `cfa4_color::bt2390_eetf` hívásával, a színkezelés kódja nem változik), ACES filmic
    (Narkowicz 2015 nyilvános racionális illesztése), Soft filmic (lumora, MIT: csatornánkénti és világosság szerinti
    görbe keveréke).
  - *Exposure* (fényértékben), *White point* (nit vagy relatív).
  - *Hue preservation* 0–100%: 100% = a görbe max(R,G,B)-re vagy világosságra, arányként (színtartó, mint a csomag
    „hue retain”); 0% = csatornánként (élénkebb, mint a csomag „vibrant”).
  - *Highlight desaturation:* a legfényesebb színek a saját világosságuk felé halványulnak (a csomag
    „túlexponálás” változatának megfelelője).
- **Nem része:** AgX (a terjedő „Minimal AgX” polinom forrásának licence bizonytalan; R4.3). Ha később tisztázott
  licencű AgX-leírás lesz, külön tételként jöhet. S-Log bemenet: a meglévő színkezelés (log-forrás) dolga, nem ez az
  effekt.
- **Kockázat:** az effektlánc munkaterét (lineáris vagy gamma) a megvalósítás első lépésében ellenőrzöm; ha nem
  lineáris, az effekt a projekt munkaterének átviteli függvényével linearizál és vissza. A `crates/color`-hoz nem
  nyúlok; ha mégis kellene, megállok és jelzem (R1.4).

#### SP2 – Adaptive Sharpen effekt + vetítési mpv shader

- **Menü:** Video Effects ▸ Blur & Sharpen ▸ Adaptive Sharpen. Effektazonosító: `adaptive_sharpen` (`CFA4_OWN`).
- **Mit tud:** kontrasztadaptív élesítés (AMD CAS nyilvános elve; meridian-shaders, MIT): ahol a környezetben már nagy a
  kontraszt, kevésbé élesít, így nincs csengés és vágás. Paraméter: *Amount*, *Limit* (vágásvédelem). A meglévő
  Sharpen / Unsharp Mask mellett ez a felskálázott anyaghoz való változat.
- **mpv:** `packaging/mpv-shaders/cfa4-adaptive-sharpen.glsl` a meglévő négy vetítési shader mellé (2K anyag 4K
  vetítőn), `//!PARAM`-okkal; a README táblázata és a `python/tests/test_mpv_shaders.py` libplacebo-renderteszt bővül.

### 4. Rend és szabályok

- **Sorrend:** SP1, majd SP2, egymás után. A „Valósítsd meg a shader terveket” szál H1–H8 PR-jai még nyitottak; a
  közös fájlokba (`effect/vfx.rs`, `gpufx.rs`, `fx.wgsl`, `i18n/*.tsv`) csak saját sorokat adok, a H-ágaktól eltérő
  horgonyoknál, és minden PR előtt próbaösszefésülést futtatok a nyitott H-ágakkal.
- **Nyitott PR-ok:** most 98 nyitott PR van (R1.11 küszöb: 30); a fejlesztés csak a kifejezett kérésedre indul.
- **Fizikai teszt:** a referenciagépes mérés (1080p/4K, CPU és GPU) mindkét tételnél a
  `docs/development/deferred-physical-tests.md` listára kerül.
- **Nem AI:** egyik tétel sem MI-alapú.

### Döntés

Jóváhagyva (tulajdonos, 2026-12-13, „jóváhagyom véglegesítsd és mehet a fejlesztés”): az SP1, majd az SP2 ebben a
sorrendben; az AgX kimarad, amíg nincs tisztázott licencű forrás; a fejlesztés a 30 feletti nyitott PR-szám mellett is
indul.

## 7. Cinema Shader Pack – frissítés-ellenőrzés (2026-12-13)

Projekt: CFA4-SHADERS-001 (1. fejezet: Cinema Shader Pack). Jelentés jóváhagyásra (R1.14a); kódváltozás nincs.

### Eredmény röviden

**A VoidXH/Cinema-Shader-Pack nem frissült.** Az utolsó commit 2024-04-27-i (`37a0b0c`, „Black bar filler link”),
vagyis másfél évvel régebbi, mint a CFA4-es terv (2026-10-26). Az elkészült munkán **nem kell változtatni**, új
feladat nem keletkezik.

### Mit ellenőriztem

| Ellenőrzés | Eredmény |
|---|---|
| Friss klón, `git log` (minden ág) | Egyetlen ág (`master`), fej `37a0b0c57188e06a8bb6a0e1c8661cfd750f5226`, 2024-04-27 04:22 (+0200) |
| Commitok 2024-04-27 után | nincs |
| Címkék / kiadások (`git ls-remote`) | nincs egy címke sem, így GitHub-kiadás sincs |
| Shaderek száma | 29 `.hlsl` fájl, azonos a terv 1. fejezetének leltárával |
| Licenc (README 4. fejezet) | változatlan (utolsó README-módosítás 2024-04-27); továbbra sem GPL-kompatibilis, a tiszta szobás szabály marad |

### A legutóbbi upstream változások (2024-04) és a CFA4-állapot

Ezek a változások már a 2026-10-26-i felmérés előtt megvoltak, így a terv eleve a mostani állapotra épült:

| Upstream commit (2024-04) | Mit változtatott | CFA4-ben |
|---|---|---|
| `09adec7` Black bar filler | új shader | megvan: `packaging/mpv-shaders/cfa4-black-bar-filler.glsl` (S5) |
| `3d1735c` Refactor | ScreenXizer – Cinerama átdolgozás | megvan: `packaging/mpv-shaders/cfa4-screenxizer-cylinder.glsl` (S5) |
| `c6f874d`, `f74584c` | fájlnevek kisbetűsítése (Gamma, Screen file, Spot correction) | nincs hatása (kódot nem vettünk át) |
| `37a0b0c` | README-hivatkozás | nincs hatása |

### Az elkészült munka állapota (CFA4-editor `main`, `5d1e9936`, 2026-12-13)

- S1 Swap Eyes, S2 Stereo to 2D, S3 Stereo Parallax, S4 Six-Point Pin, S5 négy mpv GLSL shader: mind a `main`-ben.
- Korábban is lefedve: Gamma, Corner Pin, BT.2390 tone mapping, Reframe, VR OU/SBS.
- Bottomizer („kiváltható” sor): H8 preset, editor PR #821, nyitott, a gazdára vár (nem e szál dolga).
- Anaglif shaderek: István döntése szerint kimaradnak (változatlan).
- Nem szerkesztői / későbbre hagyott: Resolution demo, ScreenXizer – Cubemap; ezeken a frissítés hiánya miatt nincs mit újraértékelni.

### Javaslat

1. Nincs teendő a kódban; a CFA4-SHADERS-001 1. fejezete érvényes marad.
2. Ha István kéri, a tervfájl Változásnaplójába egy sor kerülhet: „2026-12-13 – Cinema Shader Pack upstream ellenőrizve: 2024-04-27 óta nincs változás, a terv érvényes.” (Ez R1.14a szerint a tervfájl teljes új változataként menne jóváhagyásra; most nem készítettem el, mert tartalmi változás nincs.)
3. Újraellenőrzés: ha szükséges, néhány havonta egy `git ls-remote` elég (fej-hash összevetése a fenti `37a0b0c`-vel).

## 8. Változásnapló

| Dátum | Változás | Jóváhagyás |
|---|---|---|
| 2026-10-26 | Cinema Shader Pack terv (1. fejezet); S1–S5 | tulajdonos, 2026-10-26 |
| 2026-10-26 | Glitch-effect értékelés (2. fejezet) | tulajdonos, 2026-10-30 (Glitch-csomag) |
| 2026-11-15 | Datamosh terv (3. fejezet), DM0–DM4 | tulajdonos, 2026-11-15 |
| 2026-12-06 | Repó-értékelések összefoglalója (4. fejezet) | tulajdonos, 2026-12-06 |
| 2026-12-12 | T0: a négy tervfájl összevonása ebbe a fájlba (R1.14b); 5. fejezet: hátralék H1–H8 | tulajdonos, 2026-12-12 |
| 2026-12-13 | Cinema Shader Pack upstream-ellenőrzés: 2024-04-27 óta nincs változás (fej `37a0b0c`, címke és kiadás nincs, licenc változatlan); az 1. fejezet munkája érvényes, módosítás nem kell | tulajdonos, 2026-12-13 |
| 2026-12-13 | 6. fejezet: a github.com/topics/shader-pack 13 repójának értékelése; SP1 Tone Map, SP2 Adaptive Sharpen + mpv shader | tulajdonos, 2026-12-13 |
| 2026-12-19 | 7. fejezet: a Cinema Shader Pack frissítés-ellenőrzés jelentése (2026-12-13) változatlan tartalommal; a Változásnapló 8. fejezet lett | tulajdonos, 2026-12-19 („Cinema Shader Pack – frissítés-ellenőrzés (2026-12-13) jóváhagyom véglegesítsd és mehet”) |
