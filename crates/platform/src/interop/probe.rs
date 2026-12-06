//! The GPU-interop feasibility probe (CFA4-GPU-INTEROP-001 M0): does a decoded NVDEC picture reach
//! a wgpu buffer through a GPU-internal copy, bit for bit (B1), and does the driver map imported
//! Vulkan memory as a CUDA array the decoder could write into (B2)? `cfa4-cli gpu-interop-probe`.
use std::fmt::Write as _;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cfa4_codecs::VideoDecoder;

use super::cuda::Cuda;
use super::vulkan;
use crate::nvdec::ffi::{CUDA_ARRAY3D_DESCRIPTOR, CUDA_ARRAY3D_SURFACE_LDST, CUDA_ARRAY3D_VIDEO_ENCODE_DECODE};
use crate::nvenc::device::Device;

/// wgpu's `COPY_BYTES_PER_ROW_ALIGNMENT`: a buffer row pitch a later buffer → texture copy takes.
const ROW_ALIGNMENT: usize = 256;
pub const MAX_FRAMES: usize = 16;

/// The probe's result: the Markdown report and whether B1 worked (every picture bit-identical).
pub struct Outcome {
    pub report: String,
    pub b1: bool,
}

fn hex(uuid: &[u8; 16]) -> String {
    let h: String = uuid.iter().map(|b| format!("{b:02x}")).collect();
    format!("GPU-{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

/// Byte layout of one picture in the shared buffer: luma rows, then interleaved chroma rows, each
/// row `pitch` bytes (of which `row` carry samples).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub row: usize,
    pub pitch: usize,
    pub rows: usize,
    pub frame: usize,
}

impl Layout {
    pub fn new(coded: (u32, u32), bits: u32) -> Result<Self, String> {
        if coded.0 == 0 || coded.1 == 0 || !coded.1.is_multiple_of(2) || !matches!(bits, 8 | 10) {
            return Err("invalid picture size or bit depth".into());
        }
        let row = (coded.0 as usize).checked_mul(if bits == 10 { 2 } else { 1 }).ok_or("row size overflows")?;
        let pitch = row.checked_next_multiple_of(ROW_ALIGNMENT).ok_or("row pitch overflows")?;
        let rows = coded.1 as usize;
        let frame = pitch.checked_mul(rows + rows / 2).ok_or("picture size overflows")?;
        Ok(Self { row, pitch, rows, frame })
    }
}

#[derive(Default)]
struct Taps {
    layout: Option<Layout>,
    expected: Vec<Vec<u8>>,
    device_copy: Duration,
    host_copy: Duration,
}

/// Run the probe on the first video track of an MP4 / MOV (H.264 8-bit or HEVC 8/10-bit),
/// checking `frames` pictures (1..=16).
pub fn run(path: &Path, frames: usize) -> Result<Outcome, String> {
    let frames = frames.clamp(1, MAX_FRAMES);
    let mut r = String::new();
    let _ = writeln!(r, "# GPU interop probe (CFA4-GPU-INTEROP-001 M0)\n");
    let _ = writeln!(r, "- File: `{}`; pictures checked: {frames}", path.display());

    let (cuda, _cuda_library) = Cuda::load()?;
    let devices = cuda.devices()?;
    let _ = writeln!(r, "\n## CUDA devices\n\n| Ordinal | Name | UUID |\n|---|---|---|");
    for d in &devices {
        let _ = writeln!(r, "| {} | {} | `{}` |", d.ordinal, d.name, hex(&d.uuid));
    }
    // the NVDEC sessions use ordinal 0's primary context (`nvenc::device::Device`)
    let target = devices.first().ok_or("no CUDA device")?;
    let opened = vulkan::open_matching(target.uuid);
    let _ = writeln!(r, "\n## Vulkan adapters\n\n| Name | UUID | External memory (fd) | CUDA device 0 |\n|---|---|---|---|");
    for (name, id, external) in &opened.adapters {
        let id_text = id.as_ref().map_or("–".to_string(), |u| format!("`{}`", hex(u)));
        let same = if *id == Some(target.uuid) { "yes" } else { "no" };
        let _ = writeln!(r, "| {name} | {id_text} | {} | {same} |", if *external { "yes" } else { "no" });
    }
    let _ = writeln!(r, "\n## Steps\n");
    let Some((_adapter, device, queue)) = opened.device else {
        let why = opened.why.unwrap_or_else(|| "no device".into());
        let _ = writeln!(r, "1. Vulkan device on CUDA device 0's GPU: **failed** – {why}\n\n**B1: not possible on this machine.**");
        return Ok(Outcome { report: r, b1: false });
    };
    let _ = writeln!(r, "1. Vulkan device on CUDA device 0's GPU ({}) with `VULKAN_EXTERNAL_MEMORY_FD`: ok", target.name);

    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mp4 = cfa4_isobmff::open(file.try_clone().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let track = mp4.track_of_kind(cfa4_isobmff::TrackKind::Video).ok_or("no video track")?;
    let entry = mp4.tracks[track].entries.first().ok_or("the video track has no sample entry")?;
    let info = cfa4_codecs::hw::NalStreamInfo::from_entry(entry).ok_or("not an H.264 / HEVC track")?.map_err(|e| e.to_string())?;
    // the driver may round the coded size up (less than 64 samples; 1080 comes back as 1088): give
    // every picture a slot that holds that, and take the real layout from the first picture
    let round = |n: u32| n.checked_next_multiple_of(64).ok_or("picture size overflows");
    let slot = Layout::new((round(info.coded.0)?, round(info.coded.1)?), info.bit_depth_luma)?.frame;
    // the probe compares pitch-linear pictures: CUDA-array output never maps them
    crate::nvdec::opaque::set_enabled(false);
    let mut decoder = crate::nvdec::NvDecoder::new(info.clone())?;
    let _ = writeln!(r, "2. NVDEC decoder: ok ({}x{} coded, {} bits; {slot} bytes per picture slot)", info.coded.0, info.coded.1, info.bit_depth_luma);

    // CUDA calls below need the primary context current; the decoder pushes the same one. Kept
    // current to the end, so the imported memory is released with it on every return (locals
    // drop in reverse order: mapped buffer, external memory, then the wgpu buffer).
    let context = Device::new()?;
    let _current = context.push_current()?;
    let total = (slot as u64).checked_mul(frames as u64).ok_or("buffer size overflows")?;
    let exported = vulkan::export_buffer(&device, total)?;
    let _ = writeln!(r, "3. Exportable Vulkan buffer: ok ({total} bytes, allocation {})", exported.allocation);
    let external = match cuda.import(exported.fd, exported.allocation) {
        Ok(e) => e,
        Err(e) => {
            let _ = writeln!(r, "4. CUDA import of the Vulkan memory: **failed** – {e}\n\n**B1: not possible.**");
            return Ok(Outcome { report: r, b1: false });
        }
    };
    let mapped = match external.mapped_buffer(total) {
        Ok(m) => m,
        Err(e) => {
            let _ = writeln!(r, "4. CUDA import of the Vulkan memory: **failed** – {e}\n\n**B1: not possible.**");
            return Ok(Outcome { report: r, b1: false });
        }
    };
    let _ = writeln!(r, "4. CUDA import of the Vulkan memory (`cuImportExternalMemory`, mapped buffer): ok");

    let taps = Arc::new(Mutex::new(Taps::default()));
    let shared = Arc::clone(&taps);
    let base = mapped.address;
    decoder.set_device_tap(Some(Box::new(move |address, pitch, coded, bits| {
        let mut t = shared.lock().map_err(|_| "probe state poisoned")?;
        let index = t.expected.len();
        if index >= frames {
            return Ok(());
        }
        let layout = Layout::new(coded, bits)?;
        if layout.frame > slot || t.layout.is_some_and(|l| l != layout) {
            return Err("the picture does not fit its slot, or its size changed".into());
        }
        t.layout = Some(layout);
        let pitch = pitch as usize;
        let chroma_src = address + (pitch * layout.rows) as u64;
        let dst = base + (index * slot) as u64;
        let chroma_dst = dst + (layout.pitch * layout.rows) as u64;
        cuda.synchronize()?;
        let start = Instant::now();
        cuda.copy_device(address, pitch, dst, layout.pitch, layout.row, layout.rows)?;
        cuda.copy_device(chroma_src, pitch, chroma_dst, layout.pitch, layout.row, layout.rows / 2)?;
        cuda.synchronize()?;
        t.device_copy += start.elapsed();
        // what today's path copies to the host: the reference for the comparison
        let mut host = vec![0u8; layout.row * (layout.rows + layout.rows / 2)];
        let (luma, chroma) = host.split_at_mut(layout.row * layout.rows);
        let start = Instant::now();
        cuda.copy_to_host(address, pitch, luma, layout.row, layout.rows)?;
        cuda.copy_to_host(chroma_src, pitch, chroma, layout.row, layout.rows / 2)?;
        t.host_copy += start.elapsed();
        t.expected.push(host);
        Ok(())
    })));
    let mut decoded = 0usize;
    let mut decode_error = None;
    for (i, sample) in mp4.tracks[track].samples.iter().enumerate() {
        if taps.lock().map(|t| t.expected.len()).unwrap_or(frames) >= frames {
            break;
        }
        let data = mp4.read_sample(&file, track, i).map_err(|e| e.to_string())?;
        match decoder.decode(&data, sample.pts) {
            Ok(out) => decoded += out.len(),
            Err(e) => {
                decode_error = Some(e.to_string());
                break;
            }
        }
    }
    if decode_error.is_none() {
        decoded += decoder.flush().len();
    }
    decoder.set_device_tap(None);
    let t = std::mem::take(&mut *taps.lock().map_err(|_| "probe state poisoned")?);
    if let Some(e) = decode_error {
        let _ = writeln!(r, "5. Decoding with the GPU-internal copy: **failed** – {e}");
    }
    let copied = t.expected.len();
    let _ = writeln!(r, "5. Decoded {decoded} pictures; {copied} copied device → device into the shared buffer");
    if let Some(l) = t.layout {
        let _ = writeln!(r, "   (mapped surface {} rows of {} sample bytes; shared buffer rows padded to {} bytes)", l.rows, l.row, l.pitch);
    }

    cuda.synchronize()?;
    let back = vulkan::read_back(&device, &queue, &exported.buffer, total)?;
    let mut identical = 0;
    let layout = t.layout.unwrap_or(Layout { row: 0, pitch: 0, rows: 0, frame: 0 });
    for (i, expected) in t.expected.iter().enumerate() {
        let frame = &back[i * slot..i * slot + layout.frame];
        let same = (0..layout.rows + layout.rows / 2)
            .all(|y| frame[y * layout.pitch..y * layout.pitch + layout.row] == expected[y * layout.row..(y + 1) * layout.row]);
        identical += usize::from(same);
    }
    let b1 = copied == frames && identical == copied;
    let _ = writeln!(r, "6. wgpu reads the shared buffer back: {identical} of {copied} pictures bit-identical with the host copy");
    if copied > 0 {
        let per = |d: Duration| d.as_secs_f64() * 1000.0 / copied as f64;
        let _ =
            writeln!(r, "7. Copy time per picture: device → device {:.3} ms, device → host (today's readback) {:.3} ms", per(t.device_copy), per(t.host_copy));
    }

    // B2: imported memory as the decoder's CUDA array
    let desc = CUDA_ARRAY3D_DESCRIPTOR {
        Width: info.coded.0 as usize,
        Height: info.coded.1 as usize,
        Depth: 0,
        Format: crate::nvdec::opaque::array_format(info.bit_depth_luma),
        NumChannels: 3,
        Flags: CUDA_ARRAY3D_SURFACE_LDST | CUDA_ARRAY3D_VIDEO_ENCODE_DECODE,
    };
    let b2 = external.try_mapped_array(desc);
    drop(mapped);
    drop(external);
    let _ = match &b2 {
        Ok(()) => writeln!(r, "8. B2: the driver maps the imported memory as an NV12 / P016 CUDA array with `CUDA_ARRAY3D_VIDEO_ENCODE_DECODE`: yes"),
        Err(e) => writeln!(r, "8. B2: the driver maps the imported memory as an NV12 / P016 CUDA array with `CUDA_ARRAY3D_VIDEO_ENCODE_DECODE`: no – {e}"),
    };
    let _ =
        writeln!(r, "\n**B1: {}.** **B2 (array mapping): {}.**", if b1 { "works" } else { "does not work" }, if b2.is_ok() { "accepted" } else { "refused" });
    Ok(Outcome { report: r, b1 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts_align_rows_for_texture_copies() {
        let l = Layout::new((1920, 1088), 8).unwrap();
        assert_eq!((l.row, l.pitch, l.rows), (1920, 2048, 1088));
        assert_eq!(l.frame, 2048 * (1088 + 544));
        let l = Layout::new((3840, 2160), 10).unwrap();
        assert_eq!((l.row, l.pitch), (7680, 7680));
        assert!(Layout::new((1920, 1081), 8).is_err());
        assert!(Layout::new((1920, 1080), 12).is_err());
        assert!(Layout::new((0, 1080), 8).is_err());
    }

    #[test]
    fn uuids_print_like_nvidia_smi() {
        let u = [0x1f, 0x15, 0x69, 0x3b, 0x27, 0xaa, 0xd2, 0x3b, 0x22, 0x0f, 0x04, 0xaa, 0x3b, 0xab, 0x49, 0x2f];
        assert_eq!(hex(&u), "GPU-1f15693b-27aa-d23b-220f-04aa3bab492f");
    }
}
