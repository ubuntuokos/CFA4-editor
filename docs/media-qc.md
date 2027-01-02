# Media QC

Local quality control of media files before and after a render (`crates/qc`, `cfa4-qc`, layer
L3). Plan and owner decisions: [plans/MEDIA-QC-2026-10-27.md](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/MEDIA-QC-2026-10-27.md).

QC reads media and writes its own report. It never changes a project, a timeline or render
settings, needs no cloud service, and runs on the CPU (a GPU path is optional). Measurements
use CFA4's own demuxers and decoders. An optional **second opinion** from FFmpeg (the `crosscheck.*`
checks, below) compares a second, independent reading of the file with the own one; it needs a build
with the `ffmpeg` feature and is `NOT_RUN` otherwise
([ADR 0005](adr/ADR-0005-media-backends.md), section 8 of the
[plan](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/MEDIA-QC-2026-10-27.md)).

Status: stages A–G of the plan are on `main` (report schema, profiles, input, integrity, audio and picture checks,
`cfa4-cli qc`, the engine's `qc.*` commands, the export queue's QC state and the Qt 6 Quality
Check window, [qt-gui.md](qt-gui.md#export-window), the end-to-end test and the packaging check). `video.referenceSsim` reports NOT_RUN until
the engine supplies preview references.

## Command line

```sh
cfa4-cli qc export.mp4 --expect plan.json --out export.mp4.cfa4qc.json
cfa4-cli qc export.mp4 --profile my-profile.toml      # report JSON on stdout
cfa4-cli qc export.mp4 --contact-sheet export.qc.png # also write the contact sheet
cfa4-cli qc export.mp4 --no-decode                    # only what the file says about itself
```

`--profile` takes a built-in id, the id of one of your own profiles, or a `.toml` file.
`cfa4-cli qc profiles list`, `qc profiles show <id|file.toml>` and `qc profiles check <file.toml>`
list the profiles, print one, and say whether a file is a usable profile.

Your own profiles live in `$XDG_CONFIG_HOME/cfa4/qc-profiles/<id>.toml` (else
`~/.config/cfa4/qc-profiles/`). The id is the file name and can only use `a-z`, `0-9` and `-`
(at most 64 characters, never a path, never a built-in id). The report records the profile's
`id`, `version` and `sha256`, so an edited profile is told apart from the one a report used.

The report is written atomically. Exit code: 0 PASS, 3 WARN, 4 FAIL, 5 INCOMPLETE (1 is an
error, 2 a usage error).

`--expect` is the render plan, JSON; every field is optional and a check whose expectation is
missing reports NOT_RUN ("no render plan given"):

```json
{"video": true, "frames": 240, "frameRate": {"num": 24000, "den": 1001}, "width": 1920,
 "height": 1080, "videoCodec": "H.264", "audioTracks": 1, "audioChannels": 2,
 "sampleRate": 48000, "audioCodec": "AAC", "subtitleStreams": 0}
```

## Engine commands

The engine runs QC as a background job (followed in `jobs.list`, cancelled with `jobs.cancel`),
so every frontend, the control channel and MCP use the same commands:

| Command | Does |
|---|---|
| `qc.run` `{"path"?, "queueItem"?, "profile"?, "expect"?, "captions"?, "wait"?}` | checks a file, or a finished queued export; for a queue item the render plan (frames rendered, rate, size, audio) and the links (project, sequence, export job, preset, render outcome) come from the item; `expect` refines the plan |
| `qc.report.get` `{"path"}` | the verified report of a file (or its report path): verdict, summary, contact sheet path, the review questions and the full report |
| `qc.review.save` `{"path", "review"}` | stores the human review (answers, findings with severity, time code and note) in the report and recomputes the verdict |
| `qc.profiles.list` | the built-in profiles and the user's own (`source`: `builtin` or `user`), with their checks; a user file that cannot be used is listed under `unusable` with the reason |
| `qc.profiles.get` `{"id"}` | one profile with its TOML text, `version` and `sha256` |
| `qc.profiles.validate` `{"toml"}` | whether a text is a usable profile, and whether it can be saved as a user profile |
| `qc.profiles.save` `{"toml"}` | validates and saves a user profile atomically; the `version` rises above the one on disk when the profile changed, an unchanged profile is left as it is |
| `qc.profiles.duplicate` `{"from","id","title"?}` | copies a built-in or user profile under a new id (version 1) |
| `qc.profiles.delete` `{"id"}` | removes a user profile (a built-in one is refused) |
| `qc.index` | the reports recorded for the saved project |

`export.queue.add` takes `"qc": "<profile>"` (or `true` for `delivery-web`): each output is
checked when it finishes. `export.queue.list` shows each item's `qc` state (`notChecked`,
`running`, `passed`, `warned`, `failed`, `incomplete`, with the report path) next to its render
`status`: a render that finished is `done` even when QC fails it.

Storage: the report is `<export>.cfa4qc.json` and the contact sheet `<export>.cfa4qc.png`,
written atomically next to the export; a saved project also gets
`<project>.cfa4qc/index.json` (one entry per export, the latest check wins). QC never writes
the project file.

## What the input and integrity checks look at

The file is opened with CFA4's own demuxers (`cfa4-media`, `cfa4-codecs`) and read in place.
For **MP4 / MOV** (the containers CFA4 exports H.264, HEVC and AV1 to) QC also reads the sample
index and decodes every video and audio sample with CFA4's software decoders, sample by sample,
so a damaged picture is reported at its frame and time code instead of being concealed as
playback would. A decoder that crashes on a sample is reported as a decode error. Every
other container (MXF, Matroska, …) is decoded through the same playback reader the editor uses:
each picture and each audio block is decoded and measured (picture and audio checks, `integrity.decode`,
`integrity.frameCount`), so a damaged picture is reported at its frame. The checks that read the
MP4 sample index itself (timestamps, container duration and A/V sync, `tmcd` timecode, subtitle
counts) still report NOT_RUN there ("sample-level analysis covers MP4 / MOV only"); the
format-specific MXF index and metadata checks (AS-11, MCA labels) are separate TV-F1 items. A stream with no decoder in this build (for example an AV1 profile the
decoder does not support) makes `integrity.decode` NOT_RUN, never PASS.

| Check | Looks at |
|---|---|
| `probe.open` | the file opens; container, stream counts |
| `probe.video` | codec, size, frame rate, time base, pixel format, pixel aspect; against the plan |
| `probe.color` | primaries, transfer, matrix, range, HDR metadata (PQ without mastering metadata warns) |
| `probe.audio` | sample rate, channels, codec per stream; against the plan |
| `probe.timecode` | the MP4 / MOV `tmcd` track: present (WARN when missing), start timecode in the detail, and a counter that runs on from sample to sample (a jump is an event; the day wrap is not a jump). Other containers: NOT_RUN (TV-F1, TV-02) |
| `probe.consistency` | duration present, empty tracks, codec setup changes, variable frame rate (warn), broken timestamps |
| `integrity.decode` | every sample decodes (errors with frame / time code) |
| `integrity.frameCount` | decoded pictures minus the planned frame count |
| `integrity.duration` | presented video duration (edit list applied) minus the planned one, ms |
| `integrity.frames` | decode timestamps going backwards, two pictures at one time (FAIL), pictures the decoder did not return, size changes; steps longer than 1.5 frame periods (WARN, the frames a constant-rate plan misses). Repeated identical pictures are counted in the detail, not judged: stills repeat by design |
| `integrity.avOffset` | end of the first audio track minus end of the video, ms (a different start is noted) |
| `integrity.streams` | video present or not, audio track count and channels, subtitle streams; against the plan |

## What the audio and picture checks look at

They measure the samples the integrity decode returns, so the file is read once. Audio is cut to
the track's edit list first (encoder priming and padding are not measured): what is measured is
what plays. Each audio check is judged per track and reports the worst track; the detail lists
every track.

| Check | Measures |
|---|---|
| `audio.loudness` | integrated loudness, ITU-R BS.1770-4 / EBU R128 (`cfa4-audio-dsp`), LUFS. A track with nothing above the −70 LUFS gate reports −70. Shorter than 0.4 s: NOT_RUN |
| `audio.loudnessRange` | loudness range, EBU Tech 3342, LU. Shorter than 3 s: NOT_RUN |
| `audio.truePeak` | maximum true peak (4× oversampled, BS.1770), dBTP. Digital silence reports −150 |
| `audio.clipping` | samples at or above 32767/32768 of full scale, over all channels and tracks; runs of 3+ clipped sample frames are events with their time |
| `audio.silence` | stretches of 2 s or more below −60 dBFS (WARN, with start and end); a whole track below −60 dBFS (FAIL) |
| `audio.layout` | decoded channel count against the plan (FAIL); a channel below −60 dBFS while another carries signal (WARN). Per-channel peaks and dual mono are in the detail |
| `video.black` | black pictures: 98 % of the luma at most 10 % above black (as `ffmpeg blackdetect`). Runs inside the programme WARN with start and end; black at the very start or end (fades, slates) is counted in the detail only; an all-black file FAILs |
| `video.scan` | declared field order against measured combing (a line differs from both neighbours in the same direction by more than 24 of 255 levels at 0.5 % of the sampled pixels). A stream declared progressive with combing in at least 10 % of the pictures, or declared interlaced without any combing, WARNs; 16-bit pictures are not measured (NOT_RUN when none can be) (TV-F1, TV-02) |
| `video.frozen` | a frozen picture: consecutive pictures whose mean luma difference (64×36 grid) is at most 0.5 of 255 levels, held for 2 s or more (50 pictures when there are no presentation times). Black pictures are left to `video.black`. Each run WARNs with start and end; a pre-screen to look at, not a verdict (stills and slates are legitimate). Not in a built-in profile yet: name it in a profile (TV-F1) |
| `video.flash` | flash pre-screen by the public ITU-R BT.1702 / Ofcom rule, on the whole picture's mean relative luminance (64×36 grid, gamma 2.4 undone): a swing of 0.10 or more is a transition, two opposing transitions whose darker level is below 0.80 are a flash, more than 3 flashes in any 1 s WARN (start and end of the stretch). On a 64×36 colour grid it also tests flashes weighted by area (at least 25 % of the cells must change by a transition between two pictures), saturated-red flashes (R/(R+G+B) ≥ 0.8 in one of the states and a change of R−G−B of at least 20/320 in linear light over 25 % of the cells) and regular stripes (more than 5 light-dark pairs along at least 25 % of the rows or columns, on screen for 0.5 s or more); findings are prefixed `area-weighted:`, `red:` and `pattern:`. Stripes finer than a grid cell and diagonal stripes are not seen. **Information, not certification**; certified checking needs an external tool. Optional in both built-in profiles |
| `mxf.as11` | MXF only (a file that is not MXF FAILs): AS-11 Core / UK DPP metadata. A file with no AS-11 framework FAILs; with a known `ShimName` (`UK DPP HD` / `UK DPP SD`) the metadata, the OP1a pattern and the programme parts are checked by the same rules the writer enforces (`cfa4-mxf` `as11_shim`); an unknown shim name is the file's own and only the parts are checked. One event per problem. Not in a built-in profile: name it in the profile of an MXF delivery (TV-F1) |
| `mxf.mca` | MXF only: the multichannel-audio labels of the sound (ST 377-4). No channel labels at all WARNs; labels that do not cover each channel once, a label with no dictionary entry, or a channel pointing at a missing soundfield group FAIL. Not in a built-in profile (TV-F1) |
| `video.clipBlack`, `video.clipWhite` | share of luma samples beyond the EBU R 103 limits, −1 % and 103 % (8-bit limited range: below 13.8, above 241.6; full range: the first and last code), %. The worst picture is an event |
| `video.contactSheet` | 12 evenly spaced pictures in a 4-column PNG for the human review; the detail lists their frames and time codes and the PNG's SHA-256 (`--contact-sheet` writes it, and the path goes in the detail) |
| `video.referenceSsim` | NOT_RUN: needs the preview reference frames the engine supplies (stage E) |

When the render plan rules out audio (`"audioTracks": 0`) or video (`"video": false`) and the
file agrees, those checks report PASS with the reason "not applicable: …" and no value. Without
such a plan a missing stream is no evidence: the checks report NOT_RUN. Loudness and true peak
agree with `ffmpeg -af ebur128=peak=true` to 0.1 LU / 0.1 dB on the test material.

## Checks

Every check has a stable id (`crates/qc/src/catalog.rs`). A check either measures a **value**
in a fixed unit, judged by the profile's bounds, or reports **findings** (events with a frame
or time code). Ids are part of the report format and are never renamed.

