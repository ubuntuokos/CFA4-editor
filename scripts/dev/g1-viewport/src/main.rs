//! Isolated G1 Candidate B: off-screen wgpu 30 mesh preview from `cfa4-model3d` geometry,
//! optional `cfa4-gpu` compositor smoke, FrameMaps-compatible shared-memory frames, and a
//! versioned snapshot/delta JSON protocol. Not linked into `cfa4-cli` or the Qt GUI.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

use std::fs::OpenOptions;
use std::io::BufRead;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::time::Instant;

use cfa4_model3d::{Format, Limits, SceneGeometry, parse_geometry};
use serde_json::{Value, json};

const PROTOCOL: u32 = 1;
const MAX_DIM: u32 = 1920;
const MAX_FRAMES: u32 = 120;
const SHM_SLOTS: u64 = 4;

fn main() {
    let mut args = std::env::args().skip(1);
    let cmd = args.next().unwrap_or_else(|| "help".into());
    let rest: Vec<String> = args.collect();
    let result = match cmd.as_str() {
        "probe" => cmd_probe(),
        "render" => cmd_render(&rest),
        "serve-shm" => cmd_serve_shm(&rest),
        "protocol" => cmd_protocol(),
        "help" | "--help" | "-h" => {
            println!("cfa4-g1-viewport probe|render|serve-shm|protocol");
            Ok(())
        }
        other => Err(format!("unknown command {other}")),
    };
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn cmd_probe() -> Result<(), String> {
    let gpu = Gpu::open()?;
    let compositor = cfa4_gpu::ExportRenderer::new().is_some();
    let geo = load_cube()?;
    println!(
        "{}",
        json!({
            "candidate": "B",
            "wgpu": "30",
            "adapter": gpu.adapter_name,
            "backend": gpu.backend,
            "device_type": gpu.device_type,
            "software": gpu.software,
            "cfa4_gpu_export_renderer": compositor,
            "model3d_meshes": geo.meshes.len(),
            "model3d_triangles": geo.scene.triangle_count(),
            "protocol": PROTOCOL,
        })
    );
    Ok(())
}

fn cmd_render(args: &[String]) -> Result<(), String> {
    let width = flag_u32(args, "--width").unwrap_or(640).clamp(16, MAX_DIM);
    let height = flag_u32(args, "--height").unwrap_or(360).clamp(16, MAX_DIM);
    let frames = flag_u32(args, "--frames").unwrap_or(30).clamp(1, MAX_FRAMES);
    let mut gpu = Gpu::open()?;
    let mesh = MeshGpu::upload(&gpu, &load_cube()?)?;
    let mut times_ms = Vec::with_capacity(frames as usize);
    let mut last = Vec::new();
    let mut yaw = 0.4f32;
    for i in 0..frames {
        yaw += 0.03;
        let t0 = Instant::now();
        last = gpu.draw(&mesh, width, height, yaw, 0.35)?;
        times_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
        let _ = i;
        let _ = yaw;
    }
    times_ms.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let lit = last.chunks_exact(4).filter(|p| p[0] > 80 && p[1] > 40 && p[2] < 120).count();
    println!(
        "{}",
        json!({
            "candidate": "B",
            "width": width,
            "height": height,
            "frames": frames,
            "adapter": gpu.adapter_name,
            "backend": gpu.backend,
            "software": gpu.software,
            "p50_ms": percentile(&times_ms, 0.50),
            "p95_ms": percentile(&times_ms, 0.95),
            "min_ms": times_ms.first().copied().unwrap_or(0.0),
            "max_ms": times_ms.last().copied().unwrap_or(0.0),
            "nonzero_pixels": lit,
            "pixel_count": (width as usize).saturating_mul(height as usize),
        })
    );
    if lit == 0 {
        return Err("render produced an empty frame".into());
    }
    Ok(())
}

fn cmd_serve_shm(args: &[String]) -> Result<(), String> {
    let width = flag_u32(args, "--width").unwrap_or(320).clamp(16, MAX_DIM);
    let height = flag_u32(args, "--height").unwrap_or(180).clamp(16, MAX_DIM);
    let mut gpu = Gpu::open()?;
    let mesh = MeshGpu::upload(&gpu, &load_cube()?)?;
    let pixels = gpu.draw(&mesh, width, height, 0.6, 0.3)?;
    let info = write_shm("g1view", &pixels)?;
    println!("{}", json!({"ok": true, "shm": info, "width": width, "height": height, "len": pixels.len()}));
    Ok(())
}

fn cmd_protocol() -> Result<(), String> {
    let mut rev: u64 = 0;
    let mut yaw = 0.4f32;
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = handle_message(&line, &mut rev, &mut yaw);
        println!("{reply}");
    }
    Ok(())
}

