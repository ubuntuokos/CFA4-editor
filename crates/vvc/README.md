# cfa4-vvc

Clean-room H.266/VVC bitstream parsing from ITU-T H.266 (08/2020 and later editions; ISO/IEC 23090-3),
the Rust side of ADR 0013 and VVC-02 of `docs/plans/CFA4-VVC-PLAN-001-2026-11-07.md`. L0: depends only on
`cfa4-bitstream`. It decodes no pictures: decoding runs in the `cfa4-vvc-decode` helper process
(VVdeC, `packaging/vvc-decode/`); this crate gives the engine what it needs around it.

| Feature | Where |
|---|---|
| NAL unit header, NAL unit types (Table 5) | `NalHeader`, `NalType` |
| Annex B access-unit splitting (§ 7.4.2.4.3 boundaries: AUD, parameter sets, picture header, first slice) | `annexb_access_units`, `split_access_units` |
| Random access (IDR, CRA, GDR) and non-reference pictures (`ph_non_ref_pic_flag`) | `is_random_access`, `is_disposable` |
| `vvcC` configuration box payload (ISO/IEC 14496-15 § 11.2.4.2) | `VvcConfig` |
| Sequence parameter set up to the bit depth: profile/tier/level incl. general constraints info, picture size, conformance window, sub-pictures, chroma format, bit depth | `Sps` |
| Field pictures: parity from the frame-field information SEI message (payload type 168, H.274 § 8.19) | `field_parity`, `Parity` |

Everything is hostile-input safe: no panics, bounded allocation, every number checked.