| Group | Ids |
|---|---|
| input | `probe.open`, `probe.video`, `probe.color`, `probe.audio`, `probe.timecode`, `probe.consistency` |
| integrity | `integrity.decode`, `integrity.frameCount` (frames), `integrity.duration` (ms), `integrity.frames`, `integrity.avOffset` (ms), `integrity.streams` |
| audio | `audio.silence`, `audio.clipping` (samples), `audio.truePeak` (dBTP), `audio.loudness` (LUFS), `audio.loudnessRange` (LU), `audio.layout` |
| picture | `video.contactSheet`, `video.black`, `video.scan`, `video.clipBlack` (%), `video.clipWhite` (%), `video.referenceSsim` (SSIM) |
| second opinion | `crosscheck.streams`, `crosscheck.duration` (ms), `crosscheck.frameCount` (frames), `crosscheck.loudness` (LU) |

### Second opinion (`crosscheck.*`)

A second media engine reads the file too, and the checks compare its reading with CFA4's own. The
engine is FFmpeg, in process through `cfa4-ffmpeg` and the router (task `qc.crosscheck`, never the
`ffmpeg` command; ADR 0005). `cfa4-qc` (L3) only knows the `CrossCheck` trait; `cfa4-ffmpeg`
implements and registers it with `cfa4_ffmpeg::register()`. FFmpeg supplies samples only: the
loudness is still measured by CFA4's own meter, so a difference is a difference between decoders.

