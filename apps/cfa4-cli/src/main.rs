//! CFA4 headless CLI: every engine command is one shell call away, for scripts and AI agents.
//!
//! Run `cfa4-cli help` for the full reference (also in docs/agents.md).

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

/// `println!` that doesn't panic when stdout is closed (`cfa4-cli commands | head`) with
/// "failed printing to stdout: Broken pipe (os error 32)". Once stdout has failed, later output is
/// dropped and the work goes on: see `stdout_failed`.
macro_rules! outln {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        if !$crate::stdout_gone() {
            if let Err(e) = writeln!(std::io::stdout(), $($arg)*) {
                $crate::stdout_failed(e);
            }
        }
    }};
}

/// `print!` counterpart of `outln!`.
macro_rules! out {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        if !$crate::stdout_gone() {
            if let Err(e) = write!(std::io::stdout(), $($arg)*) {
                $crate::stdout_failed(e);
            }
        }
    }};
}

mod args;
#[cfg(feature = "assurance")]
mod assurance_cmd;
mod binaural;
mod camera_host;
mod codecs_cmd;
mod crypt_cmd;
mod engine_log;
mod ff_args;
mod ff_cmd;
mod gpu_conformance;
mod gpu_multi;
mod gpu_report;
mod gpu_transfer;
mod media_ops;
mod memory_host;
mod mi_bench;
mod probe;
mod qc;
mod render_worker;
mod serve;
mod serve_feedback;
mod serve_graphics;
mod serve_io;
mod serve_keyimg;
mod serve_keyring;
mod serve_live;
mod serve_lumetri;
mod serve_media_browser;
mod serve_monitor;
mod serve_multicam;
mod serve_project;
mod serve_record;
mod serve_scopes;
mod serve_shm;
mod serve_shuttle;
mod serve_surface;
mod serve_system;
mod serve_tcsync;
mod serve_text;
mod serve_tts;
mod serve_viewport3d;
mod settings_cmd;
mod studio_feeds;

use args::{Args, parse_value};
use cfa4_automation::BridgeClient;
use cfa4_engine::Session;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};

/// Set once a write to stdout has failed; later output is dropped.
static STDOUT_GONE: AtomicBool = AtomicBool::new(false);
/// Set when stdout failed for a reason other than a closed reader: the exit status becomes 1.
static STDOUT_ERROR: AtomicBool = AtomicBool::new(false);

fn stdout_gone() -> bool {
    STDOUT_GONE.load(Ordering::Relaxed)
}

/// stdout went away. The program doesn't stop there: the rest of `exec`/`run`/`import` (later
/// script lines, `--save`, `--save-as`) still runs and the exit status still tells how it went, so
/// `exec … --save | head -1` keeps the edit. A reader that stopped early (a closed pipe) is not an
/// error, as in ripgrep; any other write error is reported and makes the exit status 1.
fn stdout_failed(e: std::io::Error) {
    if STDOUT_GONE.swap(true, Ordering::Relaxed) || e.kind() == std::io::ErrorKind::BrokenPipe {
        return;
    }
    diag(format_args!("cfa4-cli: can't write to stdout: {e}"));
    STDOUT_ERROR.store(true, Ordering::Relaxed);
}

const HELP: &str = "\
cfa4-cli: drive CFA4 from the shell (headless engine, or the live app with --bridge)

USAGE
  cfa4-cli [OPTIONS] <SUBCOMMAND> [ARGS]

