//! `cfa4-cli gpu-conformance` (CFA4-GPUOPEN-TECHNOLOGY-ADAPTATION-001 U5): run the same checks on
//! every GPU and hardware codec path of this machine and say, as JSON, what passed.
//!
//! Per Vulkan adapter: discovery, allocation, a compute kernel against the CPU's result,
//! synchronisation, device loss, release and a repeated run. Between every pair of GPUs: the
//! transfer check of `gpu-transfer-check`. Per codec backend: encoding measured against the source
//! (PSNR) and decoding bit exact against CFA4's software decoder. A software rasteriser is only
//! run with `--allow-software` and never counts as a GPU. A check that cannot run is `skipped`
//! with the reason, never `pass`. The report holds no serial number and no user name.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use cfa4_codecs::{DecodedFrame, VideoDecoder};
use cfa4_export::{EncoderFrame, VideoEncoder};
use cfa4_frame::PixelData;
use cfa4_gpu::export_renderer::is_software_rasterizer;
use cfa4_gpu::transfer::{TransferDevice, vulkan_adapters};
use cfa4_isobmff::{AvcConfig, SampleEntry};
use serde_json::{Value, json};

use crate::gpu_transfer;

pub const DEFAULT_REPEAT: u32 = 20;
pub const MAX_REPEAT: u32 = 10_000;
const TIMEOUT: Duration = Duration::from_secs(60);
const KERNEL_WORDS: u32 = 1 << 20;
const REOPENS: u32 = 5;
const SIZE: (u32, u32) = (640, 352);
const FRAMES: u32 = 24;
/// The luma floor of CFA4's hardware encoder tests (ADR 0004: encoding is measured by PSNR).
const MIN_LUMA_PSNR: f64 = 34.0;

pub struct Options {
    pub repeat: u32,
    /// Also run software rasterisers (to try the checks on a machine without a GPU).
    pub allow_software: bool,
}

/// What a check found: `Ok(detail)` passed, `Err(Outcome)` did not.
enum Outcome {
    Fail(String),
    Skip(String),
}

type Checked = Result<Value, Outcome>;

fn fail(why: impl Into<String>) -> Outcome {
    Outcome::Fail(why.into())
}

/// Runs one check; a panic in a driver binding is a failure of that check, not of the program.
fn check(name: &str, f: impl FnOnce() -> Checked) -> Value {
    let started = Instant::now();
    let (status, detail) = match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(detail)) => ("pass", detail),
        Ok(Err(Outcome::Fail(why))) => ("fail", json!(why)),
        Ok(Err(Outcome::Skip(why))) => ("skipped", json!(why)),
        Err(_) => ("fail", json!("panicked")),
    };
    json!({"name": name, "status": status, "detail": detail, "seconds": started.elapsed().as_secs_f64()})
}

const KERNEL: &str = "
@group(0) @binding(0) var<storage, read_write> data: array<u32>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x < arrayLength(&data)) { data[id.x] = data[id.x] * 3u + 7u; }
}";

fn expected(words: &[u32]) -> Vec<u32> {
    words.iter().map(|x| x.wrapping_mul(3).wrapping_add(7)).collect()
}

fn input(seed: u32) -> Vec<u32> {
    (0..KERNEL_WORDS).map(|i| i.wrapping_mul(0x9E37_79B9).wrapping_add(seed)).collect()
}

fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

/// Runs the kernel `passes` times over `words`, each pass its own submission without waiting in
/// between (so the result is right only if the driver orders them), and reads the result back.
fn run_kernel(on: &TransferDevice, words: &[u32], passes: u32) -> Result<Vec<u32>, String> {
    let device = on.device();
    let size = u64::try_from(words.len()).ok().and_then(|n| n.checked_mul(4)).ok_or("too large")?;
    let buffer = |label, usage| device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false });
    let data = buffer("conformance data", wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC);
    let back = buffer("conformance read back", wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(KERNEL.into()) });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: data.as_entire_binding() }],
    });
    on.queue().write_buffer(&data, 0, &bytes(words));
    let groups = u32::try_from(words.len()).map_err(|_| "too large")?.div_ceil(64);
    for _ in 0..passes {
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(groups, 1, 1);
        }
        on.queue().submit([encoder.finish()]);
    }
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_buffer_to_buffer(&data, 0, &back, 0, size);
    let submission = on.queue().submit([encoder.finish()]);
    let slice = back.slice(..);
    let (tx, rx) = mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    device.poll(wgpu::PollType::Wait { submission_index: Some(submission), timeout: Some(TIMEOUT) }).map_err(|e| format!("waiting for the GPU: {e}"))?;
    rx.recv_timeout(TIMEOUT).map_err(|_| "the read back never came")?.map_err(|e| format!("mapping: {e}"))?;
    let mapped = slice.get_mapped_range().map_err(|e| format!("reading: {e}"))?;
    Ok(mapped.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c)).collect())
}

