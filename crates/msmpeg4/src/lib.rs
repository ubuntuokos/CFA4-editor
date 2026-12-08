//! Microsoft MPEG-4 versions 1, 2 and 3 (MS MPEG-4 v1 `MPG4` / `MP41`, v2 `MP42` / `DIV2`, v3
//! `MP43` / `DIV3` / `DIV4` ..., Matroska `V_MPEG4/MS/V3`) decoder, a Rust re-expression of FFmpeg n7.1.1 `libavcodec/msmpeg4dec.c`,
//! `msmpeg4.c`, `msmpeg4data.c` and the H.263 / MPEG-4 helpers they use (motion vector
//! prediction, DC / AC prediction, half-pel motion compensation, the simple IDCT). Pure safe
//! Rust, no dependencies but `thiserror`.
//!
//! Intra and predicted pictures with one motion vector per 16x16 macroblock; the pictures are
//! planar YUV 4:2:0. Damaged pictures return an error (no error concealment).

mod data;
mod dsp;
mod vlc;

use dsp::{RefPlane, idct_add, idct_put, mc_block};
use thiserror::Error;
use vlc::{Bits, Vlc};

/// MS MPEG-4 v3 decoding errors.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum Error {
    #[error("MS MPEG-4: invalid frame: {0}")]
    Invalid(&'static str),
}

/// The bitstream version: they share the macroblock layer of H.263 (versions 1 and 2) or the
/// own coded block pattern and motion tables (version 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Version {
    /// `MPG4`, `MP41` (FFmpeg `msmpeg4v1`).
    V1,
    /// `MP42`, `DIV2` (FFmpeg `msmpeg4v2`).
    V2,
    /// `MP43`, `DIV3`, `DIV4` ... (FFmpeg `msmpeg4v3`).
    V3,
}

fn inv<T>(why: &'static str) -> Result<T, Error> {
    Err(Error::Invalid(why))
}

/// Largest picture side accepted (FFmpeg's `av_image_check_size` limit is far larger; this keeps
/// the allocation of a damaged header bounded).
const MAX_SIDE: u32 = 16384;

/// A decoded picture: planar YUV 4:2:0, tightly packed (`Y`, `U`, `V`; chroma at half the width
/// and height, rounded up).
#[derive(Clone, Debug, Default)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub planes: Vec<Vec<u8>>,
    /// Whether this was a key (intra) picture.
    pub key: bool,
}

impl Picture {
    /// Width and height of plane `i`.
    pub fn plane_size(&self, i: usize) -> (usize, usize) {
        let (w, h) = (self.width as usize, self.height as usize);
        if i == 0 { (w, h) } else { (w.div_ceil(2), h.div_ceil(2)) }
    }
}

/// `Some(true)` for an intra picture, `Some(false)` for a predicted one, `None` when the two
/// picture type bits are not a valid MS MPEG-4 v3 picture type.
pub fn is_key_frame(data: &[u8]) -> Option<bool> {
    is_key_frame_version(Version::V3, data)
}

