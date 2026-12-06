//! Decoded pictures that stay on the GPU (CFA4-GPU-INTEROP-001): a biplanar 4:2:0 picture in a
//! wgpu buffer on the compositor's device, written there by a hardware decoder without passing
//! through the host. [`SharedBiplanar`] is the [`GpuPicture`] such a decoder hands out (wrapped in
//! [`PixelData::Gpu`]); the compositor turns it into its planar textures on the GPU ([`Unpacker`]),
//! everything else gets the host copy, read back through the same conversion the decoders use
//! ([`cfa4_frame::biplanar`]), so both are bit for bit what the host path gives.
use std::any::Any;
use std::sync::Arc;

use cfa4_frame::biplanar::{Biplanar, Geometry, to_frame};
use cfa4_frame::gpu::{GpuFrame, GpuPicture};
use cfa4_frame::{Chroma, PixelData, VideoFrame};

/// wgpu's buffer → texture row alignment.
pub const ROW_ALIGNMENT: u32 = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;

/// Where a picture sits in its buffer: luma rows from `offset`, interleaved chroma rows after
/// them, every row `pitch` bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SharedLayout {
    pub offset: u64,
    /// Bytes per row, a multiple of [`ROW_ALIGNMENT`].
    pub pitch: u32,
    /// Luma rows in the buffer (the decoder's surface height; chroma has half as many).
    pub rows: u32,
    /// The picture inside: x, y (both even), width, height in luma samples.
    pub crop: (u32, u32, u32, u32),
    /// 8 (NV12) or 10 (P010: the code in the high bits of 16-bit little-endian words).
    pub bits: u32,
}

impl SharedLayout {
    /// Bytes from `offset` to the end of the last chroma row.
    pub fn bytes(&self) -> Option<u64> {
        u64::from(self.pitch).checked_mul(u64::from(self.rows) + u64::from(self.rows).div_ceil(2))
    }
    fn bps(&self) -> u32 {
        if self.bits > 8 { 2 } else { 1 }
    }
    /// Whether the layout is one this module reads: 8 or 10 bits, aligned rows and offset, an even,
    /// non-empty crop inside the rows.
    pub fn valid(&self) -> bool {
        let (x, y, w, h) = self.crop;
        matches!(self.bits, 8 | 10)
            && self.pitch.is_multiple_of(ROW_ALIGNMENT)
            && self.offset.is_multiple_of(4)
            && w > 0
            && h > 0
            && x.is_multiple_of(2)
            && y.is_multiple_of(2)
            && x.checked_add(w).and_then(|e| e.checked_mul(self.bps())).is_some_and(|e| e <= self.pitch)
            && y.checked_add(h).is_some_and(|e| e <= self.rows)
            && self.rows.is_multiple_of(2)
    }
}

/// A biplanar picture in a buffer on the compositor's device. `lease` is dropped first (field
/// order): it releases whatever else maps the buffer (the decoder's CUDA import, a pool slot)
/// before the buffer itself can go.
pub struct SharedBiplanar {
    lease: Option<Arc<dyn Any + Send + Sync>>,
    buffer: wgpu::Buffer,
    device: wgpu::Device,
    queue: wgpu::Queue,
    layout: SharedLayout,
    geometry: Geometry,
}

impl SharedBiplanar {
    /// A picture in `buffer` (written and synchronised by the caller) at `layout`; `None` for a
    /// layout outside the buffer or one [`SharedLayout::valid`] refuses.
    pub fn new(
        buffer: wgpu::Buffer,
        device: wgpu::Device,
        queue: wgpu::Queue,
        layout: SharedLayout,
        color: cfa4_color::ColorInfo,
        par: (u32, u32),
        lease: Option<Arc<dyn Any + Send + Sync>>,
    ) -> Option<Self> {
        let end = layout.offset.checked_add(layout.bytes()?)?;
        if !layout.valid() || end > buffer.size() {
            return None;
        }
        let geometry = Geometry { crop: layout.crop, bits: layout.bits, color, par };
        Some(Self { lease, buffer, device, queue, layout, geometry })
    }

    /// As a frame: [`PixelData::Gpu`] of the picture's size, colour and aspect.
    pub fn into_frame(self, pts: cfa4_time::Tick) -> VideoFrame {
        let (_, _, w, h) = self.layout.crop;
        let (color, par, bits) = (self.geometry.color, self.geometry.par, self.layout.bits);
        VideoFrame { width: w, height: h, data: PixelData::Gpu(GpuFrame::new(Arc::new(self), Chroma::C420, bits)), color, par, pts, layout: Default::default() }
    }

