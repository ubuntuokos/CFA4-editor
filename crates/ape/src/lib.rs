// Re-expressed in Rust from FFmpeg n7.1.1 libavcodec/apedec.c (LGPL-2.1-or-later, Copyright (c)
// 2007 Benjamin Zores, Jason Jordan, Konstantin Shishkov) and libavformat/ape.c (Copyright (c)
// 2007 Benjamin Zores); see docs/licensing.md §5. CFA4 changes GPL-3.0-or-later.

//! Pure-Rust Monkey's Audio (APE) decoder (codec backlog CB-5.2).
//!
//! A `.ape` file is a header (`MAC `, version, compression level, a seek table) and frames of
//! up to 294 912 blocks. A frame codes each channel with an adaptive range / Rice coder; the
//! decoded residuals run through one to three cascaded sign-LMS filters ("NN filters") and a
//! first stage predictor, and the channels are mid/side decorrelated.
//!
//! - [`parse_file`] reads the header and the frame table of a `.ape` file.
//! - [`Decoder::decode_frame`] decodes one frame (the packet FFmpeg's demuxer cuts out).
//! - [`decode_file`] decodes a whole file.
//!
//! Supported: file versions 3.93 to 3.99 (and newer headers), compression levels 1000 to 5000,
//! mono (also "pseudo stereo") and stereo, 8, 16 and 24 bits. **Not** decoded: files of versions
//! 3.80 to 3.92 (the older entropy coders and predictors; refused with [`Error::Unsupported`]).

/// Errors from parsing and decoding.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("APE data is truncated")]
    Truncated,
    #[error("invalid APE data: {0}")]
    Invalid(&'static str),
    #[error("unsupported APE stream: {0}")]
    Unsupported(&'static str),
}

pub type Result<T> = std::result::Result<T, Error>;

/// The first and last file versions the header parser accepts.
pub const MIN_VERSION: u16 = 3800;
pub const MAX_VERSION: u16 = 3990;
/// The oldest file version the decoder handles.
pub const MIN_DECODE_VERSION: u16 = 3930;
/// Cap on the blocks of one frame (the largest real frames have 294 912).
pub const MAX_FRAME_BLOCKS: u32 = 1 << 22;
/// Cap on decoded values of [`decode_file`] (2³⁰).
pub const MAX_FILE_VALUES: u64 = 1 << 30;

const HISTORY_SIZE: usize = 512;
const PREDICTOR_ORDER: usize = 8;
const PREDICTOR_SIZE: usize = 50;
const YDELAYA: usize = 18 + PREDICTOR_ORDER * 4;
const YDELAYB: usize = 18 + PREDICTOR_ORDER * 3;
const XDELAYA: usize = 18 + PREDICTOR_ORDER * 2;
const XDELAYB: usize = 18 + PREDICTOR_ORDER;
const YADAPTCOEFFSA: usize = 18;
const XADAPTCOEFFSA: usize = 14;
const YADAPTCOEFFSB: usize = 10;
const XADAPTCOEFFSB: usize = 5;

const FRAMECODE_STEREO_SILENCE: u32 = 3;
const FRAMECODE_PSEUDO_STEREO: u32 = 4;
/// Blocks decoded per call, as ffmpeg's default (a multiple of the history size).
const BLOCKS_PER_LOOP: usize = 4608;

const FILTER_LEVELS: usize = 3;
const FILTER_ORDERS: [[usize; FILTER_LEVELS]; 5] = [[0, 0, 0], [16, 0, 0], [64, 0, 0], [32, 256, 0], [16, 256, 1280]];
const FILTER_FRACBITS: [[u32; FILTER_LEVELS]; 5] = [[0, 0, 0], [11, 0, 0], [11, 0, 0], [10, 13, 0], [11, 13, 15]];

const COUNTS_3970: [u16; 22] =
    [0, 14824, 28224, 39348, 47855, 53994, 58171, 60926, 62682, 63786, 64463, 64878, 65126, 65276, 65365, 65419, 65450, 65469, 65480, 65487, 65491, 65493];
const COUNTS_DIFF_3970: [u16; 21] = [14824, 13400, 11124, 8507, 6139, 4177, 2755, 1756, 1104, 677, 415, 248, 150, 89, 54, 31, 19, 11, 7, 4, 2];
const COUNTS_3980: [u16; 22] =
    [0, 19578, 36160, 48417, 56323, 60899, 63265, 64435, 64971, 65232, 65351, 65416, 65447, 65466, 65476, 65482, 65485, 65488, 65490, 65491, 65492, 65493];
const COUNTS_DIFF_3980: [u16; 21] = [19578, 16582, 12257, 7906, 4576, 2366, 1170, 536, 261, 119, 65, 31, 19, 10, 6, 3, 3, 2, 1, 1, 1];

/// The stream parameters (the six bytes of ffmpeg's extradata, plus the format).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Params {
    pub version: u16,
    pub compression_level: u16,
    pub flags: u16,
    pub channels: u16,
    /// Bits per sample: 8, 16 or 24.
    pub bits: u16,
    pub sample_rate: u32,
}

