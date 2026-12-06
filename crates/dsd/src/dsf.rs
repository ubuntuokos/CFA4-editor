//! DSF files (Sony "DSF File Format Specification", version 1.01).
//!
//! Layout, all integers little-endian:
//! - `DSD ` chunk: chunk size (u64, 28), total file size (u64), pointer to the ID3v2 metadata
//!   chunk (u64, 0 when there is none).
//! - `fmt ` chunk: chunk size (u64, 52), format version (u32, 1), format id (u32, 0 = raw DSD),
//!   channel type (u32), channel count (u32), sampling frequency (u32, bits per second),
//!   bits per sample (u32: 1 = least significant bit first, 8 = most significant bit first),
//!   sample count per channel (u64), block size per channel (u32, 4096), reserved (u32).
//! - `data` chunk: chunk size (u64, 12 + data), then blocks of `block size` bytes, one block
//!   per channel in turn; the last block of each channel is padded with zeros.

use crate::{C, Container, Dsd, Error, L, LFE, LS, MAX_CHANNELS, R, RS, Result, check_pcm_size, check_rate, known_layout_channels, to_known_layout};

/// The block size per channel every DSF writer uses.
pub const BLOCK: usize = 4096;

fn u32_at(b: &[u8], at: usize) -> Result<u32> {
    at.checked_add(4).and_then(|end| b.get(at..end)).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])).ok_or(Error::Invalid("truncated header"))
}

fn u64_at(b: &[u8], at: usize) -> Result<u64> {
    at.checked_add(8)
        .and_then(|end| b.get(at..end))
        .map(|s| u64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]))
        .ok_or(Error::Invalid("truncated header"))
}

/// DSF channel type → channel count (spec table): 1 mono, 2 stereo, 3 three channels (L R C),
/// 4 quad (L R Ls Rs), 5 four channels (L R C LFE), 6 five channels (L R C Ls Rs), 7 5.1.
fn channels_of_type(t: u32) -> Option<usize> {
    match t {
        1 => Some(1),
        2 => Some(2),
        3 => Some(3),
        4 | 5 => Some(4),
        6 => Some(5),
        7 => Some(6),
        _ => None,
    }
}

/// Speaker positions (WAV order) of a DSF channel type's channels, in file order.
fn positions_of_type(t: u32) -> Option<&'static [usize]> {
    match t {
        1 => Some(&[C]),
        2 => Some(&[L, R]),
        3 => Some(&[L, R, C]),
        4 => Some(&[L, R, LS, RS]),
        5 => Some(&[L, R, C, LFE]),
        6 => Some(&[L, R, C, LS, RS]),
        7 => Some(&[L, R, C, LFE, LS, RS]),
        _ => None,
    }
}

/// The DSF channel type for a channel count (the layouts in the WAV order CFA4 uses).
pub fn channel_type(channels: usize) -> Option<u32> {
    match channels {
        1 => Some(1),
        2 => Some(2),
        3 => Some(3),
        4 => Some(4),
        5 => Some(6),
        6 => Some(7),
        _ => None,
    }
}

/// Reads a DSF file.
pub fn read(b: &[u8]) -> Result<Dsd> {
    read_within(b, u64::MAX)
}

/// [`read`] with a limit on the decimated PCM ([`crate::read_within`]).
pub fn read_within(b: &[u8], max_pcm_samples: u64) -> Result<Dsd> {
    if b.get(..4) != Some(b"DSD ") {
        return Err(Error::NotDsd);
    }
    let dsd_size = u64_at(b, 4)?;
    if dsd_size < 28 {
        return Err(Error::Invalid("DSD chunk size"));
    }
    let fmt = usize::try_from(dsd_size).map_err(|_| Error::Invalid("DSD chunk size"))?;
    if fmt.checked_add(4).is_none_or(|end| end > b.len()) {
        return Err(Error::Invalid("no fmt chunk"));
    }
    if b.get(fmt..fmt + 4) != Some(b"fmt ") {
        return Err(Error::Invalid("no fmt chunk"));
    }
    let fmt_size = u64_at(b, fmt + 4)?;
    if fmt_size < 52 {
        return Err(Error::Invalid("fmt chunk size"));
    }
    if u32_at(b, fmt + 16)? != 0 {
        return Err(Error::Unsupported("DSF format id (only raw DSD)"));
    }
    let channel_type = u32_at(b, fmt + 20)?;
    let channels = u32_at(b, fmt + 24)? as usize;
    let rate = u32_at(b, fmt + 28)?;
    let bits = u32_at(b, fmt + 32)?;
    let samples = u64_at(b, fmt + 36)?;
    let block = u32_at(b, fmt + 44)? as usize;
    if channels == 0 || channels > MAX_CHANNELS {
        return Err(Error::Unsupported("channel count"));
    }
    if channels_of_type(channel_type).is_some_and(|n| n != channels) {
        return Err(Error::Invalid("channel type and channel count disagree"));
    }
    check_rate(rate)?;
    let lsb_first = match bits {
        1 => true,
        8 => false,
        _ => return Err(Error::Invalid("bits per sample (1 or 8)")),
    };
    if block == 0 || block > 1 << 20 {
        return Err(Error::Invalid("block size"));
    }
    let data = fmt.checked_add(usize::try_from(fmt_size).map_err(|_| Error::Invalid("fmt chunk size"))?).ok_or(Error::Invalid("fmt chunk size"))?;
    if data.checked_add(12).is_none_or(|end| end > b.len()) {
        return Err(Error::Invalid("no data chunk"));
    }
    if b.get(data..data + 4) != Some(b"data") {
        return Err(Error::Invalid("no data chunk"));
    }
    let data_size = u64_at(b, data + 4)?;
    let payload = b.get(data + 12..).ok_or(Error::Invalid("truncated data chunk"))?;
    // A short last block is accepted; the chunk size may also claim more than is there.
    let payload = &payload[..payload.len().min(usize::try_from(data_size.saturating_sub(12)).unwrap_or(usize::MAX))];
    let bytes_per_channel = usize::try_from(samples.div_ceil(8)).map_err(|_| Error::Invalid("sample count"))?;
    if samples == 0 {
        return Err(Error::Empty);
    }
    // Blocks of `block` bytes, one per channel in turn. Never allocate more than the file holds.
    let keep = bytes_per_channel.min(payload.len() / channels + block);
    let mut out = vec![Vec::with_capacity(keep); channels];
    for (i, chunk) in payload.chunks(block).enumerate() {
        let plane = &mut out[i % channels];
        let want = keep.saturating_sub(plane.len()).min(chunk.len());
        plane.extend_from_slice(&chunk[..want]);
        if i % channels == channels - 1 && out.iter().all(|p| p.len() >= keep) {
            break;
        }
    }
    let got = out.iter().map(Vec::len).min().unwrap_or(0);
    if got == 0 {
        return Err(Error::Empty);
    }
    for plane in &mut out {
        plane.truncate(got);
        if lsb_first {
            for v in plane.iter_mut() {
                *v = v.reverse_bits();
            }
        }
    }
    let truncated = (got as u64) < samples.div_ceil(8);
    let samples = samples.min(got as u64 * 8);
    // L R C LFE (type 5) has the count of quad: it becomes 5.1 with silent surrounds
    let layout = positions_of_type(channel_type);
    check_pcm_size(layout.map_or(out.len(), |p| known_layout_channels(out.len(), p)), samples, rate, max_pcm_samples)?;
    let out = match layout {
        Some(positions) => to_known_layout(out, positions),
        None => out,
    };
    Ok(Dsd { rate, samples, channels: out, container: Container::Dsf, truncated })
}