    pub fn layout(&self) -> SharedLayout {
        self.layout
    }
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }
    pub fn buffer(&self) -> &wgpu::Buffer {
        &self.buffer
    }
    fn read_back(&self) -> Result<Vec<u8>, String> {
        let size = self.layout.bytes().ok_or("picture size overflows")?;
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cfa4 GPU picture download"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("cfa4 GPU picture download") });
        encoder.copy_buffer_to_buffer(&self.buffer, self.layout.offset, &staging, 0, size);
        self.queue.submit([encoder.finish()]);
        let slice = staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device
            .poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(std::time::Duration::from_secs(10)) })
            .map_err(|e| format!("waiting for the download: {e}"))?;
        rx.recv().map_err(|e| e.to_string())?.map_err(|e| format!("mapping the download: {e}"))?;
        let bytes = slice.get_mapped_range().map_err(|e| format!("reading the download: {e}"))?.to_vec();
        staging.unmap();
        Ok(bytes)
    }
}

impl GpuPicture for SharedBiplanar {
    fn download(&self) -> Option<PixelData> {
        let read = self.read_back().and_then(|bytes| {
            let luma_bytes = (self.layout.pitch as usize).checked_mul(self.layout.rows as usize).ok_or("picture size overflows")?;
            let (luma, chroma) = bytes.split_at_checked(luma_bytes).ok_or("short download")?;
            to_frame(&Biplanar { luma, chroma, stride: self.layout.pitch as usize, rows: self.layout.rows as usize }, &self.geometry)
        });
        match read {
            Ok(frame) => Some(frame.data),
            Err(e) => {
                log::warn!("GPU picture download failed: {e}");
                None
            }
        }
    }
    fn gpu_bytes(&self) -> usize {
        self.layout.bytes().and_then(|b| usize::try_from(b).ok()).unwrap_or(usize::MAX)
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    /// The same buffer and lease, a smaller crop (`x`, `y` relative to this picture, even).
    fn cropped(&self, x: u32, y: u32, w: u32, h: u32) -> Option<Arc<dyn GpuPicture>> {
        let (cx, cy, cw, ch) = self.layout.crop;
        if x.checked_add(w)? > cw || y.checked_add(h)? > ch {
            return None;
        }
        let layout = SharedLayout { crop: (cx.checked_add(x)?, cy.checked_add(y)?, w, h), ..self.layout };
        let picture =
            Self::new(self.buffer.clone(), self.device.clone(), self.queue.clone(), layout, self.geometry.color, self.geometry.par, self.lease.clone())?;
        Some(Arc::new(picture))
    }
}

impl Drop for SharedBiplanar {
    fn drop(&mut self) {
        // the lease first (it may unmap the buffer elsewhere); the buffer then drops with `self`
        drop(self.lease.take());
    }
}

/// The planar textures of a shared picture: Y, Cb, Cr (R8Unorm for 8 bits, R16Float holding
/// `code / 2^bits` for 10), as a planar upload of its host copy would make them.
pub struct Planes {
    pub views: [wgpu::TextureView; 3],
    pub chroma: (u32, u32),
    pub bytes: u64,
}

/// Turns shared pictures into planar textures on the GPU: buffer → staging texture copies, then a
/// pass that deinterleaves chroma (and converts 10-bit codes).
pub struct Unpacker {
    split8: wgpu::RenderPipeline,
    luma16: wgpu::RenderPipeline,
    split16: wgpu::RenderPipeline,
    bgl8: wgpu::BindGroupLayout,
    bgl16: wgpu::BindGroupLayout,
}

fn target(format: wgpu::TextureFormat) -> Option<wgpu::ColorTargetState> {
    Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })
}

