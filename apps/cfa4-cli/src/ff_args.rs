//! `cfa4-cli ff`: parse ffmpeg-style options (FF-1, `docs/cli-ff.md`, CFA4-FF-CLI-001).
//!
//! A pure translation of an argument list into [`FfJob`]; nothing here touches the engine or the file
//! system. Every option the table in `docs/cli-ff.md` does not list is an error, never ignored. All values
//! are hostile (R2.4): bounded, checked arithmetic, no panics. Time is exact [`Tick`], never f64 seconds.

use cfa4_time::{TICKS_PER_SECOND, Tick};

/// Longest accepted option value, in bytes.
const MAX_VALUE_LEN: usize = 4096;
/// Largest accepted frame size per side (matches what the engine can allocate sanely).
const MAX_SIDE: u32 = 16_384;
/// Most digits after the decimal point in a time or rate.
const MAX_FRACTION_DIGITS: usize = 9;

/// What the user asked for, in engine terms.
#[derive(Debug, Default, PartialEq)]
pub struct FfJob {
    pub input: String,
    pub output: String,
    /// Engine export `format` (`h264`, `hevc`, `prores`, `wav`, …), when it follows from `-c:v`, `-vn` or the extension.
    pub format: Option<String>,
    pub audio_codec: Option<&'static str>,
    pub copy_video: bool,
    pub copy_audio: bool,
    pub bitrate_kbps: Option<u32>,
    pub crf: Option<u8>,
    pub preset: Option<String>,
    pub size: Option<(u32, u32)>,
    /// Frame rate as numerator/denominator, exact until the engine call.
    pub fps: Option<(u32, u32)>,
    pub start: Option<Tick>,
    pub end: Option<Tick>,
    pub no_audio: bool,
    pub no_video: bool,
    /// `-y` (true), `-n` (false), neither (None: an existing output is an error).
    pub overwrite: Option<bool>,
}

/// Options that take a value (the next argument).
pub(crate) const VALUED: &[&str] = &[
    "-i",
    "-c",
    "-c:v",
    "-c:a",
    "-codec",
    "-codec:v",
    "-codec:a",
    "-vcodec",
    "-acodec",
    "-b:v",
    "-b:a",
    "-crf",
    "-preset",
    "-s",
    "-vf",
    "-r",
    "-ss",
    "-to",
    "-t",
    "-f",
    "-map",
    "-metadata",
    "-loglevel",
    "-v",
];
/// Options without a value.
pub(crate) const FLAGS: &[&str] = &["-y", "-n", "-an", "-vn", "-hide_banner", "-nostdin"];
/// Accepted and without effect: script compatibility (`docs/cli-ff.md`).
const NO_EFFECT: &[&str] = &["-hide_banner", "-nostdin", "-loglevel", "-v"];
/// ffmpeg encoder speed presets: not CFA4 export presets.
const FFMPEG_PRESETS: &[&str] = &["ultrafast", "superfast", "veryfast", "faster", "fast", "medium", "slow", "slower", "veryslow", "placebo"];