fn kernel_once(on: &TransferDevice, seed: u32, passes: u32) -> Result<Duration, Outcome> {
    let words = input(seed);
    let mut want = words.clone();
    for _ in 0..passes {
        want = expected(&want);
    }
    let started = Instant::now();
    let got = run_kernel(on, &words, passes).map_err(fail)?;
    let took = started.elapsed();
    match got.iter().zip(&want).position(|(a, b)| a != b) {
        None if got.len() == want.len() => Ok(took),
        None => Err(fail(format!("{} values came back of {}", got.len(), want.len()))),
        Some(i) => Err(fail(format!("value {i} differs from the CPU's"))),
    }
}

fn open(adapter: &wgpu::Adapter) -> Result<TransferDevice, Outcome> {
    TransferDevice::open(adapter).map_err(|e| fail(e.to_string()))
}

fn device_checks(adapter: &wgpu::Adapter, repeat: u32) -> Vec<Value> {
    let limits = adapter.limits();
    let mut checks = vec![check("discover", || Ok(json!({"maxBufferSize": limits.max_buffer_size})))];
    let on = match open(adapter) {
        Ok(d) => d,
        Err(e) => {
            checks.push(check("allocate", || Err(e)));
            return checks;
        }
    };
    checks.push(check("allocate", || {
        // an upload and a read back of a buffer the kernel does not touch
        let words = input(1);
        let got = run_kernel(&on, &words, 0).map_err(fail)?;
        if got == words { Ok(json!({"bytes": words.len() * 4})) } else { Err(fail("the buffer does not hold what was written")) }
    }));
    checks.push(check("kernel", || kernel_once(&on, 2, 1).map(|t| json!({"seconds": t.as_secs_f64(), "words": KERNEL_WORDS}))));
    checks.push(check("synchronisation", || kernel_once(&on, 3, 8).map(|_| json!({"passes": 8}))));
    checks.push(check("repeated", || {
        let mut times = Vec::new();
        for n in 0..repeat {
            times.push(kernel_once(&on, n, 1)?.as_secs_f64());
        }
        times.sort_by(f64::total_cmp);
        Ok(json!({"runs": repeat, "medianSeconds": times.get(times.len() / 2), "maxSeconds": times.last()}))
    }));
    checks.push(check("device_loss", || {
        let lost = open(adapter)?;
        lost.device().destroy();
        match run_kernel(&lost, &input(4), 1) {
            Err(why) => Ok(json!({"reported": why})),
            Ok(_) => Err(fail("work on a destroyed device reported success")),
        }
    }));
    checks.push(check("release_and_reopen", || {
        for n in 0..REOPENS {
            kernel_once(&open(adapter)?, n, 1)?;
        }
        Ok(json!({"cycles": REOPENS}))
    }));
    checks
}

/// A moving picture with some texture, as straight RGBA8.
fn picture(i: u32) -> Vec<u8> {
    let (w, h) = (SIZE.0, SIZE.1);
    let mut v = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let texture = ((x * 31 + y * 17 + i * 5) % 23) as u8;
            let moving = x.wrapping_sub(i * 7) % w < 64;
            let red = if moving { 230 } else { (x * 200 / w) as u8 + texture };
            v.extend_from_slice(&[red, (y * 200 / h) as u8 + texture, 90 + texture, 255]);
        }
    }
    v
}

