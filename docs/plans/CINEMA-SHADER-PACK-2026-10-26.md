# Cinema Shader Pack funkciók a CFA4-ben – megvalósítási terv

Oct 26, 2026 · @Horváth H. István

## Összefoglaló

A javaslat: három új, saját kódú sztereó 3D effekt kerüljön a CFA4-be (Szemcsere, Sztereó → 2D, Sztereó parallaxis). A szemüveggel nézhető anaglif változatok kimaradnak. A Cinema Shader Pack 29 shaderéből 6 funkciója már megvan a CFA4-ben, 6-ot ez a három effekt fed le, a 8 anaglif shader kimarad, a maradék 9 pedig kiváltható, későbbre hagyható vagy lejátszási feladat.

- A Cinema Shader Pack kódja licencproblémák miatt nem másolható; csak a nyilvános matematika alapján, tiszta szobás módszerrel lehet újraírni.
- Az új effektek a meglévő `FxOp` mintát követik: CPU-s referencia, WGSL compute shader és paritásteszt.
- A becsült munka három effekt-PR és egy záró PR, nagyjából egy hét fejlesztés; az első PR a közös alap és a Szemcsere lehet.

## Licenc

A Cinema Shader Pack kódja nem vehető át a CFA4-be, mert a licence többet tilt, mint amit a GPL-3.0 megenged.

- A pack licence megtiltja bármely rész eladását és a reklámot, és ezek a feltételek a beépítő projektre is érvényesek maradnak. A GPL-3.0 7. pontja tiltja az ilyen további korlátozásokat, így a kettő nem fér össze.
- A CFA4 `docs/licensing.md` szabályzata szerint az ilyen kódot nem lehet átvenni; a megoldás az újraírás. A CFA4 fizetős részei (támogatás, kész csomagok) is ütnének az eladási tilalóval.

**Tiszta szobás szabály a megvalósításhoz:**

1. A HLSL fájlokat nem nyitjuk meg fejlesztés közben, és nem másolunk belőlük sem kódot, sem konstanst.
2. A funkciót a pack README-jében szereplő egysoros leírás alapján határozzuk meg.
3. A matematikát nyilvános forrásból vesszük (pl. Rec. 709 luma, bilineáris mintavétel), és a forrást a kód kommentjében megnevezzük.
4. Az új fájlok `GPL-3.0-or-later` SPDX fejlécet kapnak; a `docs/licensing.md` átvételi nyilvántartása üres marad, mert nincs átvett kód.

## Shaderenkénti leképezés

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

## Hol kell módosítani a CFA4-ben

Egy új effekt öt helyen jelenik meg; a felület magától készül a paraméterdefiníciókból, külön UI-kód nem kell.

| Réteg | Fájl | Teendő |
| --- | --- | --- |
| Effektkatalógus (L1) | `crates/project/src/effect.rs`, `crates/project/src/effect/vfx.rs` | Új `video(...)` definíciók egy új „Stereoscopic 3D” kategóriában; a `frame_layout` választó (`FRAME_LAYOUTS`) újrahasználható az OU/SBS megadására |
| CPU referencia | `crates/render/src/gpufx.rs` | Új `FxOp` változatok, `eval` (paraméterek kiolvasása, korlátozása), `apply` (pixelművelet), `gpu_ok` |
| GPU shader | `crates/gpu/src/fx.wgsl`, `crates/gpu/src/fx.rs` | Új `OP_*` kódok (32-től), a `color_op`/fő ág kiegészítése, a `step(...)` paraméterbecsomagolás |
| Tesztek | `crates/gpu/src/fx_tests.rs`, `crates/render/src/vfx/tests.rs` | CPU–GPU paritásteszt, regressziós tesztek ellenséges értékekre |
| Fordítások | `crates/ui-egui/src/i18n/*.tsv` | Az effekt- és paraméternevek a meglévő nyelvekre |