pub fn parse(args: &[String]) -> Result<FfJob, String> {
    let mut job = FfJob::default();
    let mut inputs: Vec<String> = Vec::new();
    let mut outputs: Vec<String> = Vec::new();
    let mut vcodec: Option<String> = None;
    let mut fmt: Option<String> = None;
    let mut duration: Option<Tick> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if !a.starts_with('-') || a == "-" {
            outputs.push(bounded(a, "output")?);
            continue;
        }
        if FLAGS.contains(&a.as_str()) {
            match a.as_str() {
                "-y" => job.overwrite = Some(true),
                "-n" => job.overwrite = Some(false),
                "-an" => job.no_audio = true,
                "-vn" => job.no_video = true,
                _ => {}
            }
            continue;
        }
        if !VALUED.contains(&a.as_str()) {
            return Err(unsupported(a));
        }
        let v = it.next().ok_or_else(|| format!("{a}: missing value"))?;
        let v = bounded(v, a)?;
        if NO_EFFECT.contains(&a.as_str()) {
            continue;
        }
        match a.as_str() {
            "-i" => inputs.push(v),
            "-c" | "-codec" => {
                job.copy_video = copy_or(&v, &mut vcodec)?;
                job.copy_audio = job.copy_video;
                if !job.copy_video {
                    return Err(format!("{a} {v}: give -c:v and -c:a separately (or `-c copy`)"));
                }
            }
            "-c:v" | "-codec:v" | "-vcodec" => job.copy_video = copy_or(&v, &mut vcodec)?,
            "-c:a" | "-codec:a" | "-acodec" => {
                if v == "copy" {
                    job.copy_audio = true;
                } else {
                    job.audio_codec = Some(audio_codec(&v)?);
                }
            }
            "-b:v" => job.bitrate_kbps = Some(named(a, parse_bitrate_kbps(&v))?),
            "-crf" => {
                let n: u8 = v.parse().map_err(|_| format!("-crf: expected 0..51, got `{v}`"))?;
                if n > 51 {
                    return Err(format!("-crf: expected 0..51, got `{v}`"));
                }
                job.crf = Some(n);
            }
            "-preset" => {
                if FFMPEG_PRESETS.contains(&v.as_str()) {
                    return Err(format!("-preset {v}: an ffmpeg speed preset is not a CFA4 export preset (see `cfa4-cli export --list-presets`)"));
                }
                job.preset = Some(v);
            }
            "-s" => job.size = Some(named(a, parse_size(&v))?),
            "-vf" => job.size = Some(named(a, parse_scale(&v))?),
            "-r" => job.fps = Some(named(a, parse_rate(&v))?),
            "-ss" => job.start = Some(named(a, parse_time(&v))?),
            "-to" => job.end = Some(named(a, parse_time(&v))?),
            "-t" => duration = Some(named(a, parse_time(&v))?),
            "-f" => fmt = Some(v),
            "-b:a" | "-map" | "-metadata" => return Err(format!("{a}: not supported yet (docs/cli-ff.md)")),
            _ => return Err(unsupported(a)),
        }
    }
    if inputs.len() != 1 {
        return Err(if inputs.is_empty() { "missing -i input".into() } else { "more than one -i is not supported (docs/cli-ff.md)".into() });
    }
    if outputs.len() != 1 {
        return Err(if outputs.is_empty() { "missing output file".into() } else { "more than one output file is not supported (docs/cli-ff.md)".into() });
    }
    job.input = inputs.remove(0);
    job.output = outputs.remove(0);
    if let Some(d) = duration {
        // `-t` wins over `-to`, as in ffmpeg
        let base = job.start.unwrap_or(Tick::ZERO);
        job.end = Some(Tick(base.0.checked_add(d.0).ok_or("-t: duration out of range")?));
    }
    if let (Some(s), Some(e)) = (job.start, job.end)
        && e <= s
    {
        return Err("the end time must be after the start time".into());
    }
    if job.crf.is_some() && job.bitrate_kbps.is_some() {
        return Err("-crf and -b:v together are not supported (pick one rate control)".into());
    }
    if job.no_audio && job.no_video {
        return Err("-an and -vn together leave nothing to write".into());
    }
    job.format = Some(pick_format(&job, vcodec.as_deref(), fmt.as_deref())?);
    Ok(job)
}

/// A value error with the option named first (CFA4-FF-CLI-001 §8, NY-3): kept as is when it already is.
fn named<T>(opt: &str, r: Result<T, String>) -> Result<T, String> {
    r.map_err(|e| if e.starts_with(&format!("{opt}:")) || e.starts_with(&format!("{opt} ")) { e } else { format!("{opt}: {e}") })
}

fn unsupported(opt: &str) -> String {
    format!("{opt}: not supported (see docs/cli-ff.md for the supported options)")
}

fn bounded(v: &str, what: &str) -> Result<String, String> {
    if v.len() > MAX_VALUE_LEN {
        return Err(format!("{what}: value longer than {MAX_VALUE_LEN} bytes"));
    }
    Ok(v.to_string())
}

/// `copy` for a stream, else the named codec into `slot`.
fn copy_or(v: &str, slot: &mut Option<String>) -> Result<bool, String> {
    if v == "copy" {
        return Ok(true);
    }
    *slot = Some(v.to_string());
    Ok(false)
}

