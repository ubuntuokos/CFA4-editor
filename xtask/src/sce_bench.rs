//! `cargo xtask sce-bench [--out FILE]`: the Stream Copy throughput benchmark of CFA4-SCE-001 P7c.2.
//! It runs the ignored test `copy::bench_tests::stream_copy_throughput` of `cfa4-export` in release
//! mode and writes its JSON (default `target/sce-bench.json`). A regression baseline, not a gate:
//! it exits 0 whenever the copies were bit-exact, whatever the speed.

use std::process::Command;

pub fn run(args: &[String]) -> Result<(), String> {
    let mut out = "target/sce-bench.json".to_string();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--out" => out = it.next().ok_or("--out needs a file")?.clone(),
            other => return Err(format!("unknown option {other}")),
        }
    }
    let abs = std::env::current_dir().map_err(|e| e.to_string())?.join(&out);
    if let Some(p) = abs.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    let st = Command::new("cargo")
        .args(["test", "--release", "-p", "cfa4-export", "stream_copy_throughput", "--", "--ignored", "--nocapture", "--test-threads", "1"])
        .env("CFA4_SCE_BENCH_OUT", &abs)
        .status()
        .map_err(|e| e.to_string())?;
    if !st.success() {
        return Err("the benchmark test failed".into());
    }
    if !abs.exists() {
        return Err("the benchmark wrote no result (is ffmpeg available?)".into());
    }
    println!("sce-bench: {out}");
    Ok(())
}
