# cfa4-vvc-decode

The out-of-process H.266/VVC decoder helper (ADR 0013, VVC-02). It wraps VVdeC
(BSD-3-Clause-Clear; the licence grants no patent rights, so the helper ships in the
`cfa4-restricted-extras` package only) and speaks the CFA4 frame protocol v1 on stdin/stdout,
the same protocol as `cfa4-av2-decode` (`crates/codecs/src/external_decoder.rs` documents it).
A crash, hang or bad output becomes a `CodecError` in the engine, never a crash of CFA4.

- Build: `scripts/dev/vvc-decoder.py build` (CMake; pinned commit in `vvdec.json`; private prefix `target/vvc-decoder`).
- Test fixtures: `scripts/dev/vvc-decoder.py fixtures` (VVenC `vvencapp`, pinned in `vvenc.json`).
- Use: `CFA4_VVC_DECODER=target/vvc-decoder/bin/cfa4-vvc-decode`, cargo feature `vvc-external` of `cfa4-codecs`.
- Hello identifier `CFA4VVCD`; one `DATA` request is one access unit (Annex B).
