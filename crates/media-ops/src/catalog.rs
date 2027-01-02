// SPDX-License-Identifier: GPL-3.0-or-later
//! The allow-list: nine operations of ffmpeg-skill (plan 1.1, "Első műveletkészlet") and, from F5, `metadata`
//! (the first P1 operation, plan chapter "F5").
//!
//! Left out on purpose: `render`, `batch`, every `--transcribe` / `--model` / `--engine` / `--words`
//! (speech models are downloaded by the skill), `--hw` (empty on Linux), and the switches the adapter
//! sets itself (`--overwrite`, `--plan`, `--json`, `--timeout`, `--dry-run`). `proxy` is not on the list
//! (the base FFmpeg build has no x264). Re-encoding is ProRes only: `--codec=prores` is fixed.

/// What an operation does to the world (docs: plan "Első műveletkészlet").
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Analysis,
    Execution,
    Verification,
}

/// The type and range of a parameter value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// `true` adds the bare flag, `false` adds nothing.
    Flag,
    Int {
        min: i64,
        max: i64,
    },
    Num {
        min: f64,
        max: f64,
    },
    Choice(&'static [&'static str]),
    /// Seconds, `mm:ss` or `hh:mm:ss.ms`: digits, `:` and `.` only.
    Time,
    /// `START-END,START-END`: digits, `:`, `.`, `,` and `-` only.
    Segments,
    /// `COLSxROWS`, each 1..=20.
    Tiles,
    /// Free text for a container tag: at most `max_bytes` UTF-8 bytes, no control character (empty clears the tag).
    Text {
        max_bytes: usize,
    },
    /// An existing plain file under a read root or the work directory (read by the skill, so it is hashed
    /// before and after like an input, AC-03).
    InFile,
    /// A new file directly in the work directory (EDL, contact sheet, time map).
    OutFile {
        exts: &'static [&'static str],
    },
}

/// One accepted parameter: the request key (camelCase) and the skill's flag.
#[derive(Debug, Clone, Copy)]
pub struct Param {
    pub key: &'static str,
    pub flag: &'static str,
    pub kind: Kind,
}

/// Whether the operation writes a main output file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    /// Prints JSON on stdout only.
    None,
    /// `output` is required.
    Required,
    /// `output` is required unless the named flag parameter is `true`.
    RequiredUnless(&'static str),
}

#[derive(Debug, Clone, Copy)]
pub struct Operation {
    pub name: &'static str,
    /// Relative to the skill directory.
    pub script: &'static str,
    pub role: Role,
    pub min_inputs: usize,
    pub max_inputs: usize,
    pub output: Output,
    /// Extensions of the main output (lower case, no dot); empty = no check.
    pub out_exts: &'static [&'static str],
    /// Arguments that are always passed.
    pub fixed: &'static [&'static str],
    pub params: &'static [Param],
    /// Why the operation is restricted.
    pub note: &'static str,
}

const fn flag(key: &'static str, flag: &'static str) -> Param {
    Param { key, flag, kind: Kind::Flag }
}
const fn int(key: &'static str, flag: &'static str, min: i64, max: i64) -> Param {
    Param { key, flag, kind: Kind::Int { min, max } }
}
const fn num(key: &'static str, flag: &'static str, min: f64, max: f64) -> Param {
    Param { key, flag, kind: Kind::Num { min, max } }
}

/// A container tag (`--title`, …): 256 bytes is room for any title, far below an argument-size problem.
const fn tag(key: &'static str, flag: &'static str) -> Param {
    Param { key, flag, kind: Kind::Text { max_bytes: 256 } }
}

/// Containers that can hold chapter markers (the skill's `CHAPTER_CONTAINERS`). `metadata` writes only into
/// these: a tag-only write into `.mp3` or `.flac` is not on the first-iteration list.
const CHAPTER_OUT: &[&str] = &["mp4", "m4v", "m4a", "mov", "mkv", "mka", "webm"];

