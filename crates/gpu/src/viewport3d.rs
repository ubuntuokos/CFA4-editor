//! Native wgpu 30 3D preview (CFA4-THREEJS-PLAN-001 G2, Candidate B).
//!
//! Off-screen RGBA8 frames for the existing FrameMaps shared-memory path. The caller passes the
//! world-space triangles to draw; with nothing to draw a unit cube stands in. This is a preview,
//! not a final renderer. Failures are errors; the compositor and timeline keep working.

use cfa4_model3d::{Format, Limits, MeshGeometry, SceneGeometry, parse_geometry};
use cfa4_project::scene3d::{Camera, EvaluatedScene, Light, Scene3d};

/// Off-screen wgpu 30 viewport.
pub struct Viewport3d {
    /// The camera of the last drawn frame.
    camera: Option<Camera>,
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
            // no culling: imported models may be open or mirrored
            primitive: wgpu::PrimitiveState::default(),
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
        let mesh = MeshGpu::upload(&device, &queue, &merge(&cube_geometry()?.meshes.iter().collect::<Vec<_>>())?.ok_or("empty cube")?)?;
        Ok(Self {
            camera: None,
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

    /// Draw `meshes` (world coordinates) from the first camera of `scene` into packed RGBA8.
    /// Without a camera the view is framed around the meshes.
    /// With `orbit` the view circles the meshes instead of using the scene's camera. The
    /// `selected` meshes are drawn too, in the highlight colour.
    pub fn draw(
        &mut self,
        scene: &EvaluatedScene,
        meshes: &[MeshGeometry],
        selected: &[MeshGeometry],
        orbit: Option<Orbit>,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, String> {
        let width = width.clamp(16, 1920);
        let height = height.clamp(16, 1080);
        let all: Vec<&MeshGeometry> = meshes.iter().chain(selected).collect();
        // the index where the selected triangles start
        let split = meshes.iter().filter(|m| m.indices.len() >= 3).fold(0u64, |n, m| n.saturating_add(m.indices.len() as u64));
        let merged = merge(&all)?;
        let camera = match (orbit, scene.cameras.first()) {
            (None, Some(camera)) => camera.clone(),
            (orbit, _) => framing(merged.as_ref(), orbit.unwrap_or_default()),
        };
        let light = scene.lights.first();
        self.camera = Some(camera.clone());
        let uploaded = match merged {
            Some(mesh) => Some(MeshGpu::upload(&self.device, &self.queue, &mesh)?),
            None => None,
        };
        let drawn = uploaded.as_ref().unwrap_or(&self.mesh);
        let split = if uploaded.is_some() { u32::try_from(split).unwrap_or(u32::MAX).min(drawn.index_count) } else { drawn.index_count };
        self.draw_camera(drawn, split, &camera, light, width, height)
    }

    /// Where a move gizmo at `origin` shows in the last drawn frame of this size. `axes` are the
    /// world directions of one unit of the three coordinates that dragging changes. `None` before
    /// the first frame or when the origin is behind the camera.
    pub fn gizmo(&self, origin: [f64; 3], axes: [[f64; 3]; 3], width: u32, height: u32) -> Option<Gizmo> {
        gizmo_in(self.camera.as_ref()?, origin, axes, width.clamp(16, 1920), height.clamp(16, 1080))
    }

    fn draw_camera(&self, mesh: &MeshGpu, split: u32, camera: &Camera, light: Option<&Light>, width: u32, height: u32) -> Result<Vec<u8>, String> {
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
            pass.set_vertex_buffer(0, mesh.vertices.slice(..));
            pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
            // instance 1 marks the selection for the shader
            pass.draw_indexed(0..split, 0, 0..1);
            pass.draw_indexed(split..mesh.index_count, 0, 1..2);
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
    fn upload(device: &wgpu::Device, queue: &wgpu::Queue, mesh: &MeshGeometry) -> Result<Self, String> {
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

/// A free view around the meshes: angles in radians, `zoom` > 1 comes closer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orbit {
    pub yaw: f64,
    pub pitch: f64,
    pub zoom: f64,
}

impl Default for Orbit {
    fn default() -> Self {
        Orbit { yaw: 0.0, pitch: 0.0, zoom: 1.0 }
    }
}

impl Orbit {
    /// Finite and in range, whatever the input was.
    fn bounded(self) -> Self {
        let finite = |v: f64, or: f64| if v.is_finite() { v } else { or };
        Orbit {
            yaw: finite(self.yaw, 0.0) % std::f64::consts::TAU,
            pitch: finite(self.pitch, 0.0).clamp(-1.5, 1.5),
            zoom: finite(self.zoom, 1.0).clamp(0.1, 20.0),
        }
    }
}

/// Most vertices one preview frame draws.
const MAX_VERTICES: usize = 4_000_000;

/// All meshes as one; `None` when there is no triangle.
fn merge(meshes: &[&MeshGeometry]) -> Result<Option<MeshGeometry>, String> {
    let mut out = MeshGeometry::default();
    for m in meshes.iter().filter(|m| m.indices.len() >= 3) {
        if out.positions.len().saturating_add(m.positions.len()) > MAX_VERTICES || out.indices.len().saturating_add(m.indices.len()) > MAX_VERTICES * 6 {
            return Err("the scene is too large for the preview".into());
        }
        let base = u32::try_from(out.positions.len()).map_err(|e| e.to_string())?;
        out.positions.extend_from_slice(&m.positions);
        out.indices.extend(m.indices.iter().map(|&i| i.saturating_add(base)));
    }
    Ok((!out.indices.is_empty()).then_some(out))
}

/// A camera that sees the bounds of `mesh` (the origin when there is none) from `orbit`; the
/// default orbit looks from +Z.
fn framing(mesh: Option<&MeshGeometry>, orbit: Orbit) -> Camera {
    let orbit = orbit.bounded();
    let mut camera = Camera::new(0, "default".into(), "Camera".into());
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in mesh.iter().flat_map(|m| &m.positions).filter(|p| p.iter().all(|x| x.is_finite())) {
        for ((lo, hi), &x) in lo.iter_mut().zip(&mut hi).zip(p) {
            *lo = lo.min(x);
            *hi = hi.max(x);
        }
    }
    if lo[0] > hi[0] {
        (lo, hi) = ([-0.5; 3], [0.5; 3]);
    }
    let center = [0, 1, 2].map(|i| f64::from(lo[i]) * 0.5 + f64::from(hi[i]) * 0.5);
    let radius = [0, 1, 2].map(|i| f64::from(hi[i]) - f64::from(lo[i])).iter().map(|x| x * x).sum::<f64>().sqrt().max(0.01) * 0.5;
    let distance = radius / (camera.vfov_rad() * 0.5).sin().max(0.05) * 1.1 / orbit.zoom;
    let (sy, cy) = orbit.yaw.sin_cos();
    let (sp, cp) = orbit.pitch.sin_cos();
    camera.transform.translation = [center[0] + distance * cp * sy, center[1] + distance * sp, center[2] + distance * cp * cy];
    // yaw about +Y, then pitch about the camera's own X
    let (hy, hp) = (orbit.yaw * 0.5, -orbit.pitch * 0.5);
    camera.transform.rotation = [hy.cos() * hp.sin(), hy.sin() * hp.cos(), -hy.sin() * hp.sin(), hy.cos() * hp.cos()];
    camera.near = (distance - radius * 2.0).max(distance * 0.001);
    camera.far = distance + radius * 4.0;
    camera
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

/// A move gizmo in frame pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gizmo {
    pub origin: [f32; 2],
    /// The point `step` units along each axis; `None` when it is behind the camera.
    pub tips: [Option<[f32; 2]>; 3],
    pub step: f64,
}

fn gizmo_in(camera: &Camera, origin: [f64; 3], axes: [[f64; 3]; 3], width: u32, height: u32) -> Option<Gizmo> {
    let mvp = view_projection(camera, width, height);
    let screen = |p: [f64; 3]| {
        let [x, y, z] = p.map(|v| v as f32);
        let clip = |row: usize| [x, y, z, 1.0].iter().enumerate().map(|(k, v)| mvp.get(k * 4 + row).copied().unwrap_or(0.0) * v).sum::<f32>();
        let w = clip(3);
        let at = [(clip(0) / w * 0.5 + 0.5) * width as f32, (0.5 - clip(1) / w * 0.5) * height as f32];
        (w > 1e-6 && at.iter().all(|v| v.is_finite())).then_some(at)
    };
    let eye = camera.transform.translation;
    let distance = origin.iter().zip(eye).map(|(a, b)| (a - b) * (a - b)).sum::<f64>().sqrt();
    // a tenth of the distance: long enough on screen, short enough to stay nearly linear
    let step = (distance * 0.1).max(1e-3);
    let tips = axes.map(|axis| {
        let mut tip = origin;
        for (t, d) in tip.iter_mut().zip(axis) {
            *t += d * step;
        }
        screen(tip)
    });
    Some(Gizmo { origin: screen(origin)?, tips, step })
}

fn view_projection(camera: &Camera, width: u32, height: u32) -> [f32; 16] {
    let aspect = if height == 0 { camera.aspect as f32 } else { width as f32 / height as f32 };
    let proj = match camera.kind {
        cfa4_project::scene3d::CameraKind::Perspective => perspective(camera.vfov_rad() as f32, aspect, camera.near as f32, camera.far as f32),
        cfa4_project::scene3d::CameraKind::Orthographic => ortho(camera.ortho_height as f32, aspect, camera.near as f32, camera.far as f32),
    };
    let eye = [camera.transform.translation[0] as f32, camera.transform.translation[1] as f32, camera.transform.translation[2] as f32];
    let fwd = Scene3d::camera_forward(camera);
    let target = [eye[0] + fwd[0] as f32, eye[1] + fwd[1] as f32, eye[2] + fwd[2] as f32];
    let view = look_at(eye, target, [0.0, 1.0, 0.0]);
    mul4(&proj, &view)
}

fn uniforms(camera: &Camera, light: Option<&Light>, width: u32, height: u32) -> Vec<u8> {
    let mvp = view_projection(camera, width, height);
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
struct VsOut { @builtin(position) pos: vec4<f32>, @location(0) p: vec3<f32>, @location(1) @interpolate(flat) selected: u32 }
@vertex fn vs(@location(0) p: vec3<f32>, @builtin(instance_index) instance: u32) -> VsOut {
    var o: VsOut;
    o.pos = u.mvp * vec4<f32>(p, 1.0);
    o.p = p;
    o.selected = instance;
    return o;
}
@fragment fn fs(i: VsOut) -> @location(0) vec4<f32> {
    // flat face normal from the screen derivatives; the sign does not matter
    let n = normalize(cross(dpdx(i.p), dpdy(i.p)));
    let ndl = max(abs(dot(n, normalize(u.light.xyz))), 0.15);
    let base = select(vec3<f32>(0.85, 0.55, 0.25), vec3<f32>(0.3, 0.65, 1.0), i.selected == 1u);
    return vec4<f32>(base * ndl, 1.0);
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
        let px = gpu.draw(&ev, &[], &[], None, 64, 64).expect("draw");
        let lit = px.chunks_exact(4).filter(|p| p[0] > 40).count();
        assert!(lit > 10, "expected a visible preview, lit={lit}");

        // a triangle far from the origin and no camera: the view is framed around it
        let tri = MeshGeometry { positions: vec![[99.0, 99.0, 0.0], [101.0, 99.0, 0.0], [100.0, 101.0, 0.0]], indices: vec![0, 1, 2] };
        let empty = Scene3d::default().evaluate(Tick::ZERO);
        let px = gpu.draw(&empty, std::slice::from_ref(&tri), &[], None, 64, 64).expect("draw");
        let center = px.get((32 * 64 + 32) * 4).copied().unwrap_or(0);
        assert!(center > 25, "expected the framed triangle in the middle, {center}");

        // the free view turned a little still sees it, also with a project camera in the scene
        let orbit = Orbit { yaw: 0.6, pitch: 0.4, zoom: 1.0 };
        let px = gpu.draw(&ev, std::slice::from_ref(&tri), &[], Some(orbit), 64, 64).expect("draw");
        let center = px.get((32 * 64 + 32) * 4).copied().unwrap_or(0);
        assert!(center > 25, "expected the orbited triangle in the middle, {center}");

        // a selected mesh is drawn bluer than red
        let px = gpu.draw(&empty, &[], &[tri], None, 64, 64).expect("draw");
        let i = (32 * 64 + 32) * 4;
        assert!(px.get(i + 2) > px.get(i), "expected the highlight colour");
    }

    #[test]
    fn the_gizmo_projects_the_axes_of_the_framing_camera() {
        let camera = framing(None, Orbit::default());
        let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let g = gizmo_in(&camera, [0.0; 3], axes, 200, 100).expect("visible");
        assert!((g.origin[0] - 100.0).abs() < 0.5 && (g.origin[1] - 50.0).abs() < 0.5, "{g:?}");
        let [x, y, z] = g.tips.map(|t| t.expect("tip"));
        assert!(x[0] > 101.0 && (x[1] - 50.0).abs() < 0.5, "X points right: {x:?}");
        assert!(y[1] < 49.0 && (y[0] - 100.0).abs() < 0.5, "Y points up: {y:?}");
        assert!((z[0] - 100.0).abs() < 0.5 && (z[1] - 50.0).abs() < 0.5, "Z points at the camera: {z:?}");
        assert_eq!(gizmo_in(&camera, [0.0, 0.0, 1e6], axes, 200, 100), None, "behind the camera");
    }
}