| Check | Compares | Verdict |
|---|---|---|
| `crosscheck.streams` | stream count, kind, codec (names are mapped: `H.264` is `h264`), size, audio channels, sample rate | any difference FAILs |
| `crosscheck.duration` | the engines' durations, ms | within one frame PASS, two WARN, more FAIL |
| `crosscheck.frameCount` | decoded pictures | any difference FAILs |
| `crosscheck.loudness` | integrated loudness of the second decode against the QC's own, LU | 0.1 PASS, 0.5 WARN, more FAIL |

The checks are `optional` in the built-in profiles (v2), so a failing cross-check is a WARN and a
build without FFmpeg stays complete. They are **never PASS without a second reading**: no `ffmpeg`
feature in the build, FFmpeg switched off (Settings ▸ Media Backends; `cfa4-cli qc` reads the
switch from the data directory's `preferences.json`), a refused FFmpeg version, a file FFmpeg
cannot decode, a crash inside FFmpeg or a cancelled run give `NOT_RUN` with the reason (a file
FFmpeg alone cannot open is a finding). The report's `tools.ffmpeg` names the FFmpeg version when
the second reading ran, otherwise it is `null`. Two correct decoders can differ (for example on
lossy audio), which is why the loudness bound is wider than the 0.1 LU of the measurement oracle.

### Caption QC (module `cfa4_qc::captions`, TV-F1d)

Timing and layout rules on a parsed caption document (`cfa4-captions`), rule-based: `captions.empty`, `captions.order`, `captions.overlap`, `captions.duration` (default 833 ms to 7 s on screen), `captions.readingSpeed` (17 characters per second), `captions.lineLength` (42 characters) and `captions.lineCount` (2 lines). Every limit is a field of `CaptionLimits`. Inline tags do not count as characters. The module only reads. In a QC run the rules are the checks `captions.empty`, `captions.order`, `captions.overlap`, `captions.duration`, `captions.readingSpeed`, `captions.lineLength` and `captions.lineCount` (group `captions`): the caption file reaches the run as `Options::captions` (a parsed `cfa4_captions::Document` and its limits) or, in the engine, as the `captions` parameter of `qc.run` (path of an SRT, WebVTT, SCC, MCC, STL, TTML, DFXP or ASS file; the format is detected from the content). Each check lists its rule's findings at the cue (start and end tick, cue number); a failing optional check is a WARN. **Without a caption file the checks are `NOT_RUN`, never PASS.** The limits are the defaults of `CaptionLimits`; the built-in `broadcast-ebu-r128` profile lists the checks as optional.

`integrity.frameCount` and `integrity.duration` are the difference from the render plan
(0 = as planned).

## Profiles (`cfa4-qc-profile/1` and `/2`)

A profile is a TOML file that lists the checks to run, whether each is `mandatory` (default) or
`optional`, and for value checks the bounds:

- inside `pass` → `PASS`;
- inside `accept` but outside `pass` → `WARN`;
- outside `accept` (or outside `pass` when there is no `accept`) → `FAIL`;
- no finite value → `NOT_RUN`.

A value check reports `PASS` without a value only when it does not apply (reason starting with
"not applicable: ", see above).

`human_review = "mandatory"` makes the guided human review part of the verdict. There is no
global threshold: loudness and picture bounds always come from the profile chosen for the
export's purpose. Unknown keys and unknown check ids are errors. Raise `version` whenever a
bound changes; a report records the profile's id, version and the SHA-256 of its file.

Built-in: [`delivery-web`](../crates/qc/profiles/delivery-web.toml) (v2, v1 plus the optional `crosscheck.*` checks): online platforms,
loudness −15…−13 LUFS (warn to −16…−12), true peak ≤ −1 dBTP (warn to 0), frame count exact,
duration and A/V end within one frame at 23.976 fps.

[`broadcast-ebu-r128`](../crates/qc/profiles/broadcast-ebu-r128.toml) (v2, with the optional `crosscheck.*` checks): broadcast delivery by
EBU R 128. Programme loudness −23 LUFS ±0.5 (warn to ±1), true peak ≤ −1 dBTP (no warning band),
no clipped samples, loudness range reported (optional), frame count exact, duration and A/V end
within one frame at 25 fps (40 ms). The bounds are the owner's decision (2026-11-28); copy the file
for a broadcaster's own spec.

**Archive and mezzanine profiles** (`cfa4-qc-profile/2`, owner decision 2026-12-19, plan `MEDIA-QC-2026-10-27` chapter 9): there is no fixed
"archive" threshold, because how to archive is the user's choice. Four starting points ship in the library, each a starting point, not a standard:

| Id | What it asks for |
|---|---|
| `archive-ffv1-mkv` | FFV1 in Matroska, 10 bit or more with 4:2:2 or 4:4:4 (8 bit and 4:2:0 warn), PCM audio of 24 bit or more at 48 or 96 kHz (16 bit and 44.1 kHz warn), clean full decode, exact frame count, human review mandatory |
| `archive-prores-mov` | ProRes 422 HQ or 4444 in QuickTime, 10 bit or more, PCM audio of 24 bit or more at 48 kHz, clean full decode, exact frame count, human review mandatory |
| `mezzanine` | ProRes 422 or DNxHR in QuickTime or Matroska, 10 bit or more (8 bit warns), PCM audio of 16 bit or more, clean full decode, exact frame count, human review optional |
| `custom-blank` | the file opens, decodes cleanly and has the planned frame count; the template for your own profile |

A `/2` profile may carry `[target.container]`, `[target.video]`, `[target.audio]`, `[target.loudness]` and `[tolerance]` sections; the engine turns them into
check rows when the profile loads (`probe.container`, `probe.videoFormat`, `probe.colorTarget`, `probe.audioFormat`, and the loudness, frame count, duration and A/V
offset bounds). A row written by hand next to a target that sets the same thing is an error. Bit depth and chroma subsampling come from the
stream's pixel format; a label the probe cannot read gives `NOT_RUN`, never PASS. `decode_errors` accepts only `0`. In the Qt6 GUI you pick a
profile in the Quality Check window and in the Export panel, and **Profile…** opens the editor ([qt-gui.md](qt-gui.md)); a built-in profile opens as a copy
under `my-<id>`.

**UWA parameter profiles** (`cfa4-qc-profile/2`, owner-approved 2026-12-23, plan `CODEC-BACKLOG-PLAN`, chapter "UWA-szabványok hasznosítása", item U2):
`uwa-012-1-programme-4k` / `uwa-012-1-programme-8k` (T/UWA 012.1-2023: MXF OP1a, 4:2:2 or 4:4:4, 10 or 12 bit, BT.2020 HLG or PQ, audio 48 kHz
or higher, true peak ≤ −2 dBTP, loudness −24 LKFS ±2 LU, A/V offset 20 ms, warn to 60 ms), `uwa-012-3-avs2-4k` / `uwa-012-3-avs3-8k`
(T/UWA 012.3-2022: picture size, 4:2:0, 10 or 12 bit, BT.2020 HLG or PQ), `uwa-008-4k-edited-exchange` / `uwa-008-4k-compressed-exchange`
(T/UWA 008-2022 §4.3.1 / §4.3.2: 3840×2160 or larger, 10 bit or more, BT.2020 HLG or PQ, 48 kHz). They check parameters only: a pass is not an
UWA certification and the profiles never say "compliant". The standards' text is not copied; only the numeric requirements are. Not checked
because no QC check measures it yet: bitrate and bitrate window, frame rate, GOP length, CBR fluctuation, signal range, programme length.
The codec is not constrained either (the probe labels of AVS2/AVS3/XAVC-I/JPEG XS are not settled); the picture size, depth, chroma and colour are.

## Resumable run (TV-F1)

The full decode is the slow part, and it runs stream by stream (the video stream, then each audio
stream). After every finished stream `cfa4_qc::check_resumable` hands out a `Checkpoint`
(`cfa4-qc-checkpoint/1`, JSON: the file's SHA-256 and size, and the decoded facts of the finished
streams). A later run given the last checkpoint of the same file skips those streams and decodes
only the rest; the report is the same as an uninterrupted run's. A checkpoint is trusted only when
its SHA-256 and size match the file being checked (the file is hashed again each run) and the run
decodes; otherwise it is ignored and the run starts afresh. The unit is a stream: the stream that
was cut off is decoded again from its start. `cfa4-cli qc --checkpoint progress.json` keeps the
checkpoint in a file (written atomically after every stream, removed when the run ends).

## Report (`cfa4-qc-report/2`)

**`/2` (TV-F1)** adds three optional fields to every event, so a delivery tool can sort and route findings
without parsing the message: `severity` (`info` | `warn` | `fail`: the status of the check the event belongs to,
`info` in a check that passed), `track` (the audio track, as the file numbers its tracks) and `channel` (its
channel, counted from 0), set by the audio checks that know them. The check ids are unchanged. A reader accepts
`/1` and `/2`: a `/1` report is a `/2` report without these fields. A writer always writes `/2`.

JSON with: the profile reference; the checked file (`output`: path, SHA-256, size) and
optionally the source (`input`); links to project, sequence, export job and preset; the render's
own outcome (`render`, kept apart from the QC result); tool versions (CFA4, and FFmpeg/ffprobe
or `null` when not used); run info (start, duration, executable, CPU/GPU, cancelled); one result
per profile check (status, value, unit, `pass`/`accept` bounds, events with frame / tick /
time code, reason for `NOT_RUN`, measured detail); the human review (answers to the guided
questions, findings with severity, time code and note); and the summary.

Same input and profile give the same report bytes, apart from the `run` section.

### Verdict

1. A mandatory check `FAIL`, or a critical human finding → `FAIL`.
2. Otherwise a mandatory check `NOT_RUN` or missing, a required human review not done, a render
   that did not finish, or a cancelled run → `INCOMPLETE`. A required review marked done also
   needs every guided question answered (not "unsure"), and a problem it reports ("yes" to a
   defect, distortion or noise, "no" to acceptable colour and contrast) needs a finding that gives
   its severity; otherwise → `INCOMPLETE`.
3. Otherwise any `WARN`, an optional check `FAIL`, a major/minor human finding, or (in an optional
   review) a problem answered without a finding → `WARN`.
4. Otherwise `PASS`.

Only `PASS` and `WARN` allow the "quality checked" state. Skipped checks are listed with their
reasons in `summary.skipped`. Reading a report checks that every status matches its value and
bounds and that the summary matches the results, so a hand-edited or truncated report is
refused instead of trusted.

## Export receipt (`cfa4-export-receipt/1`)

Every export started by `file.exportMedia`, Quick Export or the Export Queue writes
`<output>.cfa4receipt.json` next to its output, whether it succeeded, failed or was cancelled:
the preset and a hash of the settings, the sources (file name and the size and fingerprint recorded
at import), the video encoder and the published backend chains, the render graph hash when
`CFA4_RENDER_GRAPH=1`, and the size and SHA-256 of every written file. A finished QC run adds its
verdict and profile. Paths are relative to the output's folder; nothing is sent anywhere. A receipt
that cannot be written is a log warning, never a failed export. `"noReceipt": true` switches it off.

## Test material

All QC test media is synthetic, generated by CFA4 code (in memory, `crates/qc/tests/common`, or
into `target/fixtures/`; never committed): tones of known level, silence, a muted channel,
clipped audio, black pictures and luma above legal white.
`crates/qc/src/patterns.rs` holds the pattern catalogue of the plan (§2.2) with exact known
values: grey steps, ramp, near-black and near-white steps, RGB boxes, a frame counter (every
frame differs and reads back), a sync flash with its beep, 1 kHz tone per channel, seeded pink
noise at a requested loudness, a silence gap, a clipped tone, and damaged copies of a file
(truncated, corrupted). `cargo xtask fixtures qc` writes them (WAV, PNG) to `target/fixtures/qc/`
for manual and visual checks; no ffmpeg is needed. Third-party test patterns (for example Cinematesttools) are not bundled: their
licences are inconsistent or non-commercial; see the plan, §2.

## End to end

`apps/cfa4-cli/tests/qc_e2e.rs` drives a real `cfa4-cli mcp` process. It renders two exports to
disk, checks them and saves reviews, and follows each export's QC state in
`export.queue.list`. Every step keeps the render `done`. Through those steps:

- An automatic FAIL stays `failed` after a clean review.
- Nothing is `passed` before a complete review.
- A finished review with an open question, or with a problem but no finding, stays `incomplete`.
- A clean review gives `passed`.
- A minor finding gives `warned`, and a critical one gives `failed`.
- A report edited to say PASS is refused.

## Installed builds

`scripts/release/f5_staged_runtime.py` runs the QC with the CLI of every package format
(tarball and .deb). Each package must:

- read an MP4 fixture (MPEG-2 video and AAC, made with FFmpeg as for the Smart Cut smoke) through
  its own decoders (`probe.open` and `integrity.decode` PASS) with the built-in `delivery-web`
  profile, without a PASS verdict, because nobody has reviewed the file;
- FAIL the same file against a render plan with one more frame (`integrity.frameCount`);
- FAIL a truncated copy (`integrity.decode`).

The audit's `qc_profiles` part covers the archive profiles the same way in all four formats: `qc profiles list` shows the four built-in sets as `builtin`; a ProRes 422 HQ
QuickTime file with 24 bit PCM (made with FFmpeg on the spot, never packaged or downloaded) meets `archive-prores-mov` (`probe.container`, `probe.videoFormat` and
`probe.audioFormat` PASS); the MPEG-2 MP4 fixture FAILs it at `probe.container`; and a profile written to the isolated user folder (`$XDG_CONFIG_HOME/cfa4/qc-profiles/`) is
listed as `user` and runs, then is removed. The profiles are compiled into the library, so no format gets a new file; the user's own profiles are never part of a
package and a (re)install or removal does not touch them. The translation catalogs for the picker and editor (all 32 full catalogs) are checked for presence in every
package by `verify_cfa4_packages.py`, and for content by `python/tests/test_i18n_complete.py`; the editor itself is not started in the package audit.

The packaged FFmpeg must make the second opinion run: `tools.ffmpeg` names the pinned FFmpeg
major version and `crosscheck.duration`, `crosscheck.frameCount` and `crosscheck.loudness` are PASS or
WARN (`crosscheck.streams` must have run). With FFmpeg switched off in the preferences
(`--data-dir` with `{"mediaBackends": {"ffmpeg": false}}`) every `crosscheck.*` is `NOT_RUN`, no
FFmpeg version is named, and the file still does not PASS.

Each report must also match its exit code, carry `cfa4-qc-report/1` or `/2` and the profile's SHA-256,
and leave no half-written temp file behind. The `qc` part of the audit JSON gives the verdicts.