fn handle_message(line: &str, rev: &mut u64, yaw: &mut f32) -> Value {
    let parsed: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(e) => return json!({"v": PROTOCOL, "ok": false, "error": format!("json: {e}")}),
    };
    let v = parsed.get("v").and_then(Value::as_u64).unwrap_or(0);
    let id = parsed.get("id").cloned().unwrap_or(Value::Null);
    if v != u64::from(PROTOCOL) {
        return json!({"v": PROTOCOL, "id": id, "ok": false, "error": "unknown protocol version"});
    }
    let kind = parsed.get("kind").and_then(Value::as_str).unwrap_or("");
    match kind {
        "capability" => json!({
            "v": PROTOCOL, "id": id, "ok": true, "kind": "capability",
            "revision": *rev, "renderer": "wgpu30-model3d"
        }),
        "snapshot" => {
            if let Some(y) = parsed.get("yaw").and_then(Value::as_f64)
                && y.is_finite()
            {
                *yaw = y as f32;
            }
            *rev = rev.saturating_add(1);
            json!({"v": PROTOCOL, "id": id, "ok": true, "kind": "snapshot", "revision": *rev, "yaw": *yaw})
        }
        "delta" => {
            let base = parsed.get("base").and_then(Value::as_u64).unwrap_or(u64::MAX);
            if base != *rev {
                return json!({"v": PROTOCOL, "id": id, "ok": false, "error": "stale revision", "revision": *rev});
            }
            if let Some(y) = parsed.get("yaw").and_then(Value::as_f64)
                && y.is_finite()
            {
                *yaw = y as f32;
            }
            *rev = rev.saturating_add(1);
            json!({"v": PROTOCOL, "id": id, "ok": true, "kind": "delta", "revision": *rev, "yaw": *yaw})
        }
        _ => json!({"v": PROTOCOL, "id": id, "ok": false, "error": "unknown kind"}),
    }
}

fn flag_u32(args: &[String], name: &str) -> Option<u32> {
    args.windows(2).find(|w| w.first().map(String::as_str) == Some(name)).and_then(|w| w.get(1)).and_then(|s| s.parse().ok())
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() as f64 - 1.0) * p).round() as usize;
    sorted.get(idx).copied().unwrap_or(0.0)
}

fn load_cube() -> Result<SceneGeometry, String> {
    let bytes = cube_glb();
    parse_geometry(&bytes, Format::Glb, None, &Limits::default()).map_err(|e| e.to_string())
}