fn luma(rgba: &[u8]) -> Vec<u8> {
    let (mut y, mut u, mut v) = (Vec::new(), Vec::new(), Vec::new());
    cfa4_export::rgba_to_yuv420_8(rgba, SIZE.0 as usize, SIZE.1 as usize, &mut y, &mut u, &mut v);
    y
}

fn psnr(a: &[u8], b: &[u8]) -> f64 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let mse = a.iter().zip(b).map(|(x, y)| (f64::from(*x) - f64::from(*y)).powi(2)).sum::<f64>() / a.len() as f64;
    if mse == 0.0 { 99.0 } else { 10.0 * (255.0f64 * 255.0 / mse).log10() }
}

/// A coded stream: the sample entry and the samples with their presentation numbers.
struct Stream {
    entry: SampleEntry,
    samples: Vec<(Vec<u8>, i64)>,
}

fn decode(decoder: &mut dyn VideoDecoder, stream: &Stream) -> Result<Vec<DecodedFrame>, Outcome> {
    let mut out = Vec::new();
    for (data, pts) in &stream.samples {
        out.extend(decoder.decode(data, *pts).map_err(|e| fail(format!("decoding: {e}")))?);
    }
    out.extend(decoder.flush());
    Ok(out)
}

fn software(stream: &Stream) -> Result<Vec<DecodedFrame>, Outcome> {
    let mut decoder = cfa4_codecs::software_video_decoder(&stream.entry).map_err(|e| fail(e.to_string()))?;
    decode(decoder.as_mut(), stream)
}

/// The H.264 stream of [`picture`] made by CFA4's software encoder: what the hardware decodes.
fn reference_stream() -> Result<Stream, Outcome> {
    let mut config = cfa4_h264enc::EncoderConfig::new(SIZE.0, SIZE.1, 24, 1);
    config.format = cfa4_h264enc::PacketFormat::LengthPrefixed;
    let mut encoder = cfa4_h264enc::Encoder::new(config).map_err(|e| fail(e.to_string()))?;
    let (sps, pps) = encoder.sps_pps();
    let mut packets = Vec::new();
    for i in 0..FRAMES {
        let (mut y, mut u, mut v) = (Vec::new(), Vec::new(), Vec::new());
        cfa4_export::rgba_to_yuv420_8(&picture(i), SIZE.0 as usize, SIZE.1 as usize, &mut y, &mut u, &mut v);
        let frame = cfa4_h264enc::YuvFrame { y: &y, u: &u, v: &v, y_stride: SIZE.0 as usize, uv_stride: SIZE.0 as usize / 2 };
        packets.extend(encoder.encode(&frame, i64::from(i)).map_err(|e| fail(e.to_string()))?);
    }
    packets.extend(encoder.flush());
    let entry = SampleEntry::avc(AvcConfig::new(vec![sps], vec![pps], 4), SIZE.0 as u16, SIZE.1 as u16);
    Ok(Stream { entry, samples: packets.into_iter().map(|p| (p.data, p.pts)).collect() })
}

type Factory = fn(&SampleEntry) -> Option<cfa4_codecs::Result<Box<dyn VideoDecoder>>>;

fn decode_check(factory: Factory) -> Checked {
    let stream = reference_stream()?;
    let before = cfa4_codecs::hw::hw_stats().frames;
    let mut hardware = match factory(&stream.entry) {
        None => return Err(Outcome::Skip("this path does not take H.264 on this machine".into())),
        Some(made) => made.map_err(|e| fail(e.to_string()))?,
    };
    let got = decode(hardware.as_mut(), &stream)?;
    // a decoder that fell back to software would trivially match the reference
    if cfa4_codecs::hw::hw_stats().frames <= before {
        return Err(fail("the hardware produced no picture"));
    }
    let want = software(&stream)?;
    if got.len() != want.len() {
        return Err(fail(format!("{} pictures came out of {}", got.len(), want.len())));
    }
    for (a, b) in got.iter().zip(&want) {
        let same = match (&a.frame.data, &b.frame.data) {
            (PixelData::Yuv8 { planes: x, .. }, PixelData::Yuv8 { planes: y, .. }) => x == y,
            _ => false,
        };
        if a.pts != b.pts || !same {
            return Err(fail(format!("picture {} is not bit exact with the software decoder", b.pts)));
        }
    }
    // damaged input must end in an error or a picture, never in a crash
    let _ = hardware.decode(&[0xFF; 64], 1000);
    Ok(json!({"pictures": got.len(), "bitExact": true}))
}

