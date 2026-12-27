//! Compressed-texture upload: refusals (no adapter needed) and GPU-vs-CPU parity of the sampled BC1/BC4 blocks
//! (needs an adapter with `TEXTURE_COMPRESSION_BC`; skips without one, plan CFA4-TECH-INTEL-TSNC-001 P3b-5).

use super::compressed::{UploadError, level_bytes, upload, wanted_features};

fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
    let features = wanted_features(adapter.features());
    let info = adapter.get_info();
    eprintln!("compressed tests on {} ({:?}, {:?}), features {features:?}", info.name, info.backend, info.device_type);
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_features: features, ..Default::default() })).ok()
}

fn bare_device() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()
}

/// A deterministic block stream (xorshift) of `n` blocks of `size` bytes.
fn blocks(n: usize, size: usize, mut x: u32) -> Vec<u8> {
    let mut v = Vec::with_capacity(n * size);
    for _ in 0..n * size {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        v.push((x >> 8) as u8);
    }
    v
}

fn rgb565(c: u16) -> [f32; 3] {
    [f32::from((c >> 11) & 31) / 31.0, f32::from((c >> 5) & 63) / 63.0, f32::from(c & 31) / 31.0]
}

/// Reference BC1 decode of one block into 16 RGBA values (the 4-colour mode and the 3-colour+transparent mode).
fn bc1_block(b: &[u8]) -> [[f32; 4]; 16] {
    let c0 = u16::from_le_bytes([b[0], b[1]]);
    let c1 = u16::from_le_bytes([b[2], b[3]]);
    let (a, z) = (rgb565(c0), rgb565(c1));
    let mix = |p: f32, q: f32, t: f32| p + (q - p) * t;
    let pal: [[f32; 4]; 4] = if c0 > c1 {
        [
            [a[0], a[1], a[2], 1.0],
            [z[0], z[1], z[2], 1.0],
            [mix(a[0], z[0], 1.0 / 3.0), mix(a[1], z[1], 1.0 / 3.0), mix(a[2], z[2], 1.0 / 3.0), 1.0],
            [mix(a[0], z[0], 2.0 / 3.0), mix(a[1], z[1], 2.0 / 3.0), mix(a[2], z[2], 2.0 / 3.0), 1.0],
        ]
    } else {
        [[a[0], a[1], a[2], 1.0], [z[0], z[1], z[2], 1.0], [mix(a[0], z[0], 0.5), mix(a[1], z[1], 0.5), mix(a[2], z[2], 0.5), 1.0], [0.0, 0.0, 0.0, 0.0]]
    };
    let bits = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
    std::array::from_fn(|i| pal[((bits >> (2 * i)) & 3) as usize])
}

/// Reference BC4 (unsigned) decode of one block into 16 values.
fn bc4_block(b: &[u8]) -> [f32; 16] {
    let (r0, r1) = (f32::from(b[0]) / 255.0, f32::from(b[1]) / 255.0);
    let pal: [f32; 8] = if b[0] > b[1] {
        std::array::from_fn(|i| match i {
            0 => r0,
            1 => r1,
            k => (((8 - k) as f32) * r0 + ((k - 1) as f32) * r1) / 7.0,
        })
    } else {
        std::array::from_fn(|i| match i {
            0 => r0,
            1 => r1,
            6 => 0.0,
            7 => 1.0,
            k => (((6 - k) as f32) * r0 + ((k - 1) as f32) * r1) / 5.0,
        })
    };
    let mut idx = 0u64;
    for (i, byte) in b[2..8].iter().enumerate() {
        idx |= u64::from(*byte) << (8 * i);
    }
    std::array::from_fn(|i| pal[((idx >> (3 * i)) & 7) as usize])
}

const SHADER: &str = "
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var<storage, read_write> out: array<vec4<f32>>;
@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(tex);
    if (id.x >= size.x || id.y >= size.y) { return; }
    out[id.y * size.x + id.x] = textureLoad(tex, vec2<i32>(id.xy), 0);
}";

/// Samples every texel of `texture` (`w` x `h`) with `textureLoad` and returns the RGBA values.
fn sample(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture, w: u32, h: u32) -> Vec<[f32; 4]> {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let bytes = u64::from(w) * u64::from(h) * 16;
    let out = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let read = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let view = texture.create_view(&Default::default());
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
            wgpu::BindGroupEntry { binding: 1, resource: out.as_entire_binding() },
        ],
    });
    let mut enc = device.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
    }
    enc.copy_buffer_to_buffer(&out, 0, &read, 0, bytes);
    queue.submit([enc.finish()]);
    let slice = read.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    let data = slice.get_mapped_range().expect("mapped");
    data.chunks_exact(16).map(|c| std::array::from_fn(|i| f32::from_le_bytes([c[4 * i], c[4 * i + 1], c[4 * i + 2], c[4 * i + 3]]))).collect()
}