fn video_format(codec: &str) -> Result<&'static str, String> {
    Ok(match codec {
        "h264" | "libx264" | "h264_nvenc" | "h264_vaapi" => "h264",
        "hevc" | "h265" | "libx265" | "hevc_nvenc" | "hevc_vaapi" => "hevc",
        "prores" | "prores_ks" | "prores_aw" => "prores",
        "dnxhd" | "dnxhr" => "dnxhr",
        "mjpeg" => "mjpeg",
        "mpeg2video" => "mpeg2",
        "png" => "png",
        "gif" => "gif",
        other => return Err(format!("-c:v {other}: not a supported video codec (see `cfa4-cli codecs`)")),
    })
}

fn audio_codec(codec: &str) -> Result<&'static str, String> {
    Ok(match codec {
        "aac" | "libfdk_aac" => "aac",
        "flac" => "flac",
        "libopus" | "opus" => "opus",
        "ac3" => "ac3",
        "mp2" | "libtwolame" => "mp2",
        c if c.starts_with("pcm_") => "pcm",
        other => return Err(format!("-c:a {other}: not a supported audio codec (see `cfa4-cli codecs`)")),
    })
}

/// The engine `format`: from `-vn` (audio file), the video codec, `-f`, then the output's extension.
fn pick_format(job: &FfJob, vcodec: Option<&str>, fmt: Option<&str>) -> Result<String, String> {
    if let Some(c) = vcodec {
        return Ok(video_format(c)?.to_string());
    }
    if let Some(f) = fmt {
        return Ok(match f {
            "mp4" | "m4v" => "h264",
            "mov" => "prores",
            "mxf" => "mxf-op1a",
            "wav" => "wav",
            "aiff" => "aiff",
            "flac" => "flac",
            "gif" => "gif",
            "mpegts" | "mpeg" => "mpeg2",
            other => return Err(format!("-f {other}: no matching CFA4 format (docs/cli-ff.md)")),
        }
        .to_string());
    }
    if job.no_video {
        let ext = job.output.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
        return match ext.as_deref() {
            Some("wav") => Ok("wav".into()),
            Some("aif" | "aiff") => Ok("aiff".into()),
            Some("m4a" | "aac") => Ok("aac".into()),
            Some("flac") => Ok("flac".into()),
            _ => Err("-vn needs an audio output (.wav, .aiff, .m4a, .aac, .flac)".into()),
        };
    }
    match crate::format_for(&job.output) {
        Some(f) => Ok(f.to_string()),
        None => Err("cannot tell the format from the output file name; give -c:v or -f".into()),
    }
}

/// `5M`, `800k`, `5000000` (bits per second) into kbit/s; at least 1 kbit/s.
pub fn parse_bitrate_kbps(v: &str) -> Result<u32, String> {
    let err = || format!("-b:v: expected a bit rate like 800k, 5M or 5000000, got `{v}`");
    let (num, mult): (&str, u64) = match v.chars().last() {
        Some('k' | 'K') => (&v[..v.len() - 1], 1_000),
        Some('m' | 'M') => (&v[..v.len() - 1], 1_000_000),
        _ => (v, 1),
    };
    let n: u64 = num.parse().map_err(|_| err())?;
    let bps = n.checked_mul(mult).ok_or_else(err)?;
    let kbps = u32::try_from(bps / 1000).map_err(|_| err())?;
    if kbps == 0 {
        return Err(err());
    }
    Ok(kbps)
}

fn side(s: &str, what: &str) -> Result<u32, String> {
    let n: u32 = s.parse().map_err(|_| format!("{what}: expected a positive whole number, got `{s}` (-1/-2 keep-aspect is not supported yet)"))?;
    if n == 0 || n > MAX_SIDE {
        return Err(format!("{what}: expected 1..={MAX_SIDE}, got `{s}`"));
    }
    Ok(n)
}

/// `-s 1920x1080`
pub fn parse_size(v: &str) -> Result<(u32, u32), String> {
    let (w, h) = v.split_once('x').ok_or_else(|| format!("-s: expected WxH, got `{v}`"))?;
    Ok((side(w, "-s width")?, side(h, "-s height")?))
}

/// `-vf scale=1920:1080`; any other filter is an error.
pub fn parse_scale(v: &str) -> Result<(u32, u32), String> {
    let body = v.strip_prefix("scale=").ok_or_else(|| format!("-vf {v}: only `scale=W:H` is supported"))?;
    if body.contains(',') {
        return Err("-vf: filter chains are not supported (only `scale=W:H`)".into());
    }
    let (w, h) = body.split_once(':').ok_or_else(|| format!("-vf scale: expected W:H, got `{body}`"))?;
    Ok((side(w, "-vf scale width")?, side(h, "-vf scale height")?))
}

