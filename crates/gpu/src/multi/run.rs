//! The devices' side of a run. A fault of the secondary device moves the work to the primary and
//! says why; a fault of the primary, a cancellation, a timeout or a failed verification ends the
//! run.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use super::{Job, Outcome, Strategy, invalid};
use crate::transfer::{Control, GpuTransfer, HostStaging, TransferDevice, TransferError, TransferRequest, read_back};

/// Rows of one submission: short ones, so a GPU that drives a display stays responsive.
const BLOCK_ROWS: u32 = 128;

/// The deadline and cancel flag of one run.
struct Budget<'a> {
    control: &'a Control,
    deadline: Instant,
}

impl Budget<'_> {
    fn check(&self) -> Result<(), TransferError> {
        if self.control.cancel.load(Ordering::SeqCst) {
            Err(TransferError::Cancelled)
        } else if Instant::now() >= self.deadline {
            Err(TransferError::Timeout)
        } else {
            Ok(())
        }
    }

    fn left(&self) -> Duration {
        self.deadline.saturating_duration_since(Instant::now())
    }
}

/// `f` with the device held, its faults reported and a panic turned into an error.
fn guarded<T>(on: &TransferDevice, f: impl FnOnce() -> Result<T, TransferError>) -> Result<T, TransferError> {
    let _held = on.hold();
    on.take_fault();
    on.check()?;
    let result = catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| {
        on.exclude("a computation panicked");
        Err(TransferError::Backend("the computation panicked".into()))
    });
    // a fault the device reported explains the failure better than what followed from it
    on.take_fault().map_or(result, Err)
}

fn storage(on: &TransferDevice, bytes: u64) -> wgpu::Buffer {
    on.device().create_buffer(&wgpu::BufferDescriptor {
        label: Some("cfa4 multi"),
        size: bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn upload(on: &TransferDevice, buffer: &wgpu::Buffer, offset: u64, values: &[f32]) {
    let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
    on.queue().write_buffer(buffer, offset, &bytes);
}

fn entry(binding: u32, buffer: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry { binding, resource: buffer.as_entire_binding() }
}

fn matrix_bytes(rows: u32, n: u32) -> u64 {
    u64::from(rows) * u64::from(n) * 4
}

/// `input` (`rows × n`, in `buffer`) through every matrix of `weights`; the buffer with the result.
fn chain(on: &TransferDevice, mut buffer: wgpu::Buffer, rows: u32, n: u32, weights: &[Vec<f32>], budget: &Budget<'_>) -> Result<wgpu::Buffer, TransferError> {
    let device = on.device();
    let shader = device.create_shader_module(wgpu::include_wgsl!("matmul.wgsl"));
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("cfa4 matmul"),
        layout: None,
        module: &shader,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let params = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("cfa4 multi params"),
        size: 16,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let weight = storage(on, matrix_bytes(n, n));
    let mut output = storage(on, matrix_bytes(rows, n));
    on.check()?;
    for matrix in weights {
        upload(on, &weight, 0, matrix);
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[entry(0, &params), entry(1, &buffer), entry(2, &weight), entry(3, &output)],
        });
        let mut first = 0;
        while first < rows {
            budget.check()?;
            let count = BLOCK_ROWS.min(rows - first);
            let values: Vec<u8> = [n, first, count, 0].iter().flat_map(|v| v.to_le_bytes()).collect();
            on.queue().write_buffer(&params, 0, &values);
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("cfa4 matmul") });
            {
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, &bind, &[]);
                pass.dispatch_workgroups((count * n).div_ceil(64), 1, 1);
            }
            let submission = on.queue().submit([encoder.finish()]);
            on.check()?;
            match device.poll(wgpu::PollType::Wait { submission_index: Some(submission), timeout: Some(budget.left()) }) {
                Ok(_) => {}
                Err(wgpu::PollError::Timeout) => return Err(TransferError::Timeout),
                Err(e) => return Err(TransferError::Backend(format!("waiting for the GPU: {e}"))),
            }
            first += count;
        }
        std::mem::swap(&mut buffer, &mut output);
    }
    Ok(buffer)
}

/// Rows `rows` of `X` through `weights` on one device.
fn part(on: &TransferDevice, job: &Job, first_row: u32, rows: u32, weights: &[Vec<f32>], budget: &Budget<'_>) -> Result<wgpu::Buffer, TransferError> {
    guarded(on, || {
        let n = job.n as usize;
        let from = first_row as usize * n;
        let values = job.x.get(from..from + rows as usize * n).ok_or_else(|| invalid("rows outside the matrix"))?;
        let input = storage(on, matrix_bytes(rows, job.n));
        upload(on, &input, 0, values);
        chain(on, input, rows, job.n, weights, budget)
    })
}

fn download(on: &TransferDevice, buffer: &wgpu::Buffer, budget: &Budget<'_>) -> Result<Vec<f32>, TransferError> {
    guarded(on, || {
        budget.check()?;
        let bytes = read_back(on, buffer, 0, buffer.size(), budget.deadline)?;
        Ok(bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect())
    })
}

/// Copy the whole of `src` (on `from`) to `dst` (on `to`) at `offset`.
fn send(
    from: &Arc<TransferDevice>,
    src: &wgpu::Buffer,
    to: &Arc<TransferDevice>,
    dst: &wgpu::Buffer,
    offset: u64,
    budget: &Budget<'_>,
) -> Result<Duration, TransferError> {
    budget.check()?;
    let control = Control { cancel: budget.control.cancel.clone(), timeout: budget.left() };
    let request = TransferRequest { src, src_offset: 0, dst, dst_offset: offset, len: src.size() };
    Ok(HostStaging::new(from.clone(), to.clone()).copy(&request, &control)?.elapsed)
}

