# cfa4-midi

Musical score, Piano Roll data, Standard MIDI File / MusicXML interchange, and the first-round
SF2/SFZ sampler contracts for CFA4 (`CFA4-AUDIO-LAYER-MASTER-PLAN-001` FINAL 1.1, M4, D9, U8).

Layer L1. Depends on `cfa4-time` (L0). Hardware control-surface MIDI stays in `crates/surface*`
(`CONTROL-SURFACE-001`); this crate is the musical sequencer / score path only.

Every musical, timeline and hit-point timestamp is a [`cfa4_time::Tick`]. Audio output is 32-bit
float planar; the default rate is 48 kHz, with 44.1 / 88.2 / 96 / 176.4 kHz also accepted.

The crate never downloads a soundfont or a model (R4.7). A bank is loaded only from a local path
after an optional SHA-256 check. CLAP/LV2 hosting is a process-isolated contract for the second
step; this crate does not link a plugin binary.

No `unsafe`, no panics on hostile input.

`bank` renders a score offline on a local SF2 preset or SFZ file (`open_instrument`, `BankSampler`,
`write_wav`). It plays key and velocity ranges, root key, tuning, attenuation, pan, loops and the
envelope's attack and release; filters, LFOs, modulators and the other envelope stages are not
applied. SFZ samples must be WAV files below the SFZ file's folder.

Both offline synths follow channel automation: CC 7 (volume), CC 10 (pan), CC 11 (expression),
CC 64 (sustain pedal) and pitch bend (±2 semitones). Aftertouch and other controllers are kept in
the score and exported, but do not change the built-in sound.
