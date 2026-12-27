# cfa4-ingest-capture

The capture recorder backend of the ingest core `cfa4-ingest` (layer L3, CFA4-DECKLINK-001 F1a.7).
`CaptureRecorder` implements the core's `Recorder` trait on any `cfa4-capture` stream (DeckLink,
mock, replay). The core (state machine, extent view, events, recovery) belongs to the TV-INGEST
thread and is not changed here.

- File: MXF OP1a (ST 378) with uncompressed v210 pictures (ST 384), 24-bit PCM of all channels,
  the start time code (drop frame too) and one ANC element per frame (ST 436).
- `pump(handle, max)` takes frames from the device and writes them; the caller drives it (no
  thread, no clock), so a test is exact.
- No silent loss (`RecordReport.lost`): a dropped frame is filled with the last picture and
  silence (audio and picture stay in step); frames in another video mode after a format change
  are not written; markers are counted (an OP1a file has no marker track).
- Not yet: interlaced capture, segmentation and the growing-file `ExtentView` (F1b with the
  DeckLink provider), recording into the project (F1a.10, needs `files.stage.*`).

Tests: `cargo test -p cfa4-ingest-capture --release` (the mock device into a file that
`cfa4-mxf` reads back, dropped frames, markers, bad jobs, SMPTE 12M time code).
