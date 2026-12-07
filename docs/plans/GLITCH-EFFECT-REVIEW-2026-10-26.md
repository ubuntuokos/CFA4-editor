# Glitch-effect repók a CFA4-hez

CFA4 · külső effektforrások · 2026-10-26

A [github.com/topics/glitch-effect](https://github.com/topics/glitch-effect?o=asc) téma mind a 86 repóját átnéztem: a GitHub keresés 86 találatot adott, mindet egy oldalon lekértem, 82-nek elolvastam a README-jét (4-nek nincs), a licencet a GitHub metaadataiból vettem, a legjobb jelölteknél a forrást és a harmadik féltől származó kódról szóló közleményeket is megnéztem. Az értékelés szempontja a CFA4 GPL-3.0-or-later licence, a Rust CPU-s effektmotor (`crates/render/src/vfx`, `transitions`) és a már meglévő effektek.

**86** repó · **9** kód átvehető · **30** csak ötlet · **45** nem releváns · **2** kerülendő

### Mi van már meg a CFA4-ben, és mi hiányzik

**Megvan:** `rgb_split`, `vr_digital_glitch` (sáveltolás, színszétválás, scanline), a `glitch` és `vhs_damage` átmenet, `mosaic` (csak négyzetes), `noise`, `wave_warp`, `turbulent_displace`, `posterize_time`, `echo`, `kaleidoscope` (csak átmenetként), `typewriter`/`text_animator`.

**Hiányzik (a kódban nincs találat):** pixel sort, datamosh, bit crush / ordered dither, palettás dither (CGA, Game Boy), halftone, makroblokk-glitch, scanline jitter / tile jitter / screen jump, databend (JPEG-hiba imitáció), VHS mint önálló effekt (nem átmenet), slit scan, scramble/decode szövegeffekt, nem négyzetes pixelize formák (hatszög, kör, LED).

## Rangsor

### 1. [koupypavel/glitchESP](https://github.com/koupypavel/glitchESP)

*MIT · C99 · kód átvehető · 22 effekt*

- **Tartalom:** ESP32 glitch-kamera, de az effektek platformfüggetlen, tiszta C-ben vannak: channel shift, scanline smear, bit crush (4×4 Bayer dither), blocks (makroblokk), wave, pixel sort, tracers, hue drift, kaleido, diffraction, drift, breathe, VHS, slit scan, databend, palette (7 paletta), squint, Van Gogh, dream, starburst, light trails, neon.
- **Miért ez az első:** A szerkezete szinte egy az egyben illik a CFA4-hez: minden effekt egy `apply()` függvény és egy paramétertábla, a véletlen seedelt és visszajátszható (seed, frame, salt), a pixel sort számlálós rendezés rekurzió nélkül, statikus pufferekkel. Ez közel áll a CFA4 „never crash” és determinisztikus renderelési szabályaihoz.
- **Licenc:** MIT, a THIRD_PARTY_NOTICES szerint az effektkódban nincs idegen kód (csak ötletek: ASDFPixelSort). C→Rust fordítással átvehető, MIT-fejléccel és regiszterbejegyzéssel.
- **Újdonság a CFA4-nek:** pixel sort, bit crush, blocks, databend, palette dither, VHS effekt, diffraction, light trails, starburst, neon. A channel shift, wave és drift már nagyrészt megvan.

### 2. [QianMo/X-PostProcessing-Library](https://github.com/QianMo/X-PostProcessing-Library)

*MIT · HLSL (Unity) · kód átvehető · 3 569 ★*

- **Tartalom:** 17 glitch shader: Image Block v1–v4, Line Block, Analog Noise, Digital Stripe, RGB Split v1–v5, Scan Line Jitter, Screen Jump, Screen Shake, Tile Jitter, Wave Jitter. Mellette 9 pixelize forma (quad, LED, leaf, circle, diamond, sector, triangle, hexagon, hexagon grid), Sobel/Roberts/Scharr neon élkeresés, old TV vignetta, bleach bypass, technicolor.
- **Technológia:** Rövid, egyfázisú fragment shaderek; HLSL→WGSL vagy Rust CPU-ra gond nélkül átírhatók.
- **Licenc:** MIT („Copyright (C) 2020 QianMo”). Egyes shaderek a keijiro/KinoGlitch-re hivatkoznak; átvétel előtt azt a licencet is ellenőrizni kell.
- **Újdonság a CFA4-nek:** scanline/tile/wave jitter, screen jump, image block, a pixelize formák és a neon élkeresés. Az RGB split már megvan.

### 3. Pixel sorting csoport

*MIT / EUPL-1.2 · kód átvehető*

- **Repók:** [Akascape/Pixelort](https://github.com/Akascape/Pixelort) (a satyarth/pixelsort 6 módja: random, edges, threshold, waves, file, none; maszk, szög), [RusticFlare/pixel-sorter](https://github.com/RusticFlare/pixel-sorter) (minták: vonal, kör, szinusz), [h43lb1t0/PixelSorter](https://github.com/h43lb1t0/PixelSorter) (maszkos), [PixelsorterApp](https://github.com/h43lb1t0/PixelsorterApp) (EUPL-1.2, GPL-3-mal kompatibilis).
- **Javaslat:** Egy „Pixel Sort” effekt a CFA4-ben: intervallum-módok a satyarth-féle logika szerint, rendezés a glitchESP számlálós rendezésével, maszk a CFA4 meglévő maszkrendszeréből. A CFA4-ben jelenleg nincs pixel sort.

### 4. [supermosh](https://github.com/supermosh/supermosh.github.io) + [Datamosher-Pro](https://github.com/Akascape/Datamosher-Pro)

*GPL-3.0 / MIT · TS + ffmpeg.wasm / Python · ötlet, nagy munka*

- **Tartalom:** Valódi datamosh: I-frame-ek eldobása, P-frame-ek ismétlése, mozgásvektorok átvitele. A supermosh böngészőben csinálja ffmpeg.wasm-mal és mp4box-szal; a Datamosher-Pro 30+ módot ad ffmpeg-szkriptekkel.
- **CFA4-illeszkedés:** A supermosh GPL-3.0, tehát licencben rendben van, de ffmpeg-re épül, amit a CFA4 nem linkelhet. A CFA4 saját H.264 dekóderével viszont valódi datamosh készülhet (rossz referenciaképből dekódolás). Ez a leglátványosabb hiányzó glitch, de a legtöbb munka is.

### 5. [robertdevore/scramble-decode](https://github.com/robertdevore/scramble-decode)

*MIT · JS · kód átvehető*

- **Tartalom:** Két szövegeffekt: scramble-decode (a szöveg balról jobbra áll össze zajkarakterekből) és glitch-pop (néhány vízszintes rántás és ferdítés). Minden frame a progress tiszta, seedelt függvénye.
- **CFA4-illeszkedés:** Pontosan ez kell a Tick-pontos, scrubolható szöveganimátorhoz. Kicsi, könnyen portolható. Rokon ötlet: [xfetch-cli/effects](https://github.com/xfetch-cli/effects) (Rust, MIT, decrypt/glitch).

### 6. [TotallyNotChase/glitch-this](https://github.com/TotallyNotChase/glitch-this)

*MIT · Python · kód átvehető · 1 794 ★*

- **Tartalom:** ImageGlitcher-szerű algoritmus: vízszintes sáveltolás, csatornaeltolás, színeltolás, scanline, 0.1–10 közötti intenzitás, seed.
- **CFA4-illeszkedés:** Nagyrészt lefedi a `vr_digital_glitch` és a `glitch` átmenet. Hasznos, ha kell egy egygombos, nem VR-es „Glitch” videóeffekt.

### 7. VHS/CRT kisebbek

*MIT / WTFPL · részben ötlet*

- **Repók:** [unity-vhs-screen-effect](https://github.com/fmihalcioiu/unity-vhs-screen-effect) (MIT, egy URP shader: RGB split, vándorló scanline, glitch-sáv, posterize), [UstymUkhman/video-glitch](https://github.com/UstymUkhman/video-glitch) (WTFPL, three.js shaderek; a shaderfájlokat nem tudtam egyenként megnyitni), [smyrgeorge/pyeffects](https://github.com/smyrgeorge/pyeffects) (MIT: Glitch, Pop Art duotone+halftone, Pixelate). Licenc nélküli ötletforrás: [non-npc/Video-Glitcher](https://github.com/non-npc/Video-Glitcher) (VHS tracking failure, vertical sync roll, TV reception, CMYK halftone).

### Kizárva vagy óvatosan

- **naughtyduk/glitchGL:** kereskedelmi használatra fizetős kettős licenc, kód nem vehető át.
- **GPL-2.0 repók** (Glitch-FX-Processing, random-art, Repeatorus): a CFA4 nem vehet át GPL-2.0-only kódot, legfeljebb ötletet.
- **Licenc nélküli repók** (pl. Video-Glitcher, firaja/glitch, opkna/pxs, SlideToGlitch): csak ötletként.
- **blimpish-appendicitis915/GESTURE-FX:** véletlen nevű fiók, egy másik repó README-je letöltés-gombokkal átírva. Tipikus kártevő-csali, ne töltsd le.
- **Hang:** a quamplex/entropictron (GPL-3.0, C++) stutter/bitcrusher hangeffektje licencben kompatibilis, ha a CFA4 hang-glitchet is kapna.

## Mind a 86 repó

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
