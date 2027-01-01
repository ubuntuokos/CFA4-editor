//! The monitor assist views (CFA4-PROFESSIONAL-COLOR-SUITE-001 C1) on the GPU: monitoring LUT,
//! false colour and zebra over an SDR monitor frame, the counterpart of
//! [`cfa4_render::assist::apply_rgba8`]. Tested for parity with the CPU pass, which stays the
//! reference and the fallback (and draws the HDR and gamut views, which need linear light).

use cfa4_color::Lut;
use cfa4_render::assist::{Assist, ZONE_COLORS};

/// Uniform block size of `Params` in `assist.wgsl`.
const PARAMS_BYTES: usize = 8 * 4 + 4 * 16 + 2 * 16 + 16 + 9 * 16;

pub struct GpuAssist {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::ComputePipeline,
    bgl: wgpu::BindGroupLayout,
}

fn entry(binding: u32, ty: wgpu::BufferBindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
        count: None,
    }
}

fn params(assist: &Assist, lut: Option<&Lut>, count: u32, width: u32) -> Vec<u8> {
    let shaper = lut.and_then(|l| l.shaper.as_ref());
    let cube = lut.and_then(|l| l.cube.as_ref());
    let flags = u32::from(assist.false_color) | (u32::from(assist.zebra) << 1) | (u32::from(lut.is_some()) << 2);
    let mut out = Vec::with_capacity(PARAMS_BYTES);
    let u = |v: u32, out: &mut Vec<u8>| out.extend_from_slice(&v.to_le_bytes());
    for v in [count, width, flags, shaper.map_or(0, |s| s.data.len() as u32), cube.map_or(0, |c| c.size as u32), 0, 0, 0] {
        u(v, &mut out);
    }
    let f = |v: f32, out: &mut Vec<u8>| out.extend_from_slice(&v.to_le_bytes());
    let domains = [
        shaper.map_or([0.0; 3], |s| s.domain_min),
        shaper.map_or([1.0; 3], |s| s.domain_max),
        cube.map_or([0.0; 3], |c| c.domain_min),
        cube.map_or([1.0; 3], |c| c.domain_max),
    ];
    for d in domains {
        d.iter().chain(&[0.0]).for_each(|v| f(*v, &mut out));
    }
    assist.sdr.false_color.iter().for_each(|v| f(*v, &mut out));
    for v in [assist.sdr.zebra_low, assist.sdr.zebra_high, 0.0, 0.0] {
        f(v, &mut out);
    }
    for zone in ZONE_COLORS {
        let rgb = zone.unwrap_or_default();
        for v in [u32::from(rgb[0]), u32::from(rgb[1]), u32::from(rgb[2]), u32::from(zone.is_some())] {
            u(v, &mut out);
        }
    }
    out
}

impl GpuAssist {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cfa4-assist"),
            source: wgpu::ShaderSource::Wgsl(include_str!("assist.wgsl").into()),
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("assist"),
            entries: &[
                entry(0, wgpu::BufferBindingType::Uniform),
                entry(1, wgpu::BufferBindingType::Storage { read_only: true }),
                entry(2, wgpu::BufferBindingType::Storage { read_only: true }),
                entry(3, wgpu::BufferBindingType::Storage { read_only: false }),
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("assist"), bind_group_layouts: &[Some(&bgl)], immediate_size: 0 });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("assist"),
            layout: Some(&pl),
            module: &shader,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        GpuAssist { device: device.clone(), queue: queue.clone(), pipeline, bgl }
    }

    /// Apply the views to an SDR monitor frame (`w` pixels wide) in place. `false` leaves `px`
    /// untouched for the CPU pass: a frame or LUT over the device's limits, or a failed readback.
    pub fn apply_rgba8(&self, assist: &Assist, lut: Option<&Lut>, w: usize, px: &mut [u8]) -> bool {
        use wgpu::util::DeviceExt;
        let (Ok(width), Ok(count)) = (u32::try_from(w), u32::try_from(px.len() / 4)) else { return false };
        if width == 0 || count == 0 || !px.len().is_multiple_of(4) {
            return false;
        }
        // the 1D table, then the cube, each only if it has the entries its size says
        let shaper = lut.and_then(|l| l.shaper.as_ref());
        let cube = lut.and_then(|l| l.cube.as_ref());
        if shaper.is_some_and(|s| s.data.len() < 2) || cube.is_some_and(|c| c.size < 2 || c.size.checked_pow(3) != Some(c.data.len())) {
            return false;
        }
        let entries = shaper.map_or(0, |s| s.data.len()).saturating_add(cube.map_or(0, |c| c.data.len()));
        let limits = self.device.limits();
        let binding = limits.max_storage_buffer_binding_size;
        let size = px.len() as u64;
        if size > binding.min(limits.max_buffer_size) || (entries as u64).saturating_mul(16) > binding {
            return false;
        }
        let mut lut_bytes: Vec<u8> = shaper
            .into_iter()
            .flat_map(|s| s.data.iter())
            .chain(cube.into_iter().flat_map(|c| c.data.iter()))
            .flat_map(|c| [c[0], c[1], c[2], 0.0])
            .flat_map(f32::to_le_bytes)
            .collect();
        if lut_bytes.is_empty() {
            lut_bytes = vec![0; 16];
        }
        let d = &self.device;
        let init = |label, contents: &[u8], usage| d.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents, usage });
        let ub = init("assist-params", &params(assist, lut, count, width), wgpu::BufferUsages::UNIFORM);
        let lb = init("assist-lut", &lut_bytes, wgpu::BufferUsages::STORAGE);
        let sb = init("assist-src", px, wgpu::BufferUsages::STORAGE);
        let buffer = |label, usage| d.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false });
        let ob = buffer("assist-dst", wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
        let rb = buffer("assist-read", wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ);
        let bg = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("assist"),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ub.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: lb.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: sb.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: ob.as_entire_binding() },
            ],
        });
        let mut enc = d.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("assist") });
        let timer = crate::timing::KernelTimer::new(d);
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("assist"), timestamp_writes: timer.as_ref().map(|t| t.writes()) });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bg, &[]);
            let groups = count.div_ceil(64);
            pass.dispatch_workgroups(groups.min(65535), groups.div_ceil(65535), 1);
        }
        if let Some(t) = &timer {
            t.resolve(&mut enc);
        }
        enc.copy_buffer_to_buffer(&ob, 0, &rb, 0, size);
        self.queue.submit([enc.finish()]);
        if let Some(t) = timer {
            t.submitted(&self.queue, "assist");
        }
        let slice = rb.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        if d.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(std::time::Duration::from_secs(8)) }).is_err() {
            return false;
        }
        if !matches!(rx.recv(), Ok(Ok(()))) {
            return false;
        }
        let Ok(data) = slice.get_mapped_range() else { return false };
        let ok = data.len() == px.len();
        if ok {
            px.copy_from_slice(&data);
        }
        drop(data);
        rb.unmap();
        ok
    }
}

#[cfg(test)]
#[path = "assist_tests.rs"]
mod tests;