impl Params {
    /// A decoded sample (as [`Decoder::decode_frame`] returns it) as `f32` in −1…1.
    pub fn to_f32(&self, v: i32) -> f32 {
        let scale = match self.bits {
            8 => 128.0,
            24 => 8_388_608.0,
            _ => 32_768.0,
        };
        v as f32 / scale
    }
}

fn apesign(x: i32) -> i32 {
    i32::from(x < 0) - i32::from(x > 0)
}

fn crc_table() -> [u32; 256] {
    let mut t = [0u32; 256];
    for (i, e) in t.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        *e = c;
    }
    t
}

#[derive(Clone, Copy, Default)]
struct Rice {
    k: u32,
    ksum: u32,
}

/// The range decoder over the byte-swapped frame data.
struct Range<'a> {
    data: &'a [u8],
    end: usize,
    ptr: usize,
    low: u32,
    range: u32,
    help: u32,
    buffer: u32,
    error: bool,
}

const BOTTOM_VALUE: u32 = 1 << 23;
const EXTRA_BITS: u32 = 7;

impl Range<'_> {
    fn byte(&mut self) -> u8 {
        let b = self.data.get(self.ptr).copied().unwrap_or(0);
        self.ptr += 1;
        b
    }
    fn start(&mut self) {
        self.buffer = u32::from(self.byte());
        self.low = self.buffer >> (8 - EXTRA_BITS);
        self.range = 1 << EXTRA_BITS;
    }
    fn normalize(&mut self) {
        while self.range <= BOTTOM_VALUE {
            self.buffer <<= 8;
            if self.ptr < self.end {
                self.buffer = self.buffer.wrapping_add(u32::from(self.data.get(self.ptr).copied().unwrap_or(0)));
                self.ptr += 1;
            } else {
                self.error = true;
            }
            self.low = (self.low << 8) | ((self.buffer >> 1) & 0xFF);
            self.range <<= 8;
        }
    }
    fn div(&mut self, a: u32, b: u32) -> u32 {
        a.checked_div(b).unwrap_or_else(|| {
            self.error = true;
            0
        })
    }
    fn culfreq(&mut self, tot_f: u32) -> u32 {
        self.normalize();
        self.help = self.div(self.range, tot_f);
        self.div(self.low, self.help)
    }
    fn culshift(&mut self, shift: u32) -> u32 {
        self.normalize();
        self.help = self.range >> shift;
        self.div(self.low, self.help)
    }
    fn update(&mut self, sy_f: u32, lt_f: u32) {
        self.low = self.low.wrapping_sub(self.help.wrapping_mul(lt_f));
        self.range = self.help.wrapping_mul(sy_f);
    }
    fn bits(&mut self, n: u32) -> u32 {
        let sym = self.culshift(n);
        self.update(1, sym);
        sym
    }
    fn symbol(&mut self, counts: &[u16; 22], diff: &[u16; 21]) -> u32 {
        let cf = self.culshift(16);
        if cf > 65492 {
            let symbol = cf.wrapping_sub(65535).wrapping_add(63);
            self.update(1, cf);
            if cf > 65535 {
                self.error = true;
            }
            return symbol;
        }
        let mut symbol = 0usize;
        while symbol < 21 && u32::from(counts[symbol + 1]) <= cf {
            symbol += 1;
        }
        self.update(u32::from(diff[symbol.min(20)]), u32::from(counts[symbol]));
        symbol as u32
    }
}

fn update_rice(rice: &mut Rice, x: u32) {
    let lim: u32 = if rice.k != 0 { 1 << (rice.k + 4) } else { 0 };
    rice.ksum = rice.ksum.wrapping_add((x.wrapping_add(1) / 2).wrapping_sub(rice.ksum.wrapping_add(16) >> 5));
    if rice.ksum < lim {
        rice.k = rice.k.saturating_sub(1);
    } else if rice.ksum >= (1u32 << (rice.k + 5)) && rice.k < 24 {
        rice.k += 1;
    }
}

fn to_signed(x: u32) -> i32 {
    ((x >> 1) ^ ((x & 1).wrapping_sub(1))).wrapping_add(1) as i32
}

fn decode_value_3900(rc: &mut Range<'_>, version: u16, rice: &mut Rice) -> i32 {
    let mut overflow = rc.symbol(&COUNTS_3970, &COUNTS_DIFF_3970);
    let tmpk: u32;
    if overflow == 63 {
        tmpk = rc.bits(5);
        overflow = 0;
    } else {
        tmpk = rice.k.saturating_sub(1);
    }
    let mut x;
    if tmpk <= 16 || version < 3910 {
        if tmpk > 23 {
            rc.error = true;
            return 0;
        }
        x = rc.bits(tmpk);
    } else if tmpk <= 31 {
        x = rc.bits(16);
        x |= rc.bits(tmpk - 16) << 16;
    } else {
        rc.error = true;
        return 0;
    }
    x = x.wrapping_add(overflow.wrapping_shl(tmpk));
    update_rice(rice, x);
    to_signed(x)
}

