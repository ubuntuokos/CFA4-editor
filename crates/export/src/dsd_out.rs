//! DSD (DSF): the sequence mix at 88.2 kHz through CFA4's 5th-order sigma-delta modulator
//! (`cfa4-dsd`) at DSD64 or DSD128, written as a DSF file (Sony DSF 1.01) while it is modulated:
//! the sample count is known up front, so the header comes first and the blocks stream after it.
//! Levels follow the SACD convention (PCM full scale is 50 % modulation).

use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use cfa4_dsd::{dsf, modulate};
use cfa4_project::{ItemId, Project};
use cfa4_render::SourceProvider;
use cfa4_time::TimeRange;

use crate::audio_out::AudioOut;
use crate::settings::{DSD_PCM_RATE, dsd_multiple};
use crate::{ExportError, ExportSettings, Out, Progress, Result};

/// Modulate the mix of `range` to `settings.path`; returns (bytes written, PCM frames per channel).
pub(crate) fn export(
    project: &Arc<Project>,
    seq: ItemId,
    settings: &ExportSettings,
    range: TimeRange,
    sources: &dyn SourceProvider,
    progress: &Progress,
) -> Result<(u64, u64)> {
    let cancelled = || progress.cancel.load(Ordering::Relaxed);
    let mut a = AudioOut::new(project.clone(), seq, settings, range)?;
    if a.sr != DSD_PCM_RATE {
        return Err(ExportError::Unsupported(format!("DSD: the modulator takes {DSD_PCM_RATE} Hz, not {} Hz", a.sr)));
    }
    let rate = dsd_multiple(settings.audio.dsd) * 44_100;
    let unsupported = |e: cfa4_dsd::Error| ExportError::Unsupported(format!("DSD: {e}"));
    let mut enc = modulate::Encoder::new(a.channels, a.sr, rate).map_err(unsupported)?;
    let frames = a.remaining();
    if frames == 0 {
        return Err(ExportError::Unsupported("DSD: the export range is shorter than one audio sample".into()));
    }
    let bits = frames.saturating_mul(u64::from(rate / a.sr));
    let head = dsf::header(a.channels, rate, bits).map_err(unsupported)?;
    let chunk = i64::from(a.sr);
    if !settings.part_of_batch {
        progress.total.store(frames.div_ceil(chunk as u64).max(1), Ordering::Relaxed);
        progress.set_status(format!("Exporting audio ({})", settings.format.label()));
    }
    a.measure(settings, sources, &cancelled)?;
    *progress.loudness.lock().unwrap_or_else(|e| e.into_inner()) = a.loudness;

    let io = |e: std::io::Error| ExportError::Io(e.to_string());
    let mut out = Out::create(settings)?;
    out.write_all(&head).map_err(io)?;
    let mut blocks = dsf::BlockWriter::new(a.channels);
    loop {
        progress.wait_while_paused();
        if cancelled() {
            return Err(ExportError::Cancelled);
        }
        let Some(planar) = a.pull(a.out.saturating_add(chunk), sources) else { break };
        out.write_all(&blocks.push(&enc.push(&planar))).map_err(io)?;
        if !settings.part_of_batch {
            progress.done.fetch_add(1, Ordering::Relaxed);
        }
    }
    out.write_all(&blocks.push(&enc.finish())).map_err(io)?;
    out.write_all(&blocks.finish()).map_err(io)?;
    if enc.bits_written() != bits {
        return Err(ExportError::Encode(format!("DSD: wrote {} of {bits} bits", enc.bits_written())));
    }
    let resets = enc.stats().resets;
    if resets > 0 {
        progress.set_status(format!("DSD: the modulator was reset {resets} times (overloaded input)"));
    }
    let n = out.finish(settings)?;
    if settings.part_of_batch {
        progress.done.store(1, Ordering::Relaxed);
    }
    Ok((n, frames))
}
