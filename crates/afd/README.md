# cfa4-afd

SMPTE ST 2016-1 Active Format Description (AFD) and Bar Data, CFA4-SMPTE-GAP-002 SZ-D
([plan](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SMPTE-GAP-002.md), chapter B). Pure Rust, no I/O; depends on `cfa4-anc` (L0), `serde`, `serde_json` and `thiserror`.

- `Afd`, `AfdCode`: the 4-bit code with the coded frame's aspect bit, the information byte
  (`to_byte`, `from_byte`), the meaning of each code in a 4:3 and a 16:9 frame (`format`) and the
  preferred form of a duplicate code (`preferred`). Reserved codes have no meaning.
- `BarData`: none, a top/bottom pair or a left/right pair, and the five-byte coding with the `11`
  marker bits (`to_bytes`, `from_bytes`). The ATSC A/53 flags byte (low nibble `1111`) is read.
- `VideoFormat`: the seven production formats of Table 2 with their line numbering (first and
  second field lines for interlaced formats), `letterbox_bars`, `pillarbox_bars`.
- `active_image`: the active image rectangle for an AFD and Bar Data. The AFD decides, except that
  codes `0000` and `0100` take their exact extent from the Bar Data (§8). With no way to know the
  extent the whole frame is returned with `exact` false.

- `anc`: the ST 2016-3 packet content (DID 41h, SDID 05h, eight user data words) mapped to `Afd` and `BarData` and back (DECKLINK F3.4.1). The carrier packet, its parity and checksum are `cfa4-anc`'s.
- `AfdTrack` (`track`): the AFD of a recording as change points, with counters and the `<media>.afd.json` side file (`cfa4-afd-track/1`), read with bounds (DECKLINK F3.4.2–F3.4.3).

Not here: the KLV coding of ST 2016-5. Pan-Scan
(ST 2016-2) is not covered.

Checks: the two examples of Annex B (1280 x 720p, 1920 x 1080i) and the line numbers of Table B.2
(top and bottom bars, both fields) are tests; every code and aspect bit round trips; hostile
bytes and bar numbers are errors. Limit: a pillarbox needs a left bar of at least one pixel, as
pixel -1 cannot be coded. The first field is taken as the even rows for the 480 and 576 line
interlaced formats too, as Table B.2 shows it for 1080i.

Written from the public document's section and table numbers; no text of the standard is
reproduced and nothing of it is in the repository.