/// A positive decimal number as an exact fraction `(numerator, denominator)`: `25`, `29.97`, `1.5`.
fn decimal(v: &str, what: &str) -> Result<(u64, u64), String> {
    let (int, frac) = v.split_once('.').unwrap_or((v, ""));
    let digits_ok = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if int.is_empty() && frac.is_empty() || !digits_ok(int) || !digits_ok(frac) || frac.len() > MAX_FRACTION_DIGITS || int.len() > 12 {
        return Err(format!("{what}: expected a non-negative decimal number, got `{v}`"));
    }
    let den = 10u64.pow(frac.len() as u32);
    let whole: u64 = if int.is_empty() { 0 } else { int.parse().map_err(|_| format!("{what}: `{v}` out of range"))? };
    let f: u64 = if frac.is_empty() { 0 } else { frac.parse().map_err(|_| format!("{what}: `{v}` out of range"))? };
    let num = whole.checked_mul(den).and_then(|x| x.checked_add(f)).ok_or_else(|| format!("{what}: `{v}` out of range"))?;
    Ok((num, den))
}

/// `-r 30000/1001`, `25`, `29.97` as an exact rate.
pub fn parse_rate(v: &str) -> Result<(u32, u32), String> {
    let (num, den) = match v.split_once('/') {
        Some((n, d)) => {
            let n: u64 = n.parse().map_err(|_| format!("-r: expected N/D, got `{v}`"))?;
            let d: u64 = d.parse().map_err(|_| format!("-r: expected N/D, got `{v}`"))?;
            (n, d)
        }
        None => decimal(v, "-r")?,
    };
    let g = gcd(num, den);
    if num == 0 || den == 0 || g == 0 {
        return Err(format!("-r: expected a positive rate, got `{v}`"));
    }
    let (n, d) = (num / g, den / g);
    match (u32::try_from(n), u32::try_from(d)) {
        (Ok(n), Ok(d)) if n / d.max(1) <= 1000 => Ok((n, d)),
        _ => Err(format!("-r: `{v}` out of range")),
    }
}