fn decode_value_3990(rc: &mut Range<'_>, rice: &mut Rice) -> i32 {
    let pivot = (rice.ksum >> 5).max(1);
    let mut overflow = rc.symbol(&COUNTS_3980, &COUNTS_DIFF_3980);
    if overflow == 63 {
        overflow = rc.bits(16) << 16;
        overflow |= rc.bits(16);
    }
    let base: u32;
    if pivot < 0x10000 {
        base = rc.culfreq(pivot);
        rc.update(1, base);
    } else {
        let mut base_hi = pivot;
        let mut bbits = 0;
        while base_hi & !0xFFFF != 0 {
            base_hi >>= 1;
            bbits += 1;
        }
        let hi = rc.culfreq(base_hi + 1);
        rc.update(1, hi);
        let lo = rc.culfreq(1 << bbits);
        rc.update(1, lo);
        base = (hi << bbits).wrapping_add(lo);
    }
    let x = base.wrapping_add(overflow.wrapping_mul(pivot));
    update_rice(rice, x);
    to_signed(x)
}

/// A sign-LMS ("NN") filter.
struct Filter {
    buf: Vec<i16>,
    order: usize,
    delay: usize,
    adapt: usize,
    avg: u32,
}

impl Filter {
    fn new(order: usize) -> Self {
        Self { buf: vec![0; order * 3 + HISTORY_SIZE], order, delay: order * 3, adapt: order * 2, avg: 0 }
    }
    fn reset(&mut self) {
        self.buf.iter_mut().for_each(|v| *v = 0);
        self.delay = self.order * 3;
        self.adapt = self.order * 2;
        self.avg = 0;
    }

    fn apply(&mut self, version: u16, data: &mut [i32], fracbits: u32) {
        let order = self.order;
        for d in data.iter_mut() {
            let sign = apesign(*d);
            let (coeffs, rest) = self.buf.split_at_mut(order);
            let delay = &rest[self.delay - order - order..self.delay - order - order + order];
            let adapt = &rest[self.adapt - order - order..self.adapt - order - order + order];
            let mut res: i32 = 0;
            for j in 0..order {
                res = res.wrapping_add(i32::from(coeffs[j]).wrapping_mul(i32::from(delay[j])));
                coeffs[j] = coeffs[j].wrapping_add(sign.wrapping_mul(i32::from(adapt[j])) as i16);
            }
            let mut r = ((i64::from(res) + (1i64 << (fracbits - 1))) >> fracbits) as i32;
            r = r.wrapping_add(*d);
            *d = r;
            self.buf[self.delay] = r.clamp(-32768, 32767) as i16;
            self.delay += 1;
            let a = self.adapt;
            if version < 3980 {
                self.buf[a] = if r == 0 { 0 } else { (((r >> 28) & 8) - 4) as i16 };
                self.buf[a - 4] >>= 1;
                self.buf[a - 8] >>= 1;
            } else {
                let absres = r.unsigned_abs();
                self.buf[a] = if absres != 0 {
                    let m = u32::from(u64::from(absres) > u64::from(self.avg) * 3) + u32::from(absres > self.avg.wrapping_add(self.avg / 3));
                    apesign(r).wrapping_mul(8i32 << m) as i16
                } else {
                    0
                };
                self.avg = self.avg.wrapping_add(((absres.wrapping_sub(self.avg)) as i32 / 16) as u32);
                self.buf[a - 1] >>= 1;
                self.buf[a - 2] >>= 1;
                self.buf[a - 8] >>= 1;
            }
            self.adapt += 1;
            if self.delay == order + HISTORY_SIZE + order * 2 {
                self.buf.copy_within(self.delay - order * 2..self.delay, order);
                self.delay = order * 3;
                self.adapt = order * 2;
            }
        }
    }
}

/// The 32-bit predictor of versions 3.93 and 3.94.
struct Predictor32 {
    hist: [i32; HISTORY_SIZE + PREDICTOR_SIZE],
    base: usize,
    last_a: [i32; 2],
    filter_a: [i32; 2],
    coeffs_a: [[u32; 4]; 2],
}

impl Predictor32 {
    fn new() -> Self {
        Self { hist: [0; HISTORY_SIZE + PREDICTOR_SIZE], base: 0, last_a: [0; 2], filter_a: [0; 2], coeffs_a: [[360, 317, (-109i32) as u32, 98]; 2] }
    }
    fn update(&mut self, decoded: i32, filter: usize, delay_a: usize) -> i32 {
        let b = self.base;
        self.hist[b + delay_a] = self.last_a[filter];
        let h = |i: usize| self.hist[b + i];
        let d0 = h(delay_a) as u32;
        let d1 = (h(delay_a) as u32).wrapping_sub(h(delay_a - 1) as u32);
        let d2 = (h(delay_a - 1) as u32).wrapping_sub(h(delay_a - 2) as u32);
        let d3 = (h(delay_a - 2) as u32).wrapping_sub(h(delay_a - 3) as u32);
        let c = self.coeffs_a[filter];
        let prediction =
            d0.wrapping_mul(c[0]).wrapping_add(d1.wrapping_mul(c[1])).wrapping_add(d2.wrapping_mul(c[2])).wrapping_add(d3.wrapping_mul(c[3])) as i32;
        self.last_a[filter] = decoded.wrapping_add(prediction >> 9);
        self.filter_a[filter] = self.last_a[filter].wrapping_add(((self.filter_a[filter] as u32).wrapping_mul(31) as i32) >> 5);
        let sign = apesign(decoded);
        for (k, d) in [d0, d1, d2, d3].into_iter().enumerate() {
            let step = ((i32::from((d as i32) < 0) * 2) - 1).wrapping_mul(sign);
            self.coeffs_a[filter][k] = self.coeffs_a[filter][k].wrapping_add(step as u32);
        }
        self.filter_a[filter]
    }
    fn advance(&mut self) {
        self.base += 1;
        if self.base == HISTORY_SIZE {
            self.hist.copy_within(self.base..self.base + PREDICTOR_SIZE, 0);
            self.base = 0;
        }
    }
}