impl Unpacker {
    pub fn new(device: &wgpu::Device) -> Self {
        let tex = |binding, sample_type| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { sample_type, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
            count: None,
        };
        let bgl8 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cfa4-unpack8"),
            entries: &[tex(0, wgpu::TextureSampleType::Float { filterable: false })],
        });
        let bgl16 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cfa4-unpack16"),
            entries: &[
                tex(0, wgpu::TextureSampleType::Uint),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
            ],
        });
        let pipeline = |source: &str, bgl: &wgpu::BindGroupLayout, entry: &str, targets: &[Option<wgpu::ColorTargetState>]| {
            let module =
                device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("cfa4-unpack"), source: wgpu::ShaderSource::Wgsl(source.into()) });
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("cfa4-unpack"),
                bind_group_layouts: &[Some(bgl)],
                immediate_size: 0,
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("cfa4-unpack"),
                layout: Some(&layout),
                vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
                fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some(entry), compilation_options: Default::default(), targets }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let r8 = wgpu::TextureFormat::R8Unorm;
        let r16 = wgpu::TextureFormat::R16Float;
        Self {
            split8: pipeline(include_str!("unpack8.wgsl"), &bgl8, "fs_split8", &[target(r8), target(r8)]),
            luma16: pipeline(include_str!("unpack16.wgsl"), &bgl16, "fs_luma16", &[target(r16)]),
            split16: pipeline(include_str!("unpack16.wgsl"), &bgl16, "fs_split16", &[target(r16), target(r16)]),
            bgl8,
            bgl16,
        }
    }

    /// The planar textures of `picture` (which must live on `device`).
    pub fn unpack(&self, device: &wgpu::Device, queue: &wgpu::Queue, picture: &SharedBiplanar) -> Planes {
        let l = picture.layout;
        let (x, y, w, h) = l.crop;
        let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
        let texture = |label, width, height, format, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let staging_usage = wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING;
        let plane_usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let bps = u64::from(l.bps());
        let luma_at = l.offset + u64::from(y) * u64::from(l.pitch) + u64::from(x) * bps;
        let chroma_at = l.offset + (u64::from(l.rows) + u64::from(y / 2)) * u64::from(l.pitch) + u64::from(x) * bps;
        let copy = |encoder: &mut wgpu::CommandEncoder, texture: &wgpu::Texture, offset: u64, width: u32, height: u32| {
            encoder.copy_buffer_to_texture(
                wgpu::TexelCopyBufferInfo {
                    buffer: &picture.buffer,
                    layout: wgpu::TexelCopyBufferLayout { offset, bytes_per_row: Some(l.pitch), rows_per_image: Some(height) },
                },
                texture.as_image_copy(),
                wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            );
        };
        let pass = |encoder: &mut wgpu::CommandEncoder, pipeline: &wgpu::RenderPipeline, bind: &wgpu::BindGroup, outputs: &[&wgpu::TextureView]| {
            let attachments: Vec<Option<wgpu::RenderPassColorAttachment<'_>>> = outputs
                .iter()
                .map(|v| {
                    Some(wgpu::RenderPassColorAttachment {
                        view: v,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                    })
                })
                .collect();
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("cfa4-unpack"),
                color_attachments: &attachments,
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            rp.set_pipeline(pipeline);
            rp.set_bind_group(0, bind, &[]);
            rp.draw(0..3, 0..1);
        };
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("cfa4-unpack") });
        let views = if l.bits == 8 {
            // luma copies straight into its plane texture; chroma is split by a pass
            let y_tex = texture("cfa4-plane", w, h, wgpu::TextureFormat::R8Unorm, staging_usage);
            let c_tex = texture("cfa4-unpack-chroma", cw, ch, wgpu::TextureFormat::Rg8Unorm, staging_usage);
            copy(&mut encoder, &y_tex, luma_at, w, h);
            copy(&mut encoder, &c_tex, chroma_at, cw, ch);
            let u = texture("cfa4-plane", cw, ch, wgpu::TextureFormat::R8Unorm, plane_usage).create_view(&Default::default());
            let v = texture("cfa4-plane", cw, ch, wgpu::TextureFormat::R8Unorm, plane_usage).create_view(&Default::default());
            let c_view = c_tex.create_view(&Default::default());
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("cfa4-unpack8"),
                layout: &self.bgl8,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&c_view) }],
            });
            pass(&mut encoder, &self.split8, &bind, &[&u, &v]);
            [y_tex.create_view(&Default::default()), u, v]
        } else {
            let y_codes = texture("cfa4-unpack-luma", w, h, wgpu::TextureFormat::R16Uint, staging_usage);
            let c_codes = texture("cfa4-unpack-chroma", cw, ch, wgpu::TextureFormat::Rg16Uint, staging_usage);
            copy(&mut encoder, &y_codes, luma_at, w, h);
            copy(&mut encoder, &c_codes, chroma_at, cw, ch);
            let mut params = [0u8; 16];
            params[0..4].copy_from_slice(&(16 - l.bits).to_le_bytes());
            params[4..8].copy_from_slice(&(-(l.bits as f32)).exp2().to_le_bytes());
            let uniform = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("cfa4-unpack16"),
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&uniform, 0, &params);
            let bind = |codes: &wgpu::Texture| {
                let view = codes.create_view(&Default::default());
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("cfa4-unpack16"),
                    layout: &self.bgl16,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                        wgpu::BindGroupEntry { binding: 1, resource: uniform.as_entire_binding() },
                    ],
                })
            };
            let r16 = wgpu::TextureFormat::R16Float;
            let yv = texture("cfa4-plane", w, h, r16, plane_usage).create_view(&Default::default());
            let u = texture("cfa4-plane", cw, ch, r16, plane_usage).create_view(&Default::default());
            let v = texture("cfa4-plane", cw, ch, r16, plane_usage).create_view(&Default::default());
            pass(&mut encoder, &self.luma16, &bind(&y_codes), &[&yv]);
            pass(&mut encoder, &self.split16, &bind(&c_codes), &[&u, &v]);
            [yv, u, v]
        };
        queue.submit([encoder.finish()]);
        let bytes = u64::from(w) * u64::from(h) * bps + u64::from(cw) * u64::from(ch) * 2 * bps;
        Planes { views, chroma: (cw, ch), bytes }
    }
}