/// Like [`is_key_frame`] for any version (a version 1 picture starts with a start code and a
/// frame number).
pub fn is_key_frame_version(version: Version, data: &[u8]) -> Option<bool> {
    let ty = if version == Version::V1 {
        if data.get(..4)? != [0, 0, 1, 0] {
            return None;
        }
        (data.get(4)? >> 1) & 3
    } else {
        data.first()? >> 6
    };
    match ty {
        0 => Some(true),
        1 => Some(false),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------
// Tables

/// A run / level table (FFmpeg `RLTable`).
struct RlTable {
    vlc: Vlc,
    run: &'static [i8],
    level: &'static [i8],
    /// Number of table entries (the escape is symbol `n`).
    n: usize,
    /// Entries from `last` on end a block.
    last: usize,
    max_level: [[i8; 65]; 2],
    max_run: [[i8; 65]; 2],
}

impl RlTable {
    fn new(codes: &'static [[u16; 2]], run: &'static [i8], level: &'static [i8], last: usize) -> RlTable {
        let n = level.len();
        let pairs: Vec<(u32, u8)> = codes.iter().map(|c| (u32::from(c[0]), c[1] as u8)).collect();
        let mut max_level = [[0i8; 65]; 2];
        let mut max_run = [[0i8; 65]; 2];
        for l in 0..2 {
            let (start, end) = if l == 0 { (0, last) } else { (last, n) };
            for i in start..end {
                let (r, lv) = (run.get(i).copied().unwrap_or(0), level.get(i).copied().unwrap_or(0));
                if let (Some(ml), Some(mr)) = (max_level[l].get_mut(r.max(0) as usize), max_run[l].get_mut(lv.max(0) as usize)) {
                    *ml = (*ml).max(lv);
                    *mr = (*mr).max(r);
                }
            }
        }
        RlTable { vlc: Vlc::new(&pairs), run, level, n, last, max_level, max_run }
    }

    /// FFmpeg's `rl_vlc` element for the next code: `(run, level)` with the run as stored there
    /// (table run + 1, plus 192 for a last coefficient; 66 for an escape or a damaged code) and
    /// the level already scaled by `qmul` / `qadd` (an escape is level 0, a damaged code 64).
    fn entry(&self, b: &mut Bits<'_>, qmul: i32, qadd: i32) -> (i32, i32) {
        match self.vlc.get(b) {
            None => (66, 64),
            Some(sym) if sym >= self.n => (66, 0),
            Some(sym) => {
                let mut run = i32::from(self.run.get(sym).copied().unwrap_or(0)) + 1;
                let level = i32::from(self.level.get(sym).copied().unwrap_or(0)) * qmul + qadd;
                if sym >= self.last {
                    run += 192;
                }
                (run, level)
            }
        }
    }
}

struct MvTable {
    vlc: Vlc,
    x: &'static [u8],
    y: &'static [u8],
}

struct Tables {
    rl: [RlTable; 6],
    mb_non_intra: Vlc,
    mb_intra: Vlc,
    dc: [[Vlc; 2]; 2],
    mv: [MvTable; 2],
    v12: V12Tables,
}

/// The tables of versions 1 and 2.
struct V12Tables {
    intra_mcbpc: Vlc,
    inter_mcbpc: Vlc,
    cbpy: Vlc,
    mv: Vlc,
    v2_mb_type: Vlc,
    v2_intra_cbpc: Vlc,
    /// Luminance and chrominance DC (symbol = level + 256).
    v2_dc: [Vlc; 2],
}

impl V12Tables {
    fn new() -> V12Tables {
        use data::*;
        // `init_h263_dc_for_msmpeg4`
        let dc = |tab: &[(u32, u8); 13]| {
            let mut codes = Vec::with_capacity(512);
            for level in -256i32..256 {
                let size = 32 - level.unsigned_abs().leading_zeros();
                let l = if level < 0 { (-level) as u32 ^ ((1u32 << size) - 1) } else { level as u32 };
                let (c, len) = tab.get(size as usize).copied().unwrap_or((0, 0));
                // "M$ does not like compatibility"
                let mut code = c ^ ((1u32 << len) - 1);
                let mut len = len;
                if size > 0 {
                    code = (code << size) | l;
                    len += size as u8;
                    if size > 8 {
                        code = (code << 1) | 1;
                        len += 1;
                    }
                }
                codes.push((code, len));
            }
            Vlc::new(&codes)
        };
        V12Tables {
            intra_mcbpc: Vlc::new(&H263_INTRA_MCBPC),
            inter_mcbpc: Vlc::new(&H263_INTER_MCBPC),
            cbpy: Vlc::new(&H263_CBPY),
            mv: Vlc::new(&H263_MVTAB),
            v2_mb_type: Vlc::new(&V2_MB_TYPE),
            v2_intra_cbpc: Vlc::new(&V2_INTRA_CBPC),
            v2_dc: [dc(&MPEG4_DCTAB_LUM), dc(&MPEG4_DCTAB_CHROM)],
        }
    }
}

fn pairs32(t: &[[u32; 2]]) -> Vec<(u32, u8)> {
    t.iter().map(|c| (c[0], c[1] as u8)).collect()
}

impl Tables {
    fn new() -> Tables {
        use data::*;
        let mv = |code: &[u16], bits: &[u8], x: &'static [u8], y: &'static [u8]| MvTable {
            vlc: Vlc::new(&code.iter().zip(bits).map(|(&c, &l)| (u32::from(c), l)).collect::<Vec<_>>()),
            x,
            y,
        };
        Tables {
            rl: [
                RlTable::new(&RL0_VLC, &RL0_RUN, &RL0_LEVEL, 85),
                RlTable::new(&RL1_VLC, &RL1_RUN, &RL1_LEVEL, 119),
                RlTable::new(&RL2_VLC, &RL2_RUN, &RL2_LEVEL, 67),
                RlTable::new(&RL3_VLC, &RL3_RUN, &RL3_LEVEL, 81),
                RlTable::new(&RL4_VLC, &RL4_RUN, &RL4_LEVEL, 99),
                RlTable::new(&RL5_VLC, &RL5_RUN, &RL5_LEVEL, 58),
            ],
            mb_non_intra: Vlc::new(&pairs32(&MB_NON_INTRA)),
            mb_intra: Vlc::new(&MB_I_TABLE.iter().map(|c| (u32::from(c[0]), c[1] as u8)).collect::<Vec<_>>()),
            dc: [
                [Vlc::new(&pairs32(&DC_TABLE_0_0)), Vlc::new(&pairs32(&DC_TABLE_0_1))],
                [Vlc::new(&pairs32(&DC_TABLE_1_0)), Vlc::new(&pairs32(&DC_TABLE_1_1))],
            ],
            mv: [mv(&MV0_CODE, &MV0_BITS, &MV0_X, &MV0_Y), mv(&MV1_CODE, &MV1_BITS, &MV1_X, &MV1_Y)],
            v12: V12Tables::new(),
        }
    }
}

/// The index of the escape symbol of the motion vector tables.
const MV_ESCAPE: usize = 1099;
/// The escape symbol of the DC tables.
const DC_MAX: i32 = 119;

/// FFmpeg's `ff_inverse[i]` (`ceil(2^32 / i)`).
fn inverse(i: i32) -> i64 {
    (1u64 << 32).div_ceil(i as u64) as i64
}

/// `FASTDIV` as the x86 build of `ff_msmpeg4_pred_dc` computes it: the high word of the signed
/// product with the inverse (a floor division, off by one below zero for exact multiples).
fn fastdiv(x: i32, scale: i32) -> i32 {
    ((i64::from(x) * inverse(scale)) >> 32) as i32
}

// ---------------------------------------------------------------------------------------------
// Pictures

/// A frame buffer of macroblock-aligned planes (the decoder works on the aligned size, as
/// FFmpeg does; the picture is cropped on output).
#[derive(Clone)]
struct Frame {
    y: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
}

/// One macroblock's six coefficient blocks and their last indexes.
struct Mb {
    block: [[i16; 64]; 6],
    last_index: [i32; 6],
}

fn median(a: i32, b: i32, c: i32) -> i32 {
    a.max(b).min(a.min(b).max(c))
}

/// An MS MPEG-4 v3 decoder for pictures of a fixed size.
pub struct Decoder {
    version: Version,
    width: u32,
    height: u32,
    mbw: usize,
    mbh: usize,
    tables: Tables,
    /// The previous decoded picture (the reference of predicted pictures).
    last: Option<Frame>,
    // state kept from picture to picture
    slice_height: usize,
    flipflop_rounding: bool,
    no_rounding: bool,
    // luma (2*mbw+1 x 2*mbh+1 blocks) and chroma (mbw+1 x mbh+1 blocks) predictors, with a
    // border row above and a border column on the left
    dc: [Vec<i16>; 3],
    ac: [Vec<i16>; 3],
    coded_block: Vec<u8>,
    mb_intra_table: Vec<bool>,
    // per-picture parameters
    key: bool,
    qscale: i32,
    y_dc_scale: i32,
    c_dc_scale: i32,
    rl_table_index: usize,
    rl_chroma_table_index: usize,
    dc_table_index: usize,
    mv_table_index: usize,
    use_skip_mb_code: bool,
    esc3_level_length: u32,
    esc3_run_length: u32,
    // per-picture macroblock state
    mvs: Vec<(i32, i32)>,
    first_slice_line: bool,
    ac_pred: bool,
    /// Version 1 DC predictors (`last_dc`).
    last_dc: [i32; 3],
}

impl Decoder {
    /// A decoder for pictures of `width` x `height` (taken from the container).
    pub fn new(width: u32, height: u32) -> Result<Decoder, Error> {
        Decoder::with_version(Version::V3, width, height)
    }

    /// A decoder for pictures of `width` x `height` of the given bitstream version.
    pub fn with_version(version: Version, width: u32, height: u32) -> Result<Decoder, Error> {
        if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
            return inv("picture size");
        }
        let mbw = (width as usize).div_ceil(16);
        let mbh = (height as usize).div_ceil(16);
        let lw = 2 * mbw + 1;
        let lh = 2 * mbh + 1;
        let (cw, ch) = (mbw + 1, mbh + 1);
        let mut d = Decoder {
            version,
            width,
            height,
            mbw,
            mbh,
            tables: Tables::new(),
            last: None,
            slice_height: mbh,
            flipflop_rounding: false,
            no_rounding: false,
            dc: [vec![1024; lw * lh], vec![1024; cw * ch], vec![1024; cw * ch]],
            ac: [vec![0; lw * lh * 16], vec![0; cw * ch * 16], vec![0; cw * ch * 16]],
            coded_block: vec![0; lw * lh],
            mb_intra_table: vec![true; mbw * mbh],
            key: true,
            qscale: 1,
            y_dc_scale: 8,
            c_dc_scale: 8,
            rl_table_index: 0,
            rl_chroma_table_index: 0,
            dc_table_index: 0,
            mv_table_index: 0,
            use_skip_mb_code: false,
            esc3_level_length: 0,
            esc3_run_length: 0,
            mvs: Vec::new(),
            first_slice_line: true,
            ac_pred: false,
            last_dc: [128; 3],
        };
        d.reset();
        Ok(d)
    }

    /// Forget the reference picture and the predictor state (after a seek).
    pub fn reset(&mut self) {
        self.last = None;
        self.slice_height = self.mbh;
        self.flipflop_rounding = false;
        self.no_rounding = false;
        for v in &mut self.dc {
            v.fill(1024);
        }
        for v in &mut self.ac {
            v.fill(0);
        }
        self.coded_block.fill(0);
        self.mb_intra_table.fill(true);
    }

    fn new_frame(&self, gray: bool) -> Frame {
        let luma = vec![if gray { 128 } else { 0 }; self.mbw * 16 * self.mbh * 16];
        let chroma = vec![128; self.mbw * 8 * self.mbh * 8];
        Frame { y: luma, u: chroma.clone(), v: chroma }
    }

    /// Decode one picture.
    pub fn decode(&mut self, data: &[u8]) -> Result<Picture, Error> {
        let mut b = Bits::new(data);
        // FFmpeg refuses pictures that cannot hold even one bit per macroblock
        if (b.left() as i64) * 8 < (self.mbw * self.mbh) as i64 {
            return inv("picture too small");
        }
        if self.version == Version::V1 {
            if b.get(32) != 0x100 {
                return inv("start code");
            }
            b.skip(5); // frame number
        }
        let ptype = b.get(2) + 1;
        if ptype != 1 && ptype != 2 {
            return inv("picture type");
        }
        self.key = ptype == 1;
        self.qscale = b.get(5) as i32;
        if self.qscale == 0 {
            return inv("qscale");
        }
        if self.key {
            let code = b.get(5) as usize;
            if self.version == Version::V1 {
                if code == 0 || code > self.mbh {
                    return inv("slice height");
                }
                self.slice_height = code;
            } else {
                // 0x17: one slice, 0x18: two slices, ...
                if code < 0x17 {
                    return inv("slice code");
                }
                self.slice_height = self.mbh / (code - 0x16);
            }
            if self.version == Version::V3 {
                self.rl_chroma_table_index = b.decode012() as usize;
                self.rl_table_index = b.decode012() as usize;
                self.dc_table_index = usize::from(b.get1());
            } else {
                self.rl_chroma_table_index = 2;
                self.rl_table_index = 2;
                self.dc_table_index = 0; // not used
            }
            self.no_rounding = true;
        } else {
            if self.version == Version::V3 {
                self.use_skip_mb_code = b.get1();
                self.rl_table_index = b.decode012() as usize;
                self.rl_chroma_table_index = self.rl_table_index;
                self.dc_table_index = usize::from(b.get1());
                self.mv_table_index = usize::from(b.get1());
            } else {
                self.use_skip_mb_code = self.version == Version::V1 || b.get1();
                self.rl_table_index = 2;
                self.rl_chroma_table_index = 2;
                self.dc_table_index = 0; // not used
                self.mv_table_index = 0;
            }
            if self.flipflop_rounding {
                self.no_rounding = !self.no_rounding;
            } else {
                self.no_rounding = false;
            }
        }
        self.esc3_level_length = 0;
        self.esc3_run_length = 0;
        let q = self.qscale as usize;
        if self.version == Version::V3 {
            // FFmpeg's default `-bug autodetect` selects these DC scale tables
            self.y_dc_scale = i32::from(data::Y_DC_SCALE.get(q).copied().unwrap_or(8));
            self.c_dc_scale = i32::from(data::C_DC_SCALE.get(q).copied().unwrap_or(8));
        } else {
            // the MPEG-1 DC scale table: always 8
            self.y_dc_scale = 8;
            self.c_dc_scale = 8;
        }
        if self.slice_height == 0 {
            return inv("slice height");
        }

        if self.last.is_none() && !self.key {
            // a stream that does not start with a key picture predicts from mid-grey
            self.last = Some(self.new_frame(true));
        }
        let mut cur = self.new_frame(false);
        self.mvs = vec![(0, 0); (self.mbh + 1) * (self.mbw + 2)];

        let (mut mb_x, mut mb_y) = (0usize, 0usize);
        let mut res = self.decode_slice(&mut b, &mut cur, &mut mb_x, &mut mb_y);
        while mb_y < self.mbh {
            if res.is_err() || mb_x != 0 || mb_y % self.slice_height != 0 || b.left() < 0 {
                break;
            }
            self.clean_buffers(mb_x, mb_y);
            res = self.decode_slice(&mut b, &mut cur, &mut mb_x, &mut mb_y);
        }
        res?;
        if mb_y < self.mbh {
            return inv("slice end not reached");
        }
        if self.key {
            self.decode_ext_header(&b, data.len());
        }

        let pic = self.crop(&cur);
        self.last = Some(cur);
        Ok(pic)
    }

    /// `ff_msmpeg4_decode_ext_header` for version 3: the frame rate, bit rate and the rounding
    /// flip-flop that follow the macroblocks of an intra picture.
    fn decode_ext_header(&mut self, b: &Bits<'_>, size: usize) {
        let left = (size * 8) as isize - b.pos as isize;
        let length = if self.version == Version::V3 { 17 } else { 16 };
        if left >= length && left < length + 8 {
            let mut bits = b.clone();
            bits.skip(5);
            let _bit_rate = bits.get(11) * 1024;
            self.flipflop_rounding = self.version == Version::V3 && bits.get1();
        } else if left < length + 8 {
            self.flipflop_rounding = false;
        }
    }

    fn crop(&self, f: &Frame) -> Picture {
        let (w, h) = (self.width as usize, self.height as usize);
        let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
        let (sy, sc) = (self.mbw * 16, self.mbw * 8);
        let take = |p: &[u8], stride: usize, w: usize, h: usize| -> Vec<u8> {
            let mut out = Vec::with_capacity(w * h);
            for y in 0..h {
                out.extend_from_slice(p.get(y * stride..y * stride + w).unwrap_or(&[]));
            }
            out
        };
        Picture { width: self.width, height: self.height, planes: vec![take(&f.y, sy, w, h), take(&f.u, sc, cw, ch), take(&f.v, sc, cw, ch)], key: self.key }
    }

    // -----------------------------------------------------------------------------------------
    // Predictor grids

    fn lidx(&self, r: isize, c: isize) -> usize {
        ((r + 1) as usize) * (2 * self.mbw + 1) + (c + 1) as usize
    }

    fn cidx(&self, r: isize, c: isize) -> usize {
        ((r + 1) as usize) * (self.mbw + 1) + (c + 1) as usize
    }

    /// Grid position of block `n` of macroblock `(mb_x, mb_y)`: `(plane, row, column)`.
    fn block_pos(&self, n: usize, mb_x: usize, mb_y: usize) -> (usize, isize, isize) {
        if n < 4 { (0, (2 * mb_y + (n >> 1)) as isize, (2 * mb_x + (n & 1)) as isize) } else { (n - 3, mb_y as isize, mb_x as isize) }
    }

    fn gidx(&self, plane: usize, r: isize, c: isize) -> usize {
        if plane == 0 { self.lidx(r, c) } else { self.cidx(r, c) }
    }

    /// `ff_mpeg4_clean_buffers`: forget the AC predictors around the start of a new slice.
    fn clean_buffers(&mut self, mb_x: usize, mb_y: usize) {
        let l_wrap = 2 * self.mbw + 1;
        let c_wrap = self.mbw + 1;
        let l_xy = self.lidx(2 * mb_y as isize - 1, 2 * mb_x as isize - 1);
        let c_xy = self.cidx(mb_y as isize - 1, mb_x as isize - 1);
        for (plane, xy, count) in [(0, l_xy, l_wrap * 2 + 1), (1, c_xy, c_wrap + 1), (2, c_xy, c_wrap + 1)] {
            let end = ((xy + count) * 16).min(self.ac[plane].len());
            if let Some(s) = self.ac[plane].get_mut(xy * 16..end) {
                s.fill(0);
            }
        }
    }

    /// `ff_clean_intra_table_entries`: an inter macroblock resets its DC / AC predictors.
    fn clean_intra_table_entries(&mut self, mb_x: usize, mb_y: usize) {
        for n in 0..6 {
            let (p, r, c) = self.block_pos(n, mb_x, mb_y);
            let i = self.gidx(p, r, c);
            if let Some(v) = self.dc[p].get_mut(i) {
                *v = 1024;
            }
            if let Some(s) = self.ac[p].get_mut(i * 16..i * 16 + 16) {
                s.fill(0);
            }
        }
        if let Some(f) = self.mb_intra_table.get_mut(mb_y * self.mbw + mb_x) {
            *f = false;
        }
    }

    // -----------------------------------------------------------------------------------------
    // Slices and macroblocks

    /// `decode_slice` of `h263dec.c` for MS MPEG-4: decodes macroblock rows from `(mb_x, mb_y)`
    /// until the slice ends (`slice_height` rows) or the picture does.
    fn decode_slice(&mut self, b: &mut Bits<'_>, cur: &mut Frame, mb_x: &mut usize, mb_y: &mut usize) -> Result<(), Error> {
        let resync_x = *mb_x;
        let resync_y = *mb_y;
        self.first_slice_line = true;
        while *mb_y < self.mbh {
            if resync_y + self.slice_height == *mb_y {
                return Ok(());
            }
            if self.version == Version::V1 {
                self.last_dc = [128; 3];
            }
            while *mb_x < self.mbw {
                if resync_x == *mb_x && resync_y + 1 == *mb_y {
                    self.first_slice_line = false;
                }
                self.decode_mb(b, cur, *mb_x, *mb_y, resync_x)?;
                *mb_x += 1;
            }
            *mb_x = 0;
            *mb_y += 1;
        }
        Ok(())
    }

    fn mv_at(&self, mb_x: isize, mb_y: isize) -> (i32, i32) {
        let i = ((mb_y + 1) as usize) * (self.mbw + 2) + (mb_x + 1) as usize;
        self.mvs.get(i).copied().unwrap_or((0, 0))
    }

    fn set_mv(&mut self, mb_x: usize, mb_y: usize, mv: (i32, i32)) {
        let i = (mb_y + 1) * (self.mbw + 2) + mb_x + 1;
        if let Some(m) = self.mvs.get_mut(i) {
            *m = mv;
        }
    }

    /// `ff_h263_pred_motion` for the single 16x16 vector of a macroblock.
    fn pred_motion(&self, mb_x: usize, mb_y: usize, resync_x: usize) -> (i32, i32) {
        let (x, y) = (mb_x as isize, mb_y as isize);
        let a = self.mv_at(x - 1, y);
        if self.first_slice_line {
            // slices start at the left edge, so a macroblock in the first line of a slice
            // predicts from its left neighbour only
            if mb_x == resync_x { (0, 0) } else { a }
        } else {
            let bb = self.mv_at(x, y - 1);
            let c = self.mv_at(x + 1, y - 1);
            (median(a.0, bb.0, c.0), median(a.1, bb.1, c.1))
        }
    }

    /// `ff_msmpeg4_decode_motion`.
    fn decode_motion(&self, b: &mut Bits<'_>, pred: (i32, i32)) -> Result<(i32, i32), Error> {
        let t = self.tables.mv.get(self.mv_table_index).ok_or(Error::Invalid("mv table"))?;
        let code = t.vlc.get(b).ok_or(Error::Invalid("motion vector code"))?;
        let (mut mx, mut my);
        if code == MV_ESCAPE {
            mx = b.get(6) as i32;
            my = b.get(6) as i32;
        } else {
            mx = i32::from(t.x.get(code).copied().unwrap_or(0));
            my = i32::from(t.y.get(code).copied().unwrap_or(0));
        }
        mx += pred.0 - 32;
        my += pred.1 - 32;
        // they do not do exactly modulo encoding
        if mx <= -64 {
            mx += 64;
        } else if mx >= 64 {
            mx -= 64;
        }
        if my <= -64 {
            my += 64;
        } else if my >= 64 {
            my -= 64;
        }
        Ok((mx, my))
    }

    /// `msmpeg4v34_decode_mb` followed by the reconstruction of `mpv_reconstruct_mb_internal`.
    fn decode_mb(&mut self, b: &mut Bits<'_>, cur: &mut Frame, mb_x: usize, mb_y: usize, resync_x: usize) -> Result<(), Error> {
        if b.left() <= 0 {
            return inv("out of data");
        }
        let mut mb = Mb { block: [[0; 64]; 6], last_index: [-1; 6] };
        let (skipped, intra, cbp, mv) =
            if self.version == Version::V3 { self.mb_header_v3(b, mb_x, mb_y, resync_x)? } else { self.mb_header_v12(b, mb_x, mb_y, resync_x)? };
        self.set_mv(mb_x, mb_y, if intra { (0, 0) } else { mv });

        if !skipped {
            for i in 0..6 {
                self.decode_block(b, &mut mb, i, (cbp >> (5 - i)) & 1 != 0, intra, mb_x, mb_y)?;
            }
        }

        // reconstruction
        let mb_xy = mb_y * self.mbw + mb_x;
        if !intra {
            if self.mb_intra_table.get(mb_xy).copied().unwrap_or(false) {
                self.clean_intra_table_entries(mb_x, mb_y);
            }
        } else if let Some(f) = self.mb_intra_table.get_mut(mb_xy) {
            *f = true;
        }
        self.reconstruct(cur, &mut mb, mb_x, mb_y, intra, mv);
        Ok(())
    }

    /// `msmpeg4v12_decode_mb` up to the blocks: `(skipped, intra, cbp, mv)`.
    fn mb_header_v12(&mut self, b: &mut Bits<'_>, mb_x: usize, mb_y: usize, resync_x: usize) -> Result<(bool, bool, i32, (i32, i32)), Error> {
        let v2 = self.version == Version::V2;
        let t = &self.tables.v12;
        let intra;
        let mut cbp: i32;
        if !self.key {
            if self.use_skip_mb_code && b.get1() {
                return Ok((true, false, 0, (0, 0)));
            }
            let code = if v2 { t.v2_mb_type.get(b) } else { t.inter_mcbpc.get(b) };
            let code = match code {
                Some(c) if c <= 7 => c as i32,
                _ => return inv("cbpc"),
            };
            intra = code >> 2 != 0;
            cbp = code & 3;
        } else {
            intra = true;
            let c = if v2 { t.v2_intra_cbpc.get(b) } else { t.intra_mcbpc.get(b) };
            cbp = match c {
                Some(c) if c <= 3 => c as i32,
                _ => return inv("cbpc"),
            };
        }
        let mut mv = (0, 0);
        if !intra {
            let cbpy = t.cbpy.get(b).ok_or(Error::Invalid("cbpy"))? as i32;
            cbp |= cbpy << 2;
            if self.version == Version::V1 || (cbp & 3) != 3 {
                cbp ^= 0x3C;
            }
            let pred = self.pred_motion(mb_x, mb_y, resync_x);
            mv.0 = self.decode_motion_v2(b, pred.0)?;
            mv.1 = self.decode_motion_v2(b, pred.1)?;
        } else {
            if v2 {
                self.ac_pred = b.get1();
            } else {
                self.ac_pred = false;
            }
            let v = self.tables.v12.cbpy.get(b).ok_or(Error::Invalid("cbpy"))? as i32;
            cbp |= v << 2;
            if !v2 && !self.key {
                cbp ^= 0x3C;
            }
        }
        Ok((false, intra, cbp, mv))
    }

    /// `msmpeg4v2_decode_motion` (H.263 motion vector differences with `f_code` 1).
    fn decode_motion_v2(&self, b: &mut Bits<'_>, pred: i32) -> Result<i32, Error> {
        let code = self.tables.v12.mv.get(b).ok_or(Error::Invalid("motion vector code"))? as i32;
        if code == 0 {
            return Ok(pred);
        }
        let mut val = code;
        if b.get1() {
            val = -val;
        }
        val += pred;
        if val <= -64 {
            val += 64;
        } else if val >= 64 {
            val -= 64;
        }
        Ok(val)
    }

    /// `msmpeg4v34_decode_mb` up to the blocks: `(skipped, intra, cbp, mv)`.
    fn mb_header_v3(&mut self, b: &mut Bits<'_>, mb_x: usize, mb_y: usize, resync_x: usize) -> Result<(bool, bool, i32, (i32, i32)), Error> {
        let intra;
        let mut mv = (0, 0);
        let mut skipped = false;
        let mut cbp: i32 = 0;
        if !self.key {
            if self.use_skip_mb_code && b.get1() {
                skipped = true;
                intra = false;
            } else {
                let code = self.tables.mb_non_intra.get(b).map_or(-1, |c| c as i32);
                intra = (!code & 0x40) != 0;
                cbp = code & 0x3f;
            }
        } else {
            intra = true;
            let code = self.tables.mb_intra.get(b).map_or(-1, |c| c as i32);
            for i in 0..6 {
                let mut val = (code >> (5 - i)) & 1;
                if i < 4 {
                    // predict the coded block pattern
                    let (_, r, c) = self.block_pos(i as usize, mb_x, mb_y);
                    let xy = self.lidx(r, c);
                    let a = self.coded_block.get(xy - 1).copied().unwrap_or(0);
                    let bb = self.coded_block.get(xy - 1 - (2 * self.mbw + 1)).copied().unwrap_or(0);
                    let cc = self.coded_block.get(xy - (2 * self.mbw + 1)).copied().unwrap_or(0);
                    let pred = if bb == cc { a } else { cc };
                    val ^= i32::from(pred);
                    if let Some(s) = self.coded_block.get_mut(xy) {
                        *s = val as u8;
                    }
                }
                cbp |= val << (5 - i);
            }
        }

        if skipped {
            // nothing to decode: a zero vector and no residue
        } else if !intra {
            let pred = self.pred_motion(mb_x, mb_y, resync_x);
            mv = self.decode_motion(b, pred)?;
        } else {
            self.ac_pred = b.get1();
        }
        Ok((skipped, intra, cbp, mv))
    }

    fn reconstruct(&self, cur: &mut Frame, mb: &mut Mb, mb_x: usize, mb_y: usize, intra: bool, mv: (i32, i32)) {
        let (ys, cs) = (self.mbw * 16, self.mbw * 8);
        let yoff = [mb_y * 16 * ys + mb_x * 16, mb_y * 16 * ys + mb_x * 16 + 8, (mb_y * 16 + 8) * ys + mb_x * 16, (mb_y * 16 + 8) * ys + mb_x * 16 + 8];
        let coff = mb_y * 8 * cs + mb_x * 8;
        if intra {
            for n in 0..6 {
                self.dequant_intra(&mut mb.block[n], n);
            }
            for n in 0..4 {
                idct_put(&mut cur.y, yoff[n], ys, &mut mb.block[n]);
            }
            idct_put(&mut cur.u, coff, cs, &mut mb.block[4]);
            idct_put(&mut cur.v, coff, cs, &mut mb.block[5]);
            return;
        }
        // motion compensation from the previous picture
        if let Some(last) = &self.last {
            let (mx, my) = mv;
            let dxy = (((my & 1) << 1) | (mx & 1)) as u8;
            let sx = (mb_x * 16) as i64 + i64::from(mx >> 1);
            let sy = (mb_y * 16) as i64 + i64::from(my >> 1);
            let uvdxy = dxy | (my & 2) as u8 | ((mx & 2) >> 1) as u8;
            let (uvx, uvy) = (sx >> 1, sy >> 1);
            let nr = self.no_rounding;
            let lp = RefPlane { data: &last.y, w: ys, h: self.mbh * 16 };
            mc_block(&mut cur.y, mb_y * 16 * ys + mb_x * 16, ys, &lp, sx, sy, dxy, 16, nr);
            let up = RefPlane { data: &last.u, w: cs, h: self.mbh * 8 };
            mc_block(&mut cur.u, coff, cs, &up, uvx, uvy, uvdxy, 8, nr);
            let vp = RefPlane { data: &last.v, w: cs, h: self.mbh * 8 };
            mc_block(&mut cur.v, coff, cs, &vp, uvx, uvy, uvdxy, 8, nr);
        }
        for n in 0..4 {
            if mb.last_index[n] >= 0 {
                idct_add(&mut cur.y, yoff[n], ys, &mut mb.block[n]);
            }
        }
        if mb.last_index[4] >= 0 {
            idct_add(&mut cur.u, coff, cs, &mut mb.block[4]);
        }
        if mb.last_index[5] >= 0 {
            idct_add(&mut cur.v, coff, cs, &mut mb.block[5]);
        }
    }

    /// `dct_unquantize_h263_intra_c` (the picture has no AIC): the DC scaled, the AC levels
    /// expanded with `2q` and `(q - 1) | 1`.
    fn dequant_intra(&self, block: &mut [i16; 64], n: usize) {
        let scale = if n < 4 { self.y_dc_scale } else { self.c_dc_scale };
        block[0] = (i32::from(block[0]) * scale) as i16;
        let qmul = self.qscale << 1;
        let qadd = (self.qscale - 1) | 1;
        for v in block.iter_mut().skip(1) {
            let level = i32::from(*v);
            if level != 0 {
                *v = if level < 0 { level * qmul - qadd } else { level * qmul + qadd } as i16;
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // Blocks

    /// `ff_msmpeg4_pred_dc` (version 3): the DC prediction and its direction (0 = left, 1 = top);
    /// returns the position of the block's own predictor too.
    fn pred_dc(&self, n: usize, mb_x: usize, mb_y: usize) -> (i32, i32, usize) {
        let scale = if n < 4 { self.y_dc_scale } else { self.c_dc_scale };
        let (p, r, c) = self.block_pos(n, mb_x, mb_y);
        let wrap = if p == 0 { 2 * self.mbw + 1 } else { self.mbw + 1 };
        let xy = self.gidx(p, r, c);
        let get = |i: usize| i32::from(self.dc[p].get(i).copied().unwrap_or(1024));
        let mut a = get(xy - 1);
        let mut b = get(xy - 1 - wrap);
        let mut cc = get(xy - wrap);
        if self.first_slice_line && n & 2 == 0 {
            b = 1024;
            cc = 1024;
        }
        let half = scale >> 1;
        a = fastdiv(a + half, scale);
        b = fastdiv(b + half, scale);
        cc = fastdiv(cc + half, scale);
        if (a - b).abs() <= (b - cc).abs() { (cc, 1, xy) } else { (a, 0, xy) }
    }

    /// `msmpeg4_decode_dc`: the DC level of block `n` and the prediction direction.
    fn decode_dc(&mut self, b: &mut Bits<'_>, n: usize, mb_x: usize, mb_y: usize) -> Result<(i32, i32), Error> {
        if self.version != Version::V3 {
            let sym = self.tables.v12.v2_dc[usize::from(n >= 4)].get(b).ok_or(Error::Invalid("illegal dc vlc"))?;
            let mut level = sym as i32 - 256;
            if self.version == Version::V1 {
                let i = if n < 4 { 0 } else { n - 3 };
                level += self.last_dc.get(i).copied().unwrap_or(128);
                if let Some(p) = self.last_dc.get_mut(i) {
                    *p = level;
                }
                return Ok((level, -1));
            }
            let (pred, dir, xy) = self.pred_dc(n, mb_x, mb_y);
            level += pred;
            let scale = if n < 4 { self.y_dc_scale } else { self.c_dc_scale };
            let p = if n < 4 { 0 } else { n - 3 };
            if let Some(v) = self.dc[p].get_mut(xy) {
                *v = (level * scale) as i16;
            }
            return Ok((level, dir));
        }
        let table = self.tables.dc.get(self.dc_table_index).and_then(|t| t.get(usize::from(n >= 4)));
        let mut level = match table {
            Some(t) => t.get(b).map_or(-1, |s| s as i32),
            None => -1,
        };
        if level == DC_MAX {
            level = b.get(8) as i32;
            if b.get1() {
                level = -level;
            }
        } else if level != 0 && b.get1() {
            level = -level;
        }
        let (pred, dir, xy) = self.pred_dc(n, mb_x, mb_y);
        level += pred;
        let scale = if n < 4 { self.y_dc_scale } else { self.c_dc_scale };
        let p = if n < 4 { 0 } else { n - 3 };
        if let Some(v) = self.dc[p].get_mut(xy) {
            *v = (level * scale) as i16;
        }
        Ok((level, dir))
    }

    /// `ff_mpeg4_pred_ac` (all macroblocks of a picture share one qscale, so the rescaling
    /// branch cannot occur).
    fn pred_ac(&mut self, block: &mut [i16; 64], n: usize, dir: i32, mb_x: usize, mb_y: usize) {
        let (p, r, c) = self.block_pos(n, mb_x, mb_y);
        let wrap = if p == 0 { 2 * self.mbw + 1 } else { self.mbw + 1 };
        let xy = self.gidx(p, r, c);
        if self.ac_pred {
            if dir == 0 {
                // left: its first column
                if let Some(nb) = self.ac[p].get((xy - 1) * 16..(xy - 1) * 16 + 16) {
                    for i in 1..8 {
                        block[i << 3] = block[i << 3].wrapping_add(nb[i]);
                    }
                }
            } else if let Some(nb) = self.ac[p].get((xy - wrap) * 16..(xy - wrap) * 16 + 16) {
                // top: its first row
                for i in 1..8 {
                    block[i] = block[i].wrapping_add(nb[i + 8]);
                }
            }
        }
        if let Some(own) = self.ac[p].get_mut(xy * 16..xy * 16 + 16) {
            for i in 1..8 {
                own[i] = block[i << 3];
                own[8 + i] = block[i];
            }
        }
    }

    /// `ff_msmpeg4_decode_block`.
    fn decode_block(&mut self, b: &mut Bits<'_>, mb: &mut Mb, n: usize, coded: bool, intra: bool, mb_x: usize, mb_y: usize) -> Result<(), Error> {
        let (qmul, qadd, rl_idx, run_diff);
        let mut dc_dir = -1;
        let mut i: i32;
        let mut scan: &'static [u8; 64] = &data::ZIGZAG;
        if intra {
            qmul = 1;
            qadd = 0;
            let (level, dir) = self.decode_dc(b, n, mb_x, mb_y)?;
            dc_dir = dir;
            let limit;
            if n < 4 {
                rl_idx = self.rl_table_index;
                limit = 256 * self.y_dc_scale;
            } else {
                rl_idx = 3 + self.rl_chroma_table_index;
                limit = 256 * self.c_dc_scale;
            }
            if level > limit {
                return inv("dc overflow");
            }
            if let Some(blk) = mb.block.get_mut(n) {
                blk[0] = level as i16;
            }
            run_diff = 0;
            i = 0;
            if !coded {
                return self.finish_intra_block(mb, n, dc_dir, i, mb_x, mb_y);
            }
            if self.ac_pred {
                scan = if dc_dir == 0 { &data::ALT_V } else { &data::ALT_H };
            }
        } else {
            qmul = self.qscale << 1;
            qadd = (self.qscale - 1) | 1;
            i = -1;
            rl_idx = 3 + self.rl_table_index;
            run_diff = i32::from(self.version != Version::V2);
            if !coded {
                if let Some(l) = mb.last_index.get_mut(n) {
                    *l = i;
                }
                return Ok(());
            }
        }
        let rl = self.tables.rl.get(rl_idx).ok_or(Error::Invalid("rl table"))?;
        let (q_mul, q_add) = (qmul, qadd);
        loop {
            let (mut run, mut level) = rl.entry(b, q_mul, q_add);
            if level == 0 {
                // escape
                let cache = b.peek(2);
                let v1 = self.version == Version::V1;
                if v1 || cache & 2 == 0 {
                    if v1 || cache & 1 == 0 {
                        // third escape (always, in version 1)
                        if !v1 {
                            b.skip(2);
                        }
                        let last = b.get1();
                        run = b.get(6) as i32;
                        level = i32::from(b.get(8) as u8 as i8);
                        level = if level > 0 { level * q_mul + q_add } else { level * q_mul - q_add };
                        i += run + 1;
                        if last {
                            i += 192;
                        }
                    } else {
                        // second escape
                        b.skip(2);
                        let (r2, l2) = rl.entry(b, q_mul, q_add);
                        run = r2;
                        level = l2;
                        let mr = rl.max_run.get((run >> 7) as usize & 1).and_then(|t| t.get((level / q_mul) as usize)).copied().unwrap_or(0);
                        i += run + i32::from(mr) + run_diff;
                        if b.get1() {
                            level = -level;
                        }
                    }
                } else {
                    // first escape
                    b.skip(1);
                    let (r2, l2) = rl.entry(b, q_mul, q_add);
                    run = r2;
                    level = l2;
                    i += run;
                    let ml = rl.max_level.get((run >> 7) as usize & 1).and_then(|t| t.get(((run - 1) & 63) as usize)).copied().unwrap_or(0);
                    level += i32::from(ml) * q_mul;
                    if b.get1() {
                        level = -level;
                    }
                }
            } else {
                i += run;
                if b.get1() {
                    level = -level;
                }
            }
            if i > 62 {
                i -= 192;
                if i & !63 != 0 {
                    if b.left() >= 0 {
                        // ignoring overflow
                        i = 63;
                        break;
                    }
                    return inv("ac-tex damaged");
                }
                if let (Some(blk), Some(&pos)) = (mb.block.get_mut(n), scan.get(i as usize))
                    && let Some(c) = blk.get_mut(pos as usize)
                {
                    *c = level as i16;
                }
                break;
            }
            if let (Some(blk), Some(&pos)) = (mb.block.get_mut(n), scan.get(i.max(0) as usize))
                && let Some(c) = blk.get_mut(pos as usize)
            {
                *c = level as i16;
            }
        }
        if intra {
            return self.finish_intra_block(mb, n, dc_dir, i, mb_x, mb_y);
        }
        if let Some(l) = mb.last_index.get_mut(n) {
            *l = i;
        }
        Ok(())
    }

    /// The tail of `ff_msmpeg4_decode_block` for intra blocks: AC prediction and the last index.
    fn finish_intra_block(&mut self, mb: &mut Mb, n: usize, dc_dir: i32, mut i: i32, mb_x: usize, mb_y: usize) -> Result<(), Error> {
        if let Some(blk) = mb.block.get_mut(n) {
            self.pred_ac(blk, n, dc_dir, mb_x, mb_y);
        }
        if self.ac_pred {
            i = 63;
        }
        if let Some(l) = mb.last_index.get_mut(n) {
            *l = i;
        }
        Ok(())
    }
}