/// The 64-bit predictor of versions 3.95 and later.
#[derive(Clone)]
struct Predictor64 {
    hist: [i64; HISTORY_SIZE + PREDICTOR_SIZE],
    base: usize,
    last_a: [i64; 2],
    filter_a: [i64; 2],
    filter_b: [i64; 2],
    coeffs_a: [[i64; 4]; 2],
    coeffs_b: [[i64; 5]; 2],
}

fn sign64(x: i64) -> i64 {
    i64::from(apesign(x as i32))
}

impl Predictor64 {
    fn new() -> Self {
        Self {
            hist: [0; HISTORY_SIZE + PREDICTOR_SIZE],
            base: 0,
            last_a: [0; 2],
            filter_a: [0; 2],
            filter_b: [0; 2],
            coeffs_a: [[360, 317, -109, 98]; 2],
            coeffs_b: [[0; 5]; 2],
        }
    }
    fn advance(&mut self) {
        self.base += 1;
        if self.base == HISTORY_SIZE {
            self.hist.copy_within(self.base..self.base + PREDICTOR_SIZE, 0);
            self.base = 0;
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn update_filter(&mut self, decoded: i32, filter: usize, delay_a: usize, delay_b: usize, adapt_a: usize, adapt_b: usize, interim_mode: bool) -> i32 {
        let b = self.base;
        let h = &mut self.hist;
        h[b + delay_a] = self.last_a[filter];
        h[b + adapt_a] = sign64(h[b + delay_a]);
        h[b + delay_a - 1] = h[b + delay_a].wrapping_sub(h[b + delay_a - 1]);
        h[b + adapt_a - 1] = sign64(h[b + delay_a - 1]);
        let ca = self.coeffs_a[filter];
        let mut prediction_a = h[b + delay_a]
            .wrapping_mul(ca[0])
            .wrapping_add(h[b + delay_a - 1].wrapping_mul(ca[1]))
            .wrapping_add(h[b + delay_a - 2].wrapping_mul(ca[2]))
            .wrapping_add(h[b + delay_a - 3].wrapping_mul(ca[3]));

        h[b + delay_b] = self.filter_a[filter ^ 1].wrapping_sub(self.filter_b[filter].wrapping_mul(31) >> 5);
        h[b + adapt_b] = sign64(h[b + delay_b]);
        h[b + delay_b - 1] = h[b + delay_b].wrapping_sub(h[b + delay_b - 1]);
        h[b + adapt_b - 1] = sign64(h[b + delay_b - 1]);
        self.filter_b[filter] = self.filter_a[filter ^ 1];
        let cb = self.coeffs_b[filter];
        let mut prediction_b = h[b + delay_b]
            .wrapping_mul(cb[0])
            .wrapping_add(h[b + delay_b - 1].wrapping_mul(cb[1]))
            .wrapping_add(h[b + delay_b - 2].wrapping_mul(cb[2]))
            .wrapping_add(h[b + delay_b - 3].wrapping_mul(cb[3]))
            .wrapping_add(h[b + delay_b - 4].wrapping_mul(cb[4]));

        if !interim_mode {
            prediction_a = i64::from(prediction_a as i32);
            prediction_b = i64::from(prediction_b as i32);
            let s = prediction_a.wrapping_add(prediction_b >> 1) as i32 >> 10;
            self.last_a[filter] = i64::from((decoded as u32).wrapping_add(s as u32) as i32);
        } else {
            let s = (prediction_a as u64).wrapping_add((prediction_b >> 1) as u64) as i64 >> 10;
            self.last_a[filter] = i64::from(decoded).wrapping_add(s);
        }
        self.filter_a[filter] = self.last_a[filter].wrapping_add(self.filter_a[filter].wrapping_mul(31) >> 5);

        let sign = i64::from(apesign(decoded));
        for k in 0..4 {
            self.coeffs_a[filter][k] = self.coeffs_a[filter][k].wrapping_add(self.hist[b + adapt_a - k].wrapping_mul(sign));
        }
        for k in 0..5 {
            self.coeffs_b[filter][k] = self.coeffs_b[filter][k].wrapping_add(self.hist[b + adapt_b - k].wrapping_mul(sign));
        }
        self.filter_a[filter] as i32
    }
}

/// The decoder: the filter and predictor state is rebuilt for every frame, `interim_mode`
/// (24-bit stereo) carries over.
pub struct Decoder {
    params: Params,
    filters: Vec<[Filter; 2]>,
    interim_mode: i32,
    fset: usize,
    crc_table: [u32; 256],
}

/// One decoded frame: planar samples (8-bit audio as signed values, 24-bit as signed 24-bit).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub planes: Vec<Vec<i32>>,
    /// `false` when the frame CRC did not match (versions 3.99 and older files with a CRC).
    pub crc_ok: bool,
}

impl Decoder {
    pub fn new(params: Params) -> Result<Self> {
        if params.channels == 0 || params.channels > 2 {
            return Err(Error::Unsupported("only mono and stereo"));
        }
        if !matches!(params.bits, 8 | 16 | 24) {
            return Err(Error::Unsupported("bits per sample"));
        }
        let cl = params.compression_level;
        if !cl.is_multiple_of(1000) || cl > 5000 || cl == 0 || (params.version < 3930 && cl == 5000) {
            return Err(Error::Invalid("compression level"));
        }
        if params.version < MIN_DECODE_VERSION {
            return Err(Error::Unsupported("file versions before 3.93"));
        }
        let fset = usize::from(cl / 1000 - 1);
        let filters = (0..FILTER_LEVELS)
            .map_while(|i| (FILTER_ORDERS[fset][i] != 0).then(|| [Filter::new(FILTER_ORDERS[fset][i]), Filter::new(FILTER_ORDERS[fset][i])]))
            .collect();
        Ok(Self { params, filters, interim_mode: if params.bits == 24 { -1 } else { 0 }, fset, crc_table: crc_table() })
    }