A rétegszabály (`cargo xtask layers`) miatt az effektlogika nem függhet az egui-tól, ezért minden a `render` és `gpu` crate-be kerül. A Qt-felületen az új effektek akkor jelennek meg, amikor a Qt-port eljut az effektpanelig.

## Az új effektek

Mindhárom effekt OU (fent-lent) vagy SBS (egymás mellett) sztereó képet kap, és ugyanazzal a „Frame Layout” választóval adja meg az elrendezést, mint a VR-effektek. A számolás lineáris fényben, premultiplikált RGBA-n történik, ahogy a többi `FxOp`-nál.

**Közös mintavétel:** a kimenet (u, v) pontjához a bal szem SBS-nél a (u/2, v), a jobb a (0,5 + u/2, v) pontból jön; OU-nál (u, v/2) és (u, 0,5 + v/2). A mintavétel bilineáris, a meglévő `sample_bilinear` függvénnyel.

### 1. Szemcsere

Felcseréli a bal és jobb nézetet. Egyetlen paramétere a Frame Layout. Ez tiszta pixelmásolás, mintavétel nélkül, így a CPU és a GPU eredménye bitre azonos.

### 2. Sztereó → 2D

Az egyik nézetet megtartja, és teljes képméretre nyújtja.

| Paraméter | Értékek | Alapérték |
| --- | --- | --- |
| Frame Layout | Over/Under, Side by Side | Over/Under |
| Megtartott szem | bal, jobb | bal |

A „Fél-SBS/fél-OU” forrásnál a nyújtás helyreállítja a képarányt. Teljes szélességű SBS-nél a sorozat képméretét kell felére venni; ezt a leírásban jelezni kell.

### 3. Sztereó parallaxis

A két nézetet ellentétes irányba tolja vízszintesen, hogy a kép a vászon elé vagy mögé kerüljön.

| Paraméter | Értékek | Alapérték |
| --- | --- | --- |
| Frame Layout | Over/Under, Side by Side | Over/Under |
| Eltolás | −50 … +50, a nézet szélességének ezrelékében, kulcskockázható | 0 |
| Szélek | átlátszó, szélső pixel ismétlése | átlátszó |

A bal nézet +d/2, a jobb −d/2 képpontot mozdul, és mindkét eltolás a saját nézetén belül marad, nem csúszik át a másikba. Az eltolás ezrelékben van megadva, ezért előnézeti felbontáson és exportban ugyanaz.

**Biztonság (AGENTS.md §0):** minden paraméter `eval`-ban korlátozva, nem véges értéknél `gpu_ok` hamis, páratlan vagy nulla képméretnél nincs osztás nullával vagy túlindexelés, `unwrap` és `[i]` indexelés nélkül.

## Tesztelés és minőségkapuk

Minden effekt akkor kész, ha a CPU és a GPU ugyanazt adja, és a CFA4 összes kapuja zöld.

- **Paritásteszt** (`crates/gpu/src/fx_tests.rs`): ugyanaz a tesztkép mindkét úton, csatornánkénti eltérés a meglévő tűrésen belül; a Szemcserénél pontos egyezés.
- **Ismert kimenet:** színes sávos OU/SBS tesztképen ellenőrizni, hogy kétszeri szemcsere az eredetit adja; és hogy 0 parallaxis változatlan képet ad.
- **Ellenséges értékek:** NaN és végtelen paraméter, 1×1 és páratlan méretű kép, szélső eltolás; egyik sem okozhat pánikot.
- **Tesztképek** ffmpeg-gel generálva a `target/fixtures/` mappába, média nem kerül a repóba.
- **Kapuk commit előtt:** `cargo xtask ci` (fmt, clippy `-D warnings`, `cargo test --workspace`, `xtask layers`, `xtask assets`, `xtask wasm`).
- **Vizuális ellenőrzés:** `cargo run -p cfa4 -- --control 9876`, majd `ui.screenshot` a vezérlőcsatornán.

## Ütemezés, kockázatok, nyitott kérdések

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