/// Whether the primary may take over after this error.
fn can_fall_back(error: &TransferError) -> bool {
    !matches!(error, TransferError::Cancelled | TransferError::Timeout | TransferError::Integrity { .. })
}

fn budget(control: &Control) -> Result<Budget<'_>, TransferError> {
    let deadline = Instant::now().checked_add(control.timeout).ok_or_else(|| invalid("the timeout is too long"))?;
    Ok(Budget { control, deadline })
}

fn alone(on: &TransferDevice, job: &Job, budget: &Budget<'_>) -> Result<Vec<f32>, TransferError> {
    budget.check()?;
    let buffer = part(on, job, 0, job.n, &job.weights, budget)?;
    download(on, &buffer, budget)
}

/// The job on one GPU: the reference a shared run is compared with.
pub fn single(job: &Job, on: &TransferDevice, control: &Control) -> Result<Outcome, TransferError> {
    let started = Instant::now();
    let result = alone(on, job, &budget(control)?)?;
    Ok(Outcome { result, devices: 1, fallback: None, transfer: Duration::ZERO, elapsed: started.elapsed() })
}

/// The job shared between `primary` and `secondary`; the result ends on the primary.
pub fn run(job: &Job, strategy: Strategy, primary: &Arc<TransferDevice>, secondary: &Arc<TransferDevice>, control: &Control) -> Result<Outcome, TransferError> {
    if Arc::ptr_eq(primary, secondary) {
        return Err(invalid("the two devices are the same"));
    }
    let started = Instant::now();
    let budget = budget(control)?;
    budget.check()?;
    // the reason when the job cannot be shared at all
    let unshared = match strategy {
        Strategy::Split { primary_percent } => {
            if !(1..=99).contains(&primary_percent) {
                return Err(invalid("the primary's share must be 1 to 99 percent"));
            }
            (job.n < 2).then_some("a single row cannot be split")
        }
        Strategy::Pipeline { first_layers } => {
            if job.layers() >= 2 && !(1..job.layers()).contains(&first_layers) {
                return Err(invalid("both devices need at least one layer"));
            }
            (job.layers() < 2).then_some("a single layer cannot be a pipeline")
        }
    };
    let why = match unshared {
        Some(why) => why.to_owned(),
        None => {
            let shared = match strategy {
                Strategy::Split { primary_percent } => split(job, primary_percent, primary, secondary, &budget),
                Strategy::Pipeline { first_layers } => pipeline(job, first_layers, primary, secondary, &budget),
            };
            match shared {
                Ok((result, transfer)) => return Ok(Outcome { result, devices: 2, fallback: None, transfer, elapsed: started.elapsed() }),
                Err(e) if can_fall_back(&e) => e.to_string(),
                Err(e) => return Err(e),
            }
        }
    };
    // an error of the primary shows up again here and ends the run
    let result = alone(primary, job, &budget)?;
    Ok(Outcome { result, devices: 1, fallback: Some(why), transfer: Duration::ZERO, elapsed: started.elapsed() })
}

fn split(
    job: &Job,
    percent: u32,
    primary: &Arc<TransferDevice>,
    secondary: &Arc<TransferDevice>,
    budget: &Budget<'_>,
) -> Result<(Vec<f32>, Duration), TransferError> {
    let mine = (job.n * percent / 100).clamp(1, job.n - 1);
    let theirs = job.n - mine;
    let (first, second) = std::thread::scope(|scope| {
        let other = scope.spawn(|| part(secondary, job, mine, theirs, &job.weights, budget));
        let first = part(primary, job, 0, mine, &job.weights, budget);
        let second = other.join().unwrap_or_else(|_| Err(TransferError::Backend("the secondary's thread panicked".into())));
        (first, second)
    });
    let (first, second) = (first?, second?);
    let all = guarded(primary, || {
        let all = storage(primary, matrix_bytes(job.n, job.n));
        let mut encoder = primary.device().create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(&first, 0, &all, 0, first.size());
        primary.queue().submit([encoder.finish()]);
        Ok(all)
    })?;
    let transfer = send(secondary, &second, primary, &all, matrix_bytes(mine, job.n), budget)?;
    Ok((download(primary, &all, budget)?, transfer))
}

fn pipeline(
    job: &Job,
    first_layers: u32,
    primary: &Arc<TransferDevice>,
    secondary: &Arc<TransferDevice>,
    budget: &Budget<'_>,
) -> Result<(Vec<f32>, Duration), TransferError> {
    let at = first_layers as usize;
    let (head, tail) = job.weights.split_at_checked(at).ok_or_else(|| invalid("more layers than the job has"))?;
    let middle = part(primary, job, 0, job.n, head, budget)?;
    let arrived = guarded(secondary, || Ok(storage(secondary, middle.size())))?;
    let mut transfer = send(primary, &middle, secondary, &arrived, 0, budget)?;
    let last = guarded(secondary, || chain(secondary, arrived, job.n, job.n, tail, budget))?;
    let home = guarded(primary, || Ok(storage(primary, last.size())))?;
    transfer += send(secondary, &last, primary, &home, 0, budget)?;
    Ok((download(primary, &home, budget)?, transfer))
}