fn cube_glb() -> Vec<u8> {
    let positions: [[f32; 3]; 8] =
        [[-0.5, -0.5, -0.5], [0.5, -0.5, -0.5], [0.5, 0.5, -0.5], [-0.5, 0.5, -0.5], [-0.5, -0.5, 0.5], [0.5, -0.5, 0.5], [0.5, 0.5, 0.5], [-0.5, 0.5, 0.5]];
    let indices: [u16; 36] = [0, 1, 2, 0, 2, 3, 4, 6, 5, 4, 7, 6, 0, 4, 5, 0, 5, 1, 3, 2, 6, 3, 6, 7, 0, 3, 7, 0, 7, 4, 1, 5, 6, 1, 6, 2];
    let mut bin = Vec::new();
    for p in positions {
        for c in p {
            bin.extend(c.to_le_bytes());
        }
    }
    let pos_len = bin.len();
    for i in indices {
        bin.extend(i.to_le_bytes());
    }
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let json = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"name":"cube","mesh":0}}],"meshes":[{{"name":"Cube","primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":8,"type":"VEC3","min":[-0.5,-0.5,-0.5],"max":[0.5,0.5,0.5]}},{{"bufferView":1,"componentType":5123,"count":36,"type":"SCALAR"}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":{pos_len}}},{{"buffer":0,"byteOffset":{pos_len},"byteLength":72}}],"buffers":[{{"byteLength":{}}}]}}"#,
        bin.len()
    );
    let mut json_bytes = json.into_bytes();
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }
    let total = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend(b"glTF");
    out.extend(2u32.to_le_bytes());
    out.extend((total as u32).to_le_bytes());
    out.extend((json_bytes.len() as u32).to_le_bytes());
    out.extend(0x4E4F_534Au32.to_le_bytes());
    out.extend(json_bytes);
    out.extend((bin.len() as u32).to_le_bytes());
    out.extend(0x004E_4942u32.to_le_bytes());
    out.extend(bin);
    out
}

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    bind_layout: wgpu::BindGroupLayout,
    adapter_name: String,
    backend: String,
    device_type: String,
    software: bool,
}

struct MeshGpu {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
}

impl Gpu {
    fn open() -> Result<Self, String> {
        if wgpu::Instance::enabled_backend_features().is_empty() {
            return Err("this build has no wgpu backend".into());
        }
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN | wgpu::Backends::GL,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).map_err(|e| format!("no wgpu adapter: {e}"))?;
        let info = adapter.get_info();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).map_err(|e| format!("wgpu device: {e}"))?;
        device.on_uncaptured_error(std::sync::Arc::new(|e| {
            eprintln!("wgpu error: {e}");
        }));
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("g1-mesh"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("g1-ubo"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("g1-pl"),
            bind_group_layouts: &[Some(&bind_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("g1-pipe"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 12,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 }],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba8Unorm, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            primitive: wgpu::PrimitiveState { cull_mode: Some(wgpu::Face::Back), ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let software = matches!(info.device_type, wgpu::DeviceType::Cpu);
        Ok(Self {
            device,
            queue,
            pipeline,
            bind_layout,
            adapter_name: info.name,
            backend: format!("{:?}", info.backend),
            device_type: format!("{:?}", info.device_type),
            software,
        })
    }

    fn draw(&mut self, mesh: &MeshGpu, width: u32, height: u32, yaw: f32, pitch: f32) -> Result<Vec<u8>, String> {
        let color = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("g1-color"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let depth = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("g1-depth"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let color_view = color.create_view(&wgpu::TextureViewDescriptor::default());
        let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());
        let uniforms = uniforms(width, height, yaw, pitch);
        let ubo = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("g1-ubo"),
            size: uniforms.len() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&ubo, 0, &uniforms);
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("g1-bg"),
            layout: &self.bind_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: ubo.as_entire_binding() }],
        });
        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("g1-enc") });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("g1-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color_view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.08, g: 0.09, b: 0.11, a: 1.0 }), store: wgpu::StoreOp::Store },
                    depth_slice: None,
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bind, &[]);
            pass.set_vertex_buffer(0, mesh.vertices.slice(..));
            pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..mesh.index_count, 0, 0..1);
        }
        let row = width.saturating_mul(4).div_ceil(256).saturating_mul(256);
        let buf_size = u64::from(row).saturating_mul(u64::from(height));
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("g1-read"),
            size: buf_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &color, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(height) },
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        self.queue.submit([enc.finish()]);
        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device
            .poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(std::time::Duration::from_secs(8)) })
            .map_err(|e| format!("poll: {e}"))?;
        rx.recv().map_err(|e| e.to_string())?.map_err(|e| format!("map: {e}"))?;
        let data = slice.get_mapped_range().map_err(|e| format!("mapped range: {e}"))?;
        let mut out = vec![0u8; (width as usize).saturating_mul(height as usize).saturating_mul(4)];
        for y in 0..height as usize {
            let src = y.saturating_mul(row as usize);
            let dst = y.saturating_mul(width as usize).saturating_mul(4);
            let nbytes = (width as usize).saturating_mul(4);
            let Some(row_bytes) = data.get(src..src + nbytes) else {
                return Err("readback truncated".into());
            };
            if let Some(slot) = out.get_mut(dst..dst + nbytes) {
                slot.copy_from_slice(row_bytes);
            }
        }
        drop(data);
        readback.unmap();
        Ok(out)
    }
}

