//! P4-5: the donor's WGSL decoder (`shaders/nntc_view.wgsl`) against the CPU reference decoder, on a synthetic payload.
//!
//! * `the_wgsl_decoder_is_valid_wgsl` always runs: it parses and validates the shader (no adapter needed).
//! * `the_gpu_decode_matches_the_cpu_reference` renders every output texture on the first wgpu adapter and compares it with
//!   [`cfa4_texture_nntc::decode::decode_mip0`]. It skips itself (with a message) without an adapter that has BC texture
//!   compression, which is the case on a machine with no GPU; the row in `docs/development/deferred-physical-tests.md`
//!   lists it for the reference machine (R1.15).
//!
//! The payload is built here from a fixed pseudo-random sequence (random BC5 blocks, a random RGBA8 latent 1, a random
//! affine decoder), so the test needs no worker. One pixel of the 64x64 target is one texel of level 0, sampled at its centre.

use cfa4_texture_nntc::decode::decode_mip0;

const SHADER: &str = include_str!("../shaders/nntc_view.wgsl");
const W: u32 = 64;
const W1: u32 = 16;
const OUT: usize = 2;
const C0: usize = 2;
const C1: usize = 4;
const NIN: usize = C1 + C0 + C0 * C1;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn byte(&mut self) -> u8 {
        (self.next() >> 24) as u8
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn dds(w: u32, h: u32, dxgi: u32, body: &[u8]) -> Vec<u8> {
    let mut b = vec![0u8; 148];
    let mut put = |at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    put(0, 0x2053_4444);
    put(4, 124);
    put(12, h);
    put(16, w);
    put(28, 1);
    put(84, 0x3031_5844);
    put(128, dxgi);
    put(132, 3);
    put(140, 1);
    b.extend_from_slice(body);
    b
}

struct Payload {
    descriptor: String,
    lat0: Vec<u8>,
    lat1: Vec<u8>,
    lo0: [f32; 4],
    hi0: [f32; 4],
    lo1: [f32; 4],
    hi1: [f32; 4],
    weights: Vec<f32>,
    bias: Vec<f32>,
}

fn payload() -> Payload {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let blocks = ((W / 4) * (W / 4)) as usize;
    let body0: Vec<u8> = (0..blocks * 16).map(|_| rng.byte()).collect();
    let body1: Vec<u8> = (0..(W1 * W1) as usize * 4).map(|_| rng.byte()).collect();
    let (lo0, hi0) = ([-0.8f32, -0.9, 0.0, 0.0], [0.97f32, 0.97, 0.0, 0.0]);
    let (lo1, hi1) = ([-0.97f32, -0.97, -0.99, -0.5], [0.95f32, 0.95, 0.6, 0.9]);
    let rows = 3 * OUT;
    let weights: Vec<f32> = (0..rows * NIN).map(|_| ((rng.unit() - 0.5) * 1.2) as f32).collect();
    let bias: Vec<f32> = (0..rows).map(|_| 0.5 + ((rng.unit() - 0.5) * 0.1) as f32).collect();
    let list = |v: &[f32]| v.iter().map(|x| format!("{x:.9}")).collect::<Vec<_>>().join(",");
    let descriptor = format!(
        r#"{{"format":"nntc-dds-1","decode":{{"width":{W},"height":{W},"textures_out":{OUT}}},"block":4,"lod_bias_level1":2,
"textures":[{{"file":"a_lat0.dds","level":0,"width":{W},"height":{W},"dxgi_format_id":83,"mip_count":1,"channels_used":2,
"dequantise":{{"kind":"range","lo":[{}],"hi":[{}],"levels":255}}}},
{{"file":"a_lat1.dds","level":1,"width":{W1},"height":{W1},"dxgi_format_id":28,"mip_count":1,"channels_used":4,
"dequantise":{{"kind":"range","lo":[{}],"hi":[{}],"levels":255}}}}],
"decoder":{{"type":"bilinear","terms":"a b sc","C0":{C0},"C1":{C1},"nin":{NIN},"nout":{rows},"output":"identity","hidden":[],
"layers":[{{"rows":{rows},"cols":{NIN},"weights":[{}],"bias":[{}]}}]}}}}"#,
        list(&lo0[..2]),
        list(&hi0[..2]),
        list(&lo1),
        list(&hi1),
        list(&weights),
        list(&bias)
    );
    Payload { descriptor, lat0: dds(W, W, 83, &body0), lat1: dds(W1, W1, 28, &body1), lo0, hi0, lo1, hi1, weights, bias }
}

#[test]
fn the_wgsl_decoder_is_valid_wgsl() {
    let module = wgpu::naga::front::wgsl::parse_str(SHADER).expect("the donor WGSL parses");
    wgpu::naga::valid::Validator::new(wgpu::naga::valid::ValidationFlags::all(), wgpu::naga::valid::Capabilities::all())
        .validate(&module)
        .expect("the donor WGSL validates");
    let entries: Vec<&str> = module.entry_points.iter().map(|e| e.name.as_str()).collect();
    assert!(entries.contains(&"VSMain") && entries.contains(&"PSMain"), "{entries:?}");
}