/// The worst luma PSNR of the decoded stream against the source pictures.
fn worst_psnr(stream: &Stream) -> Result<f64, Outcome> {
    let out = software(stream)?;
    if out.len() != FRAMES as usize {
        return Err(fail(format!("{} pictures decoded of {FRAMES}", out.len())));
    }
    let mut worst = 99.0f64;
    for frame in &out {
        let PixelData::Yuv8 { planes, .. } = &frame.frame.data else { return Err(fail("not 8-bit pictures")) };
        let number = u32::try_from(frame.pts).ok().filter(|n| *n < FRAMES).ok_or_else(|| fail("a picture out of range"))?;
        worst = worst.min(psnr(&planes[0], &luma(&picture(number))));
    }
    Ok(worst)
}

fn measured(stream: &Stream) -> Checked {
    let worst = worst_psnr(stream)?;
    let bytes: usize = stream.samples.iter().map(|(d, _)| d.len()).sum();
    if worst >= MIN_LUMA_PSNR {
        Ok(json!({"worstLumaPsnr": worst, "bytes": bytes}))
    } else {
        Err(fail(format!("worst luma PSNR {worst:.1} dB is below {MIN_LUMA_PSNR} dB")))
    }
}

fn nvenc_check() -> Checked {
    use cfa4_platform::nvenc::{Config, NvencH264, Profile};
    let config = Config {
        width: SIZE.0,
        height: SIZE.1,
        fps: (24, 1),
        bitrate_kbps: 6000,
        max_bitrate_kbps: 9000,
        cbr: false,
        keyint: 24,
        profile: Profile::High,
        level: None,
        sar: None,
        bframes: false,
        tuning: Default::default(),
    };
    let mut encoder = NvencH264::new(&config).map_err(Outcome::Skip)?;
    let (sps, pps) = encoder.parameter_sets();
    let entry = SampleEntry::avc(AvcConfig::new(vec![sps.to_vec()], vec![pps.to_vec()], 4), SIZE.0 as u16, SIZE.1 as u16);
    let mut packets = Vec::new();
    for i in 0..FRAMES {
        let (mut y, mut u, mut v) = (Vec::new(), Vec::new(), Vec::new());
        cfa4_export::rgba_to_yuv420_8(&picture(i), SIZE.0 as usize, SIZE.1 as usize, &mut y, &mut u, &mut v);
        packets.extend(encoder.encode(&y, &u, &v, u64::from(i)).map_err(fail)?);
    }
    packets.extend(encoder.flush().map_err(fail)?);
    if encoder.encode(&[0; 4], &[0; 1], &[0; 1], u64::from(FRAMES)).is_ok() {
        return Err(fail("a picture of the wrong size was accepted"));
    }
    measured(&Stream { entry, samples: packets.into_iter().map(|p| (p.data, p.pts)).collect() })
}

fn vaapi_encode_check() -> Checked {
    use cfa4_platform::vaapi::encode::{EncodeConfig, H264Encoder, Profile};
    use cfa4_platform::vaapi::va::EncodeSession;
    let config = EncodeConfig {
        width: SIZE.0,
        height: SIZE.1,
        fps: (24, 1),
        bitrate_kbps: 6000,
        max_bitrate_kbps: 9000,
        cbr: false,
        keyint: 24,
        profile: Profile::High,
        level: None,
        sar: None,
        colour: (1, 1, 1),
    };
    let session = EncodeSession::new(config.profile.va(), config.aligned(), config.cbr).map_err(Outcome::Skip)?;
    let mut encoder = H264Encoder::new(session, config).map_err(fail)?;
    let mut packets = Vec::new();
    for i in 0..FRAMES {
        let rgba = picture(i);
        let frame = EncoderFrame { width: SIZE.0, height: SIZE.1, rgba: &rgba, hdr: None, index: u64::from(i) };
        packets.extend(encoder.encode(&frame).map_err(|e| fail(e.to_string()))?);
    }
    packets.extend(encoder.flush().map_err(|e| fail(e.to_string()))?);
    // no B pictures: the packets come out in presentation order
    let samples = packets.into_iter().zip(0..).map(|(p, i)| (p.data, i)).collect();
    measured(&Stream { entry: encoder.sample_entry(), samples })
}

