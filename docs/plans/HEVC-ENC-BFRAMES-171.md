# HEVC-ENC-B (#171): B-képek a HEVC kódolóban: megvalósítási terv (jóváhagyva)

Állapot: **jóváhagyva, végleges** (István, 2026-11-29: az A–D döntési pontok jóváhagyása után a teljes tervet is: „A tervet jóváhagyom véglegesítsd és utána mehet a fejlesztés”). Kód a jóváhagyás időpontjában nem készült. Az ág (`claude/hevc-enc-bframes`) üres, a mainről indult.

## Cél
A `crates/hevc/src/encode` jelenleg csak I és P képeket kódol (egy lista, 2Nx2N, megjelenítési sorrend = kódolási sorrend). Cél: hierarchikus B mini-GOP (bi-predikció, merge/AMVP a 1. listához, újrarendezés DTS/PTS-sel, nem referencia B képek). Várt nyereség azonos minőségen: 15–25 %.

## Felmérés (a kódból)
- `ctu.rs`: a mozgáskeresés, a merge-jelöltek és a `write_cu` csak a 0. listát ismeri; `mvf_valid` kifejezetten tiltja a list1-et; `MvCtx.no_backward_pred` fixen `true`; `col = refs[0].first()`.
- `headers.rs`: a szelet-fejléc csak P-t ír (`slice_type` 1, csak negatív RPS); az SPS-ben `num_reorder_pics = 0`.
- `mod.rs`: `encode()` képenként egy csomagot ad, `dts == pts`; a DPB "legutóbbi N" sor.
- Már megvan és újrahasznosítható: a dekóder `motion_compensate` kétirányú ága (`pred0`/`pred1`), `derive_merge`/`derive_amvp` B-szeletre, a belső dekóderes rekonstrukció (az enkóder képe nem csúszhat el).

## Tervezett felépítés
1. **API**: `EncoderConfig.bframes: u8` (0 = mostani viselkedés, alapértelmezett 0; 1–3 használható), `hierarchical: bool` (alapérték igaz, ha `bframes ≥ 2`). `Packet.frame_type` kap `B` (referencia) és `BNonRef` értéket, `Packet.dts` valódi DTS lesz.
2. **Ütemezés (mod.rs)**: a bemeneti képeket `bframes + 1` darabos csoportban gyűjtjük; a csoport utolsó képe P (vagy IDR), a köztes képek B-k, felezőpont-rekurzióval (lo, hi → mid). A levelek nem referencia B (NAL TRAIL_N), a belső B-k referencia (TRAIL_R). `flush()` a részleges csoportot a legutolsó képpel zárja. Szimulált `num_reorder_pics` és `max_dec_pic_buffering` kerül az SPS/VPS-be.
3. **DTS/PTS**: `dts[k] = pts_rendezett[k − R]` (R = reorder mélység), az első R csomagra a kezdő lépésköz alapján visszaextrapolálva; garantáltan `dts ≤ pts`. Az MP4 composition offset (ctts) ebből a meglévő export-úton adódik. **Ellenőrizendő:** hogy az `cfa4-export` MP4/TS írója a `Packet.dts`-t már átveszi-e (ha nem, külön, kis módosítás kell).
4. **DPB/RPS**: a kódoló DPB-je POC szerint rendezett referenciaképek halmaza; minden kép RPS-e a teljes DPB (használt jelzővel); a kiesési szabály: a függő B-k lo/hi horgonyai és a legutóbbi `refs` kép marad. Szelet-fejléc: negatív és pozitív RPS, `num_ref_idx_l0/l1`, `collocated_from_l0=0`, `mvd_l1_zero_flag=0`.
5. **Referencialisták**: az alapértelmezett szabály (8.3.4): L0 = előző képek közelség szerint, majd a következők; L1 fordítva. `no_backward_pred` a valós POC-okból, a TMVP kollokált kép `refs[1][0]`.
6. **CU szintű bi-predikció**: `Mode::Amvp` kiterjesztése `pred_dir` (L0/L1/BI), két `ref_idx`/`mvd`/`mvp` mezőkkel; `inter_pred_idc` szintaxis (ctx: mélység, 8x8 → csak uni); `ref_idx_l1`, `mvd_l1`, `mvp_l1_flag`; CABAC init típus B-hez (2). Keresés: L0 és L1 külön uni-keresés, majd a két legjobb mozgásvektor kétirányú SATD-értékelése, és egy kör közös finomítás; merge-jelöltek (kombinált bi, zéró) a dekóder meglévő levezetésével.
7. **Tesztek**: bit-pontos körút a dekóderen és ffmpeg-en (`check_ffmpeg`) `bframes` ∈ {1, 2, 3} × 8/10 bit × több szelet; DTS ≤ PTS és monoton DTS; MP4 hvcC/ctts körút; RD-mérés (BD-ráta a P-only ellen a tesztkliprén, a szám a PR-ben, nem hardcode-olt küszöb).
8. **Dokumentáció**: `crates/hevc/README.md`, `docs/codec-parity.md` sor, `docs/gaps.md`, és az exportbeállítás (`bframes` preset-függő alapérték) külön issue-ban.

## Lépések (egy PR, de külön commitok)
1. Szelet-fejléc + RPS + SPS reorder + ütemező (B képek még csak uni/L0 merge-gel, működő mini-GOP).
2. L1 és bi-predikció a CU szintaxisban, mozgáskeresés.
3. Hierarchia, nem referencia B, DPB-kiesés.
4. Tesztek, mérés, dokumentáció.

## Döntési pontok (A–D jóváhagyva: István, 2026-11-29)
- **A. Alapérték**: `bframes = 0` marad (ne változzon a meglévő kimenet); az exportban az alapértelmezés bekapcsolása külön lépés.
- **B. Legnagyobb mini-GOP**: 4 kép (`bframes ≤ 3`) az első PR-ban; hosszabb később.
- **C. DPB-méret**: a szint DPB-határát nem ellenőrzöm pontosan az első PR-ban (`refs` és `bframes` együtt korlátozva: 4K-n legfeljebb `refs=2`); a pontos szintellenőrzés külön issue.
- **D. Packet API**: `FrameType` bővítése (`B`, `BNonRef`) törő változás a `cfa4-export` felé: ott egyszeri illesztés szükséges.

## Kockázat
Közepes: a CU-szintaxis bővítése a legnagyobb rész; minden hibát azonnal megfog a belső dekóder (az enkóder képe a dekóderé), és az ffmpeg-oracle. Becsült méret: ~900 sor kód + ~300 sor teszt.