/// The 92 header bytes (`DSD `, `fmt ` and the `data` chunk header) of a DSF file holding
/// `samples` bits per channel; the blocks follow ([`BlockWriter`]).
pub fn header(channels: usize, rate: u32, samples: u64) -> Result<Vec<u8>> {
    let channel_type = channel_type(channels).ok_or(Error::Unsupported("channel count"))?;
    check_rate(rate)?;
    let blocks = samples.div_ceil(8).div_ceil(BLOCK as u64).max(1);
    let data_len = blocks * BLOCK as u64 * channels as u64;
    let total = 28 + 52 + 12 + data_len;
    let mut out = Vec::with_capacity(92);
    out.extend_from_slice(b"DSD ");
    out.extend_from_slice(&28u64.to_le_bytes());
    out.extend_from_slice(&total.to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes());
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&52u64.to_le_bytes());
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&channel_type.to_le_bytes());
    out.extend_from_slice(&(channels as u32).to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&samples.to_le_bytes());
    out.extend_from_slice(&(BLOCK as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(12 + data_len).to_le_bytes());
    Ok(out)
}

/// Interleaves planar MSB-first bytes into DSF blocks (LSB first, one block per channel in
/// turn) as they arrive, so the file can be written while it is being modulated.
pub struct BlockWriter {
    pending: Vec<Vec<u8>>,
    /// Whether any block has been written (an empty stream still gets one padded block each).
    wrote: bool,
}

impl BlockWriter {
    pub fn new(channels: usize) -> Self {
        Self { pending: vec![Vec::new(); channels], wrote: false }
    }

    /// Adds bytes (one plane per channel, the same length each) and returns the complete
    /// rounds of blocks.
    pub fn push(&mut self, planes: &[Vec<u8>]) -> Vec<u8> {
        for (p, src) in self.pending.iter_mut().zip(planes) {
            p.extend(src.iter().map(|v| v.reverse_bits()));
        }
        let rounds = self.pending.iter().map(Vec::len).min().unwrap_or(0) / BLOCK;
        let mut out = Vec::with_capacity(rounds * BLOCK * self.pending.len());
        for r in 0..rounds {
            for p in &self.pending {
                out.extend_from_slice(&p[r * BLOCK..(r + 1) * BLOCK]);
            }
        }
        for p in &mut self.pending {
            p.drain(..rounds * BLOCK);
        }
        self.wrote |= rounds > 0;
        out
    }

    /// The last round of blocks, padded with zeros.
    pub fn finish(&mut self) -> Vec<u8> {
        if self.wrote && self.pending.iter().all(Vec::is_empty) {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(BLOCK * self.pending.len());
        for p in &mut self.pending {
            p.resize(BLOCK, 0);
            out.extend_from_slice(&p[..BLOCK]);
            p.clear();
        }
        self.wrote = true;
        out
    }
}

/// Writes a DSF file (bits least significant first, as most players expect; no ID3 tag).
pub fn write(dsd: &Dsd) -> Result<Vec<u8>> {
    let bytes_per_channel = usize::try_from(dsd.samples.div_ceil(8)).map_err(|_| Error::Invalid("sample count"))?;
    if dsd.channels.iter().any(|c| c.len() < bytes_per_channel) {
        return Err(Error::Invalid("a channel is shorter than the sample count"));
    }
    let mut out = header(dsd.channels.len(), dsd.rate, dsd.samples)?;
    let mut blocks = BlockWriter::new(dsd.channels.len());
    let planes: Vec<Vec<u8>> = dsd.channels.iter().map(|c| c[..bytes_per_channel].to_vec()).collect();
    out.extend(blocks.push(&planes));
    out.extend(blocks.finish());
    Ok(out)
}
