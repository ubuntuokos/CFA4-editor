//! Writes a test DSF / DSDIFF: `dsd_sine <out.dsf|out.dff> [freq] [amp] [seconds] [dsd_rate]`.

/// The longest test file this example writes (seconds).
const MAX_SECONDS: f64 = 600.0;

fn arg<T: std::str::FromStr>(a: &[String], i: usize, name: &str, default: T) -> Result<T, String> {
    a.get(i).map_or(Ok(default), |s| s.parse().map_err(|_| format!("{name}: not a number: {s}")))
}

fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().collect();
    let path = a.get(1).ok_or("usage: dsd_sine <out.dsf|out.dff> [freq] [amp] [seconds] [dsd_rate]")?;
    let freq: f64 = arg(&a, 2, "freq", 997.0)?;
    let amp: f64 = arg(&a, 3, "amp", 0.5)?;
    let secs: f64 = arg(&a, 4, "seconds", 1.0)?;
    let rate: u32 = arg(&a, 5, "dsd_rate", cfa4_dsd::DSD64)?;
    if !(secs.is_finite() && secs > 0.0 && secs <= MAX_SECONDS) {
        return Err(format!("seconds: must be more than 0 and at most {MAX_SECONDS}"));
    }
    if !(freq.is_finite() && amp.is_finite()) {
        return Err("freq and amp must be finite".into());
    }
    let n = (88_200.0 * secs) as usize;
    let pcm: Vec<Vec<f32>> =
        (0..2).map(|c| (0..n).map(|i| (amp * (2.0 * std::f64::consts::PI * freq * (c + 1) as f64 * i as f64 / 88_200.0).sin()) as f32).collect()).collect();
    let (dsd, _) = cfa4_dsd::modulate::encode(&pcm, 88_200, rate).map_err(|e| e.to_string())?;
    let bytes = if path.ends_with(".dff") { cfa4_dsd::dff::write(&dsd) } else { cfa4_dsd::dsf::write(&dsd) }.map_err(|e| e.to_string())?;
    std::fs::write(path, bytes).map_err(|e| format!("{path}: {e}"))
}