    pub fn params(&self) -> &Params {
        &self.params
    }

    /// Forgets the 24-bit "interim mode" decision (after a seek: ffmpeg keeps it, a fresh
    /// decoder starts undecided).
    pub fn reset(&mut self) {
        self.interim_mode = if self.params.bits == 24 { -1 } else { 0 };
    }

    fn apply_filters(&mut self, d0: &mut [i32], d1: Option<&mut [i32]>) {
        let version = self.params.version;
        let (fset, filters) = (self.fset, &mut self.filters);
        let mut d1 = d1;
        for (i, f) in filters.iter_mut().enumerate() {
            let fb = FILTER_FRACBITS[fset][i];
            f[0].apply(version, d0, fb);
            if let Some(d1) = d1.as_deref_mut() {
                f[1].apply(version, d1, fb);
            }
        }
    }

    /// Decodes one frame from a packet as ffmpeg's demuxer builds it: the block count and the
    /// number of bytes to skip (both little endian) and the frame data.
    pub fn decode_frame(&mut self, packet: &[u8]) -> Result<Frame> {
        let p = self.params;
        if packet.len() < 8 {
            return Err(Error::Truncated);
        }
        // the data as ffmpeg reads it: 32-bit words byte-swapped
        let size = packet.len() & !3;
        let mut data = Vec::with_capacity(size + 8);
        for w in packet[..size].chunks_exact(4) {
            data.extend_from_slice(&[w[3], w[2], w[1], w[0]]);
        }
        let end = data.len() + if p.version < 3950 { 2 } else { 0 };
        data.resize(end + 8, 0);
        let be32 = |d: &[u8], o: usize| u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]);
        let nblocks = be32(&data, 0);
        let offset = be32(&data, 4) as usize;
        if offset > 3 {
            return Err(Error::Invalid("offset"));
        }
        if end.saturating_sub(8) < offset {
            return Err(Error::Truncated);
        }
        if nblocks == 0 || nblocks > MAX_FRAME_BLOCKS {
            return Err(Error::Invalid("sample count"));
        }
        let mut rc = Range { data: &data, end, ptr: 8 + offset, low: 0, range: 0, help: 0, buffer: 0, error: false };

        // init_entropy_decoder
        if end.saturating_sub(rc.ptr) < 6 {
            return Err(Error::Invalid("frame header"));
        }
        let mut crc = be32(&data, rc.ptr);
        rc.ptr += 4;
        let mut frameflags = 0u32;
        if p.version > 3820 && crc & 0x8000_0000 != 0 {
            crc &= !0x8000_0000;
            if end.saturating_sub(rc.ptr) < 6 {
                return Err(Error::Invalid("frame header"));
            }
            frameflags = be32(&data, rc.ptr);
            rc.ptr += 4;
        }
        let mut rice_x = Rice { k: 10, ksum: (1 << 10) * 16 };
        let mut rice_y = rice_x;
        rc.ptr += 1;
        rc.start();

        // init_predictor_decoder and the filters
        let mut p32 = Predictor32::new();
        let mut p64 = Predictor64::new();
        for f in self.filters.iter_mut().flatten() {
            f.reset();
        }

