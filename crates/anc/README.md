# cfa4-anc

Ancillary data packets (SMPTE ST 291 and relatives), layer L0, [CFA4-DECKLINK-001](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-DECKLINK-001-FINAL-1.0.md) F0.5. One implementation for the SDI area and for ST 2110-40.

**State: packet type and frame block.** The packet type (`AncPacket`, `AncLocation`, `AncStream`) with a checked constructor, and `encode_block` / `decode_block`, the byte block one frame's packets travel in through the frame ring (F1a.3; bounded, hostile input is an error). The ST 291 packing and checksum, ST 334 captions, ST 2016-3 AFD, ST 12-2 timecode and ST 2038 come in F3.1; the RFC 8331 RTP packaging stays in `cfa4-st2110`.

**Layer decision (F0.5):** L0, because `cfa4-st2110` (L0) needs it for -40 and it depends on no other workspace crate.
