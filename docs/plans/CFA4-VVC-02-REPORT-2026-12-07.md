# CFA4-VVC-02 jelentés: a VVC-dekódolás visszaállítása (2026-12-07)

Állapot: jóváhagyva (István, 2026-12-11).

## 1. Mi történt
A korábbi tároló elveszett, ezért a VVC-02 kódot az ADR 0013, a jegyzetek és a megmaradt mérőfájlok alapján újraírtam a `CFA4-editor` tárolóban. Ág: `claude/project-thread-96qabq`, három commit (VVC-02.1, .2, .3). Minden mérést újra elvégeztem.

## 2. Tartalom
- `crates/vvc` (`cfa4-vvc`, L0, csak `cfa4-bitstream` függőség): NAL-fejléc, hozzáférési egység (AU) bontás, SPS, vvcC, képsorrend (POC), 71 bites gci kezelés. Ellenséges bemenetes tesztek, `vvc` fuzz-célpont a `fuzz/` crate-ben.
- `packaging/vvc-decode`: C segédfolyamat `cfa4-vvc-decode` (VVdeC v3.2.1, rögzített commit), `vvenc.json` (v1.14.0) a fixture-ekhez, `scripts/dev/vvc-decoder.py` (build, fixtures, fuzz).
- `crates/codecs`: közös külső-dekóder adapter (az AV2-ből kiemelve), `vvc_external` (`vvc-external` feature, `CFA4_VVC_DECODER`), MP4 `vvc1`/`vvcC` olvasás és lejátszás, nyers `.266` forrás. Ellenőrzött állapotjelzés a `cfa4-cli`-ben.
- `crates/isobmff`: `vvc1`/`vvi1`/`vvcC` olvasás és írás.
- Minden VVC-komponens a `cfa4-restricted-extras` csomagba való; a csomagolás (VVC-07) még nincs kész.

## 3. Mérések (felhős konténer, 4 mag, nem a referenciagép)
- **JVET FDIS_r1 konformancia**: 283 bitfolyam: 252 PASS (243 teljes, 5 luma-only 4:0:0, 2 mezős, 2 elsőképes), 31 nem támogatott (10 többrétegű, 21 4:2:2/4:4:4 SCC), 0 hiba, 0 összeomlás. Ez azonos a korábbi eredménnyel. A Main 10 és Main 10 Still Picture profil 100%.
- **Bitpontosság** FFmpeg-orákulummal (nyers .266, MP4, 8 és 10 bit, 4:0:0): egyezik.
- **Teljesítmény** (1080p, 10 bit, 48 kép, 3-ból a legjobb): FFmpeg natív vvc 18,1 fps, segéd + adapter 28,6 fps (arány 1,58). A mérést a konténer terhelése torzítja; a referenciagépes mérés hátra van.
- **Fuzz** (ASan/UBSan, seed 7, 1400 s): 17 213 futás, 1 időtúllépés a 15143. futásnál. A bemenet (915 bájt) 400 újrafuttatásnál sem reprodukálható, 1 s alatt lefut; terheltség (párhuzamos fordítás) vagy ritka szálverseny lehet. Megfigyelés alatt tartom, a bemenet megvan (`target/vvc-fuzz/failures/`).
- Kapuk: `cargo xtask ci` zöld. `cargo test -p cfa4-vvc -p cfa4-isobmff` és a codecs VVC-tesztek (lib 256, vvc_external 5, vvc_perf 1, konformancia 1) zöldek. A teljes `cargo test --workspace` fordítása itt a nagy egui-tesztkészlet miatt órákig tartana, azt a `cfa4-full-validation` címkés CI futtatja.

## 4. Ismert hiányok
- Vezető CRA RASL képei elmaradnak; `pic_output_flag` nincs kezelve.
- Nyers `.266` képsebessége fix 24 fps (nincs időbélyeg).
- 4:0:0-nál a segéd csak luma-t ír.
- NVIDIA/Battlemage hardveres VVC-dekódolás nem támogatott.

## 5. Döntés Istvánnak
Mezős (field_seq_flag) tartalomnál a VVdeC a mezőket külön 720x240-es képként adja, a VTM összefésüli. Összefésüljük-e a mezőpárokat a dekódolás után a CFA4-ben (javaslat: igen, a lejátszási rétegben, külön csomagban)? A teszt most kerülő úttal fésüli össze.

## 6. Következő lépések (terv szerint)
FFmpeg natív vvc tartalék, router-sorok (`crates/route/routing.toml`), RESTRICTED `libvvenc` bejegyzés (VVC-03), VVC-07 csomagolás, referenciagépes mérés, mkv/ts konténerek.