        let channels = usize::from(p.channels);
        let mut planes: Vec<Vec<i32>> = vec![Vec::with_capacity(nblocks as usize); channels];
        let mut crc_state = u32::MAX;
        let mut left = nblocks as usize;
        let mono = channels == 1 || frameflags & FRAMECODE_PSEUDO_STEREO != 0;
        while left > 0 {
            let n = BLOCKS_PER_LOOP.min(left);
            let mut dec = [vec![0i32; n], vec![0i32; n]];
            let silent = if mono { frameflags & FRAMECODE_STEREO_SILENCE != 0 } else { frameflags & FRAMECODE_STEREO_SILENCE == FRAMECODE_STEREO_SILENCE };
            if !silent {
                let [d0, d1] = &mut dec;
                if mono {
                    for v in d0.iter_mut() {
                        *v = if p.version < 3990 { decode_value_3900(&mut rc, p.version, &mut rice_y) } else { decode_value_3990(&mut rc, &mut rice_y) };
                    }
                } else {
                    for i in 0..n {
                        if p.version < 3990 {
                            d0[i] = decode_value_3900(&mut rc, p.version, &mut rice_y);
                            d1[i] = decode_value_3900(&mut rc, p.version, &mut rice_x);
                        } else {
                            d0[i] = decode_value_3990(&mut rc, &mut rice_y);
                            d1[i] = decode_value_3990(&mut rc, &mut rice_x);
                        }
                    }
                }
                if rc.error {
                    return Err(Error::Invalid("entropy data"));
                }
                if mono {
                    self.apply_filters(d0, None);
                    if p.version < 3950 {
                        for v in d0.iter_mut() {
                            *v = p32.update(*v, 0, YDELAYA);
                            p32.advance();
                        }
                    } else {
                        predict_mono_3950(&mut p64, d0);
                    }
                    if channels == 2 {
                        d1.copy_from_slice(d0);
                    }
                } else {
                    self.apply_filters(d0, Some(d1));
                    if p.version < 3950 {
                        for i in 0..n {
                            let (y, x) = (d1[i], d0[i]);
                            d0[i] = p32.update(y, 0, YDELAYA);
                            d1[i] = p32.update(x, 1, XDELAYA);
                            p32.advance();
                        }
                    } else {
                        self.predict_stereo_3950(&mut p64, d0, d1);
                    }
                    for i in 0..n {
                        let l = (d1[i] as u32).wrapping_sub((d0[i] / 2) as u32);
                        let r = l.wrapping_add(d0[i] as u32);
                        d0[i] = l as i32;
                        d1[i] = r as i32;
                    }
                }
            }
            for (ch, plane) in planes.iter_mut().enumerate() {
                for &v in &dec[ch] {
                    let out = match p.bits {
                        8 => ((v.wrapping_add(0x80)) & 0xff) - 0x80,
                        24 => v.wrapping_mul(256) >> 8,
                        _ => i32::from(v as i16),
                    };
                    plane.push(out);
                }
            }
            // the running CRC over the little-endian sample bytes of all channels
            if p.version >= 3900 {
                let bytes = usize::from(p.bits / 8);
                for i in 0..n {
                    for plane in planes.iter() {
                        let v = plane[plane.len() - n + i];
                        let raw = if p.bits == 8 { (v + 128) as u32 } else { v as u32 };
                        for k in 0..bytes {
                            let b = (raw >> (8 * k)) as u8;
                            crc_state = self.crc_table[((crc_state ^ u32::from(b)) & 0xff) as usize] ^ (crc_state >> 8);
                        }
                    }
                }
            }
            left -= n;
        }
        let crc_ok = p.version < 3900 || (!crc_state >> 1) ^ crc == 0;
        Ok(Frame { planes, crc_ok })
    }

    fn predict_stereo_3950(&mut self, p_default: &mut Predictor64, d0: &mut [i32], d1: &mut [i32]) {
        let n = d0.len();
        let mut p_interim = p_default.clone();
        let mut interim = [Vec::new(), Vec::new()];
        let mut num_passes = 1;
        if self.interim_mode == -1 {
            num_passes = 2;
            interim = [d0.to_vec(), d1.to_vec()];
        }
        for pass in 0..num_passes {
            let interim_mode = self.interim_mode > 0 || pass > 0;
            let (p, a, b): (&mut Predictor64, &mut [i32], &mut [i32]) = if pass > 0 {
                let [i0, i1] = &mut interim;
                (&mut p_interim, i0.as_mut_slice(), i1.as_mut_slice())
            } else {
                (&mut *p_default, &mut *d0, &mut *d1)
            };
            p.base = 0;
            for i in 0..n {
                let a0 = p.update_filter(a[i], 0, YDELAYA, YDELAYB, YADAPTCOEFFSA, YADAPTCOEFFSB, interim_mode);
                let a1 = p.update_filter(b[i], 1, XDELAYA, XDELAYB, XADAPTCOEFFSA, XADAPTCOEFFSB, interim_mode);
                a[i] = a0;
                b[i] = a1;
                if num_passes > 1 {
                    let left = (a1 as u32).wrapping_sub((a0 / 2) as u32) as i32;
                    let right = (left as u32).wrapping_add(a0 as u32) as i32;
                    let nabs = |v: i32| if v > 0 { v.wrapping_neg() } else { v };
                    if nabs(left).min(nabs(right)) < -(1 << 23) {
                        self.interim_mode = i32::from(!interim_mode);
                        break;
                    }
                }
                p.advance();
            }
        }
        if num_passes > 1 && self.interim_mode > 0 {
            d0.copy_from_slice(&interim[0]);
            d1.copy_from_slice(&interim[1]);
            *p_default = p_interim;
            p_default.base = 0;
        }
    }
}

