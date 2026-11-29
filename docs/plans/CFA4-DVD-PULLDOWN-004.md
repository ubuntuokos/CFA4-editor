# CFA4-DVD-PULLDOWN-004 — JÓVÁHAGYVA — DVD-Video D4: pulldown (3:2), időkód- és hangattribútumok (#1812, #244 3. rész)

Állapot: **jóváhagyva (István, 2026-11-29)** (a CFA4-DVD-MENU-001 1.0 négy fázisa közül a D4 részletes terve; a táblázatsort jóváhagytad, a részletek még nem). A terv jóváhagyva, a fejlesztés indulhat (`docs/coordination.md` §2.10). A terv nem a fejlesztési PR-ban, hanem ez a .md; változtatás nélkül kerül a `docs/plans/` mappába külön docs-only PR-ban.
Dátum: 2026-11-29. Előzmény: [CFA4-DVD-MENU-001.md](CFA4-DVD-MENU-001.md) 2. és 4a. pont. Függőségek: T-STD (#1753/#1857) és a program stream puffermodell (#1754) a `main`-ben **beolvasztva**; a D1 (#2058) nem függőség, a D4 a `crates/dvd` más részét és az MPEG-2 kódolót érinti.

## Rövidítések (első említéskor kifejtve)

| Rövidítés | Jelentése |
|---|---|
| DVD | Digital Versatile Disc |
| NTSC | National Television System Committee, a 29,97 kép/s-os (480 soros) szabvány |
| PAL | Phase Alternating Line, a 25 kép/s-os (576 soros) szabvány |
| Pulldown (3:2) | a 24 kép/s-os film kijelzése 29,97 kép/s-os (59,94 mezős) képernyőn úgy, hogy a kockák felét két, felét három mezőn mutatják |
| Soft pulldown | a lemezen **24 (23,976) kép/s** kódolt kép van, a lejátszó ismétli a mezőket a jelzők alapján; ellentétben a hard pulldownnal, ahol az ismétlést a kódoló már beleégeti a 29,97 kép/s-os adatfolyamba |
| `repeat_first_field` (RFF) | az MPEG-2 képfejléc jelzője: a lejátszó az első mezőt még egyszer megjeleníti |
| `top_field_first` (TFF) | az MPEG-2 képfejléc jelzője: a felső mező az első |
| VOBU | Video Object Unit, a DVD legkisebb navigációs egysége (0,4–1,0 s lejátszási idő, `NV_PCK`-val kezdődik) |
| Cell | a DVD-n a VOBU-k sorozata, a lejátszási lista egysége |
| STC | System Time Clock, az MPEG rendszeridő; a lemezen a cellák határán megszakadhat |
| PTS | Presentation Time Stamp, megjelenítési időbélyeg |
| IFO | a DVD vezérlőállománya (`VIDEO_TS.IFO`, `VTS_01_0.IFO`) |

## 1. Kiindulás (a main ágon ellenőrizve, 2026-11-29)

- Az exportban a DVD csak 25 kép/s (PAL) vagy 29,97 kép/s (NTSC) lehet (`dvd_picture`); a 23,976 kép/s-os forrást 29,97-re kell konvertálni, ami **hard pulldown** (mozgás-rezgés) vagy képismétlés volna.
- Az MPEG-2 kódoló a `repeat_first_field` bitet mindig 0-ra írja (`crates/mpeg2v/src/encode/mod.rs`), a `top_field_first` csak az átlapolt módban él.
- A `crates/dvd` a VOBU képidőtartamát **a repeat_first_field figyelmen kívül hagyásával** számolja (`lib.rs` modulleírás), vagyis pulldownos adatfolyamnál a VOBU-idők és a cellák lejátszási ideje rossz lenne.
- Hanghézag (`vob_a_stp_ptm`) és a hangattribútumok (DTS, MPEG) kitöltése nincs.

## 2. Cél és határ

Egyetlen PR, friss `main`-ből:

1. **Soft pulldown az exportban:** DVD (NTSC) export 23,976 kép/s-os forrásból, a lemezen 23,976 kép/s kódolt képpel és 2-3-2-3 RFF/TFF mintával (a lejátszó 29,97-re egészíti ki). Export-paraméter: `dvdPulldown` (`"off"` az alapértelmezés, a mai viselkedés **bájtra azonos**; `"soft"` a 23,976 kép/s-os forrásnál). A kódoló új beállítása: `pulldown` (a mintát a képek sorszámából számolja).
2. **VOBU- és cellaidők:** a VOBU `e_ptm`/időtartama, a cella lejátszási ideje és a VOBU-keresőtáblák a **kijelzett** mezőszámmal (az ismételt mezőkkel) számolnak, nem a kódolt képszámmal; ellenőrző a tesztben.
3. **STC-megszakadás:** a cellaosztályozásban (cell category) a megszakadás jelzése, ha a fejezethatár új STC-t kezd (jelenleg minden cella folytatólagos).
4. **Hangattribútumok:** a DTS és MPEG-audió attribútumai az IFO-ban (a jelenlegi AC-3/LPCM mellett), és a `vob_a_stp_ptm` (hang-hézag) kitöltése, ha a hang a videó kezdete után indul.

A 1–2. pont a lényeg; a 3–4. pont kisebb IFO-mezők ugyanabban a PR-ban, mert ugyanazt a navigációs kódot érintik.

## 3. Megoldás

### 3.1 Kódoló (`crates/mpeg2v/src/encode`)
- `Config::pulldown: bool` (alapérték hamis). Igaz esetén 23,976 kép/s-os haladó (progresszív) kép, `frame_rate_code` 24000/1001, a képfejlécben `progressive_frame = 1`, `top_field_first` és `repeat_first_field` a ciklus szerint: kép 0: TFF=1 RFF=1 (3 mező), kép 1: TFF=0 RFF=0 (2 mező), kép 2: TFF=0 RFF=1 (3 mező), kép 3: TFF=1 RFF=0 (2 mező). A sorszám a megjelenítési sorrend szerinti (B-képeknél a `temporal_reference`, nem a kódolási sorrend).
- A sorozat-kiterjesztésben `progressive_sequence = 0` (a DVD Main Profile@Main Level ezt kívánja pulldownhoz), `frame_rate_extension` nincs.

### 3.2 Navigáció (`crates/dvd`)
- A VOBU-szkenner a képfejlécből olvassa az RFF/TFF jelzőt, és a VOBU időtartamát mezőkben (90 kHz-es órán a mező 1501,5 óraütés NTSC-nél) összegzi. A meglévő `FRAMES_PER_VOBU`-féle feltételezések (menü-VOB) nem változnak.
- A cella lejátszási ideje a `PGC` és a `VTS_PTT` táblákban a mezőszám alapján (BCD időkód 29,97-es kerettel, drop-frame jelző a DVD-szabvány szerint).

### 3.3 Export (`crates/export`)
- `dvd_picture`: 23,976 kép/s elfogadott NTSC-hez, ha `dvdPulldown = "soft"`; egyébként a mai hibaüzenet. A GOP-határ, a VBV és a T-STD/P-STD puffermodell a kódolt (24 kép/s-os) ütemmel marad.
- Qt6: „Pulldown (3:2)” legördülő a DVD-tárolónál; hu/es/ja szöveg a szabály szerint (a 98%-os lefedettség és az egui `es.tsv` mesterlista szabálya betartva). Az egui nem változik.

## 4. Bizonyíték
- Egységtesztek: a kódoló RFF/TFF mintája 8 egymás utáni képre (a ciklus), a VOBU-idő 24 → 30 kép/s arány (±1 mező), a cellaidő BCD-kódolása.
- `lsdvd -x` a kimenetre: a hossz és a fejezetek helyes; `ffprobe`: a képfejléc `repeat_pict` mezői és a 23,976 kép/s-os sorozat.
- A menü nélküli, 25 vagy 29,97 kép/s-os export **bájtra azonos** marad.
- Nem állítom, hogy valódi lejátszón helyesen jelenik meg, amíg nincs mérés; a PR leírása ezt kimondja.

## 5. Kockázatok és nyitott pontok
- A 3:2 minta kezdete (melyik kocka kap három mezőt) a DVD-szabvány szerint szabadon választható, a lejátszók a jelzőket követik; a vágásnál (fejezethatár) a minta folytatódjon vagy újrainduljon: javaslat: **folytatódjon**, a cellahatár ne szakítsa meg.
- A drop-frame időkód és a 29,97 kép/s-os BCD-szabály a D1 `PGC`-kódjától függetlenül ellenőrizendő a szabvány szövegével; a szabványt nem tudom letölteni, ezért a **DVD Specifications for Read-Only Disc, Part 3 (Video)** kell, vagy elfogadod, hogy a `libdvdread`/`lsdvd` olvasását és az ffprobe-ot tekintem az egyetlen ellenőrzésnek.
- A D1 (#2058) és a D4 ugyanazt a `mpeg_out.rs`/`lib.rs` részt érinti: kis ütközés a Gazdának.

## 6. Elfogadott döntések (István, 2026-11-29)
1. **Soft pulldown** (nem hard pulldown): a lemezen 23,976 kép/s kódolt kép, a lejátszó ismétli a mezőket. ✔
2. A 3–4. pont (STC-jelző, DTS/MPEG attribútumok, hanghézag) **ugyanabban a PR-ban**. ✔
3. A 3:2 minta a cellahatáron **folytatódik**. ✔
4. A DVD-szabvány (Part 3) szövege nem kell: az `lsdvd`/`libdvdread` olvasása és az `ffprobe` az egyetlen ellenőrzés; a PR leírása kimondja, hogy valódi lejátszón mérés nem történt. ✔

## 7. Nem tartozik ide
Hard pulldown utómunka, 25→24 gyorsítás, többszögű lemez (D3), feliratok (D2), Blu-ray.
