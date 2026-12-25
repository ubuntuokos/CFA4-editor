# cfa4-pgs

Pure-Rust (no `unsafe`) decoder for PGS, the bitmap subtitles of Blu-ray (`.sup` files, Matroska
`S_HDMV/PGS`, MPEG-TS stream type 0x90). L0 crate, depends only on `thiserror`. Codec backlog item
CB-M.5 ([plan](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CODEC-BACKLOG-2026-10-27.md)).

## Sources

Own code from the public format description (segment layout, run-length code, YCrCb palettes as
documented for `.sup` files). No third-party code is used, so there is no entry in the reused-code
register. ffmpeg is only a test oracle.

## Status

- Segments PCS, WDS, PDS, ODS (also split over several segments), END; composition states (epoch
  start clears objects and palettes, acquisition point, normal), palette-only updates, up to two
  composition objects, cropping, the forced flag.
- `Decoder::feed_sup` (`.sup`, with `PG` resync), `Decoder::feed_block` (one Matroska block);
  output as `Event::Show` (straight RGBA bitmaps, BT.709 for height >= 720, BT.601 below) or
  `Event::Clear`; `cues` / `parse_sup` pair them into start/end cues. Times are 90 kHz;
  `pts_to_ticks` converts exactly to `cfa4_time::Tick` units.
- Damaged segments are skipped and counted; object sizes and counts are bounded.

Not done: compositing onto video (a subtitle-layer task), MPEG-TS stream demultiplexing of stream
type 0x90 (the segments are the same), interactive graphics (IGS, menus).

## Tests

Synthetic display sets, hostile input, and `tests/oracle.rs`: the 38 MB sample
`sub/BluRay/title03_track2.sup` from <https://samples.ffmpeg.org/> (put it into
`target/fixtures/fate/`; local only, tests skip without it) decoded without damaged segments, and
display set 3 compared with ffmpeg's overlay rendering (maximum difference 1 level of rounding).