fn predict_mono_3950(p: &mut Predictor64, d: &mut [i32]) {
    let mut current_a = p.last_a[0] as i32;
    for v in d.iter_mut() {
        let a = *v;
        let b = p.base;
        p.hist[b + YDELAYA] = i64::from(current_a);
        p.hist[b + YDELAYA - 1] = p.hist[b + YDELAYA].wrapping_sub(p.hist[b + YDELAYA - 1]);
        let c = p.coeffs_a[0];
        let prediction = p.hist[b + YDELAYA]
            .wrapping_mul(c[0])
            .wrapping_add(p.hist[b + YDELAYA - 1].wrapping_mul(c[1]))
            .wrapping_add(p.hist[b + YDELAYA - 2].wrapping_mul(c[2]))
            .wrapping_add(p.hist[b + YDELAYA - 3].wrapping_mul(c[3])) as i32;
        current_a = (a as u32).wrapping_add((prediction >> 10) as u32) as i32;
        p.hist[b + YADAPTCOEFFSA] = sign64(p.hist[b + YDELAYA]);
        p.hist[b + YADAPTCOEFFSA - 1] = sign64(p.hist[b + YDELAYA - 1]);
        let sign = i64::from(apesign(a));
        for k in 0..4 {
            p.coeffs_a[0][k] = p.coeffs_a[0][k].wrapping_add(p.hist[b + YADAPTCOEFFSA - k].wrapping_mul(sign));
        }
        p.advance();
        p.filter_a[0] = i64::from(current_a).wrapping_add(p.filter_a[0].wrapping_mul(31) >> 5);
        *v = p.filter_a[0] as i32;
    }
    p.last_a[0] = i64::from(current_a);
}

// ---- the file --------------------------------------------------------------------------------

/// One frame of a file: where it is, how many blocks it holds and how many bytes to skip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameRef {
    pub pos: u64,
    pub size: u64,
    pub blocks: u32,
    pub skip: u32,
}

/// A parsed `.ape` file header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub params: Params,
    pub frames: Vec<FrameRef>,
    pub blocks_per_frame: u32,
    pub total_blocks: u64,
}

impl File {
    /// The packet for frame `i` (`data` is the whole file): block count, skip, frame bytes.
    pub fn packet(&self, data: &[u8], i: usize) -> Result<Vec<u8>> {
        let f = self.frames.get(i).ok_or(Error::Invalid("frame index"))?;
        let start = usize::try_from(f.pos).map_err(|_| Error::Truncated)?;
        let size = usize::try_from(f.size).map_err(|_| Error::Truncated)?;
        let end = start.checked_add(size).ok_or(Error::Truncated)?;
        let bytes = data.get(start..end.min(data.len())).ok_or(Error::Truncated)?;
        let mut p = Vec::with_capacity(bytes.len() + 8);
        p.extend_from_slice(&f.blocks.to_le_bytes());
        p.extend_from_slice(&f.skip.to_le_bytes());
        p.extend_from_slice(bytes);
        Ok(p)
    }
}

fn le16(d: &[u8], o: usize) -> Result<u16> {
    d.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]])).ok_or(Error::Truncated)
}
fn le32(d: &[u8], o: usize) -> Result<u32> {
    d.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or(Error::Truncated)
}

