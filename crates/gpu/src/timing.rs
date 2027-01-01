//! Timestamp queries around compute passes (`perf.stats`, `gpuKernels`). Only when asked for and
//! only on an adapter with `TIMESTAMP_QUERY`; otherwise every call here does nothing.

use cfa4_render::kernel_times;

/// The two timestamps of one compute pass.
pub(crate) struct KernelTimer {
    set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    read: wgpu::Buffer,
}

const BYTES: u64 = 2 * wgpu::QUERY_SIZE as u64;

impl KernelTimer {
    pub(crate) fn new(device: &wgpu::Device) -> Option<Self> {
        if !kernel_times::enabled() || !device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            return None;
        }
        let set = device.create_query_set(&wgpu::QuerySetDescriptor { label: Some("kernel-time"), ty: wgpu::QueryType::Timestamp, count: 2 });
        let buffer = |usage| device.create_buffer(&wgpu::BufferDescriptor { label: Some("kernel-time"), size: BYTES, usage, mapped_at_creation: false });
        Some(Self {
            set,
            resolve: buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            read: buffer(wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ),
        })
    }

    pub(crate) fn writes(&self) -> wgpu::ComputePassTimestampWrites<'_> {
        wgpu::ComputePassTimestampWrites { query_set: &self.set, beginning_of_pass_write_index: Some(0), end_of_pass_write_index: Some(1) }
    }

    /// Call after the pass ended, on its encoder.
    pub(crate) fn resolve(&self, enc: &mut wgpu::CommandEncoder) {
        enc.resolve_query_set(&self.set, 0..2, &self.resolve, 0);
        enc.copy_buffer_to_buffer(&self.resolve, 0, &self.read, 0, BYTES);
    }

    /// Call after the encoder was submitted; the time is recorded when the device is next polled.
    pub(crate) fn submitted(self, queue: &wgpu::Queue, kernel: &'static str) {
        let period = f64::from(queue.get_timestamp_period());
        let read = self.read.clone();
        self.read.slice(..).map_async(wgpu::MapMode::Read, move |mapped| {
            if mapped.is_err() {
                return;
            }
            if let Ok(data) = read.slice(..).get_mapped_range() {
                let mut stamps = data.as_chunks::<8>().0.iter().map(|b| u64::from_le_bytes(*b));
                if let (Some(begin), Some(end)) = (stamps.next(), stamps.next())
                    && let Some(ticks) = end.checked_sub(begin)
                {
                    kernel_times::record(kernel, ticks as f64 * period / 1e6);
                }
            }
            read.unmap();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pass_is_timed_where_the_adapter_can() {
        let instance = wgpu::Instance::default();
        let Ok(adapter) = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())) else { return };
        if !adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            return;
        }
        let descriptor = wgpu::DeviceDescriptor { required_features: wgpu::Features::TIMESTAMP_QUERY, ..Default::default() };
        let Ok((device, queue)) = pollster::block_on(adapter.request_device(&descriptor)) else { return };
        kernel_times::enable();
        let Some(timer) = KernelTimer::new(&device) else { panic!("timing is on and the feature is there") };
        let mut enc = device.create_command_encoder(&Default::default());
        drop(enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: None, timestamp_writes: Some(timer.writes()) }));
        timer.resolve(&mut enc);
        queue.submit([enc.finish()]);
        timer.submitted(&queue, "timing-test");
        assert!(device.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(std::time::Duration::from_secs(8)) }).is_ok());
        assert_eq!(kernel_times::snapshot().get("timing-test").map(|t| t.runs), Some(1));
    }
}
