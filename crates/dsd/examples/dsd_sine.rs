//! Writes a test DSF / DSDIFF: `dsd_sine <out.dsf|out.dff> [freq] [amp] [seconds] [dsd_rate]`.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let path = a.get(1).expect("output path");
    let freq: f64 = a.get(2).map_or(997.0, |s| s.parse().unwrap());
    let amp: f64 = a.get(3).map_or(0.5, |s| s.parse().unwrap());
    let secs: f64 = a.get(4).map_or(1.0, |s| s.parse().unwrap());
    let rate: u32 = a.get(5).map_or(cfa4_dsd::DSD64, |s| s.parse().unwrap());
    let n = (88_200.0 * secs) as usize;
    let pcm: Vec<Vec<f32>> =
        (0..2).map(|c| (0..n).map(|i| (amp * (2.0 * std::f64::consts::PI * freq * (c + 1) as f64 * i as f64 / 88_200.0).sin()) as f32).collect()).collect();
    let (dsd, _) = cfa4_dsd::modulate::encode(&pcm, 88_200, rate).unwrap();
    let bytes = if path.ends_with(".dff") { cfa4_dsd::dff::write(&dsd) } else { cfa4_dsd::dsf::write(&dsd) }.unwrap();
    std::fs::write(path, bytes).unwrap();
}