/// Parses the header and frame table of a `.ape` file (after an optional ID3v2 tag).
pub fn parse_file(data: &[u8]) -> Result<File> {
    let mut junk = 0usize;
    if data.starts_with(b"ID3") && data.len() >= 10 {
        let s = &data[6..10];
        junk = 10 + ((usize::from(s[0] & 0x7f) << 21) | (usize::from(s[1] & 0x7f) << 14) | (usize::from(s[2] & 0x7f) << 7) | usize::from(s[3] & 0x7f));
    }
    let d = data.get(junk..).ok_or(Error::Truncated)?;
    if d.get(..4) != Some(b"MAC ") {
        return Err(Error::Invalid("not an APE file"));
    }
    let version = le16(d, 4)?;
    if !(MIN_VERSION..=MAX_VERSION).contains(&version) {
        return Err(Error::Unsupported("file version"));
    }
    let (descriptor_len, header_len, seektable_len, wavheader_len, wavtail_len);
    let (compression, flags, blocks_per_frame, final_blocks, total_frames, bps, channels, sample_rate);
    let mut pos;
    if version >= 3980 {
        descriptor_len = le32(d, 8)? as usize;
        header_len = le32(d, 12)? as usize;
        seektable_len = le32(d, 16)? as usize;
        wavheader_len = le32(d, 20)? as usize;
        wavtail_len = le32(d, 32)? as usize;
        let h = descriptor_len.max(52);
        compression = le16(d, h)?;
        flags = le16(d, h + 2)?;
        blocks_per_frame = le32(d, h + 4)?;
        final_blocks = le32(d, h + 8)?;
        total_frames = le32(d, h + 12)?;
        bps = le16(d, h + 16)?;
        channels = le16(d, h + 18)?;
        sample_rate = le32(d, h + 20)?;
        pos = h + 24;
    } else {
        descriptor_len = 0;
        let mut hl = 32usize;
        compression = le16(d, 6)?;
        flags = le16(d, 8)?;
        channels = le16(d, 10)?;
        sample_rate = le32(d, 12)?;
        wavheader_len = le32(d, 16)? as usize;
        wavtail_len = le32(d, 20)? as usize;
        total_frames = le32(d, 24)?;
        final_blocks = le32(d, 28)?;
        pos = 32;
        if flags & 4 != 0 {
            pos += 4;
            hl += 4;
        }
        if flags & 16 != 0 {
            seektable_len = (le32(d, pos)? as usize).saturating_mul(4);
            pos += 4;
            hl += 4;
        } else {
            seektable_len = (total_frames as usize).saturating_mul(4);
        }
        header_len = hl;
        bps = if flags & 1 != 0 {
            8
        } else if flags & 8 != 0 {
            24
        } else {
            16
        };
        blocks_per_frame = if version >= 3950 {
            73728 * 4
        } else if version >= 3900 || (version >= 3800 && compression >= 4000) {
            73728
        } else {
            9216
        };
        if flags & 32 == 0 {
            pos += wavheader_len;
        }
    }
    if total_frames == 0 {
        return Err(Error::Invalid("no frames"));
    }
    if (total_frames as usize) > data.len() / 4 + 1 || seektable_len / 4 < total_frames as usize {
        return Err(Error::Invalid("seek table"));
    }
    if blocks_per_frame == 0 || blocks_per_frame > MAX_FRAME_BLOCKS {
        return Err(Error::Invalid("blocks per frame"));
    }
    let n = total_frames as usize;
    let mut first = junk + descriptor_len + header_len + seektable_len + wavheader_len;
    if version < 3810 {
        first += n;
    }
    let mut frames = vec![FrameRef { pos: first as u64, size: 0, blocks: blocks_per_frame, skip: 0 }; n];
    // the seek table follows the header (for version 3.98 and later the descriptor's length counts it)
    let table_at = if version >= 3980 { junk + descriptor_len + header_len } else { junk + pos };
    le32(data, table_at)?;
    for i in 1..n {
        let e = le32(data, table_at + 4 * i)?;
        frames[i].pos = u64::from(e) + junk as u64;
        frames[i - 1].size = frames[i].pos.saturating_sub(frames[i - 1].pos);
        frames[i].skip = ((frames[i].pos.wrapping_sub(frames[0].pos)) & 3) as u32;
    }
    frames[n - 1].blocks = final_blocks;
    let last_pos = frames[n - 1].pos;
    let mut final_size = (data.len() as u64).saturating_sub(last_pos).saturating_sub(wavtail_len as u64);
    final_size -= final_size & 3;
    if final_size == 0 {
        final_size = u64::from(final_blocks) * 8;
    }
    frames[n - 1].size = final_size;
    for f in &mut frames {
        if f.skip != 0 {
            f.pos = f.pos.saturating_sub(u64::from(f.skip));
            f.size += u64::from(f.skip);
        }
        f.size = (f.size + 3) & !3;
    }
    let total_blocks = u64::from(blocks_per_frame) * (n as u64 - 1) + u64::from(final_blocks);
    Ok(File { params: Params { version, compression_level: compression, flags, channels, bits: bps, sample_rate }, frames, blocks_per_frame, total_blocks })
}

/// A decoded file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded {
    pub params: Params,
    /// Planar samples as [`Decoder::decode_frame`] returns them.
    pub planes: Vec<Vec<i32>>,
    /// The number of frames whose CRC did not match.
    pub crc_failures: usize,
}

/// Decodes a whole `.ape` file.
pub fn decode_file(data: &[u8]) -> Result<Decoded> {
    let f = parse_file(data)?;
    if f.total_blocks.saturating_mul(u64::from(f.params.channels)) > MAX_FILE_VALUES {
        return Err(Error::Unsupported("file too large"));
    }
    let mut dec = Decoder::new(f.params)?;
    let mut planes: Vec<Vec<i32>> = vec![Vec::new(); usize::from(f.params.channels)];
    let mut crc_failures = 0;
    for i in 0..f.frames.len() {
        let pkt = f.packet(data, i)?;
        let fr = dec.decode_frame(&pkt)?;
        crc_failures += usize::from(!fr.crc_ok);
        for (a, b) in planes.iter_mut().zip(fr.planes) {
            a.extend(b);
        }
    }
    Ok(Decoded { params: f.params, planes, crc_failures })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn garbage_never_panics() {
        let mut x = 0x1234_5678u32;
        for n in 0..300 {
            let mut d: Vec<u8> = (0..(40 + n % 300))
                .map(|_| {
                    x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                    (x >> 24) as u8
                })
                .collect();
            d[..4].copy_from_slice(b"MAC ");
            d[4..6].copy_from_slice(&(3990u16).to_le_bytes());
            let _ = decode_file(&d);
            if let Ok(mut dec) = Decoder::new(Params { version: 3990, compression_level: 2000, flags: 0, channels: 2, bits: 16, sample_rate: 44100 }) {
                let _ = dec.decode_frame(&d);
            }
        }
    }

    #[test]
    fn sign_is_inverse() {
        assert_eq!(apesign(5), -1);
        assert_eq!(apesign(-5), 1);
        assert_eq!(apesign(0), 0);
    }
}
