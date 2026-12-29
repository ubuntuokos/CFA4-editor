//! `cargo xtask sce-bench [--out FILE]`: the Stream Copy throughput benchmark of CFA4-SCE-001 P7c.2
//! and the Smart Cut measurement of P7c.2b. It runs the ignored test
//! `copy::bench_tests::stream_copy_throughput` of `cfa4-export` and then
//! `smart_cut_bench_tests::smart_cut_measurement` of `cfa4-engine` in release mode, and writes one
//! JSON (default `target/sce-bench.json`, the cuts under `smartCut`). A regression baseline, not a
//! gate: it exits 0 whenever every copy and cut was verified, whatever the speed.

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
    let cut_out = abs.with_extension("smartcut.json");
    let _ = std::fs::remove_file(&cut_out);
    let st = Command::new("cargo")
        .args(["test", "--release", "-p", "cfa4-engine", "--lib", "smart_cut_measurement", "--", "--ignored", "--nocapture", "--test-threads", "1"])
        .env("CFA4_SCE_BENCH_SMARTCUT_OUT", &cut_out)
        .status()
        .map_err(|e| e.to_string())?;
    if !st.success() {
        return Err("the Smart Cut measurement failed".into());
    }
    let mut all: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&abs).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    match std::fs::read_to_string(&cut_out) {
        Ok(t) => {
            all["smartCut"] = serde_json::from_str(&t).map_err(|e| e.to_string())?;
            // the Smart Cut part is no longer "not run"
            if let Some(list) = all["notRun"].as_array_mut() {
                list.retain(|n| n["case"] != "smart_cut_and_smart_render");
            }
        }
        Err(_) => return Err("the Smart Cut measurement wrote no result (is ffmpeg available?)".into()),
    }
    let _ = std::fs::remove_file(&cut_out);
    std::fs::write(&abs, serde_json::to_string_pretty(&all).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    println!("sce-bench: {out}");
    Ok(())
}