fn gcd(a: u64, b: u64) -> u64 {
    let (mut a, mut b) = (a, b);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// `90`, `1.5`, `1:30.5`, `00:01:30.500` into an exact [`Tick`]; negative values are an error.
pub fn parse_time(v: &str) -> Result<Tick, String> {
    let err = || format!("expected a time like 90, 1.5, 1:30.5 or 00:01:30.500, got `{v}`");
    let parts: Vec<&str> = v.split(':').collect();
    if parts.len() > 3 || v.is_empty() {
        return Err(err());
    }
    // whole hours and minutes, then seconds with an exact fraction
    let mut whole_secs: u128 = 0;
    for p in &parts[..parts.len() - 1] {
        let n: u128 = p.parse().map_err(|_| err())?;
        whole_secs = whole_secs.checked_mul(60).and_then(|x| x.checked_add(n)).ok_or_else(err)?;
    }
    let last = parts.last().ok_or_else(err)?;
    whole_secs = whole_secs.checked_mul(60).ok_or_else(err)?;
    let (num, den) = decimal(last, "time").map_err(|_| err())?;
    // ticks = (whole_secs + num/den) * TICKS_PER_SECOND, all in integers
    let ticks = whole_secs
        .checked_mul(TICKS_PER_SECOND as u128)
        .and_then(|a| (num as u128).checked_mul(TICKS_PER_SECOND as u128).map(|b| (a, b / den as u128)))
        .and_then(|(a, b)| a.checked_add(b))
        .ok_or_else(err)?;
    i64::try_from(ticks).map(Tick).map_err(|_| err())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Result<FfJob, String> {
        parse(&s.split_whitespace().map(str::to_string).collect::<Vec<_>>())
    }

    #[test]
    fn basic_transcode() {
        let j = p("-i in.mov -c:v libx264 -b:v 5M -s 1920x1080 -r 30000/1001 -an out.mp4").unwrap();
        assert_eq!((j.input.as_str(), j.output.as_str()), ("in.mov", "out.mp4"));
        assert_eq!(j.format.as_deref(), Some("h264"));
        assert_eq!((j.bitrate_kbps, j.size, j.fps, j.no_audio), (Some(5000), Some((1920, 1080)), Some((30000, 1001)), true));
    }

    #[test]
    fn format_from_extension_and_f() {
        assert_eq!(p("-i a.mov b.mov").unwrap().format.as_deref(), Some("prores"));
        assert_eq!(p("-i a.mov -f mxf b.bin").unwrap().format.as_deref(), Some("mxf-op1a"));
        assert_eq!(p("-i a.mov -vn b.wav").unwrap().format.as_deref(), Some("wav"));
        assert!(p("-i a.mov -vn b.mp4").is_err());
        assert!(p("-i a.mov b.unknownext").is_err());
    }

    #[test]
    fn unknown_and_unsupported_options_are_errors() {
        for bad in [
            "-i a -filter_complex x o.mp4",
            "-i a -b:a 128k o.mp4",
            "-i a -map 0:v o.mp4",
            "-i a -metadata t=x o.mp4",
            "-i a -vf eq=1 o.mp4",
            "-i a -preset slow o.mp4",
            "-i a -c:v nonsense o.mp4",
        ] {
            assert!(p(bad).is_err(), "{bad}");
        }
        assert!(p("-i a -c:v libx264 -c:a nonsense o.mp4").is_err());
    }

    #[test]
    fn inputs_and_outputs_are_counted() {
        assert!(p("o.mp4").is_err());
        assert!(p("-i a o.mp4 p.mp4").is_err());
        assert!(p("-i a -i b o.mp4").is_err());
        assert!(p("-i").is_err());
    }

    #[test]
    fn times_are_exact_ticks() {
        assert_eq!(parse_time("1").unwrap(), Tick(TICKS_PER_SECOND));
        assert_eq!(parse_time("1.5").unwrap(), Tick(TICKS_PER_SECOND * 3 / 2));
        assert_eq!(parse_time("1:30.5").unwrap(), Tick(TICKS_PER_SECOND * 905 / 10));
        assert_eq!(parse_time("00:01:30.500").unwrap(), parse_time("90.5").unwrap());
        // 1/3 s is not representable in decimal; 0.333333333 s truncates to whole ticks, never f64
        assert_eq!(parse_time("0.333333333").unwrap(), Tick((i128::from(TICKS_PER_SECOND) * 333_333_333 / 1_000_000_000) as i64));
        for bad in ["", "-1", "1:2:3:4", "a", "1.2.3", "1.0000000001", "99999999999999999999999999", ":", "1::2"] {
            assert!(parse_time(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn trim_range_t_wins_over_to() {
        let j = p("-i a -ss 10 -to 20 -t 5 o.mp4").unwrap();
        assert_eq!((j.start, j.end), (Some(parse_time("10").unwrap()), Some(parse_time("15").unwrap())));
        assert!(p("-i a -ss 20 -to 10 o.mp4").is_err());
    }

    #[test]
    fn rates_and_sizes() {
        assert_eq!(parse_rate("25").unwrap(), (25, 1));
        assert_eq!(parse_rate("29.97").unwrap(), (2997, 100));
        assert_eq!(parse_rate("60000/2002").unwrap(), (30000, 1001));
        for bad in ["0", "0/1", "1/0", "-5", "abc", "1e3", "1/", "100000"] {
            assert!(parse_rate(bad).is_err(), "{bad}");
        }
        assert_eq!(parse_scale("scale=1280:720").unwrap(), (1280, 720));
        for bad in ["scale=-1:720", "scale=1280:720,fps=25", "eq=1", "scale=1280"] {
            assert!(parse_scale(bad).is_err(), "{bad}");
        }
        assert!(parse_size("0x10").is_err() && parse_size("99999x10").is_err() && parse_size("10").is_err());
    }

    #[test]
    fn bitrates() {
        assert_eq!(parse_bitrate_kbps("800k").unwrap(), 800);
        assert_eq!(parse_bitrate_kbps("5000000").unwrap(), 5000);
        for bad in ["", "k", "0", "999", "18446744073709551615M", "1.5M"] {
            assert!(parse_bitrate_kbps(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn rate_control_conflicts_and_crf_range() {
        assert!(p("-i a -crf 23 -b:v 1M o.mp4").is_err());
        assert!(p("-i a -crf 52 o.mp4").is_err());
        assert_eq!(p("-i a -crf 18 o.mp4").unwrap().crf, Some(18));
    }

    #[test]
    fn hostile_input_never_panics() {
        let long = "x".repeat(MAX_VALUE_LEN + 1);
        assert!(parse(&["-i".into(), long, "o.mp4".into()]).is_err());
        for junk in ["-", "--", "-i -", "- -", "-ss", "-ss 1e400 o.mp4", "-r 1/ -i a o.mp4"] {
            let _ = p(junk);
        }
    }

    #[test]
    fn copy_modes() {
        let j = p("-i a -c copy o.mp4").unwrap();
        assert!(j.copy_video && j.copy_audio);
        let j = p("-i a -c:v copy -c:a aac o.mov").unwrap();
        assert!(j.copy_video && !j.copy_audio && j.audio_codec == Some("aac"));
    }

    /// The error contract (CFA4-FF-CLI-001 §8, NY-3): a refused option is named first in the message.
    #[test]
    fn a_refused_option_is_named_first() {
        let long = format!("-i a -ss {} o.mp4", "1".repeat(5000));
        let cases: Vec<(String, &str)> = vec![
            ("-i a -filter_complex x o.mp4".into(), "-filter_complex"),
            ("-i a -b:a 128k o.mp4".into(), "-b:a"),
            ("-i a -map 0:v o.mp4".into(), "-map"),
            ("-i a -metadata t=x o.mp4".into(), "-metadata"),
            ("-i a -vf eq=1 o.mp4".into(), "-vf"),
            ("-i a -preset slow o.mp4".into(), "-preset"),
            ("-i a -c:v nonsense o.mp4".into(), "-c:v"),
            ("-i a -c:a nonsense o.mp4".into(), "-c:a"),
            ("-i a -crf 99 o.mp4".into(), "-crf"),
            ("-i a -crf x o.mp4".into(), "-crf"),
            ("-i a -b:v xyz o.mp4".into(), "-b:v"),
            ("-i a -s 0x0 o.mp4".into(), "-s"),
            ("-i a -r 0 o.mp4".into(), "-r"),
            ("-i a -ss x o.mp4".into(), "-ss"),
            ("-i a -to x o.mp4".into(), "-to"),
            ("-i a -t x o.mp4".into(), "-t"),
            ("-i a -f nope o.mp4".into(), "-f"),
            ("-i a o.mp4 -b:v".into(), "-b:v"),
            (long, "-ss"),
        ];
        for (cmd, opt) in cases {
            let e = p(&cmd).err().unwrap_or_else(|| panic!("`{}` was accepted", &cmd[..cmd.len().min(60)]));
            assert!(
                e.starts_with(&format!("{opt}:")) || e.starts_with(&format!("{opt} ")),
                "`{}`: the message does not start with `{opt}`: {e}",
                &cmd[..cmd.len().min(60)]
            );
        }
    }

    /// The options the parser accepts, `cfa4-cli help` and `docs/cli-ff.md` name the same set.
    #[test]
    fn help_and_doc_list_every_accepted_option() {
        let help = crate::HELP;
        let from = help.find("  ff [-y|-n] -i <input>").expect("an ff section in `cfa4-cli help`");
        let to = help[from..].find("  export --list-presets").map_or(help.len(), |n| from + n);
        let tokens: std::collections::HashSet<&str> =
            help[from..to].split(|c: char| c.is_whitespace() || ",()/;[]|.".contains(c)).filter(|t| t.starts_with('-')).collect();
        let doc = include_str!("../../../docs/cli-ff.md");
        // spellings of an option that the doc table lists under its short name
        const ALIASES: &[&str] = &["-codec", "-codec:v", "-codec:a", "-vcodec", "-acodec", "-v"];
        for o in VALUED.iter().chain(FLAGS) {
            assert!(tokens.contains(o), "`cfa4-cli help` does not mention {o}");
            if !ALIASES.contains(o) {
                assert!(doc.contains(&format!("`{o}")), "docs/cli-ff.md does not list {o}");
            }
        }
    }
}
