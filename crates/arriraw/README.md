# cfa4-arriraw

Clean-room reader for **uncompressed ARRIRAW** (layer L0, read only, GPL-3.0-or-later). Project:
CFA4-SMPTE-GAP-002, chapter D, step A1.

| Part | Standard | What |
|---|---|---|
| `parse_header`, `decode_ari` | SMPTE RDD 30 | 4096-byte `.ari` header (image, content, camera, lens, clip fields) and 12-bit packed photosites |
| `linearize` | RDD 31 / RDD 54 | 12-bit (16-bit linear) and 13-bit (18-bit linear) AL values to linear |
| `develop` | RDD 31 | white balance, caller-supplied demosaic, matrix to ARRI Wide Gamut (header or CCT tables), exposure, logarithmic encoding (EI 160 to 1600) |
| `mxf` | RDD 54 | labels (coding, CFA layout, essence containers), picture element extraction |

Not handled: HDE (RDD 51), ARRICORE (RDD 61), the RDD 55 metadata of MXF files (the caller supplies
`ProcessParams`), 18-bit processing (the standard defines the black level only for 16-bit data),
exposure indexes outside the table, writing.

**Layering.** The crate depends on no CFA4 crate. The demosaicer (`cfa4-dng`'s `demosaic`) is
passed to `develop` as a function and the MXF demuxer (`cfa4-mxf`) hands element values to
`photosites_from_element`; the code joining them lives in a higher layer. `cfa4-dng` is a
dev-dependency of the tests only.

**Clean room.** Written from the structure of the public documents (section references in the code
comments); no standard text and no sample file is included. The RDD 30 packing routine leaves the
seventh value out of its third output word; the layout is completed with `p6 & 0xFFF`, the only one
that holds all eight values and matches RDD 54's description of "12-bit packed".

**Checks.** Synthetic frames only (header builder and packer in the tests); the middle-grey value
(EI 800, relative exposure 0.18 gives 0.391) is checked. No real camera file has been verified
(`docs/development/deferred-physical-tests.md`). Fuzz target: `arriraw`.