SUBCOMMANDS
  exec <id> [key=value ...]     run one command; prints its result as JSON
  exec <id> '<json params>'     same, params as one JSON object
  run <script.jsonl | ->        run commands, one {\"id\",\"params\"} per line (# comments ok), in
                                order: file.exportMedia waits for its file before the next line
                                (and before exit) unless its params say \"wait\": false
  commands [filter] [--json]    list commands (id, label, shortcut, params)
  describe <id>                 one command as JSON (menu, shortcut, params, enabled now)
  inspect [project|sequence]    project tree or active sequence as JSON (default: both)
  import <file>...              import media into the project
  export <out> [--preset name] [--format f] [--range r] [--start s --end s] [--settings json]
         [--gpu-rendering auto|off]
         [--scale f] [--quality 0-100] [--no-audio] [--dash] [--hls-ladder auto|1080,720] [--segment-seconds N]
         [--hls-audio Name:lang:A3,A4] [--hls-audio-language l] [--no-hls-subtitles] [--queue] [--allow-offline]
                                export the active sequence and wait for it to finish: with an
                                export preset (`export --list-presets`; built-in or the user's), or
                                a format (h264|hevc|prores|dnxhr|apv|mjpeg|mxf-op1a|mxf-opatom|mpeg2|dcp|png|tiff|bmp|gif|wav|aiff|aac, guessed
                                from the extension); --range entire|inOut|workArea, or a custom
                                range in seconds; --settings is ExportSettings JSON merged over the
                                preset; --scale renders at a fraction of the frame size (0.5 =
                                half); --quality 0-100 for the formats that take one; --no-audio
                                leaves the sound out; --dash also writes a DASH manifest (.mpd)
                                next to an HLS export; --hls-ladder writes several picture renditions
                                (auto: 1080p, 720p, 480p, 360p, or a list of heights; taller ones than the
                                sequence are left out); --segment-seconds N sets the HLS segment
                                length in seconds (1-30, default 6); --hls-audio adds alternative
                                sounds (name, language and the audio tracks mixed into it; several
                                separated by `;`), --hls-audio-language is the main mix's language,
                                --no-hls-subtitles leaves the caption tracks out; --queue adds to the export queue and runs it
                                instead. Offline media (missing, made offline, unreadable) renders
                                as placeholder frames: the export then lists it in `offlineMedia`,
                                warns on stderr and exits 1, unless --allow-offline accepts it
  ff [-y|-n] -i <input> [options] <output>
                                ffmpeg-style transcoding on the engine (docs/cli-ff.md): one input,
                                one output, options before the output file. Supported: -c:v /
                                -codec:v / -vcodec (a codec from `codecs`), -c:a / -codec:a / -acodec
                                (aac, flac, opus, ac3, mp2, pcm_*), -c / -codec (both), -b:v (800k, 5M),
                                -crf 0-51, -preset (a CFA4 export preset, not an ffmpeg speed
                                preset), -s WxH, -vf scale=W:H, -r N or N/D, -ss / -to / -t (exact
                                times: 90, 1:30.5, 00:01:30.500), -an, -vn, -f, -y, -n; accepted and
                                ignored: -hide_banner, -nostdin, -loglevel, -v. Not supported yet
                                (usage error): -c copy, -b:a, -map, -metadata. Any other option is an
                                error that names it (exit 2), never silently ignored. --dry-run prints
                                the engine calls as JSON (\"schema_version\": 1) and runs nothing.
                                Exit 0 done, 1 run error (missing input, existing output without -y,
                                export failed), 2 usage error
  export --list-presets [query] list export presets (name, category, format) as JSON
  render --seconds S --out f.png [--scale 0.5] [--allow-offline]
                                render one Program frame to PNG (offline media: as for export)
  decrypt <in.cfa4enc> --password-file f [--out file] [--force]
                                decrypt a password-protected file (CFA4ENC1); the password is the first
                                line of the file, never an argument; the result is written to a private
                                temporary file and renamed, nothing is left behind on failure;
                                forgotten passwords cannot be recovered
  encrypt <in> --password-file f [--out file.cfa4enc] [--force]
                                protect a file with a password (AES-256-GCM, Argon2id); keeps the input
  probe <media> [--image-sequence] [--password-file f]
                                media info as JSON, with MXF / Ogg / BWF details; with
                                --image-sequence <media> is the first numbered still of a sequence;
                                a .cfa4enc file is read with --password-file, without an unencrypted copy
  qc profiles list|show <id|file.toml>|check <file.toml>
  qc <media> [--profile ID|file.toml] [--expect plan.json] [--out report.json]
     [--contact-sheet sheet.png] [--checkpoint progress.json] [--no-decode]
                                media QC (docs/media-qc.md): input, integrity, audio and picture
                                checks with a QC profile (default delivery-web) against an
                                optional render plan; prints the cfa4-qc-report/2 JSON, or saves
                                it with --out; --contact-sheet writes the frame overview PNG;
                                --checkpoint keeps the decode progress per stream, so an
                                interrupted run of the same file continues (removed when done).
                                Exit code: 0 PASS, 3 WARN, 4 FAIL, 5 INCOMPLETE
  pkg validate <folder> [--profile ID|file.json] [--report out.json]
                                check a broadcast delivery package folder with a package profile (default
                                broadcast-delivery-basic; docs/pkg-validate.md); runs the engine command
                                pkg.validate; prints the cfa4-pkg-report/1 JSON, or saves it with --report
                                (outside the package) and prints a summary. Read-only.
                                Exit code: 0 PASS, 1 WARN, 2 FAIL (also an incomplete check)
  binaural <in> <out.wav> [--hrtf builtin|file.maudhrtf] [--room 0..1] [--lfe-db -30..0]
                       the sound through the headphone monitor's renderer, as a binaural stereo WAV
  media-ops list | doctor | plan '<request>' | run [--unconfined] '<request>'
                                the allow-listed ffmpeg-skill operations (probe, check, scenes,
                                cropdetect, look, loudness, cut, silence, export), run as a
                                separate process with CFA4's FFmpeg (CFA4-FFMPEG-SKILL-PLAN-001):
                                `list` the operations, `doctor` what is installed, `plan` checks a
                                request and prints the process it would start (exit 2: rejected);
                                `run` executes it (needs the confining launcher
                                CFA4_MEDIA_OPS_LAUNCHER; --unconfined for development)
  bench-decode <media> [--frames N] [--hash]
  gpu-interop-probe <media.mp4> [--frames N]
                                CFA4-GPU-INTEROP-001 M0 (NVIDIA): can a decoded NVDEC picture
                                reach a wgpu (Vulkan) buffer through a GPU-internal copy, bit for
                                bit (B1), and can imported Vulkan memory be a decoder CUDA array
                                (B2)? Prints a Markdown report; N pictures (1-16, default 8).
                                Exit code 0 when B1 works, 1 otherwise
  gpu-transfer-check [--size MiB] [--repeat N]
                                CFA4-VRAMSHARE-001 WP-03a: copy a known pattern between every
                                pair of hardware GPUs through host memory, both ways, and verify
                                it bit for bit. JSON report; size 1-256 MiB (default 64), repeat
                                1-100 (default 3). Fewer than two GPUs: status `unavailable`.
                                Writes no file. Exit code 1 when a transfer fails
  gpu-transfer-check --dmabuf-probe
                                WP-03b: can one GPU read another's buffer as a DMA_BUF? 4 MiB
                                both ways, every step in the JSON report. A refusal is a result
                                (status `unsupported`); exit code 1 only when the data differs
  mi-bench lexical --cases f.json [--k 10] [--split selection]
                                lexical search measurement (Recall@K, p95) against the media index; JSON
  gpu-conformance [--repeat N] [--allow-software]
                                       check every GPU and hardware codec path (allocation, kernel,
                                       transfer, device loss, decode/encode); prints JSON
  gpu-multi-check [--n N] [--layers K] [--repeat R] [--devices PCI,PCI]
                                CFA4-VRAMSHARE-001 WP-04: a chain of K matrix products (N x N)
                                on each hardware GPU alone and split between every ordered pair
                                (by rows and by layers), compared with the primary's own result.
                                JSON report; N 1-2048 (default 1024), K 1-16 (default 8), R 1-100
                                (default 5). Fewer than two GPUs: status `unavailable`. Writes no
                                file. Exit code 1 when a run differs, fails or falls back
  settings schema [category]    the Settings schema (groups, categories, fields, values) as JSON
  settings get [key]            the saved preferences of the data directory, or one key
  settings set '<json>'         set preferences (a JSON object of key: value); validated and saved
  settings reset [category]     a category (or everything) back to its defaults
  hardware                      GPU / NPU inventory, backend chain per workload, vendor coverage
  codecs                        what this machine decodes and encodes (software, hardware, GStreamer)
  codecs --markdown             the codec capability catalog as the table in docs/codec-parity.md
  media-backends                engine + FFmpeg / GStreamer backends, status, restricted codecs
  mcp                           MCP server on stdio (headless, or --bridge to the live app);
  agent-host [--project FILE|--demo]
                                the confined AgentHost of the AI jobs (CFA4-AI-JOBS-001 WP8):
                                loads the project read-only, applies the AgentHost sandbox
                                profile (strict: it does not start without it), then answers
                                JSON-line tool calls on stdin/stdout; queries run, a writing
                                command comes back as a proposal and never runs here
  render-worker --project p --format f | --preset name [--settings json]
                                worker of a sliced render (KDN-14): render-contracts handshake and
                                slice jobs (time ranges in ticks) as JSON lines on stdin and stdout
  serve [--autosave]            headless engine server for the CFA4 Qt 6 GUI: JSON lines on
                                stdin/stdout with binary frames (docs/qt-gui.md); --autosave
                                starts auto-save and the crash-recovery journal in the data dir
  surfaces --adapter mirabox-family
                                control surface adapter child (AJAZZ / MiraBox decks): JSON
                                lines on stdin/stdout, started by its supervisor; --probe lists
                                the family's HID devices (vid, pid, usage, path) and exits;
                                --udev-rules [--catalog DIR] prints the udev rule file generated
                                from the catalogue (packaging/linux/71-cfa4-deck-adapters.rules)
  help                          this text
  --version                     print the version

OPTIONS
  --project <p.fcproj>          open this project first (headless)
  --demo                        open the built-in demo project (headless)
  --save                        save the project back to --project when done
  --save-as <p.fcproj>          save the project to this path when done
  --bridge <127.0.0.1:PORT>     send commands to the running app (`cfa4 --control PORT`)
  --data-dir <dir>              CFA4 data directory for user export presets (headless;
                                default: the app's data directory)
  --keep-going                  `run`: report failing lines and continue
  --compact                     one-line JSON output

VALUES
  key=value parses value as JSON when it can (3.5, true, [1,2], {\"a\":1}), else as a string:
  `exec timeline.razor seconds=3.5`, `exec file.newBin name=Selects`.
  Times: 254016000000 ticks per second; most commands also take seconds=, frame= or timecode=.

EXIT STATUS
  0 success · 1 a command failed, or export/render drew offline media without --allow-offline
  · 2 usage error
";

/// Writes one diagnostic line to `w`, dropping any write error. `eprintln!` panics (exit 101) when stderr's
/// reader is gone, which would turn a usage error, a failure or a finished export into a crash.
fn write_diag(w: &mut dyn std::io::Write, msg: std::fmt::Arguments<'_>) {
    let _ = writeln!(w, "{msg}");
}

fn diag(msg: std::fmt::Arguments<'_>) {
    write_diag(&mut std::io::stderr(), msg);
}

fn usage(msg: impl std::fmt::Display) -> ! {
    diag(format_args!("cfa4-cli: {msg}\nRun `cfa4-cli help` for usage."));
    std::process::exit(2)
}

/// Read a file off the runtime thread: `cli` is async because MCP, bridge calls and control
/// commands await, so a blocking `std::fs` read would stall every other task on that thread.
async fn read_file(path: impl Into<std::path::PathBuf>) -> std::io::Result<Vec<u8>> {
    let path = path.into();
    tokio::task::spawn_blocking(move || std::fs::read(path)).await.map_err(std::io::Error::other)?
}

/// `read_file` for UTF-8 text.
async fn read_text(path: impl Into<std::path::PathBuf>) -> std::io::Result<String> {
    let path = path.into();
    tokio::task::spawn_blocking(move || std::fs::read_to_string(path)).await.map_err(std::io::Error::other)?
}

/// Write a file off the runtime thread; see `read_file`.
async fn write_file(path: impl Into<std::path::PathBuf>, data: Vec<u8>) -> std::io::Result<()> {
    let path = path.into();
    tokio::task::spawn_blocking(move || std::fs::write(path, data)).await.map_err(std::io::Error::other)?
}

fn fail(msg: impl std::fmt::Display) -> ! {
    diag(format_args!("cfa4-cli: {msg}"));
    std::process::exit(1)
}

/// Where commands go: an in-process session, or the desktop app's control channel.
enum Backend {
    Local(Box<Session>),
    Bridge(BridgeClient),
}

impl Backend {
    fn open(a: &Args) -> Self {
        if let Some(addr) = a.opt("--bridge") {
            if a.opt("--project").is_some() || a.flag("--demo") {
                usage("--bridge drives the running app; open projects there (exec file.open path=…)");
            }
            return Backend::Bridge(BridgeClient::new(addr).unwrap_or_else(|e| usage(e)));
        }
        // `render.sliced` starts this same program as its slice worker (`render-worker`)
        if let Ok(exe) = std::env::current_exe() {
            cfa4_engine::render_sliced::set_worker_program(exe);
        }
        let mut s = Session::default();
        s.camera_host = Some(std::sync::Arc::new(camera_host::V4l2Cameras));
        // `memory.*`: connects on the first call only
        s.set_project_memory(std::sync::Arc::new(memory_host::StoreMemory));
        // user export presets (and other per-user libraries) from the data directory
        if let Some(dir) = a.opt("--data-dir").map(std::path::PathBuf::from).or_else(cfa4_engine::autosave::default_data_dir) {
            s.export_presets.set_dir(&dir);
            s.camera_profiles_path = Some(dir.join("camera-profiles.json"));
        }
        if let Some(p) = a.opt("--project") {
            if let Err(e) = s.execute("file.open", json!({"path": p})) {
                fail(e);
            }
        } else if a.flag("--demo") {
            let _ = s.execute("file.openDemoProject", json!({}));
        }
        Backend::Local(Box::new(s))
    }

    async fn exec(&mut self, id: &str, mut params: Value) -> Result<Value, String> {
        // F3.4 (AC-16): the CLI must say which caption revision it edits (`"expectedRevision": "any"` overwrites knowingly)
        cfa4_engine::caption_revision::require_expected(id, &params).map_err(|e| e.to_string())?;
        match self {
            // this process exits after the command, so a background export would never be written:
            // long commands wait unless the caller says otherwise (#2342)
            Backend::Local(s) => {
                if cfa4_automation::long_job::LONG_COMMANDS.contains(&id)
                    && let Some(p) = params.as_object_mut()
                {
                    // anything but an explicit `false` (missing, null, a typo'd value) waits
                    if p.get("wait").and_then(Value::as_bool) != Some(false) {
                        p.insert("wait".into(), json!(true));
                    }
                }
                s.execute(id, params).map_err(|e| e.to_string())
            }
            // a blocking export runs as an app job polled by the client (#91, #92)
            Backend::Bridge(b) => b.execute(id, params).await.map_err(|e| e.to_string()),
        }
    }

    /// Save to the --project path (`--save`) or to `--save-as`. Bridge mode saves in the app.
    async fn finish(&mut self, a: &Args) {
        let r = if let Some(p) = a.opt("--save-as") {
            Some(self.exec("file.saveAs", json!({"path": p})).await)
        } else if a.flag("--save") {
            match a.opt("--project") {
                Some(p) => Some(self.exec("file.save", json!({"path": p})).await),
                None => Some(self.exec("file.save", json!({})).await),
            }
        } else {
            None
        };
        if let Some(Err(e)) = r {
            fail(format!("saving: {e}"));
        }
    }
}

fn print(a: &Args, v: &Value) {
    let s = if a.flag("--compact") { serde_json::to_string(v) } else { serde_json::to_string_pretty(v) };
    outln!("{}", s.unwrap_or_default());
}

/// Export format from the output file's extension.
fn format_for(path: &str) -> Option<&'static str> {
    let ext = path.rsplit_once('.')?.1.to_ascii_lowercase();
    Some(match ext.as_str() {
        "mp4" | "m4v" => "h264",
        "mov" => "prores",
        "mxf" => "mxf-op1a",
        "png" => "png",
        "gif" => "gif",
        "wav" => "wav",
        "tif" | "tiff" => "tiff",
        "bmp" => "bmp",
        "aif" | "aiff" => "aiff",
        "m4a" | "aac" => "aac",
        "mpg" | "mpeg" | "m2p" | "ts" | "m2ts" | "mts" | "m2v" => "mpeg2",
        _ => return None,
    })
}

/// OS hardware video decoders (VA-API, NVDEC) in front of our
/// own, as in the desktop app. Also what `mcp` and the headless commands decode with.
/// The GPU export frame renderer (cfa4-gpu's off-screen compositor behind cfa4-export's
/// frame-renderer hook): exports with GPU rendering Auto composite on the GPU and fall back to the
/// CPU reference renderer wherever it cannot.
struct GpuFrameRenderer(cfa4_gpu::ExportRenderer);

impl cfa4_export::FrameRenderer for GpuFrameRenderer {
    fn render(
        &mut self,
        project: &cfa4_project::Project,
        seq: cfa4_project::ItemId,
        t: cfa4_time::Tick,
        opts: cfa4_render::RenderOptions,
        sources: &dyn cfa4_render::SourceProvider,
    ) -> Option<cfa4_render::Image> {
        self.0.render(project, seq, t, opts, sources)
    }
}

/// Set (to anything but `0` / empty) to let an export composite on a software rasteriser
/// (llvmpipe, lavapipe), which is slower than the CPU renderer: the lavapipe CI checks of the GPU
/// path, and nothing else.
const GPU_SOFTWARE_ENV: &str = "CFA4_GPU_SOFTWARE";

/// Whether an export may composite on the GPU: `Err` says why it renders on the CPU. The router
/// sent the compositor to the CPU (`route`), or the adapter is a software rasteriser, slower than
/// the CPU renderer (#632), unless [`GPU_SOFTWARE_ENV`] asks for it (`forced`).
fn gpu_export_decision(route: Result<(), String>, software_adapter: bool, forced: bool) -> Result<(), String> {
    route?;
    if software_adapter && !forced {
        return Err(format!("the GPU adapter is a software rasteriser, slower than the CPU renderer ({GPU_SOFTWARE_ENV}=1 forces it)"));
    }
    Ok(())
}

/// The export's GPU frame renderer, or `None` when the export renders on the CPU.
fn gpu_export_renderer() -> Option<Box<dyn cfa4_export::FrameRenderer>> {
    let route = cfa4_platform::routes::gpu_compositor_allowed();
    if let Err(why) = &route {
        log::info!("exports render on the CPU: {why}");
        return None;
    }
    let renderer = cfa4_gpu::ExportRenderer::new()?;
    let forced = std::env::var_os(GPU_SOFTWARE_ENV).is_some_and(|v| !v.is_empty() && v != "0");
    match gpu_export_decision(route, renderer.is_software(), forced) {
        Ok(()) => Some(Box::new(GpuFrameRenderer(renderer))),
        Err(why) => {
            log::info!("exports render on the CPU: {why}");
            None
        }
    }
}

fn register_gpu_frame_renderer() {
    // the compositor on the GPU the router chose: NVDEC's, else the `display` route's
    // (CFA4-GPU-INTEROP-001 M1, CFA4-ACCEL-G5-IV1-001)
    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    cfa4_gpu::register_adapter_selector(cfa4_platform::routed_gpu_adapter);
    cfa4_export::register_frame_renderer(gpu_export_renderer);
}
/// Make GStreamer the fallback media backend (ADR 0002) when this build has the `gstreamer`
/// feature and the system has GStreamer; otherwise the built-in openers work alone, as before.
/// Make FFmpeg the first fallback media backend (ADR 0005), before GStreamer, when this build has
/// the `ffmpeg` feature and a GPL-3 FFmpeg of at least `cfa4_ffmpeg::MIN_VERSION` is linked; otherwise the built-in openers
/// (and GStreamer) work as before. Its report is registered either way, for Settings ▸ Media
/// Backends.
fn register_ffmpeg() {
    cfa4_codecs::vvc::register_status();
    cfa4_ffmpeg::register_status();
    // B4: when the media host is present, FFmpeg runs there so a C parser crash cannot take the engine
    if cfa4_media_host_client::locate().is_some() {
        cfa4_media_host_client::register_isolated_fallback("ffmpeg", "FFmpeg", cfa4_ffmpeg::EXTRA_VIDEO_EXTENSIONS, cfa4_ffmpeg::EXTRA_AUDIO_EXTENSIONS);
        log::info!("FFmpeg fallback runs in cfa4-media-host");
        return;
    }
    match cfa4_ffmpeg::register() {
        Ok(status) => log::info!("FFmpeg {} ({}) is a fallback media backend", status.version, status.license),
        Err(e) => log::info!("FFmpeg fallback not used: {e}"),
    }
}

fn register_gstreamer() {
    cfa4_gstreamer::register_status();
    if cfa4_media_host_client::locate().is_some() {
        cfa4_media_host_client::register_isolated_fallback(
            "gstreamer",
            "GStreamer",
            cfa4_gstreamer::EXTRA_VIDEO_EXTENSIONS,
            cfa4_gstreamer::EXTRA_AUDIO_EXTENSIONS,
        );
        log::info!("GStreamer fallback runs in cfa4-media-host");
        return;
    }
    match cfa4_gstreamer::register() {
        Ok(status) => log::info!("GStreamer {} is the fallback media backend", status.version),
        Err(e) => log::info!("GStreamer fallback not used: {e}"),
    }
}

/// A decoded picture's samples into `hash`, plane by plane (16-bit samples little-endian), with
/// its size and format, so two decoders' outputs compare bit for bit.
fn hash_samples(hash: &mut sha2::Sha256, frame: &cfa4_frame::VideoFrame) {
    use cfa4_frame::PixelData;
    use sha2::Digest;
    // a GPU picture hashes as its host copy (the same samples)
    let frame = &*frame.host();
    hash.update(frame.width.to_le_bytes());
    hash.update(frame.height.to_le_bytes());
    let wide = |hash: &mut sha2::Sha256, plane: &[u16]| plane.iter().for_each(|s| hash.update(s.to_le_bytes()));
    match &frame.data {
        PixelData::Rgba8(p) => {
            hash.update(b"rgba8");
            hash.update(p.as_slice());
        }
        PixelData::RgbaF32(p) => {
            hash.update(b"rgbaf32");
            p.iter().for_each(|s| hash.update(s.to_le_bytes()));
        }
        PixelData::Yuv8 { planes, chroma, alpha } => {
            hash.update(format!("yuv8 {chroma:?} alpha={}", alpha.is_some()));
            planes.iter().chain(alpha).for_each(|p| hash.update(p.as_slice()));
        }
        PixelData::Yuv16 { planes, chroma, bits, alpha } => {
            hash.update(format!("yuv16 {chroma:?} bits={bits} alpha={}", alpha.is_some()));
            planes.iter().chain(alpha).for_each(|p| wide(hash, p));
        }
        PixelData::Rgb16 { planes, bits, alpha } => {
            hash.update(format!("rgb16 bits={bits} alpha={}", alpha.is_some()));
            planes.iter().chain(alpha).for_each(|p| wide(hash, p));
        }
        PixelData::Gpu(_) => {}
    }
}

fn register_hardware_decoders() -> cfa4_platform::Availability {
    cfa4_platform::register()
}

/// `path` made absolute against the working directory, as the project stores it. Unlike
/// `canonicalize`, `std::path::absolute` keeps symlinks (#850). A path it cannot resolve is kept as given.
fn absolute(path: &str) -> String {
    std::path::absolute(path).ok().and_then(|p| p.into_os_string().into_string().ok()).unwrap_or_else(|| path.to_string())
}

fn cli_trace(stage: &str) {
    if std::env::var_os("CFA4_CLI_TRACE").is_some() {
        diag(format_args!("cfa4-cli: trace: {stage}"));
    }
}

#[tokio::main]
async fn main() {
    cli_trace("entered async main");
    cli().await;
    cli_trace("cli future returned");
    if STDOUT_ERROR.load(Ordering::Relaxed) {
        std::process::exit(1);
    }
    cli_trace("main is returning");
}

/// `cfa4-cli surfaces --adapter <family> [--probe]` (CFA4-HW-CONTROL-SURFACES-001): the adapter
/// child process its supervisor starts, speaking `cfa4-surface-adapter` JSON lines on stdin /
/// stdout; `--probe` lists the family's HID devices without opening them.
async fn surfaces(a: &Args) {
    if let Some(opt) = a.unknown_opt(&["--adapter", "--probe", "--compact", "--udev-rules", "--catalog"]) {
        usage(format!("unknown surfaces option `{opt}`"));
    }
    if a.flag("--udev-rules") {
        // AC-12: the udev rule file, generated from the catalogue (packaging/linux/71-cfa4-deck-adapters.rules)
        let dir = a
            .opt("--catalog")
            .map_or_else(|| std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../crates/surface-catalog/catalog")), std::path::PathBuf::from);
        match cfa4_surface_catalog::catalog::Catalog::load_dir(&dir) {
            Ok(catalog) => out!("{}", cfa4_surface_catalog::udev::udev_rules(&catalog, &[cfa4_surface_adapters::MIRABOX_FAMILY])),
            Err(e) => fail(e),
        }
        return;
    }
    let adapter = a.opt("--adapter").unwrap_or_else(|| usage("surfaces --adapter mirabox-family [--probe]"));
    if adapter != cfa4_surface_adapters::MIRABOX_FAMILY {
        fail(format!("unknown control surface adapter `{adapter}` (known: {})", cfa4_surface_adapters::MIRABOX_FAMILY));
    }
    if a.flag("--probe") {
        let profiles = cfa4_surface_adapters::profile::builtin().unwrap_or_else(|e| fail(e));
        match cfa4_surface_adapters::mirabox::probe(&profiles).await {
            Ok(found) => print(a, &serde_json::to_value(&found).unwrap_or_default()),
            Err(e) => fail(e),
        }
        return;
    }
    if let Err(e) = cfa4_surface_adapters::mirabox::run_stdio(env!("CARGO_PKG_VERSION")).await {
        fail(e);
    }
}

/// `cfa4-cli assurance run | rules | runs | report <runId> | legacy-import <inventory.json>`
/// (CFA4-AUDIT-PROJECT-001): the same `assurance.*` methods `serve` offers.
#[cfg(feature = "assurance")]
fn assurance(a: &Args) {
    if a.pos(1) == Some("run") {
        match assurance_cmd::run(a) {
            Ok(v) => print(a, &v),
            Err(assurance_cmd::Refusal::Usage(e)) => usage(e),
            Err(assurance_cmd::Refusal::Failed(e)) => fail(format!("assurance run: {e}")),
        }
        return;
    }
    if let Some(opt) = a.unknown_opt(&["--compact"]) {
        usage(format!("unknown assurance option `{opt}`"));
    }
    let need = |what: &str| a.pos(2).unwrap_or_else(|| usage(format!("assurance {} <{what}>", a.pos(1).unwrap_or_default())));
    let (method, params) = match a.pos(1) {
        Some("rules") => ("assurance.rules", json!({})),
        Some("runs") => ("assurance.runs", json!({})),
        Some("report") => ("assurance.report", json!({ "runId": need("runId") })),
        Some("legacy-import") => ("assurance.legacyImport", json!({ "path": need("inventory.json") })),
        _ => usage("assurance run | rules | runs | report <runId> | legacy-import <inventory.json>"),
    };
    match cfa4_store::assurance_api::handle(method, &params) {
        Ok(v) => print(a, &v),
        Err(e) => fail(format!("{}: {}", e.code, e.message)),
    }
}

async fn cli() {
    // `std::env::args` panics on an argument that is not Unicode (a Linux file name in Latin-1)
    let a = Args::parse(std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()));
    // `--help` anywhere (`cfa4-cli --help`, `cfa4-cli export --help`) prints the reference:
    // the parser takes it as a flag option, so it never reaches the subcommand match.
    if a.flag("--help") {
        out!("{HELP}");
        return;
    }
    // `--version` anywhere and `-V` as the subcommand, also after global options (`--demo --version`, #710).
    if a.wants_version() {
        outln!("CFA4 CLI {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    // allow-listed ffmpeg-skill operations: a separate process, loads nothing of the media stack
    if a.pos(0) == Some("media-ops") {
        media_ops::run(&a);
        return;
    }
    // a control surface adapter child process: it loads nothing of the media stack
    if a.pos(0) == Some("surfaces") {
        surfaces(&a).await;
        return;
    }
    // the audit tool loads nothing of the media stack
    #[cfg(feature = "assurance")]
    if a.pos(0) == Some("assurance") {
        assurance(&a);
        return;
    }
    register_hardware_decoders();
    register_ffmpeg();
    register_gstreamer();
    register_gpu_frame_renderer();
    let Some(cmd) = a.pos(0) else { usage("missing subcommand") };
    match cmd {
        "help" | "-h" => out!("{HELP}"),
        "version" => outln!("CFA4 CLI {}", env!("CARGO_PKG_VERSION")),
        "decrypt" | "encrypt" => {
            let r = if cmd == "decrypt" { crypt_cmd::decrypt(&a) } else { crypt_cmd::encrypt(&a) };
            match r {
                Ok(v) => print(&a, &v),
                Err(crypt_cmd::Refusal::Usage(e)) => usage(e),
                Err(crypt_cmd::Refusal::Failed(e)) => fail(format!("{cmd}: {e}")),
            }
        }
        "probe" => {
            let path = a.pos(1).unwrap_or_else(|| usage("probe <media> [--image-sequence] [--password-file f]"));
            let password = a.opt("--password-file").map(|f| crypt_cmd::read_password(f).unwrap_or_else(|e| fail(format!("probe: {e}"))));
            match probe::probe(path, a.flag("--image-sequence"), password.as_deref().map(Vec::as_slice)) {
                Ok(v) => print(&a, &v),
                Err(e) => fail(e),
            }
        }
        "qc" if a.pos(1) == Some("profiles") => match qc::profiles(a.pos(2), a.pos(3)) {
            Ok(v) => print(&a, &v),
            Err(e) => usage(format!("qc {e}")),
        },
        "qc" => {
            let path = a.pos(1).unwrap_or_else(|| {
                usage("qc <media> [--profile ID|file.toml] [--expect plan.json] [--out report.json] [--contact-sheet sheet.png] [--checkpoint progress.json] [--no-decode]")
            });
            // the media backend switches (Settings ▸ Media Backends) decide whether the second-opinion engine reads
            settings_cmd::apply_media_backend_switches(a.opt("--data-dir").map(std::path::PathBuf::from).or_else(cfa4_engine::autosave::default_data_dir));
            let report = qc::run(path, a.opt("--profile"), a.opt("--expect"), !a.flag("--no-decode"), a.opt("--contact-sheet"), a.opt("--checkpoint"))
                .unwrap_or_else(|e| fail(e));
            match a.opt("--out") {
                Some(out) => {
                    qc::save(&report, out).unwrap_or_else(|e| fail(e));
                    outln!("{}: {:?} ({out})", path, report.summary.verdict);
                }
                None => print(&a, &serde_json::to_value(&report).unwrap_or_default()),
            }
            let _ = std::io::Write::flush(&mut std::io::stdout());
            std::process::exit(qc::exit_code(report.summary.verdict));
        }
        "pkg" => {
            let (Some("validate"), Some(root)) = (a.pos(1), a.pos(2)) else { usage("pkg validate <folder> [--profile ID|file.json] [--report out.json]") };
            let mut params = json!({"root": root});
            if let Some(p) = a.opt("--profile") {
                params["profile"] = json!(p);
            }
            if let Some(out) = a.opt("--report") {
                params["out"] = json!(out);
            }
            let mut b = Backend::open(&a);
            let v = b.exec("pkg.validate", params).await.unwrap_or_else(|e| fail(format!("pkg validate: {e}")));
            let v = v.get("result").unwrap_or(&v);
            if a.opt("--report").is_some() {
                outln!("{}", v.get("summary").and_then(Value::as_str).unwrap_or_default().trim_end());
            } else {
                print(&a, v.get("report").unwrap_or(v));
            }
            let _ = std::io::Write::flush(&mut std::io::stdout());
            // a missing code is the strict one: a package that could not be judged is not a pass
            std::process::exit(v.get("exitCode").and_then(Value::as_i64).and_then(|c| i32::try_from(c).ok()).unwrap_or(2));
        }
        "binaural" => {
            let (Some(input), Some(out)) = (a.pos(1), a.pos(2)) else {
                usage("binaural <in> <out.wav> [--hrtf builtin|file.maudhrtf] [--room 0..1] [--lfe-db -30..0]")
            };
            if !out.to_ascii_lowercase().ends_with(".wav") {
                usage("binaural: the output must be a .wav file");
            }
            let Backend::Local(mut s) = Backend::open(&a) else { usage("binaural is headless; it cannot use --bridge") };
            let monitor = binaural::monitor_params(a.opt("--hrtf"), finite_opt(&a, "--room"), finite_opt(&a, "--lfe-db"));
            let t0 = std::time::Instant::now();
            let note = binaural::run(&mut s, &absolute(input), out, monitor).unwrap_or_else(|e| fail(e));
            diag(format_args!("wrote {out} ({note}) in {:.1}s", t0.elapsed().as_secs_f64()));
        }
        "bench-decode" => {
            let path = a.pos(1).unwrap_or_else(|| usage("bench-decode <media>"));
            let n: i64 = a.opt("--frames").and_then(|v| v.parse().ok()).unwrap_or(120);
            // `--hash`: SHA-256 over every decoded picture's samples, to compare decoders bit for bit
            let mut hash = a.flag("--hash").then(sha2::Sha256::default);
            let src = cfa4_codecs::open_bytes(path, read_file(path).await.unwrap_or_else(|e| fail(e)).into()).unwrap_or_else(|e| fail(e));
            let rate = src.info().frame_rate();
            let (hw_before, (_, arrays_before)) = (cfa4_codecs::hw::hw_stats(), cfa4_platform::nvdec_cuda_array_output());
            let t0 = std::time::Instant::now();
            for f in 0..n {
                let frame = src.video_frame(cfa4_media::FrameRequest::full(rate.tick_of(f))).unwrap_or_else(|e| fail(e));
                if let Some(h) = hash.as_mut() {
                    hash_samples(h, &frame);
                }
            }
            let dt = t0.elapsed().as_secs_f64();
            outln!("{n} frames in {dt:.2}s → {:.1} fps (sequential, via Mp4Source)", n as f64 / dt);
            // which decoder actually ran during the measurement (CFA4-NVDEC-CUARRAY-001 compares the
            // NVDEC outputs): the counters' change, not the backend registered at startup
            let hw = cfa4_codecs::hw::hw_stats();
            let (on, arrays) = cfa4_platform::nvdec_cuda_array_output();
            outln!(
                "hardware decoder: {} ({} hardware pictures, {} fallbacks to software, {} declined); NVDEC CUDA-array output: {} ({} pictures)",
                cfa4_codecs::hw::hw_backend().unwrap_or("none"),
                hw.frames - hw_before.frames,
                hw.fallbacks - hw_before.fallbacks,
                hw.declined - hw_before.declined,
                if on { "on" } else { "off" },
                arrays - arrays_before
            );
            if let Some(h) = hash {
                use sha2::Digest;
                let digest: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
                outln!("decoded samples sha256: {digest}");
            }
            let t1 = std::time::Instant::now();
            let f = src.video_frame(cfa4_media::FrameRequest::full(rate.tick_of(n / 2))).unwrap_or_else(|e| fail(e));
            let (w, h, _) = f.to_linear_f32_decimated(2);
            outln!("½-res linear conversion {w}x{h}: {:.1} ms", t1.elapsed().as_secs_f64() * 1000.0);
        }
        "gpu-interop-probe" => {
            let path = a.pos(1).unwrap_or_else(|| usage("gpu-interop-probe <media.mp4> [--frames N]"));
            let n: usize = a.opt("--frames").and_then(|v| v.parse().ok()).unwrap_or(8);
            match cfa4_platform::gpu_interop_probe(std::path::Path::new(path), n) {
                Ok((report, b1)) => {
                    outln!("{report}");
                    if !b1 {
                        std::process::exit(1);
                    }
                }
                Err(e) => fail(e),
            }
        }
        "gpu-transfer-check" if a.flag("--dmabuf-probe") => {
            let (report, ok) = gpu_transfer::dmabuf_probe();
            outln!("{report:#}");
            if !ok {
                std::process::exit(1);
            }
        }
        "gpu-transfer-check" => {
            let number = |name: &str, default: u64, max: u64| match a.opt(name) {
                None => default,
                Some(v) => v.parse().ok().filter(|n| (1..=max).contains(n)).unwrap_or_else(|| usage(format!("{name} takes a number from 1 to {max}"))),
            };
            let mib = number("--size", gpu_transfer::DEFAULT_MIB, gpu_transfer::MAX_MIB);
            let repeat = number("--repeat", u64::from(gpu_transfer::DEFAULT_REPEAT), u64::from(gpu_transfer::MAX_REPEAT));
            let (report, ok) = gpu_transfer::run(mib, u32::try_from(repeat).unwrap_or(gpu_transfer::DEFAULT_REPEAT));
            outln!("{report:#}");
            if !ok {
                std::process::exit(1);
            }
        }
        "gpu-conformance" => {
            let repeat = match a.opt("--repeat") {
                None => gpu_conformance::DEFAULT_REPEAT,
                Some(v) => v
                    .parse()
                    .ok()
                    .filter(|n| (1..=gpu_conformance::MAX_REPEAT).contains(n))
                    .unwrap_or_else(|| usage(format!("--repeat takes a number from 1 to {}", gpu_conformance::MAX_REPEAT))),
            };
            let (report, ok) = gpu_conformance::run(&gpu_conformance::Options { repeat, allow_software: a.flag("--allow-software") });
            outln!("{report:#}");
            if !ok {
                std::process::exit(1);
            }
        }
        "gpu-multi-check" => {
            let number = |name: &str, default: u32, max: u32| match a.opt(name) {
                None => default,
                Some(v) => v.parse().ok().filter(|n| (1..=max).contains(n)).unwrap_or_else(|| usage(format!("{name} takes a number from 1 to {max}"))),
            };
            let devices = a.opt("--devices").map(|v| match v.split_once(',') {
                Some((first, second)) if !first.is_empty() && !second.is_empty() && first != second => [first.to_owned(), second.to_owned()],
                _ => usage("--devices takes two different PCI addresses separated by a comma"),
            });
            let options = gpu_multi::Options {
                n: number("--n", gpu_multi::DEFAULT_N, cfa4_gpu::multi::MAX_N),
                layers: number("--layers", gpu_multi::DEFAULT_LAYERS, cfa4_gpu::multi::MAX_LAYERS),
                repeat: number("--repeat", gpu_multi::DEFAULT_REPEAT, gpu_multi::MAX_REPEAT),
                devices,
            };
            let (report, ok) = gpu_multi::run(&options);
            outln!("{report:#}");
            if !ok {
                std::process::exit(1);
            }
        }
        "commands" | "describe" => {
            let mut b = Backend::open(&a);
            let list = b.exec("command.list", json!({})).await.unwrap_or_else(|e| fail(e));
            let list = list.as_array().cloned().unwrap_or_default();
            if cmd == "describe" {
                let id = a.pos(1).unwrap_or_else(|| usage("describe <id>"));
                match list.iter().find(|c| c["id"] == id) {
                    Some(c) => print(&a, c),
                    None => fail(format!("unknown command `{id}` (try `cfa4-cli commands {id}`)")),
                }
                return;
            }
            let f = a.pos(1).map(str::to_ascii_lowercase).unwrap_or_default();
            let hit = |c: &Value| {
                let id = c["id"].as_str().unwrap_or("").to_ascii_lowercase();
                let label = c["label"].as_str().unwrap_or("").to_ascii_lowercase();
                f.is_empty() || id.contains(&f) || label.contains(&f)
            };
            let list: Vec<Value> = list.into_iter().filter(hit).collect();
            if a.flag("--json") {
                print(&a, &Value::Array(list));
            } else {
                for c in &list {
                    let s = |k: &str| c[k].as_str().unwrap_or("").to_string();
                    outln!("{:<32} {:<34} {:<14} {}", s("id"), s("label"), s("shortcut"), s("params"));
                }
            }
        }
        "exec" => {
            let id = a.pos(1).unwrap_or_else(|| usage("exec <id> [key=value ...]"));
            let params = a.params_from(2).unwrap_or_else(|e| usage(e));
            let mut b = Backend::open(&a);
            cli_trace("exec command submitted");
            match b.exec(id, params).await {
                Ok(v) => {
                    cli_trace("exec command returned successfully");
                    print(&a, &v);
                    cli_trace("exec result printed");
                }
                Err(e) => fail(format!("{id}: {e}")),
            }
            cli_trace("finishing backend");
            b.finish(&a).await;
            cli_trace("backend finish returned; dropping backend");
            drop(b);
            cli_trace("backend dropped");
        }
        "run" => {
            let script = a.pos(1).unwrap_or_else(|| usage("run <script.jsonl | ->"));
            let text = if script == "-" {
                std::io::read_to_string(std::io::stdin()).unwrap_or_else(|e| fail(e))
            } else {
                read_text(script).await.unwrap_or_else(|e| fail(format!("{script}: {e}")))
            };
            let mut b = Backend::open(&a);
            let mut failed = 0;
            for (n, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty() && !l.trim_start().starts_with('#')) {
                let v: Value = serde_json::from_str(line).unwrap_or_else(|e| usage(format!("line {}: {e}", n + 1)));
                let id = v["id"].as_str().unwrap_or_else(|| usage(format!("line {}: missing \"id\"", n + 1)));
                match b.exec(id, v.get("params").cloned().unwrap_or(json!({}))).await {
                    Ok(r) => outln!("{}", json!({"line": n + 1, "id": id, "ok": true, "result": r})),
                    Err(e) => {
                        outln!("{}", json!({"line": n + 1, "id": id, "ok": false, "error": e}));
                        failed += 1;
                        if !a.flag("--keep-going") {
                            std::process::exit(1);
                        }
                    }
                }
            }
            b.finish(&a).await;
            if failed > 0 {
                std::process::exit(1);
            }
        }
        "inspect" => {
            let mut b = Backend::open(&a);
            let what = a.pos(1).unwrap_or("all");
            let mut get = async |id: &str| b.exec(id, json!({})).await.unwrap_or_else(|e| fail(e));
            let v = match what {
                "project" => get("project.inspect").await,
                "sequence" => get("sequence.inspect").await,
                "all" => json!({"project": get("project.inspect").await, "sequence": get("sequence.inspect").await}),
                other => usage(format!("inspect: unknown `{other}` (project | sequence)")),
            };
            print(&a, &v);
        }
        "import" => {
            let paths: Vec<String> = a.positionals.get(1..).unwrap_or_default().iter().map(|p| absolute(p)).collect();
            if paths.is_empty() {
                usage("import <file>...");
            }
            let mut b = Backend::open(&a);
            match b.exec("file.import", json!({"paths": paths})).await {
                Ok(v) => print(&a, &v),
                Err(e) => fail(format!("import: {e}")),
            }
            b.finish(&a).await;
        }
        "ff" => {
            // ffmpeg-style options are single-dash, so they arrive as positionals after `ff`
            let rest: Vec<String> = a.positionals.iter().skip(1).cloned().collect();
            let job = ff_args::parse(&rest).unwrap_or_else(|e| usage(format!("ff: {e}")));
            if a.flag("--dry-run") {
                print(&a, &ff_cmd::plan(&job));
                return;
            }
            let t0 = std::time::Instant::now();
            match ff_cmd::run(&a, &job).await {
                Ok(v) => {
                    check_offline(&a, &offline_media(&v), &format!("ff: {}", job.output));
                    diag(format_args!("{} written in {:.1}s", written_paths(&v, &job.output).join(", "), t0.elapsed().as_secs_f64()));
                }
                Err(ff_cmd::Refusal::Usage(e)) => usage(format!("ff: {e}")),
                Err(ff_cmd::Refusal::Failed(e)) => fail(format!("ff: {e}")),
            }
        }
        "export" => {
            if a.flag("--list-presets") {
                let mut b = Backend::open(&a);
                let q = a.pos(1).map(|q| json!({"query": q})).unwrap_or(json!({}));
                match b.exec("export.presets.list", q).await {
                    Ok(v) => print(&a, &v["presets"]),
                    Err(e) => fail(format!("export: {e}")),
                }
                return;
            }
            let out = a.pos(1).unwrap_or_else(|| usage("export <out> [--preset name | --format f]"));
            let mut p = json!({"path": out, "wait": true});
            match (a.opt("--preset"), a.opt("--format")) {
                (Some(preset), f) => {
                    p["preset"] = json!(preset);
                    if let Some(f) = f {
                        p["format"] = json!(f);
                    }
                }
                (None, f) => {
                    let format = f.or_else(|| format_for(out)).unwrap_or_else(|| usage("export: give --preset or --format (unknown extension)"));
                    p["format"] = json!(format);
                }
            }
            for (k, key) in [("--scale", "scale"), ("--quality", "quality")] {
                if let Some(v) = a.opt(k) {
                    p[key] = parse_value(v);
                }
            }
            if let Some(r) = a.opt("--range") {
                p["range"] = json!(r);
            }
            set_custom_bounds(&mut p, a.opt("--start"), a.opt("--end"));
            if let Some(js) = a.opt("--settings") {
                p["settings"] = serde_json::from_str(js).unwrap_or_else(|e| usage(format!("--settings: {e}")));
            }
            if a.flag("--no-audio") {
                p["audio"] = json!(false);
            }
            if a.flag("--dash") {
                p["dashManifest"] = json!(true);
            }
            if let Some(v) = a.opt("--hls-ladder") {
                // auto | 1080,720,480
                p["hlsLadder"] = if v == "auto" {
                    json!("auto")
                } else {
                    let heights: Vec<u32> = v
                        .split(',')
                        .map(|h| h.trim().parse().unwrap_or_else(|_| usage(format!("--hls-ladder: auto or heights like 1080,720,480, not {v:?}"))))
                        .collect();
                    json!(heights)
                };
            }
            if let Some(v) = a.opt("--segment-seconds") {
                let n: u32 = v.parse().unwrap_or_else(|_| usage(format!("--segment-seconds: whole seconds, 1 to 30, not {v:?}")));
                p["hlsSegmentSeconds"] = json!(n);
            }
            if let Some(v) = a.opt("--hls-audio") {
                // Name:language:A3,A4 (language may be empty); several renditions are separated by `;`
                let list: Vec<serde_json::Value> = v
                    .split(';')
                    .filter(|r| !r.trim().is_empty())
                    .map(|r| {
                        let mut f = r.splitn(3, ':');
                        let (name, language, tracks) = (f.next().unwrap_or_default(), f.next(), f.next());
                        let Some(tracks) = tracks else { usage(format!("--hls-audio: Name:language:A3,A4, not {r:?}")) };
                        let tracks: Vec<&str> = tracks.split(',').map(str::trim).filter(|t| !t.is_empty()).collect();
                        json!({"name": name.trim(), "language": language.unwrap_or_default().trim(), "tracks": tracks})
                    })
                    .collect();
                p["hlsAudioRenditions"] = json!(list);
            }
            if let Some(v) = a.opt("--hls-audio-language") {
                p["hlsAudioLanguage"] = json!(v);
            }
            if a.flag("--no-hls-subtitles") {
                p["hlsSubtitles"] = json!(false);
            }
            if let Some(v) = a.opt("--gpu-rendering") {
                p["gpuRendering"] = json!(v); // off | auto (validated by the export command)
            }
            let mut b = Backend::open(&a);
            let t0 = std::time::Instant::now();
            let r = if a.flag("--queue") {
                let mut q = p.clone();
                q["start"] = json!(true);
                b.exec("export.queue.add", q).await.and_then(|v| {
                    let failed: Vec<&Value> = v["items"].as_array().map(|i| i.iter().filter(|x| x["status"] != "done").collect()).unwrap_or_default();
                    if failed.is_empty() { Ok(v) } else { Err(format!("queue: {}", Value::Array(failed.into_iter().cloned().collect()))) }
                })
            } else {
                b.exec("file.exportMedia", p).await
            };
            match r {
                Ok(v) => {
                    print(&a, &v);
                    let written = written_paths(&v, out).join(", ");
                    for warning in v.get("warnings").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
                        diag(format_args!("cfa4-cli: warning: {warning} (CLI: --range entire)"));
                    }
                    check_offline(&a, &offline_media(&v), &format!("export: {written}"));
                    diag(format_args!("exported {written} in {:.1}s", t0.elapsed().as_secs_f64()));
                }
                Err(e) => fail(format!("export: {e}")),
            }
        }
        "render" => {
            if a.opt("--bridge").is_some() {
                usage("render is headless; with --bridge use the MCP `render_frame` tool or `exec` ui commands");
            }
            let Backend::Local(mut s) = Backend::open(&a) else { usage("render is headless") };
            let secs: f64 = finite_opt(&a, "--seconds").unwrap_or(0.0);
            let scale: f32 = finite_opt(&a, "--scale").unwrap_or(1.0);
            let out = a.opt("--out").unwrap_or("frame.png");
            s.set_playhead(cfa4_time::Tick::from_seconds_f64(secs));
            let t0 = std::time::Instant::now();
            let (img, offline) = render_at_playhead(&s, scale).unwrap_or_else(|e| fail(e));
            let dt = t0.elapsed();
            let png = cfa4_automation::png_rgba(img.w as u32, img.h as u32, img.over_black_rgba8(), 0).unwrap_or_else(|e| fail(e));
            write_file(out, png).await.unwrap_or_else(|e| fail(format!("{out}: {e}")));
            let offline: Vec<Value> = offline.iter().filter_map(|o| serde_json::to_value(o).ok()).collect();
            check_offline(&a, &offline, &format!("render: {out}"));
            diag(format_args!("rendered {}x{} in {:.1} ms → {out}", img.w, img.h, dt.as_secs_f64() * 1000.0));
        }
        "agent-host" => {
            if let Some(opt) = a.unknown_opt(&["--project", "--demo", "--data-dir"]) {
                usage(format!("unknown agent-host option `{opt}`"));
            }
            let Backend::Local(mut s) = Backend::open(&a) else { usage("agent-host is headless; it cannot use --bridge") };
            // the project is loaded before the confinement (the profile makes it read-only), then nothing
            // untrusted is read until the process is confined: strict, no fallback
            if let Err(e) = cfa4_engine::agent_host::confine(&s) {
                diag(format_args!("cfa4-cli agent-host: cannot confine the process ({e}); the host does not start"));
                std::process::exit(1);
            }
            let stdin = std::io::stdin();
            if let Err(e) = cfa4_engine::agent_host::serve(&mut s, stdin.lock(), std::io::stdout().lock()) {
                diag(format_args!("cfa4-cli agent-host: {e}"));
                std::process::exit(1);
            }
        }
        "render-worker" => {
            if let Some(opt) = a.unknown_opt(&["--project", "--demo", "--data-dir", "--preset", "--format", "--settings"]) {
                usage(format!("unknown render-worker option `{opt}`"));
            }
            std::process::exit(render_worker::run(&a));
        }
        "serve" => {
            if let Some(opt) = a.unknown_opt(&["--project", "--demo", "--data-dir", "--autosave", "--no-db", "--confine"]) {
                usage(format!("unknown serve option `{opt}`"));
            }
            let Backend::Local(mut s) = Backend::open(&a) else { usage("serve is headless; it cannot use --bridge") };
            // the engine's log file, `<data dir>/Logs/engine-<day>.log`, at the Settings ▸ Logs and Diagnostics level
            if let Some(dir) = a.opt("--data-dir").map(std::path::PathBuf::from).or_else(cfa4_engine::autosave::default_data_dir) {
                engine_log::install(&dir);
            }
            if a.flag("--autosave") {
                match a.opt("--data-dir").map(std::path::PathBuf::from).or_else(cfa4_engine::autosave::default_data_dir) {
                    Some(dir) => {
                        if let Err(e) = s.start_autosave(cfa4_engine::autosave::AutosaveConfig::new(dir)) {
                            diag(format_args!("cfa4-cli serve: auto-save and crash recovery unavailable: {e}"));
                        }
                    }
                    None => diag(format_args!("cfa4-cli serve: no data directory; auto-save is off")),
                }
            }
            if !a.flag("--no-db") {
                // the task queue stays in memory; PostgreSQL only keeps a record of it (PG-001 §6)
                match cfa4_store::StoreConfig::load().and_then(|c| cfa4_store::mirror::SessionMirror::start(c, std::time::Duration::from_secs(5))) {
                    Ok(mirror) => s.tasks.set_journal(Box::new(mirror)),
                    Err(e) => diag(format_args!("cfa4-cli serve: the task record in PostgreSQL is off ({e}); tasks run as before")),
                }
                // reading that record back (`tasks.history`, CFA4-TASK-CONTROL-CENTER-001 T2)
                match cfa4_store::StoreConfig::load().and_then(|c| cfa4_store::history::StoreHistory::start(c, std::time::Duration::from_secs(5))) {
                    Ok(history) => s.tasks.set_history(std::sync::Arc::new(history)),
                    Err(e) => diag(format_args!("cfa4-cli serve: the task history is off ({e}); tasks run as before")),
                }
                // the durable WorkPlan runs (`workflow.*`, CFA4-DONOR-UPSTASH-WORKFLOW-001)
                match cfa4_store::StoreConfig::load().and_then(|c| cfa4_store::workflow::StoreWorkflows::start(c, std::time::Duration::from_secs(5))) {
                    Ok(workflows) => s.tasks.set_workflows(std::sync::Arc::new(Workflows(workflows))),
                    Err(e) => diag(format_args!("cfa4-cli serve: the workflow view is off ({e}); tasks run as before")),
                }
                // the durable record of the Adapter Registry (CFA4-ADAPTER-REGISTRY-001 AR-5)
                match cfa4_store::StoreConfig::load().and_then(|c| cfa4_store::adapters::StoreAdapters::start(c, std::time::Duration::from_secs(5))) {
                    Ok(adapters) => s.adapters.journal = Some(std::sync::Arc::new(Adapters(adapters))),
                    Err(e) => diag(format_args!("cfa4-cli serve: the adapter record in PostgreSQL is off ({e}); the adapters work as before")),
                }
                // consents for external AI providers (CFA4-AG-UI-INTEGRATION-001 F6); without them nothing is sent
                match cfa4_store::StoreConfig::load().and_then(|c| cfa4_store::ai_provider::StoreProviders::start(c, std::time::Duration::from_secs(5))) {
                    Ok(providers) => s.provider_records = Some(std::sync::Arc::new(Providers(providers))),
                    Err(e) => diag(format_args!("cfa4-cli serve: AI provider consents are off ({e}); nothing is sent to providers")),
                }
                // the media index (CFA4-MEDIA-INTELLIGENCE-001 F1): search and status; without it the `mi.*` commands say so
                match cfa4_store::StoreConfig::load().and_then(|c| cfa4_store::mi_engine::StoreIndex::start(c, std::time::Duration::from_secs(5))) {
                    Ok(index) => s.set_media_index(std::sync::Arc::new(index)),
                    Err(e) => diag(format_args!("cfa4-cli serve: the media index is off ({e}); editing is not affected")),
                }
            }
            // B3: confine after the project, helpers and store sockets are open, before the serve loop.
            // Off by default (owner decision, CFA4-DCPOMATIC-002 E1, 2026-12-23, #1496): the profile has no
            // per-file permission yet, so it blocks files outside the project folder and the DCP-o-matic
            // tools. It comes back (`--confine`, then by default) together with the file permissions.
            if a.flag("--confine") {
                let data = a.opt("--data-dir").map(std::path::PathBuf::from).or_else(cfa4_engine::autosave::default_data_dir);
                let report = cfa4_engine::security::confine_engine(&s, data.as_deref());
                if let Some(why) = &report.fallback {
                    diag(format_args!("cfa4-cli serve: sandbox fallback ({why}); security.status reports the missing protection"));
                } else if report.applied {
                    diag(format_args!("cfa4-cli serve: engine confined with the Landlock/seccomp profile"));
                }
            } else {
                diag(format_args!("cfa4-cli serve: engine confinement is off (start with --confine to apply the Landlock/seccomp profile)"));
            }
            serve::run(*s);
        }
        "settings" => {
            let action = a.pos(1).unwrap_or_else(|| usage("settings schema|get|set|reset [arg]"));
            let dir = a.opt("--data-dir").map(std::path::PathBuf::from).or_else(cfa4_engine::autosave::default_data_dir);
            match settings_cmd::settings(action, a.pos(2), dir) {
                Ok(v) => print(&a, &v),
                Err(e) => fail(e),
            }
        }
        "mi-bench" => match (a.pos(1), mi_bench::lexical_if(a.pos(1), &a)) {
            (Some("lexical"), Some(r)) => match r {
                Ok(v) => print(&a, &v),
                Err(e) => fail(format!("mi-bench: {e}")),
            },
            _ => usage("mi-bench lexical --cases cases.json [--k 10] [--split train|selection|final_test]"),
        },
        "hardware" => print(&a, &settings_cmd::hardware()),
        "codecs" if a.flag("--markdown") => print!("{}", codecs_cmd::markdown()),
        "codecs" => print(&a, &codecs_cmd::codecs()),
        "media-backends" => {
            let dir = a.opt("--data-dir").map(std::path::PathBuf::from).or_else(cfa4_engine::autosave::default_data_dir);
            match settings_cmd::media_backends(dir) {
                Ok(v) => print(&a, &v),
                Err(e) => fail(e),
            }
        }
        "mcp" => {
            if let Some(opt) = a.unknown_opt(&["--bridge", "--project", "--demo", "--data-dir"]) {
                usage(format!("unknown mcp option `{opt}`"));
            }
            let server = match a.opt("--bridge") {
                Some(addr) => cfa4_automation::Cfa4Mcp::bridge(addr).unwrap_or_else(|e| usage(e)),
                None => match Backend::open(&a) {
                    Backend::Local(s) => cfa4_automation::Cfa4Mcp::headless(*s),
                    Backend::Bridge(_) => usage("mcp: use --bridge ADDR to drive a running app"),
                },
            };
            if let Err(e) = server.serve_stdio().await {
                fail(format!("mcp: {e}"));
            }
        }
        other => usage(format!("unknown subcommand `{other}`")),
    }
}

/// The files an export wrote, from its result: `path` of a direct export, or each queued item's
/// `path` (the format may have changed the extension: `out.mp4` exported as APV is `out.mp4.mov`).
/// `requested` when the result names none.
fn written_paths(result: &Value, requested: &str) -> Vec<String> {
    let paths: Vec<String> = match result.get("path").and_then(Value::as_str) {
        Some(p) => vec![p.to_string()],
        None => result
            .get("items")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|i| i.get("path").and_then(Value::as_str))
            .map(str::to_string)
            .collect(),
    };
    if paths.is_empty() { vec![requested.to_string()] } else { paths }
}

/// The offline items an export result reports (`offlineMedia` of a direct export, or of each
/// queued item), once each.
fn offline_media(result: &Value) -> Vec<Value> {
    let lists = std::iter::once(result).chain(result.get("items").and_then(Value::as_array).into_iter().flatten());
    let mut out: Vec<Value> = Vec::new();
    for o in lists.filter_map(|r| r.get("offlineMedia").and_then(Value::as_array)).flatten() {
        if !out.iter().any(|x| x.get("item") == o.get("item")) {
            out.push(o.clone());
        }
    }
    out
}

/// One stderr line per offline item that rendered as placeholder frames (#1054).
fn offline_warning(offline: &[Value]) -> String {
    let s = |o: &Value, k: &str| o.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let mut msg = format!("cfa4-cli: warning: {} offline media item(s) rendered as placeholder frames:", offline.len());
    for o in offline {
        let id = o.get("item").and_then(Value::as_u64).map(|i| i.to_string()).unwrap_or_default();
        msg.push_str(&format!("\n  item {id} {} ({}): {}", s(o, "name"), s(o, "status"), s(o, "path")));
    }
    msg
}

/// Warn about offline media on stderr; without `--allow-offline` that fails the run (exit 1), after
/// the output (`what`) was written, so scripts don't take placeholder frames for the real picture.
fn check_offline(a: &Args, offline: &[Value], what: &str) {
    if offline.is_empty() {
        return;
    }
    diag(format_args!("{}", offline_warning(offline)));
    if !a.flag("--allow-offline") {
        fail(format!("{what} has placeholder frames for offline media; relink it (exec media.relink …) or pass --allow-offline"));
    }
}

/// A numeric option, or a usage error when it is not a finite number (so a typo never silently
/// falls back to a default).
fn finite_opt<T: std::str::FromStr + Copy + Into<f64>>(a: &Args, name: &str) -> Option<T> {
    let v = a.opt(name)?;
    match v.parse::<T>() {
        Ok(n) if n.into().is_finite() => Some(n),
        _ => usage(format!("{name}: expected a finite number, got `{v}`")),
    }
}

/// The active sequence at the playhead with the offline items it drew, or the reason it cannot be
/// rendered (no sequence, bad scale).
fn render_at_playhead(s: &Session, scale: f32) -> Result<(cfa4_engine::render::Image, Vec<cfa4_engine::media_pool::OfflineMedia>), String> {
    s.try_render_program_with_offline_at(scale, s.playhead()).map_err(|e| e.to_string())
}

/// `--start` / `--end` ask for a custom range. A lone bound is forwarded too, so the engine reports the missing one
/// instead of the export silently running over the whole sequence.
fn set_custom_bounds(p: &mut Value, start: Option<&str>, end: Option<&str>) {
    if start.is_none() && end.is_none() {
        return;
    }
    p["range"] = json!("custom");
    if let Some(s0) = start {
        p["startSeconds"] = parse_value(s0);
    }
    if let Some(s1) = end {
        p["endSeconds"] = parse_value(s1);
    }
}

/// The engine's view of the stored AI provider consents.
struct Providers(cfa4_store::ai_provider::StoreProviders);

fn row_of(c: &cfa4_provider::Consent) -> cfa4_store::ai_provider::ConsentRow {
    let data = if c.data == cfa4_provider::DataClass::UserText { "user_text" } else { "project_text" };
    cfa4_store::ai_provider::ConsentRow {
        project: c.project.clone().into(),
        endpoint: c.endpoint.clone(),
        destination: c.destination.clone(),
        data: data.to_owned(),
    }
}

impl cfa4_engine::ai_provider::ProviderRecords for Providers {
    fn grant(&self, consent: &cfa4_provider::Consent, granted_by: &str) -> Result<bool, String> {
        self.0.grant(row_of(consent), granted_by)
    }

    fn revoke(&self, consent: &cfa4_provider::Consent) -> Result<bool, String> {
        self.0.revoke(row_of(consent))
    }

    fn consents(&self, project: &cfa4_provider::ProjectId) -> Result<Vec<cfa4_provider::Consent>, String> {
        let rows = self.0.list(&String::from(project.clone()))?;
        Ok(rows
            .into_iter()
            .map(|row| cfa4_provider::Consent {
                project: project.clone(),
                endpoint: row.endpoint,
                destination: row.destination,
                data: if row.data == "user_text" { cfa4_provider::DataClass::UserText } else { cfa4_provider::DataClass::ProjectText },
            })
            .collect())
    }
}

/// The engine's adapter journal over the database.
struct Adapters(cfa4_store::adapters::StoreAdapters);

impl cfa4_engine::adapter_commands::AdapterJournal for Adapters {
    fn record(&self, c: &cfa4_engine::adapter_commands::AdapterStateChange) -> Result<(), String> {
        self.0.record(cfa4_store::adapters::AdapterChange {
            adapter_id: c.adapter_id.clone(),
            from_state: c.from_state.clone(),
            to_state: c.to_state.clone(),
            reason_code: c.reason_code.clone(),
            reason_detail: c.reason_detail.clone(),
            gpl3_compat: c.gpl3_compat.clone(),
            descriptor: c.descriptor.clone(),
        })
    }
}

/// The engine's view of the stored WorkPlan runs.
struct Workflows(cfa4_store::workflow::StoreWorkflows);

impl cfa4_engine::workflow::WorkflowReader for Workflows {
    fn runs(&self, project: &str, limit: usize) -> Result<serde_json::Value, String> {
        self.0.runs(project, limit)
    }

    fn run(&self, project: &str, run_id: &str) -> Result<serde_json::Value, String> {
        self.0.run(project, run_id)
    }
}

#[cfg(test)]
mod format_tests {
    #[test]
    fn render_reports_the_real_reason() {
        let mut s = cfa4_engine::Session::default();
        assert!(super::render_at_playhead(&s, 0.5).unwrap_err().contains("sequence"));
        s.execute("file.newSequence", serde_json::json!({"width": 16, "height": 16})).unwrap();
        for scale in [0.0, -1.0, f32::NAN] {
            let e = super::render_at_playhead(&s, scale).unwrap_err();
            assert!(e.contains("finite and positive"), "{e}");
        }
        assert_eq!(super::render_at_playhead(&s, 0.5).unwrap().0.w, 8);
    }

    /// The CLI (and MCP / headless runs, which share its entry point) registers the hardware
    /// decoders at start-up.
    #[test]
    fn startup_registers_the_hardware_decoders() {
        let hardware = super::register_hardware_decoders();
        // when a VA-API driver or NVIDIA's driver (NVDEC) is there
        let expected = cfg!(target_os = "linux") && matches!(hardware, cfa4_platform::Availability::Available(_));
        assert_eq!(cfa4_platform::registered(), expected, "{hardware:?}");
    }

    #[test]
    fn a_failing_diagnostic_stream_does_not_panic() {
        struct Closed;
        impl std::io::Write for Closed {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::BrokenPipe.into())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Err(std::io::ErrorKind::BrokenPipe.into())
            }
        }
        super::write_diag(&mut Closed, format_args!("exported {}", "a.wav"));
        let mut ok = Vec::new();
        super::write_diag(&mut ok, format_args!("hi"));
        assert_eq!(ok, b"hi\n");
    }

    #[test]
    fn export_message_names_the_written_files() {
        use serde_json::json;
        let direct = json!({"job": 1, "path": "out-apv.mp4.mov", "result": {"path": "out-apv.mp4.mov"}});
        assert_eq!(super::written_paths(&direct, "out-apv.mp4"), ["out-apv.mp4.mov"]);
        let queued = json!({"added": [1, 2], "items": [{"path": "a.mp4.mov"}, {"path": "b.wav"}]});
        assert_eq!(super::written_paths(&queued, "a.mp4"), ["a.mp4.mov", "b.wav"]);
        assert_eq!(super::written_paths(&json!({}), "x.mov"), ["x.mov"]);
        assert_eq!(super::written_paths(&json!({"items": []}), "x.mov"), ["x.mov"]);
    }

    #[test]
    fn offline_media_from_direct_and_queued_results() {
        use serde_json::json;
        let a = json!({"item": 8, "name": "a.mp4", "path": "/m/a.mp4", "status": "missing", "error": ""});
        let b = json!({"item": 9, "name": "b.mov", "path": "/m/b.mov", "status": "offline", "error": ""});
        assert_eq!(super::offline_media(&json!({"path": "x.mp4", "offlineMedia": [a]})), std::slice::from_ref(&a));
        let queued = json!({"items": [{"offlineMedia": [a, b]}, {"offlineMedia": [a]}, {"offlineMedia": []}]});
        assert_eq!(super::offline_media(&queued), [a.clone(), b.clone()]);
        assert!(super::offline_media(&json!({"path": "x.mp4"})).is_empty());
        let w = super::offline_warning(&[a, b]);
        assert!(w.contains("2 offline media item(s)") && w.contains("item 8 a.mp4 (missing): /m/a.mp4") && w.contains("item 9 b.mov (offline)"), "{w}");
    }

    #[test]
    fn export_lone_bound_is_forwarded_as_custom_range() {
        use serde_json::json;
        let mut p = json!({});
        super::set_custom_bounds(&mut p, Some("0.25"), None);
        assert_eq!(p["range"], "custom");
        assert_eq!(p["startSeconds"], 0.25);
        assert!(p.get("endSeconds").is_none());
        let mut p = json!({});
        super::set_custom_bounds(&mut p, None, Some("0.25"));
        assert_eq!(p["range"], "custom");
        assert_eq!(p["endSeconds"], 0.25);
        let mut p = json!({});
        super::set_custom_bounds(&mut p, None, None);
        assert!(p.get("range").is_none());
    }

    /// `import` used `canonicalize`, which resolves symlinks (#850).
    #[test]
    fn imported_paths_are_absolute_without_resolving_links() {
        let cwd = std::env::current_dir().unwrap();
        assert_eq!(super::absolute("clip.mov"), cwd.join("clip.mov").to_string_lossy());
        assert_eq!(super::absolute(""), "");
        let dir = std::env::temp_dir().join(format!("cfa4-cli-abs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("real.mov"), b"x").unwrap();
        let link = dir.join("link.mov");
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(dir.join("real.mov"), &link).unwrap();
        assert_eq!(super::absolute(&link.to_string_lossy()), link.to_string_lossy());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn export_format_from_extension() {
        assert_eq!(super::format_for("out/clip.MXF"), Some("mxf-op1a"));
        assert_eq!(super::format_for("a.mov"), Some("prores"));
        assert_eq!(super::format_for("noext"), None);
        assert_eq!(super::format_for("disc.mpg"), Some("mpeg2"));
        assert_eq!(super::format_for("broadcast.ts"), Some("mpeg2"));
    }
    #[test]
    fn an_export_composites_on_a_software_rasteriser_only_when_forced() {
        use super::gpu_export_decision as decide;
        assert_eq!(decide(Ok(()), false, false), Ok(()), "a hardware GPU");
        assert_eq!(decide(Ok(()), false, true), Ok(()));
        assert!(decide(Ok(()), true, false).is_err_and(|e| e.contains("software rasteriser")), "#632: the CPU renderer is faster");
        assert_eq!(decide(Ok(()), true, true), Ok(()), "CFA4_GPU_SOFTWARE=1 keeps the lavapipe checks of the GPU path");
        // the router's decision comes first, forced or not
        assert_eq!(decide(Err("cpu".into()), false, true), Err("cpu".into()));
    }
}
