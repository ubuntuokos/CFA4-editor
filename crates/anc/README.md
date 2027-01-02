# cfa4-anc

Ancillary data packets (SMPTE ST 291 and relatives), layer L0, [CFA4-DECKLINK-001](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-DECKLINK-001-FINAL-1.0.md) F0.5. One implementation for the SDI area and for ST 2110-40.

**State: packet type, frame block, ST 291 words and v210 lines (F3.1).** The packet type (`AncPacket`, `AncLocation`, `AncStream`) with a checked constructor, and `encode_block` / `decode_block`, the byte block one frame's packets travel in through the frame ring (F1a.3; bounded, hostile input is an error). `st291` packs a packet into its 10-bit words (flag, DID, SDID, data count, data, checksum; even parity in b8, its inverse in b9) and scans a stream of words for packets, listing damaged ones (parity, checksum, cut short) in `faults`; `v210` reads and builds the luma and chroma streams of a v210 line. What the packets mean is elsewhere: ST 334 captions in `cfa4-captions::anc`, ST 2016-3 AFD in `cfa4-afd::anc`. ST 12-2 time code and ST 2038 come later (F3.4b, F3.5); the RFC 8331 RTP packaging stays in `cfa4-st2110`.

**Layer decision (F0.5):** L0, because `cfa4-st2110` (L0) needs it for -40 and it depends on no other workspace crate.
