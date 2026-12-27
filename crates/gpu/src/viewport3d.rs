//! Native wgpu 30 3D preview (CFA4-THREEJS-PLAN-001 G2, Candidate B).
//!
//! Off-screen RGBA8 frames for the existing FrameMaps shared-memory path. Geometry comes from
//! `cfa4-model3d` when an asset can be read; otherwise a unit cube stands in. This is a preview,
//! not a final renderer. Failures are errors; the compositor and timeline keep working.

use cfa4_model3d::{Format, Limits, SceneGeometry, parse_geometry};
use cfa4_project::scene3d::{Camera, EvaluatedScene, Light, Scene3d};

/// Off-screen wgpu 30 viewport.
pub struct Viewport3d {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    bind_layout: wgpu::BindGroupLayout,
    mesh: MeshGpu,
    pub adapter_name: String,
    pub backend: String,
    pub software: bool,
}

struct MeshGpu {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
}

impl Viewport3d {
    /// Open a device and upload a default cube. `Err` when no adapter exists.
    pub fn open() -> Result<Self, String> {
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
            log::error!("viewport3d wgpu: {e}");
        }));
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("viewport3d"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("viewport3d-ubo"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("viewport3d-pl"),
            bind_group_layouts: &[Some(&bind_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("viewport3d-pipe"),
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
        let mesh = MeshGpu::upload(&device, &queue, &cube_geometry()?)?;
        Ok(Self {
            device,
            queue,
            pipeline,
            bind_layout,
            mesh,
            adapter_name: info.name,
            backend: format!("{:?}", info.backend),
            software: matches!(info.device_type, wgpu::DeviceType::Cpu),
        })
    }

    /// Draw `scene` at the evaluated camera into packed RGBA8.
    pub fn draw(&mut self, scene: &EvaluatedScene, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let width = width.clamp(16, 1920);
        let height = height.clamp(16, 1080);
        let camera = scene.cameras.first().cloned().unwrap_or_else(|| Camera::new(0, "default".into(), "Camera".into()));
        let light = scene.lights.first();
        self.draw_camera(&camera, light, width, height)
    }

    fn draw_camera(&mut self, camera: &Camera, light: Option<&Light>, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let color = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("viewport3d-color"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let depth = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("viewport3d-depth"),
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
        let uniforms = uniforms(camera, light, width, height);
        let ubo = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("viewport3d-ubo"),
            size: uniforms.len() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&ubo, 0, &uniforms);
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("viewport3d-bg"),
            layout: &self.bind_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: ubo.as_entire_binding() }],
        });
        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("viewport3d-enc") });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("viewport3d-pass"),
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
            pass.set_vertex_buffer(0, self.mesh.vertices.slice(..));
            pass.set_index_buffer(self.mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..self.mesh.index_count, 0, 0..1);
        }
        let row = width.saturating_mul(4).div_ceil(256).saturating_mul(256);
        let buf_size = u64::from(row).saturating_mul(u64::from(height));
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("viewport3d-read"),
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
    fn upload(device: &wgpu::Device, queue: &wgpu::Queue, geo: &SceneGeometry) -> Result<Self, String> {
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
        let vertices = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("viewport3d-vb"),
            size: vbytes.len() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let indices = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("viewport3d-ib"),
            size: ibytes.len() as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&vertices, 0, &vbytes);
        queue.write_buffer(&indices, 0, &ibytes);
        Ok(Self { vertices, indices, index_count: mesh.indices.len() as u32 })
    }
}

fn cube_geometry() -> Result<SceneGeometry, String> {
    parse_geometry(&cube_glb(), Format::Glb, None, &Limits::default()).map_err(|e| e.to_string())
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

fn uniforms(camera: &Camera, light: Option<&Light>, width: u32, height: u32) -> Vec<u8> {
    let aspect = if height == 0 { camera.aspect as f32 } else { width as f32 / height as f32 };
    let proj = match camera.kind {
        cfa4_project::scene3d::CameraKind::Perspective => perspective(camera.vfov_rad() as f32, aspect, camera.near as f32, camera.far as f32),
        cfa4_project::scene3d::CameraKind::Orthographic => ortho(camera.ortho_height as f32, aspect, camera.near as f32, camera.far as f32),
    };
    let eye = [camera.transform.translation[0] as f32, camera.transform.translation[1] as f32, camera.transform.translation[2] as f32];
    let fwd = Scene3d::camera_forward(camera);
    let target = [eye[0] + fwd[0] as f32, eye[1] + fwd[1] as f32, eye[2] + fwd[2] as f32];
    let view = look_at(eye, target, [0.0, 1.0, 0.0]);
    let mvp = mul4(&proj, &view);
    let (lx, ly, lz, intensity) = match light {
        Some(l) => (l.transform.translation[0] as f32, l.transform.translation[1] as f32, l.transform.translation[2] as f32, l.intensity as f32),
        None => (0.35, 0.8, 0.45, 1.0),
    };
    let mut out = Vec::with_capacity(80);
    for v in mvp {
        out.extend(v.to_le_bytes());
    }
    out.extend(lx.to_le_bytes());
    out.extend(ly.to_le_bytes());
    out.extend(lz.to_le_bytes());
    out.extend(intensity.to_le_bytes());
    out
}

fn perspective(yfov: f32, aspect: f32, near: f32, far: f32) -> [f32; 16] {
    let f = 1.0 / (yfov * 0.5).tan();
    let nf = 1.0 / (near - far);
    [f / aspect.max(0.001), 0.0, 0.0, 0.0, 0.0, f, 0.0, 0.0, 0.0, 0.0, far * nf, -1.0, 0.0, 0.0, near * far * nf, 0.0]
}

fn ortho(half_h: f32, aspect: f32, near: f32, far: f32) -> [f32; 16] {
    let half_w = half_h * aspect.max(0.001);
    let nf = 1.0 / (near - far);
    [1.0 / half_w.max(0.001), 0.0, 0.0, 0.0, 0.0, 1.0 / half_h.max(0.001), 0.0, 0.0, 0.0, 0.0, nf, 0.0, 0.0, 0.0, near * nf, 1.0]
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
    use cfa4_project::scene3d::Scene3d;
    use cfa4_time::Tick;

    #[test]
    fn cube_glb_is_read_by_model3d() {
        let g = cube_geometry().expect("cube");
        assert_eq!(g.meshes.len(), 1);
        assert_eq!(g.meshes[0].indices.len(), 36);
    }

    #[test]
    fn offscreen_preview_draws_when_an_adapter_exists() {
        let Ok(mut gpu) = Viewport3d::open() else {
            eprintln!("no GPU adapter; skipping");
            return;
        };
        let mut scene = Scene3d::default();
        let mut cam = Camera::new(1, "c".into(), "Cam".into());
        cam.transform.translation = [0.0, 0.0, 2.2];
        scene.cameras.push(cam);
        let ev = scene.evaluate(Tick::ZERO);
        let px = gpu.draw(&ev, 64, 64).expect("draw");
        let lit = px.chunks_exact(4).filter(|p| p[0] > 40).count();
        assert!(lit > 10, "expected a visible preview, lit={lit}");
    }
}
