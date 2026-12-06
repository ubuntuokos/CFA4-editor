# B2 – LCEVC-sáv (`lvc1`) írása és megtartása MP4-ben (terv jóváhagyásra)

**Dátum:** 2026-11-28 · **Állapot:** JÓVÁHAGYVA (István, 2026-11-28 06:37: „a javaslatokat jóváhagyom”: A, B, C a javaslat szerint)
**Alap:** [f2c-lcevc-orakulum-terv.md](f2c-lcevc-orakulum-terv.md) B pontja (István: „B2 készítsd el a tervét”), `docs/codec-parity.md` LCEVC-sora
**Viszony az F2c-hez:** az F2c a B1-gyel halad, vagyis a kiinduló kétsávos MP4-et egy csak a tesztben élő író rakja össze. A B2 ennek a termékbe kerülő változata. Az F2c-t nem tartja fel.

## Cél
Ma a CFA4 egy kétsávos LCEVC-s MP4-ben (alapsáv és `lvc1` sáv) csak felismeri az LCEVC-sávot. Az alapképet játssza le, és írni egyáltalán nem tud ilyen sávot. A B2 után a CFA4:
1. az `lvc1` sávot típusosan olvassa (`lvcC` konfiguráció, `tref/sbas` hivatkozás az alapsávra),
2. az MP4-íróval ilyen sávot írni is tud (`lvc1` + `lvcC` + `tref/sbas`),
3. a másolásos exportban (remux, `crates/export/src/copy`) **megtartja** az LCEVC-sávot, ha az alapsávot is másolja. Ma ez a sáv elveszik, vagy a másolás hibával leáll.

LCEVC-kódolás nem része a B2-nek, mert a CFA4-nek nincs LCEVC-kódolója. A B2 csak a meglévő LCEVC-adatot viszi át.

## Mit ír az FFmpeg 9.1 (a forrásból, mint referencia)
- `lvc1` vizuális sample entry, benne `lvcC` (LCEVCDecoderConfigurationRecord, 13 bájtos fejléc, utána a szekvencia- és globális blokkok NAL-jai).
- Az LCEVC-sávban `tref/sbas` mutat az alapsávra. Az FFmpeg ebből készít LCEVC stream groupot, `sbas` nélkül a sávot nem párosítja.
- A minták hosszelőtagos LCEVC NAL-ok (a hossz mérete az `lvcC`-ből jön).
- A sáv mérete az **feljavított** kép mérete (például 2× az alapé).

## Lépések (külön commitok, egy PR)
| # | Mit | Hol |
|---|---|---|
| 1 | `CodecConfig::Lcevc(LcevcConfig)`: az `lvcC` beolvasása (profil, szint, chroma, bitmélység, méret, NAL-hossz) és a nyers rekord megőrzése | `crates/isobmff/src/codec.rs`, `demux.rs` |
| 2 | Az író: `lvc1` sample entry `lvcC`-vel, és `TrackConfig`-ban sávhivatkozások (`tref`, itt `sbas`) a már hozzáadott sávokra | `crates/isobmff/src/mux.rs` |
| 3 | Oda-vissza teszt: írás, olvasás, a rekord és a minták bájtra egyeznek | `crates/isobmff` tesztjei |
| 4 | **FFmpeg-orákulum:** az általunk írt fájlban az `ffprobe` LCEVC stream groupot lát, és az LCEVC-csomagok bájtra egyeznek. Fordítva is: az FFmpeg 9.1 által írt `lvc1` fájlt a mi olvasónk helyesen olvassa | `crates/isobmff/tests` |
| 5 | Másolásos export: ha az alapsáv másolódik, és egy `lvc1` sáv `sbas`-sal rá mutat, akkor az is másolódik, és az új sávszámmal mutat. Teljes fájl másolásakor mindig. Vágott másolásnál csak akkor, ha az LCEVC-sávban is IDR van minden vágási pontnál. Ha nincs, a sáv kimarad, és a `skipped` lista megmondja, miért | `crates/export/src/copy` |
| 6 | Az F2c tesztjében a tesztben élő író helyére az isobmff-író kerül (kevesebb tesztkód) | `crates/codecs/tests/lcevc_dual_track_oracle.rs` |
| 7 | Dokumentáció: `codec-parity.md` LCEVC-sora (írás és megtartás), a crate README-je | `docs/` |

Ami kimarad, és később külön döntést kíván:
- **MPEG-TS-írás 0x36-tal** (`crates/mpegts`). Ugyanez a munka TS-re, de a #1857 éppen a `crates/mpegts/src/mux.rs`-t módosítja, ezért utána jöhet.
- **A kétsávos LCEVC dekódolása** (a kodek-hátralék 10–20 órás tétele). Ezt a B2 nem csinálja meg, de a beolvasott `lvcC` és sávhivatkozás a dekódolás előfeltétele.
- Smart Cut, amely a Qt6 befejezéséig vár (tulajdonosi döntés, 2026-10-27).

## Ütközés más munkákkal (nyitott PR-ok, 2026-11-28)
| PR | Érintett fájl | Teendő |
|---|---|---|
| #1305 | `crates/isobmff/src/codec.rs`, `lib.rs` (VVC) | Az új `CodecConfig`-ág ugyanabba az enumba kerül. Csak a saját sorainkat adjuk hozzá, és a #1305 után rebase-elünk |
| #1124 | `crates/isobmff/src/mux.rs`, `concat.rs` | A `tref`-írás a `mux.rs`-t érinti. A #1124 beolvasztását megvárom, vagy a gazdával egyeztetem a sorrendet (`docs/coordination.md` §2.8) |
| #1857 | `crates/export/src/copy/compatible.rs`, `crates/mpegts` | Az 5. lépés a `copy` modult érinti. A #1857 után jön |

A sorbanállási szabály szerint ezeket nem előzöm meg. Ha bármelyik sokáig nyitva marad, a B2 1–4. lépése (csak isobmff) előbb mehet, az 5. lépés pedig utána.

## Elfogadás
- `cargo xtask ci` és a workspace-tesztek zöldek, az FFmpeg-orákulum zöld a 9.1-gyel (`CFA4_REQUIRE_ORACLES=1`).
- Nincs új külső függőség, a rétegszabály (`cargo xtask layers`) nem sérül: az `lvcC` beolvasása az isobmff crate-ben marad, a `cfa4-lcevc` csak konstansot ad.
- Az eddigi MP4-kimenet bájtra változatlan, ha nincs LCEVC-sáv.

## Becslés
Kb. 6–10 óra munka: isobmff 3–4 óra, másolásos export 2–4 óra, tesztek és dokumentáció 1–2 óra.

## Jóváhagyásra
- **A)** A B2 ebben a formában (1–7. lépés, TS és dekódolás nélkül). **Javaslat: igen.**
- **B)** Sorrend: a B2 az F2c után és a #1124 / #1305 / #1857 beolvasztása után induljon. Ha ezek két hétnél tovább nyitva maradnak, az 1–4. lépés előbb mehet. **Javaslat: igen.**
- **C)** A vágott másolásnál, ha az LCEVC-sávban nincs IDR a vágási pontnál, a sáv maradjon ki figyelmeztetéssel (javaslat), vagy a másolás álljon le hibával.
