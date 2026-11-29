# cfa4-ffmpeg

Optional FFmpeg backend for CFA4 (layer L5). CFA4's own Rust media engine stays the base;
FFmpeg (at least `MIN_VERSION`, GPL-3 build) supplements it for files the engine does not decode yet.
Decision and rules: [ADR 0005](../../docs/adr/ADR-0005-media-backends.md).

## What it does

- `probe()`: the FFmpeg this process linked: version, licence, configuration, hardware
  acceleration methods, and whether the patent-restricted encoders of the Ubuntu model
  (`libx264`, `libx265`; [`docs/licensing.md`](../../docs/licensing.md) §7) are present. A build
  older than `MIN_VERSION` (`CFA4_FFMPEG_MIN_VERSION` in `packaging/ffmpeg-version.env`), without GPL-3, or with `--enable-nonfree` is refused.
- `discover(path)`: container, duration and streams.
- `open(path)`: an engine `MediaSource` decoded by FFmpeg at the stream's **native** layout and
  bit depth (8-bit and 9–16-bit planar Y'CbCr go to the engine as `Yuv8` / `Yuv16`, other layouts
  as RGBA 8-bit), audio as 32-bit float at the rate the engine asks for.
- `register()`: makes FFmpeg the engine's first fallback backend, before GStreamer. The built-in
  openers stay first; FFmpeg takes only what they reject. `set_enabled()` switches it at run time.
- `register_status()` / `report()`: the entry of Settings ▸ Media & Playback ▸ Media Backends
  (`media.backends`, `cfa4-cli media-backends`).
- `route_backend()`: the `ffmpeg` backend of the compute router (`cfa4-route`, ADR 0004).
- `amf`: AMD AMF hardware decoding (FFmpeg upgrade plan, part F2e-1). On an AMD GPU with AMD's
  AMF runtime (`libamfrt64.so.1`, from AMD's proprietary driver), H.264, HEVC, AV1 and VP9 are
  decoded with `h264_amf`, `hevc_amf`, `av1_amf` and `vp9_amf` instead of FFmpeg's software
  decoders, when Settings ▸ Playback ▸ Hardware decoding is Auto. A decoder that does not start
  or fails later gives way to the software decoder for that source, and `perf.stats` counts it
  (hardware declined / fallbacks). `amf::status()` says why AMF is not used; Settings ▸ Media
  Backends shows it. `amf_route_backend()` is the `ffmpeg-amf` route of the compute router.
- `encode` / `encoder`: AMD AMF hardware encoding in Export (part F2e-2). With File ▸ Export ▸
  Media ▸ "Use hardware encoding when available" on (Off by default), an H.264, H.265 or AV1 export
  on an AMD GPU with the AMF runtime is written by `h264_amf`, `hevc_amf` or `av1_amf` through a
  generic FFmpeg export encoder (rsmedia's safe API, B-frames off, BT.709 limited 4:2:0 from CFA4's
  own conversion). Annex B / OBU packets become MP4 samples and the `avcC` / `hvcC` / `av1C`
  records are built from the parameter sets here, in plain functions CFA4's parsers check. What
  AMF cannot do as asked (HDR, interlaced, two-pass, CRF, CBR, a fixed H.264 level, Baseline,
  non-square pixels) and an AMF encoder that does not start go to the software encoder, counted
  as declined. No FFmpeg option dictionary is passed to the encoder: the vendored rsmpeg frees a
  dictionary FFmpeg has already freed when the encoder then fails to open (seen with a missing AMF
  runtime), so only context fields are set. The Export window's Hardware encoding line names the
  hardware encoder an export would use (`cfa4_export::hw_encoder_reports`).

## Rules this crate keeps (measured in the rsmedia build trial, 2026-10-26)

- **Native pixel format.** rsmedia converts every frame to one target format (8-bit 4:2:0 by
  default) and has no pass-through. The source asks for the stream's own format, so 10-bit and
  4:2:2 media keep their precision. Tested bit-exact against `ffmpeg -f framemd5` for H.264 High
  4:2:2 10-bit, HEVC 4:2:2 10-bit, H.264 High 10, DV, DVCPRO HD, MPEG-4 Part 2 in AVI and WMV2.
- **No crash from FFmpeg.** rsmedia calls `CString::new(..).unwrap()` on paths and URLs, so a NUL
  byte panics inside it. Every path is checked first (existing regular file, absolute, UTF-8, no
  NUL byte, so no `concat:` or `http:` protocol either), and every call into rsmedia runs under
  `catch_unwind`. A panic becomes an `Error::Internal`.
- **Pinned sources.** rsmedia is not on crates.io: it is pinned to a reviewed commit, its rsmpeg
  fork by `Cargo.lock`; `deny.toml` allows exactly these two git sources.
- **No `unsafe`** in this crate.

## Building

The `ffmpeg` feature is **off by default**: without it the workspace builds and tests without
FFmpeg and every entry point returns `Error::Unavailable`.

```sh
sudo apt install build-essential nasm pkg-config libva-dev libdrm-dev libdav1d-dev libvpx-dev \
  libopus-dev libwebp-dev libmp3lame-dev libvulkan-dev libffmpeg-nvenc-dev libvpl-dev glslc git
scripts/dev/build-ffmpeg.sh                 # → /opt/cfa4/ffmpeg-$CFA4_FFMPEG_VERSION (base; on Ubuntu 24.04/26.04 it downloads the prebuilt one, scripts/dev/fetch-ffmpeg.sh)
. packaging/ffmpeg-version.env                # CFA4_FFMPEG_VERSION, the pinned version
export PKG_CONFIG_PATH=/opt/cfa4/ffmpeg-$CFA4_FFMPEG_VERSION/lib/pkgconfig
cargo test -p cfa4-ffmpeg --features ffmpeg
cargo build --release -p cfa4 -p cfa4-cli --features cfa4/ffmpeg,cfa4-cli/ffmpeg
```

The apps link FFmpeg dynamically and look for it at run time in
`/opt/cfa4/ffmpeg-$CFA4_FFMPEG_VERSION-restricted/lib` first, `/opt/cfa4/ffmpeg-$CFA4_FFMPEG_VERSION/lib` second and
`$ORIGIN/../lib/cfa4/ffmpeg-$CFA4_FFMPEG_VERSION/lib` third, the copy the tarball, AppImage and Flatpak carry
next to the binary (`apps/*/build.rs`, `CFA4_FFMPEG_PREFIX` moves the first two). The release
packages ship this build (ADR 0005 step 4, `packaging/linux/stage-ffmpeg.sh`): the `.deb` installs
it into `/opt/cfa4/ffmpeg-$CFA4_FFMPEG_VERSION`. The restricted build, the same FFmpeg with
x264 and x265, is what the `cfa4-restricted-extras` package installs:

```sh
sudo apt install libx264-dev libx265-dev
scripts/dev/build-ffmpeg.sh --restricted   # → /opt/cfa4/ffmpeg-$CFA4_FFMPEG_VERSION-restricted
```

## Not measured yet

VA-API and Vulkan Video encoding on a non-NVIDIA GPU, and NVENC / NVDEC on the RTX A1000
reference machine: the trial container has no GPU.

AMF decoding on a real AMD GPU: no CI or reference machine has one. The cloud tests check the
fallback (a failed AMF attempt gives the software decoder's pictures byte for byte,
`tests/amf.rs`; for encoding, a failed AMF attempt gives the software export byte for byte,
`tests/amf_encode.rs`); the AMD tests are listed in
[`docs/development/deferred-physical-tests.md`](../../docs/development/deferred-physical-tests.md).