#[test]
fn level_sizes_are_whole_blocks() {
    assert_eq!(level_bytes(wgpu::TextureFormat::Bc1RgbaUnorm, 16, 16), Some(16 * 8));
    assert_eq!(level_bytes(wgpu::TextureFormat::Bc1RgbaUnorm, 1, 1), Some(8));
    assert_eq!(level_bytes(wgpu::TextureFormat::Bc7RgbaUnorm, 5, 5), Some(4 * 16));
    assert_eq!(level_bytes(wgpu::TextureFormat::Rgba8Unorm, 4, 4), Some(64));
}

#[test]
fn refusals_do_not_panic() {
    let Some((device, queue)) = bare_device() else { return };
    let fmt = wgpu::TextureFormat::Bc1RgbaUnorm;
    // a device created without the feature: a refusal, not a wgpu validation panic
    if !device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC) {
        assert!(matches!(upload(&device, &queue, fmt, 8, 8, &[&[0; 32]]), Err(UploadError::FeatureMissing(_))));
    }
    assert_eq!(upload(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, 4, 4, &[&[0; 64]]).err(), Some(UploadError::NotCompressed));
    let Some((device, queue)) = self::device() else { return };
    if !device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC) {
        return;
    }
    let ok = vec![0u8; 32];
    assert!(matches!(upload(&device, &queue, fmt, 0, 8, &[&ok]), Err(UploadError::BadSize { .. })));
    assert!(matches!(upload(&device, &queue, fmt, u32::MAX, 8, &[&ok]), Err(UploadError::BadSize { .. })));
    assert!(matches!(upload(&device, &queue, fmt, 6, 8, &[&ok]), Err(UploadError::Unaligned { .. })));
    assert!(matches!(upload(&device, &queue, fmt, 8, 8, &[]), Err(UploadError::BadLevelCount(0))));
    assert!(matches!(upload(&device, &queue, fmt, 8, 8, &[&ok, &ok, &ok, &ok, &ok]), Err(UploadError::BadLevelCount(5))));
    assert!(matches!(upload(&device, &queue, fmt, 8, 8, &[&ok[..31]]), Err(UploadError::BadLevelLength { level: 0, expected: 32, got: 31 })));
    // a second level of the wrong length
    assert!(matches!(upload(&device, &queue, fmt, 8, 8, &[&ok, &ok]), Err(UploadError::BadLevelLength { level: 1, .. })));
}

#[test]
fn bc1_sampled_on_the_gpu_matches_the_cpu_decode() {
    let Some((device, queue)) = self::device() else { return };
    if !device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC) {
        return;
    }
    let (w, h) = (32u32, 16u32);
    let data = blocks(((w / 4) * (h / 4)) as usize, 8, 0x1234_5678);
    let tex = upload(&device, &queue, wgpu::TextureFormat::Bc1RgbaUnorm, w, h, &[&data]).expect("upload");
    let got = sample(&device, &queue, &tex, w, h);
    let mut worst = 0f32;
    for by in 0..h / 4 {
        for bx in 0..w / 4 {
            let block = &data[((by * (w / 4) + bx) * 8) as usize..][..8];
            let want = bc1_block(block);
            for (i, px) in want.iter().enumerate() {
                let (x, y) = (bx * 4 + (i as u32 % 4), by * 4 + (i as u32 / 4));
                let g = got[(y * w + x) as usize];
                for c in 0..4 {
                    worst = worst.max((g[c] - px[c]).abs());
                }
            }
        }
    }
    // hardware may round the interpolated colours differently (1/255 per channel is the usual bound)
    assert!(worst <= 0.01, "BC1: worst channel difference {worst}");
}

#[test]
fn bc4_sampled_on_the_gpu_matches_the_cpu_decode_with_mips() {
    let Some((device, queue)) = self::device() else { return };
    if !device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC) {
        return;
    }
    let (w, h) = (16u32, 16u32);
    let l0 = blocks(16, 8, 0x9e37_79b9);
    let l1 = blocks(4, 8, 0x85eb_ca6b);
    let tex = upload(&device, &queue, wgpu::TextureFormat::Bc4RUnorm, w, h, &[&l0, &l1, &blocks(1, 8, 7), &blocks(1, 8, 8), &blocks(1, 8, 9)])
        .expect("upload with mips");
    assert_eq!(tex.mip_level_count(), 5);
    let got = sample(&device, &queue, &tex, w, h);
    let mut worst = 0f32;
    for by in 0..h / 4 {
        for bx in 0..w / 4 {
            let want = bc4_block(&l0[((by * (w / 4) + bx) * 8) as usize..][..8]);
            for (i, v) in want.iter().enumerate() {
                let (x, y) = (bx * 4 + (i as u32 % 4), by * 4 + (i as u32 / 4));
                worst = worst.max((got[(y * w + x) as usize][0] - v).abs());
            }
        }
    }
    assert!(worst <= 0.01, "BC4: worst difference {worst}");
}