/// The 2032-byte uniform block of the shader (`Constants`), for the output texture `shown`.
fn uniforms(p: &Payload, shown: i32) -> Vec<u8> {
    let mut f: Vec<u8> = Vec::with_capacity(2032);
    let mut put = |v: &[f32]| v.iter().for_each(|x| f.extend(x.to_le_bytes()));
    put(&[1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]); // mvp, identity
    put(&[W as f32, W as f32, W1 as f32, W1 as f32]); // texSize
    put(&[0.0, 0.0, 0.0, 0.0]); // lodInfo
    put(&[0.0, 0.0, 4.0, 0.0]); // const0: level-1 gradient scale 2^lod_bias_level1
    put(&[0.0, 0.0, 0.0, 0.0]); // const1: draw RGB
    put(&p.lo0);
    put(&p.hi0);
    put(&p.lo1);
    put(&p.hi1);
    for v in [C0 as i32, C1 as i32, NIN as i32, (3 * OUT) as i32, 7, shown, 1, 0] {
        f.extend(v.to_le_bytes()); // dims, sel: terms a|b|sc, the texture shown, one level-0 texture
    }
    let mut w = vec![0f32; 108 * 4];
    for r in 0..3 * OUT {
        for c in 0..NIN {
            w[r * 24 + c] = p.weights[r * NIN + c];
        }
    }
    f.extend(w.iter().flat_map(|x| x.to_le_bytes()));
    let mut b = [0f32; 5 * 4];
    b[..3 * OUT].copy_from_slice(&p.bias);
    f.extend(b.iter().flat_map(|x| x.to_le_bytes()));
    assert_eq!(f.len(), 2032);
    f
}

fn texture(device: &wgpu::Device, queue: &wgpu::Queue, size: u32, format: wgpu::TextureFormat, data: &[u8], row: u32, rows: u32) -> wgpu::TextureView {
    let t = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: &t, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        data,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(rows) },
        wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 1 },
    );
    t.create_view(&Default::default())
}

#[test]
fn the_gpu_decode_matches_the_cpu_reference() {
    let p = payload();
    let cpu = decode_mip0(p.descriptor.as_bytes(), &p.lat0, &p.lat1).expect("the CPU reference decodes the synthetic payload");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN | wgpu::Backends::GL,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())) else {
        eprintln!("skipped: no wgpu adapter (deferred test row, R1.15)");
        return;
    };
    if !adapter.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC) {
        eprintln!("skipped: the adapter {:?} has no BC texture compression", adapter.get_info().name);
        return;
    }
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_features: wgpu::Features::TEXTURE_COMPRESSION_BC, ..Default::default() }))
            .expect("device");
    let lat0 = texture(&device, &queue, W, wgpu::TextureFormat::Bc5RgUnorm, &p.lat0[148..], (W / 4) * 16, W / 4);
    let lat1 = texture(&device, &queue, W1, wgpu::TextureFormat::Rgba8Unorm, &p.lat1[148..], W1 * 4, W1);
    let lat0b = texture(&device, &queue, 1, wgpu::TextureFormat::R8Unorm, &[0], 1, 1);
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Nearest,
        ..Default::default()
    });
    let tex_entry = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    };
    let smp_entry = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    };
    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            },
            tex_entry(1),
            tex_entry(2),
            tex_entry(3),
            smp_entry(4),
            smp_entry(5),
        ],
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&bgl)], immediate_size: 0 });
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("nntc_view"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("VSMain"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: 20,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &[
                    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 12, shader_location: 1 },
                ],
            })],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("PSMain"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba8Unorm, blend: None, write_mask: wgpu::ColorWrites::ALL })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });
    // a full-target quad: NDC (x, y) maps to uv ((x + 1) / 2, (1 - y) / 2), so pixel (px, py) samples the centre of texel (px, py)
    let quad: [[f32; 5]; 6] = [
        [-1.0, -1.0, 0.0, 0.0, 1.0],
        [1.0, -1.0, 0.0, 1.0, 1.0],
        [1.0, 1.0, 0.0, 1.0, 0.0],
        [-1.0, -1.0, 0.0, 0.0, 1.0],
        [1.0, 1.0, 0.0, 1.0, 0.0],
        [-1.0, 1.0, 0.0, 0.0, 0.0],
    ];
    let vertices = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 120,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&vertices, 0, &quad.iter().flatten().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>());

    let mut worst = 0u32;
    let mut sum = 0u64;
    let mut count = 0u64;
    for shown in 0..OUT {
        let ubo = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 2032,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&ubo, 0, &uniforms(&p, shown as i32));
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ubo.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&lat0) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&lat1) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&lat0b) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&sampler) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&sampler) },
            ],
        });
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: W, height: W, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&Default::default());
        let mut enc = device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &bind, &[]);
            pass.set_vertex_buffer(0, vertices.slice(..));
            pass.draw(0..6, 0..1);
        }
        let row = (W * 4).div_ceil(256) * 256;
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * W),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &target, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(W) },
            },
            wgpu::Extent3d { width: W, height: W, depth_or_array_layers: 1 },
        );
        queue.submit([enc.finish()]);
        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        device.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(std::time::Duration::from_secs(30)) }).expect("poll");
        rx.recv().expect("map callback").expect("map");
        let data = slice.get_mapped_range().expect("mapped range");
        let expect = &cpu.textures[shown];
        for y in 0..W as usize {
            for x in 0..W as usize {
                for c in 0..3 {
                    let gpu = u32::from(data[y * row as usize + x * 4 + c]);
                    let cpu_v = u32::from(expect[(y * W as usize + x) * 3 + c]);
                    let d = gpu.abs_diff(cpu_v);
                    worst = worst.max(d);
                    sum += u64::from(d);
                    count += 1;
                }
            }
        }
        drop(data);
        readback.unmap();
    }
    let info = adapter.get_info();
    eprintln!("adapter {:?} ({:?}): max difference {worst}, mean {:.4} of 255", info.name, info.backend, sum as f64 / count as f64);
    // the hardware blends level 1 in fixed point (about 8 fractional bits) and decodes BC5 in its own rounding: a few levels
    // at most on a decoder with these weights; more means the shader or the CPU reference reads the format differently
    assert!(worst <= 4, "the GPU and the CPU decode differ by up to {worst} of 255");
    assert!(sum as f64 / (count as f64) < 1.0);
}
