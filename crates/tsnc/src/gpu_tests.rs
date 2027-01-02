//! P6-2: the WGSL FMA decoder (`shaders/tsnc_fma.wgsl`) against the CPU reference decoder.
//!
//! * `the_wgsl_decoder_is_valid_wgsl` always runs: it parses and validates the shader (no adapter needed).
//! * `the_gpu_decode_matches_the_cpu_reference` runs the shader on the first wgpu adapter and compares every output channel
//!   with [`crate::Decoder::decode`]. It skips itself (with a message) on a machine without an adapter; the row in
//!   `docs/development/deferred-physical-tests.md` lists it for the reference machine (R1.15).
//!
//! The bundles come from the test writer of `tests.rs` with pseudo-random weights (plan H7): the test needs no donor
//! encoder and claims nothing about compression quality.

use crate::tests::Build;
use crate::{Bundle, LATENT_COUNT};

const SHADER: &str = include_str!("../shaders/tsnc_fma.wgsl");
/// The tolerance of the plan (20.3 R10) for the `f32` GPU.
const TOLERANCE: f32 = 2e-3;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    /// A value in -1..1.
    fn signed(&mut self) -> f32 {
        ((self.next() >> 11) as f64 / (1u64 << 52) as f64 - 1.0) as f32
    }
}

fn random_layer(rng: &mut Rng, width: u32, height: u32, scale: f32) -> (u32, u32, u32, u32, Vec<f32>, Vec<f32>) {
    let weights = (0..width * height).map(|_| rng.signed() * scale).collect();
    let bias = (0..width).map(|_| rng.signed() * 0.2).collect();
    (width, height, width * height, width, weights, bias)
}

fn bundle(rng: &mut Rng, h0: u32, h1: u32, out: u32, activation: u8) -> Bundle {
    let build = Build {
        version: 2,
        hash: 0,
        values_type: 0,
        activation,
        layers: vec![random_layer(rng, h0, 12, 0.5), random_layer(rng, h1, h0, 0.4), random_layer(rng, out, h1, 0.4)],
        latents: (0..LATENT_COUNT).map(|_| (4, 4, 1, 0, 0, 1, 0, vec![0u8; 8])).collect(),
    };
    Bundle::parse(&build.bytes()).expect("the test writer produces a valid bundle")
}

#[test]
fn the_wgsl_decoder_is_valid_wgsl() {
    let module = wgpu::naga::front::wgsl::parse_str(SHADER).expect("the WGSL parses");
    wgpu::naga::valid::Validator::new(wgpu::naga::valid::ValidationFlags::all(), wgpu::naga::valid::Capabilities::all())
        .validate(&module)
        .expect("the WGSL validates");
    assert!(module.entry_points.iter().any(|e| e.name == "main"));
}

/// Runs the shader for `inputs` (12 values per texel) and returns 12 values per texel.
fn run_gpu(device: &wgpu::Device, queue: &wgpu::Queue, bundle: &Bundle, inputs: &[f32]) -> Vec<f32> {
    use wgpu::util::DeviceExt;
    let layers = &bundle.network.layers;
    let mut weights: Vec<f32> = Vec::new();
    let mut offsets = [0u32; 6];
    for (i, l) in layers.iter().enumerate() {
        offsets[i * 2] = weights.len() as u32;
        weights.extend(&l.weights);
        offsets[i * 2 + 1] = weights.len() as u32;
        weights.extend(&l.bias);
    }
    let texels = (inputs.len() / 12) as u32;
    let activation = match bundle.network.activation {
        crate::Activation::Relu => 0u32,
        crate::Activation::Silu => 1,
        crate::Activation::Gelu => 2,
    };
    let params =
        [texels, layers[0].width, layers[1].width, layers[2].width, activation, offsets[0], offsets[1], offsets[2], offsets[3], offsets[4], offsets[5], 0];
    let bytes = |v: &[u32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
    let fbytes = |v: &[f32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
    let ubo = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &bytes(&params), usage: wgpu::BufferUsages::UNIFORM });
    let wbuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &fbytes(&weights), usage: wgpu::BufferUsages::STORAGE });
    let ibuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &fbytes(inputs), usage: wgpu::BufferUsages::STORAGE });
    let size = (inputs.len() * 4) as u64;
    let obuf = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("tsnc_fma"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &shader,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: ubo.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wbuf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: ibuf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: obuf.as_entire_binding() },
        ],
    });
    let mut enc = device.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(texels.div_ceil(64), 1, 1);
    }
    enc.copy_buffer_to_buffer(&obuf, 0, &readback, 0, size);
    queue.submit([enc.finish()]);
    let slice = readback.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    device.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(std::time::Duration::from_secs(30)) }).expect("poll");
    rx.recv().expect("map callback").expect("map");
    let data = slice.get_mapped_range().expect("mapped range");
    data.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()
}

#[test]
fn the_gpu_decode_matches_the_cpu_reference() {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN | wgpu::Backends::GL,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())) else {
        eprintln!("skipped: no wgpu adapter (deferred test row, R1.15)");
        return;
    };
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("device");
    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    let mut worst = 0f32;
    for activation in 0u8..3 {
        for (h0, h1, out) in [(32u32, 16u32, 9u32), (64, 32, 12), (16, 16, 9)] {
            let b = bundle(&mut rng, h0, h1, out, activation);
            let decoder = b.decoder().expect("a supported bundle");
            // 257 texels: not a multiple of the workgroup size, so the bounds guard is exercised
            let inputs: Vec<f32> = (0..257 * 12).map(|_| (rng.signed() + 1.0) * 0.5).collect();
            let gpu = run_gpu(&device, &queue, &b, &inputs);
            for (t, texel) in inputs.chunks_exact(12).enumerate() {
                let mut latents = [[0f32; 3]; LATENT_COUNT];
                for (i, v) in texel.iter().enumerate() {
                    latents[i / 3][i % 3] = *v;
                }
                let cpu = decoder.decode(&latents);
                for c in 0..12 {
                    let d = (gpu[t * 12 + c] - cpu[c]).abs();
                    worst = worst.max(d);
                    assert!(d <= TOLERANCE, "activation {activation}, shape {h0}/{h1}/{out}, texel {t}, channel {c}: gpu {} cpu {}", gpu[t * 12 + c], cpu[c]);
                }
            }
        }
    }
    eprintln!("adapter {:?} ({:?}): largest difference {worst:e}", adapter.get_info().name, adapter.get_info().backend);
}
