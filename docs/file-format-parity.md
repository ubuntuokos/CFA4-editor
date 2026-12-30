# File format parity

> **Last reviewed:** 2026-10-10 · **Last updated:** 2026-11-28 · **Change:** minor (HDR gain map JPEGs, MPF: read and Ultra HDR export) · **Target:** Adobe Premiere Pro 2026 (26.5.2) and Media Encoder 2026

Containers, stills, audio files, project and interchange files, captions and presets. Codecs inside
the containers are in [codec-parity.md](codec-parity.md). Our import list is
`cfa4_media::{VIDEO,AUDIO,STILL}_EXTENSIONS` plus the openers in `cfa4_codecs::openers()`;
our export list is `cfa4_export::Format`. Premiere's list is from Adobe's supported-formats
documentation and the exporter folders in the installed bundle's `MediaIO/systempresets` (names
only). "Tested" names the evidence.

## Project and interchange

| Format | Premiere | Read | Write | Tested | % |
|---|---|---|---|---|---|
| **Premiere project `.prproj`** | native | **no** | **no** | — | **0%** ([G2](gaps.md#g2-premieres-prproj-cannot-be-opened)) |
| Our project `.fcproj` | — | yes, schema migrations | yes, atomic, auto-save, recovery journal | migration tests | — |
| FCP7 XML (`xmeml`) | read + write | yes | yes | round-trip tests; Premiere-exported XML slow (#461) | 75% |
| FCPXML | read (via XtoCC) | yes | yes | round-trip tests | 80% |
| AAF (Edit Protocol) | read + write | yes | yes (embedded / linked / consolidated) | own CFB; **never opened in Media Composer / Pro Tools** | 55% |
| OMF 2.0 | write | no | yes | never opened in Pro Tools | 50% |
| EDL (CMX 3600) | read + write | yes | yes | tests | 85% |
| OpenTimelineIO | read + write (26.0) | yes | yes | tests | 80% |
| Avid Log Exchange (ALE) | write | no | yes | — | 70% |
| Shotcut project `.mlt` (MLT XML; Kdenlive's `.mlt` too) | — | yes (import only, by content; export is not a goal) | no | interchange tests, `melt` frame-exact comparison, undo and save/reopen in the engine | — |
| Marker CSV / text | write | — | yes (#454) | — | 80% |
| Selection as project | Premiere project | — | `.fcproj` only | — | 50% |
| Templates (`.prproj` templates) | yes | — | our templates | — | 70% |
| Motion Graphics templates `.mogrt` | read + write | **refused by design** (clean-room, docs/rules/assets.md §1); our `.fcgt` instead | `.fcgt` | — | n/a |
| Effect presets `.prfpset` | read + write | no | our JSON presets | — | 40% |
| Keyboard shortcuts `.kys` | read + write | no | our presets incl. a Premiere layout | — | 60% |
| Export presets `.epr` | read + write | no | our presets (import / export) | — | 50% |
| LUTs `.cube`, `.3dl` | read | yes (1D / 3D / shaper) | — | tetrahedral CPU = WGSL | 95% |

## Video containers

| Container | Premiere | Read | Write | Tested | % |
|---|---|---|---|---|---|
| MP4 / M4V / 3GP | read + write | yes | yes (H.264, HEVC + AAC; MP4 video exports are fast-start, `moov` before `mdat`, so progressive players and upload services read the metadata first; QuickTime MOV and audio-only layouts unchanged) | ffprobe, round trips | 90% |
| QuickTime MOV | read + write | yes | yes (H.264, HEVC, ProRes, DNxHR, APV, MJPEG, DV, PCM) | ffprobe | 90% |
| MXF OP1a / OP-Atom | read + write (XDCAM, AVC-Intra, P2, AS-10 / AS-11, JPEG 2000, DNx) | yes (AVC, DNx, ProRes, MPEG-2, JPEG 2000 incl. DCP X'Y'Z', PCM / AES3, IAB immersive audio, timecode; AS-11 Core, Segmentation and UK DPP metadata in OP1a, #96; AS-10 DMS metadata and shim checks, #1254) | OP1a (DNxHR, ProRes, H.264), OP-Atom | index-table seeking tests | 70% |
| HLS (RFC 8216) / MPEG-DASH | no (Adobe Media Encoder only) | no (#235) | HLS: H.264 and AAC in separate CMAF fMP4 segments (one track per file), a media playlist each, sound as an `EXT-X-MEDIA` audio group in the multivariant playlist (#100, CHAPTERS-DASH D1). DASH: with `dashManifest` (export panel, CLI `export --dash`) a static `isoff-live` MPD (`<stem>.mpd`, `SegmentTemplate` + `SegmentTimeline`) over the same segments (#234, CHAPTERS-DASH D2–D4). HLS segment length `hlsSegmentSeconds` (CLI `--segment-seconds`, 1–30 s, HLS-ABR A1); ABR ladder (`hlsLadder`, preset "HLS ABR ladder", CLI `export --hls-ladder auto|1080,720`, Qt export panel "Resolution" row; one render scaled down, one encoder per rendition, same key frames; HLS-ABR A3–A4, #230); TS segments #231, I-frame playlist #232; WebVTT subtitles: each enabled caption track is an `EXT-X-MEDIA TYPE=SUBTITLES` rendition (segments cut with the picture, `X-TIMESTAMP-MAP`; DASH text AdaptationSet; `hlsSubtitles`, on by default; HLS-ABR B1, #233); alternative sounds: `hlsAudioRenditions` (name, language, audio tracks; each its own mix and AAC encoder, `EXT-X-MEDIA TYPE=AUDIO` with `LANGUAGE`/`DEFAULT`, DASH audio AdaptationSets with `lang` and a `Role`; HLS-ABR B2, #233); engine params `hlsSubtitles`, `hlsAudioLanguage`, `hlsAudioRenditions` (tracks as `A3`, a track name or an id), CLI `export --hls-audio "Commentary:en:A3,A4;…" --hls-audio-language hu --no-hls-subtitles`, Qt export panel rows (HLS-ABR B3, closes #233) | ffprobe / ffmpeg (`hls` and `dash` demuxers) | 40% |
| MPEG TS / PS (AVCHD `.mts`, `.m2ts`, `.ts`, `.mpg`, `.vob`, `.mod`) | read; write MPEG-2 / Blu-ray / DVD | yes | **no** | fixtures | 65% |
| DVD-Audio object (`.aob`, LPCM) | no | yes: 16- and 24-bit LPCM in one or two channel groups (assignments 0-20, mixed sample sizes), 44.1-192 kHz; 20-bit groups and groups at different sample rates refused (the FFmpeg release CFA4 tests against decodes neither); MLP and AUDIO_TS navigation not read | no | sample-exact against FFmpeg's `pcm_dvda` on our own `.aob` files | 60% |
| Infinity MVR (CCTV, `.mvr`) and rare ADPCM WAV files (Rhetorex 0x0100, IMA Citrix 0x0400) | no | through the FFmpeg backend only (codec backlog: FFmpeg only); with the backend off, the refusal names the format and Settings ▸ Media & Playback ▸ Media Backends. Rhetorex decodes like the ffmpeg CLI; FFmpeg's own decoder refuses Citrix in WAV | no | `crates/ffmpeg/tests/rare_formats.rs` (synthetic ADPCM WAV files) | 30% |
| Matroska / WebM | read (limited) | yes (H.264, HEVC, VP9, AV1, ProRes, MJPEG, AVS1 `V_CAVS`, AVS2 `V_AVS2`, AVS3 `V_AVS3`, RealVideo `V_REAL/RV10`-`RV40`, JPEG 2000 `V_JPEG2000` and ffmpeg's VfW `mjp2` + AAC, Opus, FLAC, MP3, Vorbis, PCM, ALAC `A_ALAC`, RealAudio `A_REAL/*`, uncompressed video `V_UNCOMPRESSED` in YUY2 / UYVY / I420 / NV12 / Y800); WebM black report (#432), MKV multi-audio (#601) | WebM: VP9 (own encoder) + Opus, CodecDelay / DiscardPadding (#149) | fixtures; audio sample-aligned with the encoded signal (#790) | 75% |
| **AVI** | read + write | **no** (extension listed, no demuxer, #598) | no | — | 0% |
| WMV / ASF | read; write on Windows | no | no | — | 0% |
| FLV / F4V | read + write | no | no | — | 0% |
| DCP | write (Wraptor) | yes: a DCP folder, its ASSETMAP or a CPL imports as one sequence per CPL, reels in order with their EntryPoint / Duration, picture and sound, subtitle and caption track files as one caption track per kind and language with their PNG image subtitles on video tracks (#1245) (SMPTE and Interop; encrypted track files need their KDM loaded; #101) | SMPTE DCP (#115): JPEG 2000 X'Y'Z' 2K / 4K in Flat, Scope or Full, 5.1 24-bit PCM, one reel, CPL / PKL / ASSETMAP with SHA-1; immersive audio (#343): an IAB track file (ST 429-18, CPL AuxData) from the mix as a bed (7.1 DS; 9.1OH from a 7.1.2 Mix, #374) or re-wrapped from an IAB file, or made from a Dolby Atmos TrueHD stream (raw .thd, or the Atmos track of an MKV, MP4 or M2TS file, #411) with its objects kept as IAB objects (#347) and their OAMD zone constraints as ISDCF Doc 15 zone gain sets (#412), 16-channel main sound with the ST 430-12 FSK sync, by default nothing else in it (ST 429-19:2023 7.1.2; a 5.1 fallback is optional), ST 429-16 composition metadata with the ISDCF Doc 15 IAB Profile 1 and MCA labels (#348; checked with cinecert asdcp-info); plain 5.1 per SMPTE RDD 52 (#309): sg51 / chL…chRs MCA labels on channel configuration 4, the RDD 52 constraints profile, FFOC / LFOC markers, an RFC 5646 spoken language and an ISDCF (DCNC) folder name, as DCP-o-matic writes them; subtitles (#938): the first caption track as an ST 428-7 subtitle reel in an ST 429-5 timed text track file with the font embedded (Inter Regular, or the user's OpenType / TrueType file), the CPL `MainSubtitle` and the ST 429-16 subtitle language list; stereoscopic 3D (SD-04, ST 429-10): a side-by-side or over/under sequence split into the eyes, each fitted into the 2K container on its own, at 24, 25 or 30 fps per eye, in a stereoscopic picture track file with the CPL `MainStereoscopicPicture` and `3D` in the DCNC name; no Interop or encryption yet | our MXF reader and J2K decoder, PKL hashes, the native DCP validator, ffprobe / ffmpeg | 45% |
| DCP through DCP-o-matic (CFA4's bundled 2.18.51, `.deb` only; [dcpomatic.md](development/dcpomatic.md)) | write (Wraptor) | — (see DCP) | what CFA4's own DCP export does not: SMPTE and Interop, several contents in one composition, 3D from two eye files (Tools ▸ Video Tools ▸ Publish), subtitle tracks, encrypted DCPs and KDMs (DCPOM-2…5); from the timeline through File ▸ Export (2D) or any video file through Publish | real DCP-o-matic in CI (`dcpomatic.yml`, also installed in `/usr/lib/cfa4/dcpomatic` as the `.deb` carries it): CFA4's native validator, `full-integrity` profile, SMPTE and Interop; an encrypted DCP played after `dcp.loadKdm` | see DCP |
| APV raw / Y4M | — | yes | APV in MOV | — | ahead |
| Raw DV (`.dv`, `.dif`) | read + write | yes: DV25 / DVCAM, DVCPRO 25 / 50, DVCPRO HD 1080i / 720p and DV audio (own `cfa4-dv`) | yes: DV25 / DVCAM, DVCPRO 25 with 48 kHz stereo sound and start time code (export format DV to a `.dv` / `.dif` path); the same frames also go to an `.avi` path as AVI type 2 (video + PCM) or type 1 (`iavs`, `dvAviType` 1), AVI-W2 | ffmpeg oracle (`codecs` `dv_oracle`), export read back by ffprobe | 75% |
| Ogg (Opus / Vorbis) | — | yes | no | granule-seek tests | ahead |
| Camera folder structures (XDCAM, P2, AVCHD, Canon XF, RED) | Media Browser reads them | AVCHD files yes; spanned clips and metadata no | — | — | 30% |

## Stills and image sequences

| Format | Premiere | Read | Write (frame / sequence) | % |
|---|---|---|---|---|
| PNG, JPEG, TIFF, BMP, GIF | read + write | yes | PNG / TIFF / BMP / JPEG sequences, GIF | 90% |
| JPEG HDR gain map (Ultra HDR, ISO 21496-1), MPF / `.mpo` | read (Ultra HDR / ISO gain map JPEGs as HDR) | yes (F2g-1): the gain map is applied and the HDR rendition opens at its full headroom as linear Rec. 709 floats; metadata from the ISO 21496-1 block (preferred) or XMP `hdrgm`; an unreadable gain map opens the SDR base with a warning; `.mpo` opens its first picture (the left one of a stereo pair). Not yet: the gain map's own colour space and ICC profiles, Apple's older gain map form | yes (F2g-2): File ▸ Export ▸ Frame, „JPEG + gain map (Ultra HDR)”: an SDR base (BT.2390 tone mapped, sRGB) plus a 3-channel gain map up to 6 stops of headroom, with MPF, XMP `hdrgm` and ISO 21496-1 metadata; 8-bit only; not as an image sequence | FFmpeg `jpeg_mpf` demuxer (pictures byte for byte), `ffprobe` (parameters), independent f64 computation (ΔE00); exports read back by our reader and by FFmpeg | 80% |
| WebP | — | yes: lossy, lossless, alpha; animated WebP as a clip (#87); bit-exact against libwebp | no | ahead |
| JPEG XL | — | stills and sequences, own decoder (`cfa4-jxl`, safe port of jxl-oxide): VarDCT and Modular, lossless and lossy, grey / RGB, alpha; deeper than 8 bits, non-sRGB transfers (PQ / HLG / linear) and wide gamut kept as linear float; first frame only (#138), no ICC-profile conversion or CMYK (#139) | no | ahead |
| **PSD** (layers as sequence) | read (layered) | yes: merged picture, or one sequence with a track per raster layer and a nested sequence per group (name, position, opacity, visibility, blend mode, layer and group masks, clipping); 8 and 16-bit (reduced to 8); what does not come through is listed in the Import Report; text and smart objects come in as pixels; no layer effects, vector masks or adjustment layers | no | own tests with generated files; not yet checked with files saved by drawing programs | 70% |
| OpenRaster (`.ora`) | — | yes: the same merged / layers import | no | own tests with generated files | ahead |
| **OpenEXR** | read + write | stills and sequences: scan-line, none / RLE / ZIPS / ZIP / PXR24 / PIZ, half / float / uint, RGB(A) or Y, kept as linear float (#828); `chromaticities` (ACES AP0 / AP1, P3, Rec.2020) converted to the Rec.709 working primaries; no B44, DWA, tiled, multi-part or deep | sequences (half float, linear RGB / premultiplied RGBA; uncompressed, RLE, ZIPS, ZIP or PIZ; #806, #874) | 70% |
| **DPX** | read + write | yes: luma / RGB / RGBA, 8–16-bit, filled 10/12-bit, either byte order (#821); packed 10/12-bit, Y'CbCr 4:2:2 / 4:4:4 with or without alpha (#841); kept at the stored depth (16-bit RGB / Y'CbCr into the timeline), time code and frame rate from the TV/film header; no RLE; printing-density and log transfers tagged in the pixel format, not converted (the Cineon Converter effect does it) | sequences (RGB 10, 12 or 16-bit, RGBA at 12/16-bit, BT.709; #779), deep sources at 10 bits (#1151), time code and frame rate in the TV/film header (#1259) | 90% |
| Targa | read + write | yes: every image type, RLE, colour maps, 15–32-bit (#821) | sequences (24-bit, 32-bit with alpha; #779) | 95% |
| HEIF / HEIC | read | yes (#88): CFA4's own container reader and HEVC decoder, Main / Main 10 4:2:0, grids, `iden`, clean aperture, rotation, mirroring, `colr` / VUI colour, alpha planes (monochrome HEVC, #136); bit-exact against libheif. Non-HEVC items (AVIF, JPEG) go to the libheif tools when installed | HEIC frame export through `heif-enc` | 80% |
| **Radiance HDR** | read | yes: RGBE, flat, old and new run-length scan lines, every axis order, kept as linear float (#1407); no XYZE, EXPOSURE / PRIMARIES lines ignored | — | 70% |
| AI / EPS, ICO, PTL | read | no | — | 0% |

## Audio files

| Format | Premiere | Read | Write | % |
|---|---|---|---|---|
| WAV / BWF (timecode, iXML partial) | read + write | yes | yes | 90% |
| AIFF / AIFC | read + write | yes | yes | 95% |
| MP3 | read + write | read | **no** | 60% |
| AAC / M4A | read + write | yes | yes (in MP4 / MOV, and AAC Audio: `.m4a` or ADTS `.aac`, #814) | 95% |
| FLAC, Ogg, Opus | partial | yes | FLAC; Opus Audio (`.opus`, Ogg Opus, own CELT encoder, 48 kHz mono / stereo, #99) | ahead |
| DSD: DSF, DSDIFF | no | yes: uncompressed DSD64–DSD512 (`.dsf`, `.dff`; DST-compressed DSDIFF refused) | DSD (DSF), DSD64 and DSD128 (own sigma-delta modulator, F2h-2) | ahead |
| WMA | read (Windows) | no | no | 0% |

## Captions and subtitles

| Format | Premiere | Read | Write | Tested | % |
|---|---|---|---|---|---|
| SRT, WebVTT, SCC | read + write | yes | yes | frame-exact, property-tested | 95% |
| MCC (608 + 708), EBU STL, TTML / IMSC1, DFXP | read + write | yes | yes | frame-exact | 90% |
| D-Cinema subtitles (ST 428-7 XML, DCP timed text MXF) | — | yes: text as captions, PNG image subtitles as positioned still clips with their fades (#936) | — | engine import tests | 80% |
| 608 / 708 embedded in the video stream | write (MXF, H.264 SEI) | no | **no** | — | 0% |
| Burn-in | yes | — | yes | golden tests | 95% |

## Summary

**File formats dimension: ~60%, 140–240 h** (codecs counted separately). The beta blocker is
`.prproj`. After it, by user impact: AVI and WMV import, EXR / PSD stills, AAF / OMF
validation in Avid and Pro Tools, DVD / Blu-ray / DCP / broadcast MXF delivery.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-12-08 | minor | Infinity MVR and the Rhetorex / IMA Citrix ADPCM WAV files: through the FFmpeg backend only, refusals that name the format and the backend (FFmpeg upgrade plan, part F2i) |
| 2026-12-08 | minor | Export Frame writes Ultra HDR JPEGs (SDR base, gain map, MPF, XMP and ISO 21496-1 metadata; F2g-2) |
| 2026-12-07 | minor | DCP through DCP-o-matic (plan CFA4-DCPOMATIC-001, DCPOM-5): CFA4's bundled DCP-o-matic 2.18.51 in the `.deb` writes Interop, multi-content, 3D, subtitled and encrypted DCPs with KDMs; tested installed in CI |
| 2026-11-29 | minor | DCP: stereoscopic 3D export (SD-04, SMPTE ST 429-10) from side-by-side or over/under sequences |
| 2026-11-29 | minor | DSD audio: DSF and DSDIFF import, DSD (DSF) export at DSD64 and DSD128 (`cfa4-dsd`, FFmpeg upgrade plan, part F2h-2) |
| 2026-11-28 | minor | HDR gain map JPEGs (Ultra HDR, ISO 21496-1) open as HDR; MPF / `.mpo` files open their first picture (F2g-1) |
| 2026-11-23 | minor | Matroska: uncompressed video (`V_UNCOMPRESSED`, `UncompressedFourCC` YUY2, UYVY, I420, NV12, Y800) decodes with the existing raw-video decoder; codec backlog CB-M.4 |
| 2026-11-21 | minor | Matroska: `V_CAVS`, `V_REAL/RV10`-`RV40`, `V_JPEG2000` (and VfW `mjp2`), `A_ALAC` and `A_REAL/*` open through the decoders that existed outside Matroska |
| 2026-12-06 | minor | Matroska: `V_AVS2` and `V_AVS3` open through the AVS2 / AVS3 decoders (sequence header from `CodecPrivate` or the first picture) |
| 2026-10-26 | minor | JPEG 2000 MXF import, DCP picture tracks included (#77) |
| 2026-10-26 | minor | JPEG XL stills and sequences (`cfa4-jxl`) |
| 2026-10-26 | minor | Native HEIF / HEIC decode incl. alpha planes (#88, #136) |
| 2026-10-10 | major | Created: format-by-format comparison with Premiere 26.5.2 from the import / export registries, crate READMEs, the installed bundle's exporter listings and open issues |