const PLATFORMS: &[&str] = &[
    "broadcast",
    "custom",
    "facebook",
    "fb",
    "ig",
    "instagram",
    "linkedin",
    "podcast",
    "reels",
    "shorts",
    "tiktok",
    "twitter",
    "x",
    "youtube",
    "youtube-shorts",
    "yt",
    "yt-shorts",
];
const VIDEO_OUT: &[&str] = &["mov", "mkv"];

pub const OPERATIONS: &[Operation] = &[
    Operation {
        name: "probe",
        script: "scripts/probe.py",
        role: Role::Analysis,
        min_inputs: 1,
        max_inputs: 16,
        output: Output::None,
        out_exts: &[],
        fixed: &[],
        params: &[flag("analyze", "--analyze")],
        note: "measurement JSON on stdout",
    },
    Operation {
        name: "check",
        script: "scripts/check.py",
        role: Role::Verification,
        min_inputs: 1,
        max_inputs: 1,
        output: Output::None,
        out_exts: &[],
        fixed: &[],
        params: &[
            Param { key: "platform", flag: "--platform", kind: Kind::Choice(PLATFORMS) },
            flag("content", "--content"),
            num("lufs", "--lufs", -70.0, 0.0),
            num("truePeak", "--tp", -30.0, 3.0),
            num("maxDuration", "--max-duration", 1.0, 86_400.0),
            num("maxMb", "--max-mb", 1.0, 1_000_000.0),
            flag("noLoudness", "--no-loudness"),
        ],
        note: "delivery-spec check; the verdict failed is a result, not an error",
    },
    Operation {
        name: "scenes",
        script: "scripts/scenes.py",
        role: Role::Analysis,
        min_inputs: 1,
        max_inputs: 1,
        output: Output::None,
        out_exts: &[],
        fixed: &["--no-timecode"],
        params: &[
            num("threshold", "--threshold", 0.0, 100.0),
            num("minScene", "--min-scene", 0.0, 3600.0),
            num("ratio", "--ratio", 1.0, 100.0),
            int("highlights", "--highlights", 1, 100),
            num("maxScene", "--max-scene", 1.0, 3600.0),
            num("target", "--target", 1.0, 86_400.0),
            Param { key: "rankBy", flag: "--rank-by", kind: Kind::Choice(&["audio", "duration"]) },
            flag("beats", "--beats"),
            num("minConfidence", "--min-confidence", 0.0, 1.0),
            flag("audioPeaks", "--audio-peaks"),
            flag("shots", "--shots"),
            flag("speech", "--speech"),
            Param { key: "edl", flag: "--edl", kind: Kind::OutFile { exts: &["edl", "txt"] } },
            Param { key: "sheet", flag: "--sheet", kind: Kind::OutFile { exts: &["png"] } },
        ],
        note: "`--no-timecode` is fixed: the base FFmpeg build has no drawtext",
    },
    Operation {
        name: "cropdetect",
        script: "scripts/cropdetect.py",
        role: Role::Analysis,
        min_inputs: 1,
        max_inputs: 1,
        output: Output::None,
        out_exts: &[],
        fixed: &[],
        params: &[
            num("limit", "--limit", 0.0, 1.0),
            int("round", "--round", 2, 256),
            int("samples", "--samples", 1, 50),
            num("seconds", "--seconds", 1.0, 600.0),
            flag("motionCentre", "--motion-centre"),
        ],
        note: "black-border rectangle as JSON",
    },
    Operation {
        name: "look",
        script: "scripts/look.py",
        role: Role::Verification,
        min_inputs: 1,
        max_inputs: 1,
        output: Output::Required,
        out_exts: &["png"],
        fixed: &["--no-timecode"],
        params: &[Param { key: "tiles", flag: "--tiles", kind: Kind::Tiles }, int("width", "--width", 320, 7680), flag("ink", "--ink")],
        note: "contact sheet only; `--no-timecode` is fixed (no drawtext in the base build)",
    },
    Operation {
        name: "loudness",
        script: "scripts/loudness.py",
        role: Role::Execution,
        min_inputs: 1,
        max_inputs: 1,
        output: Output::RequiredUnless("measureOnly"),
        out_exts: &[],
        fixed: &[],
        params: &[
            num("lufs", "--lufs", -70.0, 0.0),
            num("lra", "--lra", 1.0, 50.0),
            num("truePeak", "--tp", -30.0, 3.0),
            flag("measureOnly", "--measure-only"),
            int("sampleRate", "--sample-rate", 8_000, 192_000),
        ],
        note: "two-pass EBU R128; video is stream-copied",
    },
    Operation {
        name: "cut",
        script: "scripts/cut.py",
        role: Role::Execution,
        min_inputs: 1,
        max_inputs: 1,
        output: Output::Required,
        out_exts: VIDEO_OUT,
        fixed: &["--codec=prores"],
        params: &[
            Param { key: "start", flag: "--start", kind: Kind::Time },
            Param { key: "end", flag: "--end", kind: Kind::Time },
            Param { key: "duration", flag: "--duration", kind: Kind::Time },
            Param { key: "segments", flag: "--segments", kind: Kind::Segments },
            flag("accurate", "--accurate"),
            num("tolerance", "--tolerance", -1.0, 60.0),
            Param { key: "vfrGuard", flag: "--vfr-guard", kind: Kind::Choice(&["average", "sampled", "off"]) },
            flag("editList", "--edit-list"),
        ],
        note: "stream copy where possible; a re-encode is ProRes only (`--codec=prores`, .mov/.mkv output)",
    },
    Operation {
        name: "silence",
        script: "scripts/silence.py",
        role: Role::Execution,
        min_inputs: 1,
        max_inputs: 1,
        output: Output::RequiredUnless("list"),
        out_exts: VIDEO_OUT,
        fixed: &["--codec=prores"],
        params: &[
            flag("list", "--list"),
            num("threshold", "--threshold", -90.0, 0.0),
            num("minSilence", "--min-silence", 0.05, 600.0),
            num("margin", "--margin", 0.0, 10.0),
            num("minKeep", "--min-keep", 0.0, 60.0),
            int("maxCuts", "--max-cuts", 1, 400),
            flag("speechAware", "--speech-aware"),
            Param { key: "edl", flag: "--edl", kind: Kind::OutFile { exts: &["edl", "txt"] } },
            Param { key: "timemap", flag: "--timemap", kind: Kind::OutFile { exts: &["json"] } },
        ],
        note: "no filler-word removal (needs speech recognition); a re-encode is ProRes only",
    },
    Operation {
        name: "export",
        script: "scripts/export.py",
        role: Role::Execution,
        min_inputs: 1,
        max_inputs: 1,
        output: Output::Required,
        out_exts: &["mov"],
        fixed: &["--preset=prores"],
        params: &[],
        note: "ProRes 422 HQ only: the base FFmpeg build has no software H.264, HEVC or AV1 encoder",
    },
    Operation {
        name: "metadata",
        script: "scripts/metadata.py",
        role: Role::Execution,
        min_inputs: 1,
        max_inputs: 1,
        output: Output::Required,
        out_exts: CHAPTER_OUT,
        fixed: &[],
        params: &[
            Param { key: "chapters", flag: "--chapters", kind: Kind::InFile },
            flag("clearChapters", "--clear-chapters"),
            tag("title", "--title"),
            tag("artist", "--artist"),
            tag("album", "--album"),
            tag("comment", "--comment"),
            tag("date", "--date"),
            tag("genre", "--genre"),
        ],
        note: "chapters and tags only, every stream copied bit for bit (`-c copy`); no `--auto-chapters` (it runs silence and scene analysis); needs `chapters`, `clearChapters` or a tag",
    },
];

/// The operation named `name`.
pub fn find(name: &str) -> Option<&'static Operation> {
    OPERATIONS.iter().find(|o| o.name == name)
}

impl Operation {
    /// The parameter with request key `key`.
    pub fn param(&self, key: &str) -> Option<&'static Param> {
        self.params.iter().find(|p| p.key == key)
    }
}
