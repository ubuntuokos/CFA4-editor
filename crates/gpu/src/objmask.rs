//! GPU coverage of a tracked object's raster mask (Object Mask plan, OM-A6), the counterpart of
//! [`cfa4_render::mask::object_coverage`]: same inputs, same result within float rounding.
//!
//! The distance transform is exact inside the band where the coverage is not saturated
//! (|signed distance| ≤ |expansion| + feather/2 + 2), which is all the falloff needs; beyond it
//! the value is clamped on both paths. Returns `None` for the inputs the CPU path refuses and for
//! sizes that exceed the device's buffer limits, so the caller falls back to the CPU.

use cfa4_render::mask::ObjectRaster;

pub struct GpuObjectMask {
    device: wgpu::Device,
    queue: wgpu::Queue,
    bgl: wgpu::BindGroupLayout,
    resample: wgpu::ComputePipeline,
    column: wgpu::ComputePipeline,
    row: wgpu::ComputePipeline,
}

fn storage(binding: u32, read_only: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only }, has_dynamic_offset: false, min_binding_size: None },
        count: None,
    }
}

impl GpuObjectMask {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cfa4-objmask"),
            source: wgpu::ShaderSource::Wgsl(include_str!("objmask.wgsl").into()),
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("objmask"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                storage(1, true),
                storage(2, false),
                storage(3, false),
                storage(4, false),
                storage(5, false),
            ],
        });
        let pl =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("objmask"), bind_group_layouts: &[Some(&bgl)], immediate_size: 0 });
        let pipe = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&pl),
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        GpuObjectMask { device: device.clone(), queue: queue.clone(), resample: pipe("resample"), column: pipe("column"), row: pipe("row"), bgl }
    }

    pub fn coverage(&self, o: &ObjectRaster<'_>, w: usize, h: usize) -> Option<Vec<f32>> {
        use wgpu::util::DeviceExt;
        const MAX_PIXELS: usize = 1 << 27;
        let src_len = o.src_w.checked_mul(o.src_h)?;
        let n = w.checked_mul(h)?;
        if src_len == 0 || n == 0 || src_len != o.src.len() || src_len > MAX_PIXELS || n > MAX_PIXELS {
            return None;
        }
        // the shader's index maths is 32-bit
        let wide = |a: usize, b: usize| a.checked_mul(2)?.checked_add(1)?.checked_mul(b).filter(|v| *v <= u32::MAX as usize);
        wide(w, o.src_w)?;
        wide(h, o.src_h)?;
        let d = &self.device;
        let limit = d.limits().max_storage_buffer_binding_size.min(d.limits().max_buffer_size);
        let cov_size = (n as u64).checked_mul(4)?;
        let src_words = src_len.div_ceil(4);
        if cov_size > limit || (src_words as u64) * 4 > limit {
            return None;
        }
        let feather = if o.feather.is_finite() { o.feather.max(0.0) } else { 0.0 };
        let expansion = if o.expansion.is_finite() { o.expansion } else { 0.0 };
        let opacity = if o.opacity.is_finite() { o.opacity.clamp(0.0, 1.0) } else { 1.0 };
        let band = expansion.abs() + feather.max(1.0) * 0.5 + 1.0;
        // the CPU clamps the signed distance to ±(band + 1); one more for the half-pixel offset
        let radius = (band + 3.0).ceil().min(65_536.0) as u32;
        let mut params = Vec::with_capacity(48);
        for v in [w as u32, h as u32, o.src_w as u32, o.src_h as u32, radius, u32::from(o.inverted)] {
            params.extend_from_slice(&v.to_le_bytes());
        }
        for v in [feather, expansion, opacity] {
            params.extend_from_slice(&v.to_le_bytes());
        }
        params.extend_from_slice(&[0u8; 12]);
        let mut words = vec![0u32; src_words];
        for (i, b) in o.src.iter().enumerate() {
            if let Some(wd) = words.get_mut(i / 4) {
                *wd |= u32::from(*b) << ((i % 4) * 8);
            }
        }
        let wbytes: Vec<u8> = words.iter().flat_map(|v| v.to_le_bytes()).collect();
        let init = |label: &str, contents: &[u8], usage| d.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents, usage });
        let ub = init("objmask-params", &params, wgpu::BufferUsages::UNIFORM);
        let sb = init("objmask-src", &wbytes, wgpu::BufferUsages::STORAGE);
        let work = |label: &str, copy_src: bool| {
            d.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: cov_size,
                usage: wgpu::BufferUsages::STORAGE | if copy_src { wgpu::BufferUsages::COPY_SRC } else { wgpu::BufferUsages::empty() },
                mapped_at_creation: false,
            })
        };
        let (inside, to_out, to_in, cov) = (work("inside", false), work("to-out", false), work("to-in", false), work("cov", true));
        let bg = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("objmask"),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ub.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: sb.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: inside.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: to_out.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: to_in.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 5, resource: cov.as_entire_binding() },
            ],
        });
        let read = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("objmask-read"),
            size: cov_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = d.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("objmask") });
        let mut timers = Vec::new();
        for pipeline in [&self.resample, &self.column, &self.row] {
            let timer = crate::timing::KernelTimer::new(d);
            {
                let mut pass =
                    enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("objmask"), timestamp_writes: timer.as_ref().map(|t| t.writes()) });
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &bg, &[]);
                pass.dispatch_workgroups((w as u32).div_ceil(8), (h as u32).div_ceil(8), 1);
            }
            if let Some(t) = timer {
                t.resolve(&mut enc);
                timers.push(t);
            }
        }
        enc.copy_buffer_to_buffer(&cov, 0, &read, 0, cov_size);
        self.queue.submit([enc.finish()]);
        for t in timers {
            t.submitted(&self.queue, "objmask");
        }
        let slice = read.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        d.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(std::time::Duration::from_secs(8)) }).ok()?;
        rx.recv().ok()?.ok()?;
        let data = slice.get_mapped_range().ok()?;
        let v = data.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        drop(data);
        read.unmap();
        Some(v)
    }
}