/// The hardware codec paths. Each opens its backend's default device, not every GPU.
fn codec_checks() -> Vec<Value> {
    cfa4_codecs::hw::set_hardware_decoding(true);
    vec![
        check("nvdec.h264.decode", || decode_check(cfa4_platform::nvdec_factory)),
        check("vaapi.h264.decode", || decode_check(cfa4_platform::vaapi_factory)),
        check("nvenc.h264.encode", nvenc_check),
        check("vaapi.h264.encode", vaapi_encode_check),
    ]
}

fn count(checks: &[Value], status: &str) -> usize {
    checks.iter().filter(|c| c["status"] == status).count()
}

/// The report and whether nothing failed.
pub fn run(options: &Options) -> (Value, bool) {
    let repeat = options.repeat.clamp(1, MAX_REPEAT);
    let mut devices = Vec::new();
    let (mut failed, mut hardware) = (0, 0);
    for adapter in vulkan_adapters() {
        let info = adapter.get_info();
        let software = is_software_rasterizer(&info.name, info.device_type);
        if software && !options.allow_software {
            continue;
        }
        let checks = device_checks(&adapter, repeat);
        failed += count(&checks, "fail");
        hardware += usize::from(!software);
        devices.push(json!({
            "adapter": {"name": info.name, "pci": info.device_pci_bus_id, "vendor": info.vendor, "device": info.device,
                "driver": info.driver, "driverInfo": info.driver_info, "software": software},
            "checks": checks,
        }));
    }
    let (transfers, transfers_ok) = gpu_transfer::run(gpu_transfer::DEFAULT_MIB, gpu_transfer::DEFAULT_REPEAT);
    let codecs = codec_checks();
    failed += count(&codecs, "fail") + usize::from(!transfers_ok);
    let tested = hardware > 0 || count(&codecs, "pass") > 0;
    let status = if failed > 0 {
        "failed"
    } else if tested {
        "ok"
    } else {
        "unavailable"
    };
    let report = json!({
        "schema": 1,
        "tool": "gpu-conformance",
        "cfa4Version": env!("CARGO_PKG_VERSION"),
        "kernel": std::fs::read_to_string("/proc/sys/kernel/osrelease").map(|s| s.trim().to_owned()).ok(),
        "repeat": repeat,
        "status": status,
        "devices": devices,
        "peerTransfers": transfers,
        "codecs": codecs,
    });
    (report, failed == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_records_pass_fail_skip_and_survives_a_panic() {
        let status = |v: Value| v["status"].as_str().unwrap_or("").to_owned();
        assert_eq!(status(check("a", || Ok(json!(1)))), "pass");
        assert_eq!(status(check("b", || Err(fail("no")))), "fail");
        assert_eq!(status(check("c", || Err(Outcome::Skip("none".into())))), "skipped");
        assert_eq!(status(check("d", || panic!("driver"))), "fail");
    }

    #[test]
    fn the_cpu_reference_and_the_reference_stream_are_sound() {
        assert_eq!(expected(&[0, 1, u32::MAX]), vec![7, 10, 4]);
        let stream = reference_stream().ok().expect("the software encoder");
        let worst = worst_psnr(&stream).ok().expect("decodes");
        assert!(worst >= MIN_LUMA_PSNR, "{worst}");
        assert!(psnr(&[0, 0], &[255, 255]) < 1.0);
    }

    /// On a machine with a Vulkan adapter (a GPU or lavapipe) the device checks must pass.
    #[test]
    fn the_device_checks_pass_where_there_is_an_adapter() {
        for adapter in vulkan_adapters() {
            let checks = device_checks(&adapter, 2);
            assert_eq!(count(&checks, "pass"), checks.len(), "{checks:#?}");
        }
    }
}