impl MeshGpu {
    fn upload(gpu: &Gpu, geo: &SceneGeometry) -> Result<Self, String> {
        let mesh = geo.meshes.first().ok_or("no mesh in model3d geometry")?;
        if mesh.positions.is_empty() || mesh.indices.len() < 3 {
            return Err("empty mesh".into());
        }
        let mut vbytes = Vec::with_capacity(mesh.positions.len().saturating_mul(12));
        for p in &mesh.positions {
            for c in p {
                vbytes.extend(c.to_le_bytes());
            }
        }
        let mut ibytes = Vec::with_capacity(mesh.indices.len().saturating_mul(4));
        for i in &mesh.indices {
            ibytes.extend(i.to_le_bytes());
        }
        let vertices = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("g1-vb"),
            size: vbytes.len() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let indices = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("g1-ib"),
            size: ibytes.len() as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue.write_buffer(&vertices, 0, &vbytes);
        gpu.queue.write_buffer(&indices, 0, &ibytes);
        Ok(Self { vertices, indices, index_count: mesh.indices.len() as u32 })
    }
}

fn uniforms(width: u32, height: u32, yaw: f32, pitch: f32) -> Vec<u8> {
    let aspect = if height == 0 { 1.0 } else { width as f32 / height as f32 };
    let proj = perspective(0.8, aspect, 0.1, 20.0);
    let eye = [2.2 * yaw.sin() * pitch.cos(), 2.2 * pitch.sin(), 2.2 * yaw.cos() * pitch.cos()];
    let view = look_at(eye, [0.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let mvp = mul4(&proj, &view);
    let mut out = Vec::with_capacity(80);
    for v in mvp {
        out.extend(v.to_le_bytes());
    }
    out.extend(0.35f32.to_le_bytes());
    out.extend(0.8f32.to_le_bytes());
    out.extend(0.45f32.to_le_bytes());
    out.extend(0.0f32.to_le_bytes());
    out
}

fn perspective(yfov: f32, aspect: f32, near: f32, far: f32) -> [f32; 16] {
    let f = 1.0 / (yfov * 0.5).tan();
    let nf = 1.0 / (near - far);
    // column-major, wgpu/WebGPU clip z in 0..1
    [f / aspect.max(0.001), 0.0, 0.0, 0.0, 0.0, f, 0.0, 0.0, 0.0, 0.0, far * nf, -1.0, 0.0, 0.0, near * far * nf, 0.0]
}

fn look_at(eye: [f32; 3], target: [f32; 3], up: [f32; 3]) -> [f32; 16] {
    let f = normalize(sub(target, eye));
    let s = normalize(cross(f, up));
    let u = cross(s, f);
    [s[0], u[0], -f[0], 0.0, s[1], u[1], -f[1], 0.0, s[2], u[2], -f[2], 0.0, -dot(s, eye), -dot(u, eye), dot(f, eye), 1.0]
}

fn mul4(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut o = [0.0f32; 16];
    for c in 0..4 {
        for r in 0..4 {
            let mut s = 0.0;
            for k in 0..4 {
                s += a[k * 4 + r] * b[c * 4 + k];
            }
            o[c * 4 + r] = s;
        }
    }
    o
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn normalize(v: [f32; 3]) -> [f32; 3] {
    let l = dot(v, v).sqrt();
    if l <= 1e-8 { [0.0, 0.0, 1.0] } else { [v[0] / l, v[1] / l, v[2] / l] }
}

fn write_shm(ring: &str, bytes: &[u8]) -> Result<Value, String> {
    if bytes.is_empty() {
        return Err("empty frame".into());
    }
    let slot = ((bytes.len() as u64).saturating_add((1 << 20) - 1) / (1 << 20)).max(1) * (1 << 20);
    let size = slot.checked_mul(SHM_SLOTS).ok_or("frame too large")?;
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_dir())
        .or_else(|| Some(PathBuf::from("/dev/shm")).filter(|p| p.is_dir()))
        .unwrap_or_else(std::env::temp_dir);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let path = dir.join(format!("cfa4-frames-{}-{ring}-{stamp:x}-0", std::process::id()));
    let file = OpenOptions::new().read(true).write(true).create_new(true).mode(0o600).open(&path).map_err(|e| format!("shm create: {e}"))?;
    file.set_len(size).map_err(|e| format!("shm size: {e}"))?;
    use std::os::unix::fs::FileExt;
    file.write_all_at(bytes, 0).map_err(|e| format!("shm write: {e}"))?;
    Ok(json!({
        "path": path.display().to_string(),
        "offset": 0,
        "len": bytes.len(),
        "slots": SHM_SLOTS,
        "slotSize": slot,
    }))
}

const SHADER: &str = r#"
struct Ubo { mvp: mat4x4<f32>, light: vec4<f32> }
@group(0) @binding(0) var<uniform> u: Ubo;
struct VsOut { @builtin(position) pos: vec4<f32>, @location(0) n: vec3<f32> }
@vertex fn vs(@location(0) p: vec3<f32>) -> VsOut {
    var o: VsOut;
    o.pos = u.mvp * vec4<f32>(p, 1.0);
    o.n = normalize(p);
    return o;
}
@fragment fn fs(i: VsOut) -> @location(0) vec4<f32> {
    let ndl = max(dot(normalize(i.n), normalize(u.light.xyz)), 0.15);
    return vec4<f32>(vec3<f32>(0.85, 0.55, 0.25) * ndl, 1.0);
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cube_glb_is_read_by_model3d() {
        let g = load_cube().expect("cube");
        assert_eq!(g.meshes.len(), 1);
        assert_eq!(g.meshes[0].positions.len(), 8);
        assert_eq!(g.meshes[0].indices.len(), 36);
    }

    #[test]
    fn protocol_rejects_stale_delta_and_unknown_version() {
        let mut rev = 0;
        let mut yaw = 0.0;
        let snap = handle_message(r#"{"v":1,"id":1,"kind":"snapshot","yaw":0.5}"#, &mut rev, &mut yaw);
        assert_eq!(snap["ok"], true);
        assert_eq!(rev, 1);
        let stale = handle_message(r#"{"v":1,"id":2,"kind":"delta","base":0,"yaw":1.0}"#, &mut rev, &mut yaw);
        assert_eq!(stale["ok"], false);
        let bad = handle_message(r#"{"v":9,"id":3,"kind":"capability"}"#, &mut rev, &mut yaw);
        assert_eq!(bad["ok"], false);
        let ok = handle_message(r#"{"v":1,"id":4,"kind":"delta","base":1,"yaw":1.25}"#, &mut rev, &mut yaw);
        assert_eq!(ok["ok"], true);
        assert_eq!(rev, 2);
    }

    #[test]
    fn offscreen_cube_draws_when_an_adapter_exists() {
        let Ok(mut gpu) = Gpu::open() else {
            eprintln!("no GPU adapter; skipping");
            return;
        };
        let mesh = MeshGpu::upload(&gpu, &load_cube().expect("cube")).expect("upload");
        let px = gpu.draw(&mesh, 64, 64, 0.5, 0.3).expect("draw");
        let lit = px.chunks_exact(4).filter(|p| p[0] > 80 && p[1] > 40 && p[2] < 120).count();
        assert!(lit > 10, "expected a visible cube, lit={lit}");
    }
}
