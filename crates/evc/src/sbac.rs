// SPDX-License-Identifier: GPL-3.0-or-later AND BSD-3-Clause
//! Binary arithmetic decoder (SBAC) of the EVC Baseline profile and the syntax
//! elements it reads (`xevd_eco.c`).

use crate::Error;
use crate::bits::Bits;
use crate::ctx_init as init;
use crate::params::SLICE_B;

const PROB_INIT: u16 = 512;

/// `g_group_idx`, `g_min_in_group` and `g_go_rice_range` (`xevdm_tbl.c`).
const GROUP_IDX: [usize; 64] = [
    0, 1, 2, 3, 4, 4, 5, 5, 6, 6, 6, 6, 7, 7, 7, 7, 8, 8, 8, 8, 8, 8, 8, 8, 9, 9, 9, 9, 9, 9, 9, 9, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10,
    10, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11,
];
const MIN_IN_GROUP: [usize; 14] = [0, 1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96];
const GO_RICE_RANGE: [i32; 10] = [6, 5, 6, 3, 3, 3, 3, 3, 3, 3];

/// Context models. Baseline initialises every model to the same state; the
/// context-selection flags of the Main profile are always 0.
#[derive(Clone)]
pub(crate) struct Ctx {
    pub(crate) split_cu_flag: [u16; 1],
    pub(crate) run: [u16; 24],
    pub(crate) last: [u16; 2],
    pub(crate) level: [u16; 24],
    pub(crate) cbf_luma: [u16; 1],
    pub(crate) cbf_cb: [u16; 1],
    pub(crate) cbf_cr: [u16; 1],
    pub(crate) cbf_all: [u16; 1],
    pub(crate) pred_mode: [u16; 3],
    /// `ibc_flag`: current-picture-referencing coding unit.
    pub(crate) ibc_flag: [u16; 2],
    /// `mode_cons`: the mode constraint of a local dual tree (the context selection flag is always 0).
    pub(crate) mode_cons: [u16; 3],
    pub(crate) direct_mode_flag: [u16; 1],
    /// ADMVP: `merge_mode_flag` (1), `merge_idx` (5) and `bi_idx` (2).
    pub(crate) merge_mode_flag: [u16; 1],
    pub(crate) merge_idx: [u16; 5],
    pub(crate) bi_idx: [u16; 2],
    pub(crate) mvr_idx: [u16; 4],
    /// MMVD: `mmvd_flag` (1), `mmvd_merge_idx` (3), `mmvd_distance_idx` (7), `mmvd_direction_idx` (2), `mmvd_group_idx` (2).
    pub(crate) mmvd_flag: [u16; 1],
    pub(crate) mmvd_merge: [u16; 3],
    pub(crate) mmvd_dist: [u16; 7],
    pub(crate) mmvd_dir: [u16; 2],
    pub(crate) mmvd_group: [u16; 2],
    /// Affine: `affine_flag` (2), `affine_mode` (1), `affine_mrg` (5), `affine_mvp_idx` (1) and `affine_mvd_flag` (2).
    pub(crate) affine_flag: [u16; 2],
    pub(crate) affine_mode: [u16; 1],
    pub(crate) affine_mrg: [u16; 5],
    pub(crate) affine_mvp: [u16; 1],
    pub(crate) affine_mvd: [u16; 2],
    pub(crate) inter_dir: [u16; 2],
    pub(crate) intra_dir: [u16; 2],
    pub(crate) mvp_idx: [u16; 3],
    pub(crate) mvd: [u16; 1],
    pub(crate) refi: [u16; 2],
    pub(crate) delta_qp: [u16; 1],
    pub(crate) skip_flag: [u16; 2],
    pub(crate) sig_coeff: [u16; 47],
    pub(crate) gt_ab: [u16; 18],
    pub(crate) last_x: [u16; 21],
    pub(crate) last_y: [u16; 21],
    /// ATS: `ats_mode` (0), `ats_cu_inter_flag` (1..3), `_quad_flag` (3), `_hor_flag` (4..7), `_pos_flag` (7).
    pub(crate) ats: [u16; 8],
    /// EIPD: `intra_luma_pred_mpm_flag` (0), `_mpm_idx` (1), `intra_chroma_pred_mode` (2).
    pub(crate) ipd: [u16; 3],
    /// `alf_ctb_flag`.
    pub(crate) alf_ctb: [u16; 1],
    /// `btt_split_flag` (15), `btt_split_dir` (5), `btt_split_type` (1), `suco_flag` (14).
    pub(crate) btt_flag: [u16; 15],
    pub(crate) btt_dir: [u16; 5],
    pub(crate) btt_type: [u16; 1],
    pub(crate) suco: [u16; 14],
    /// `sps_cm_init_flag`: context selection and initial values of the Main profile.
    pub(crate) cm_init: bool,
}

/// `xevd_eco_sbac_ctx_initialize`.
fn init_models<const N: usize>(model: &mut [u16; N], table: &[[i16; N]; 2], slice_type: u32, qp: i32) {
    let qp = qp.clamp(0, 51);
    let row = &table[usize::from(slice_type == SLICE_B)];
    for (m, &v) in model.iter_mut().zip(row) {
        let v = i32::from(v);
        let mut slope = (v & 14) << 4;
        if v & 1 != 0 {
            slope = -slope;
        }
        let mut offset = ((v >> 4) & 62) << 7;
        if (v >> 4) & 1 != 0 {
            offset = -offset;
        }
        offset += 4096;
        let mut state = ((slope * qp + offset) >> 4).clamp(1, 511);
        let mps = if state > 256 {
            state = 512 - state;
            0
        } else {
            1
        };
        *m = ((state << 1) + mps) as u16;
    }
}

impl Ctx {
    fn new(slice_type: u32, qp: i32, cm_init: bool) -> Self {
        let mut c = Self {
            split_cu_flag: [PROB_INIT; 1],
            run: [PROB_INIT; 24],
            last: [PROB_INIT; 2],
            level: [PROB_INIT; 24],
            cbf_luma: [PROB_INIT; 1],
            cbf_cb: [PROB_INIT; 1],
            cbf_cr: [PROB_INIT; 1],
            cbf_all: [PROB_INIT; 1],
            pred_mode: [PROB_INIT; 3],
            ibc_flag: [PROB_INIT; 2],
            mode_cons: [PROB_INIT; 3],
            direct_mode_flag: [PROB_INIT; 1],
            merge_mode_flag: [PROB_INIT; 1],
            merge_idx: [PROB_INIT; 5],
            bi_idx: [PROB_INIT; 2],
            mvr_idx: [PROB_INIT; 4],
            mmvd_flag: [PROB_INIT; 1],
            mmvd_merge: [PROB_INIT; 3],
            mmvd_dist: [PROB_INIT; 7],
            mmvd_dir: [PROB_INIT; 2],
            mmvd_group: [PROB_INIT; 2],
            affine_flag: [PROB_INIT; 2],
            affine_mode: [PROB_INIT; 1],
            affine_mrg: [PROB_INIT; 5],
            affine_mvp: [PROB_INIT; 1],
            affine_mvd: [PROB_INIT; 2],
            inter_dir: [PROB_INIT; 2],
            intra_dir: [PROB_INIT; 2],
            mvp_idx: [PROB_INIT; 3],
            mvd: [PROB_INIT; 1],
            refi: [PROB_INIT; 2],
            delta_qp: [PROB_INIT; 1],
            skip_flag: [PROB_INIT; 2],
            sig_coeff: [PROB_INIT; 47],
            gt_ab: [PROB_INIT; 18],
            last_x: [PROB_INIT; 21],
            last_y: [PROB_INIT; 21],
            ats: [PROB_INIT; 8],
            ipd: [PROB_INIT; 3],
            alf_ctb: [PROB_INIT; 1],
            btt_flag: [PROB_INIT; 15],
            btt_dir: [PROB_INIT; 5],
            btt_type: [PROB_INIT; 1],
            suco: [PROB_INIT; 14],
            cm_init,
        };
        if cm_init {
            let (t, q) = (slice_type, qp);
            init_models(&mut c.split_cu_flag, &init::INIT_SPLIT_CU_FLAG, t, q);
            init_models(&mut c.alf_ctb, &init::INIT_ALF_CTB_FLAG, t, q);
            init_models(&mut c.btt_flag, &init::INIT_BTT_SPLIT_FLAG, t, q);
            init_models(&mut c.btt_dir, &init::INIT_BTT_SPLIT_DIR, t, q);
            init_models(&mut c.btt_type, &init::INIT_BTT_SPLIT_TYPE, t, q);
            init_models(&mut c.suco, &init::INIT_SUCO_FLAG, t, q);
            init_models(&mut c.run, &init::INIT_RUN, t, q);
            init_models(&mut c.last, &init::INIT_LAST, t, q);
            init_models(&mut c.level, &init::INIT_LEVEL, t, q);
            init_models(&mut c.cbf_luma, &init::INIT_CBF_LUMA, t, q);
            init_models(&mut c.cbf_cb, &init::INIT_CBF_CB, t, q);
            init_models(&mut c.cbf_cr, &init::INIT_CBF_CR, t, q);
            init_models(&mut c.cbf_all, &init::INIT_CBF_ALL, t, q);
            init_models(&mut c.pred_mode, &init::INIT_PRED_MODE, t, q);
            init_models(&mut c.ibc_flag, &init::INIT_IBC_FLAG, t, q);
            init_models(&mut c.mode_cons, &init::INIT_MODE_CONS, t, q);
            init_models(&mut c.direct_mode_flag, &init::INIT_DIRECT_MODE_FLAG, t, q);
            init_models(&mut c.merge_mode_flag, &init::INIT_MERGE_MODE_FLAG, t, q);
            init_models(&mut c.merge_idx, &init::INIT_MERGE_IDX, t, q);
            init_models(&mut c.bi_idx, &init::INIT_BI_IDX, t, q);
            init_models(&mut c.mvr_idx, &init::INIT_MVR_IDX, t, q);
            init_models(&mut c.mmvd_flag, &init::INIT_MMVD_FLAG, t, q);
            init_models(&mut c.mmvd_merge, &init::INIT_MMVD_MERGE_IDX, t, q);
            init_models(&mut c.mmvd_dist, &init::INIT_MMVD_DISTANCE_IDX, t, q);
            init_models(&mut c.mmvd_dir, &init::INIT_MMVD_DIRECTION_IDX, t, q);
            init_models(&mut c.mmvd_group, &init::INIT_MMVD_GROUP_IDX, t, q);
            init_models(&mut c.affine_flag, &init::INIT_AFFINE_FLAG, t, q);
            init_models(&mut c.affine_mode, &init::INIT_AFFINE_MODE, t, q);
            init_models(&mut c.affine_mrg, &init::INIT_AFFINE_MRG, t, q);
            init_models(&mut c.affine_mvp, &init::INIT_AFFINE_MVP_IDX, t, q);
            init_models(&mut c.affine_mvd, &init::INIT_AFFINE_MVD_FLAG, t, q);
            init_models(&mut c.inter_dir, &init::INIT_INTER_DIR, t, q);
            init_models(&mut c.intra_dir, &init::INIT_INTRA_DIR, t, q);
            init_models(&mut c.mvp_idx, &init::INIT_MVP_IDX, t, q);
            init_models(&mut c.mvd, &init::INIT_MVD, t, q);
            init_models(&mut c.refi, &init::INIT_REFI, t, q);
            init_models(&mut c.delta_qp, &init::INIT_DQP, t, q);
            init_models(&mut c.skip_flag, &init::INIT_SKIP_FLAG, t, q);
            init_models(&mut c.sig_coeff, &init::INIT_SIG_COEFF_FLAG, t, q);
            init_models(&mut c.gt_ab, &init::INIT_COEFF_ABS_LEVEL_GREATERAB_FLAG, t, q);
            init_models(&mut c.last_x, &init::INIT_LAST_SIG_COEFF_X_PREFIX, t, q);
            init_models(&mut c.last_y, &init::INIT_LAST_SIG_COEFF_Y_PREFIX, t, q);
            let mut part = |off: usize, tbl: &[[i16; 1]; 2]| {
                let mut m = [PROB_INIT; 1];
                init_models(&mut m, tbl, t, q);
                if let Some(d) = c.ats.get_mut(off) {
                    *d = m[0];
                }
            };
            for (k, tbl) in
                [&init::INIT_INTRA_LUMA_PRED_MPM_FLAG, &init::INIT_INTRA_LUMA_PRED_MPM_IDX, &init::INIT_INTRA_CHROMA_PRED_MODE].into_iter().enumerate()
            {
                let mut m = [PROB_INIT; 1];
                init_models(&mut m, tbl, t, q);
                c.ipd[k] = m[0];
            }
            part(0, &init::INIT_ATS_MODE);
            part(3, &init::INIT_ATS_CU_INTER_QUAD_FLAG);
            part(7, &init::INIT_ATS_CU_INTER_POS_FLAG);
            let mut m2 = [PROB_INIT; 2];
            init_models(&mut m2, &init::INIT_ATS_CU_INTER_FLAG, t, q);
            c.ats[1..3].copy_from_slice(&m2);
            let mut m3 = [PROB_INIT; 3];
            init_models(&mut m3, &init::INIT_ATS_CU_INTER_HOR_FLAG, t, q);
            c.ats[4..7].copy_from_slice(&m3);
        }
        c
    }
}

/// Longest unary code accepted before the stream is called malformed. Valid
/// codes are far shorter (a run is below 64 × 64).
const MAX_UNARY: u32 = 1 << 13;

pub(crate) struct Sbac<'a> {
    pub(crate) bs: Bits<'a>,
    range: u32,
    value: u32,
    pub(crate) ctx: Ctx,
}

impl<'a> Sbac<'a> {
    /// `xevd_eco_sbac_reset`: reads the first 14 bits and resets all contexts.
    pub(crate) fn new(mut bs: Bits<'a>, slice_type: u32, qp: i32, cm_init: bool) -> Self {
        let mut value = 0u32;
        for _ in 0..14 {
            value = ((value << 1) | bs.bit()) & 0xFFFF;
        }
        Self { bs, range: 16384, value, ctx: Ctx::new(slice_type, qp, cm_init) }
    }

    pub(crate) fn check(&self) -> Result<(), Error> {
        if self.bs.overrun { Err(Error::Truncated) } else { Ok(()) }
    }

    pub(crate) fn bin(&mut self, model: &mut u16) -> u32 {
        let mut state = u32::from(*model >> 1);
        let mut mps = u32::from(*model & 1);
        let lps = ((state * self.range) >> 9).max(437);
        let bin;
        self.range = self.range.wrapping_sub(lps);
        if self.value >= self.range {
            bin = 1 - mps;
            self.value = self.value.wrapping_sub(self.range);
            self.range = lps;
            state += (512 - state + 16) >> 5;
            if state > 256 {
                mps = 1 - mps;
                state = 512 - state;
            }
        } else {
            bin = mps;
            state -= (state + 16) >> 5;
        }
        *model = ((state << 1) + mps) as u16;
        while self.range < 8192 {
            self.range <<= 1;
            self.value = ((self.value << 1) | self.bs.bit()) & 0xFFFF;
        }
        bin
    }

    pub(crate) fn bin_ep(&mut self) -> u32 {
        self.range >>= 1;
        let bin = if self.value >= self.range {
            self.value -= self.range;
            1
        } else {
            0
        };
        self.range <<= 1;
        self.value = ((self.value << 1) | self.bs.bit()) & 0xFFFF;
        bin
    }

    /// Terminating bin; on 1 the remaining bits up to byte alignment must be 0.
    pub(crate) fn bin_trm(&mut self) -> Result<u32, Error> {
        self.range = self.range.wrapping_sub(1);
        if self.value >= self.range {
            while !self.bs.is_byte_aligned() {
                if self.bs.bit() != 0 {
                    return Err(Error::Malformed("non-zero bits after the end of the tile"));
                }
            }
            Ok(1)
        } else {
            while self.range < 8192 {
                self.range <<= 1;
                self.value = ((self.value << 1) | self.bs.bit()) & 0xFFFF;
            }
            Ok(0)
        }
    }

    /// `sbac_read_unary_sym` over `models` (the last model repeats).
    pub(crate) fn unary(&mut self, which: Unary) -> Result<u32, Error> {
        let (base, num) = which.slot();
        if self.bin_unary(which, base) == 0 {
            return Ok(0);
        }
        let mut symbol = 0u32;
        let mut idx = 0usize;
        loop {
            if idx + 1 < num {
                idx += 1;
            }
            let t = self.bin_unary(which, base + idx);
            symbol += 1;
            if t == 0 {
                return Ok(symbol);
            }
            if symbol > MAX_UNARY || self.bs.overrun {
                return Err(Error::Malformed("unary code too long"));
            }
        }
    }

    fn bin_unary(&mut self, which: Unary, i: usize) -> u32 {
        let mut m = *self.model(which, i);
        let b = self.bin(&mut m);
        *self.model(which, i) = m;
        b
    }

    fn model(&mut self, which: Unary, i: usize) -> &mut u16 {
        let c = &mut self.ctx;
        let slot = match which {
            Unary::Run(_) => c.run.get_mut(i),
            Unary::Level(_) => c.level.get_mut(i),
            Unary::IntraDir => c.intra_dir.get_mut(i),
            Unary::DeltaQp => c.delta_qp.get_mut(i),
        };
        // Indices come from `Unary::slot` and stay inside the arrays; the
        // fallback model only exists so that no index can panic.
        slot.unwrap_or(&mut c.split_cu_flag[0])
    }

    /// `sbac_read_truncate_unary_sym` for the MVP index (3 models, max 4).
    pub(crate) fn mvp_idx(&mut self) -> u32 {
        let mut idx = 0u32;
        while idx < 3 {
            let mut m = self.ctx.mvp_idx[idx.min(2) as usize];
            let b = self.bin(&mut m);
            self.ctx.mvp_idx[idx.min(2) as usize] = m;
            if b == 0 {
                break;
            }
            idx += 1;
        }
        idx
    }

    /// `xevdm_eco_merge_idx`: truncated unary, five models, at most 5 bins.
    pub(crate) fn merge_idx(&mut self) -> u32 {
        let mut idx = 0u32;
        while idx < 5 {
            let mut m = self.ctx.merge_idx[idx as usize];
            let b = self.bin(&mut m);
            self.ctx.merge_idx[idx as usize] = m;
            if b == 0 {
                break;
            }
            idx += 1;
        }
        idx
    }

    /// `xevdm_eco_affine_flag` with the context from the neighbours.
    pub(crate) fn affine_flag(&mut self, ctx: u8) -> bool {
        let i = usize::from(ctx).min(1);
        let mut m = self.ctx.affine_flag[i];
        let b = self.bin(&mut m);
        self.ctx.affine_flag[i] = m;
        b != 0
    }

    /// `xevdm_eco_affine_mode`: 0 for four parameters, 1 for six.
    pub(crate) fn affine_mode(&mut self) -> u8 {
        let mut m = self.ctx.affine_mode[0];
        let b = self.bin(&mut m);
        self.ctx.affine_mode[0] = m;
        b as u8
    }

    /// `xevdm_eco_affine_mrg_idx`: truncated unary, at most 4 bins.
    pub(crate) fn affine_mrg_idx(&mut self) -> usize {
        let mut idx = 0usize;
        while idx < 4 {
            let mut m = self.ctx.affine_mrg[idx];
            let b = self.bin(&mut m);
            self.ctx.affine_mrg[idx] = m;
            if b == 0 {
                break;
            }
            idx += 1;
        }
        idx
    }

    /// `xevdm_eco_affine_mvp_idx`: one bin.
    pub(crate) fn affine_mvp_idx(&mut self) -> u8 {
        let mut m = self.ctx.affine_mvp[0];
        let b = self.bin(&mut m);
        self.ctx.affine_mvp[0] = m;
        b as u8
    }

    /// `xevdm_eco_affine_mvd_flag` of list `l`.
    pub(crate) fn affine_mvd_flag(&mut self, l: usize) -> bool {
        let i = l.min(1);
        let mut m = self.ctx.affine_mvd[i];
        let b = self.bin(&mut m);
        self.ctx.affine_mvd[i] = m;
        b != 0
    }

    /// `mmvd_flag`.
    pub(crate) fn mmvd_flag(&mut self) -> bool {
        let mut m = self.ctx.mmvd_flag[0];
        let b = self.bin(&mut m);
        self.ctx.mmvd_flag[0] = m;
        b != 0
    }

    /// `xevdm_eco_mmvd_data`: the MMVD index (group, base candidate, distance and direction).
    pub(crate) fn mmvd_idx(&mut self, with_group: bool) -> u32 {
        let mut group = 0u32;
        if with_group {
            let mut m = self.ctx.mmvd_group[0];
            group = self.bin(&mut m);
            self.ctx.mmvd_group[0] = m;
            if group == 1 {
                let mut m = self.ctx.mmvd_group[1];
                group += self.bin(&mut m);
                self.ctx.mmvd_group[1] = m;
            }
        }
        let mut base = 0u32;
        while base < 3 {
            let mut m = self.ctx.mmvd_merge[base as usize];
            let b = self.bin(&mut m);
            self.ctx.mmvd_merge[base as usize] = m;
            if b == 0 {
                break;
            }
            base += 1;
        }
        let mut dist = 0u32;
        while dist < 7 {
            let mut m = self.ctx.mmvd_dist[dist as usize];
            let b = self.bin(&mut m);
            self.ctx.mmvd_dist[dist as usize] = m;
            if b == 0 {
                break;
            }
            dist += 1;
        }
        let mut dir = 0u32;
        for i in 0..2 {
            let mut m = self.ctx.mmvd_dir[i];
            let b = self.bin(&mut m);
            self.ctx.mmvd_dir[i] = m;
            dir = (dir << 1) | b;
        }
        group * 128 + base * 32 + dist * 4 + dir
    }

    /// `xevdm_eco_mvr_idx`: truncated unary, four models, at most 4 bins.
    pub(crate) fn mvr_idx(&mut self) -> u8 {
        let mut idx = 0u8;
        while idx < 4 {
            let mut m = self.ctx.mvr_idx[usize::from(idx)];
            let b = self.bin(&mut m);
            self.ctx.mvr_idx[usize::from(idx)] = m;
            if b == 0 {
                break;
            }
            idx += 1;
        }
        idx
    }

    /// `xevd_eco_bi_idx`: 0, 1 or 2.
    pub(crate) fn bi_idx(&mut self) -> u8 {
        if self.bin_ctx(Model::BiIdx(0)) != 0 {
            0
        } else if self.bin_ctx(Model::BiIdx(1)) != 0 {
            1
        } else {
            2
        }
    }

    pub(crate) fn bin_ctx(&mut self, sel: Model) -> u32 {
        let mut m = *self.ctx_ref(sel);
        let b = self.bin(&mut m);
        *self.ctx_ref(sel) = m;
        b
    }

    fn ctx_ref(&mut self, sel: Model) -> &mut u16 {
        let c = &mut self.ctx;
        match sel {
            Model::SplitCu => &mut c.split_cu_flag[0],
            Model::AlfCtb => &mut c.alf_ctb[0],
            Model::BttFlag(i) => &mut c.btt_flag[usize::from(i).min(14)],
            Model::BttDir(i) => &mut c.btt_dir[usize::from(i).min(4)],
            Model::BttType => &mut c.btt_type[0],
            Model::Suco(i) => &mut c.suco[usize::from(i).min(13)],
            Model::Last(chroma) => &mut c.last[usize::from(chroma)],
            Model::CbfLuma => &mut c.cbf_luma[0],
            Model::CbfCb => &mut c.cbf_cb[0],
            Model::CbfCr => &mut c.cbf_cr[0],
            Model::CbfAll => &mut c.cbf_all[0],
            Model::PredMode(i) => &mut c.pred_mode[usize::from(i).min(2)],
            Model::IbcFlag(i) => &mut c.ibc_flag[usize::from(i).min(1)],
            Model::ModeCons => &mut c.mode_cons[0],
            Model::DirectMode => &mut c.direct_mode_flag[0],
            Model::MergeMode => &mut c.merge_mode_flag[0],
            Model::BiIdx(i) => &mut c.bi_idx[usize::from(i).min(1)],
            Model::InterDir(i) => &mut c.inter_dir[usize::from(i)],
            Model::Refi(i) => &mut c.refi[usize::from(i)],
            Model::Mvd => &mut c.mvd[0],
            Model::Skip(i) => &mut c.skip_flag[usize::from(i).min(1)],
        }
    }

    /// `xevd_eco_abs_mvd`: an Exp-Golomb-like code whose first bin uses the
    /// context model.
    pub(crate) fn abs_mvd(&mut self) -> Result<u32, Error> {
        let mut code = self.bin_ctx(Model::Mvd);
        if code != 0 {
            return Ok(0);
        }
        let mut len = 0u32;
        while code & 1 == 0 {
            code = if len == 0 { self.bin_ctx(Model::Mvd) } else { self.bin_ep() };
            len += 1;
            if len > 30 {
                return Err(Error::Malformed("motion vector difference too long"));
            }
        }
        let mut val = (1u32 << len) - 1;
        while len != 0 {
            len -= 1;
            val += self.bin_ep() << len;
        }
        Ok(val)
    }

    pub(crate) fn mvd(&mut self) -> Result<[i16; 2], Error> {
        let mut out = [0i16; 2];
        for v in &mut out {
            let t = self.abs_mvd()? as i16;
            if t != 0 {
                *v = if self.bin_ep() != 0 { t.wrapping_neg() } else { t };
            }
        }
        Ok(out)
    }

    /// `xevd_eco_refi`.
    pub(crate) fn refi(&mut self, num_refp: i32) -> i32 {
        let mut ref_num = 0;
        if num_refp > 1 && self.bin_ctx(Model::Refi(0)) != 0 {
            ref_num += 1;
            if num_refp > 2 && self.bin_ctx(Model::Refi(1)) != 0 {
                ref_num += 1;
                while ref_num < num_refp - 1 {
                    if self.bin_ep() == 0 {
                        break;
                    }
                    ref_num += 1;
                }
            }
        }
        ref_num
    }

    /// A bin with a coefficient-coding model (`sig_coeff_flag` or `coeff_abs_level_greaterAB_flag`).
    pub(crate) fn bin_ipd(&mut self, i: usize) -> u32 {
        let mut m = self.ctx.ipd.get(i).copied().unwrap_or(PROB_INIT);
        let b = self.bin(&mut m);
        if let Some(d) = self.ctx.ipd.get_mut(i) {
            *d = m;
        }
        b
    }

    pub(crate) fn bin_ats(&mut self, i: usize) -> u32 {
        let mut m = self.ctx.ats.get(i).copied().unwrap_or(PROB_INIT);
        let b = self.bin(&mut m);
        if let Some(d) = self.ctx.ats.get_mut(i) {
            *d = m;
        }
        b
    }

    pub(crate) fn bin_model(&mut self, which: Cm) -> u32 {
        let (i, sig) = match which {
            Cm::Sig(i) => (i, true),
            Cm::Gt(i) => (i, false),
        };
        let slot = if sig { self.ctx.sig_coeff.get(i) } else { self.ctx.gt_ab.get(i) };
        let mut m = slot.copied().unwrap_or(PROB_INIT);
        let b = self.bin(&mut m);
        let dst = if sig { self.ctx.sig_coeff.get_mut(i) } else { self.ctx.gt_ab.get_mut(i) };
        if let Some(d) = dst {
            *d = m;
        }
        b
    }

    /// `bin_ep` n times, most significant bit first (`sbac_decode_bins_ep`).
    pub(crate) fn bins_ep(&mut self, n: u32) -> u32 {
        let mut v = 0u32;
        for _ in 0..n {
            v = (v << 1) | self.bin_ep();
        }
        v
    }

    /// `xevdm_parse_positionLastXY` (`adcc`).
    pub(crate) fn last_pos(&mut self, width: usize, height: usize, chroma: bool) -> (usize, usize) {
        let log2 = |v: usize| -> i32 { if v < 2 { 0 } else { v.ilog2() as i32 } };
        let (off_x, off_y, sh_x, sh_y);
        if self.ctx.cm_init {
            // xevd_get_ctx_last_pos_xy_para
            let cw = (log2(width) - 2).max(0);
            let ch = (log2(height) - 2).max(0);
            let mut ox = if chroma { 0 } else { cw * 3 + ((cw + 1) >> 2) };
            let mut oy = if chroma { 0 } else { ch * 3 + ((ch + 1) >> 2) };
            let mut sx = if chroma { cw - log2(width >> 4) } else { (cw + 3) >> 2 };
            let mut sy = if chroma { ch - log2(height >> 4) } else { (ch + 3) >> 2 };
            if !chroma {
                if cw >= 4 {
                    ox += (((width >> 6) << 1) + (width >> 7)) as i32;
                    sx = 2;
                }
                if ch >= 4 {
                    oy += (((height >> 6) << 1) + (height >> 7)) as i32;
                    sy = 2;
                }
            }
            (off_x, off_y, sh_x, sh_y) = (ox.max(0) as usize, oy.max(0) as usize, sx.clamp(0, 31) as u32, sy.clamp(0, 31) as u32);
        } else {
            (off_x, off_y, sh_x, sh_y) = (0, 0, 0, 0);
        }
        let base = if chroma { if self.ctx.cm_init { 18 } else { 11 } } else { 0 };
        let group = |n: usize| -> usize { GROUP_IDX.get(n.saturating_sub(1)).copied().unwrap_or(0) };
        let mut pos_x = 0usize;
        while pos_x < group(width) {
            let i = base + off_x + (pos_x >> sh_x);
            let mut m = self.ctx.last_x.get(i).copied().unwrap_or(PROB_INIT);
            let b = self.bin(&mut m);
            if let Some(d) = self.ctx.last_x.get_mut(i) {
                *d = m;
            }
            if b == 0 {
                break;
            }
            pos_x += 1;
        }
        let mut pos_y = 0usize;
        while pos_y < group(height) {
            let i = base + off_y + (pos_y >> sh_y);
            let mut m = self.ctx.last_y.get(i).copied().unwrap_or(PROB_INIT);
            let b = self.bin(&mut m);
            if let Some(d) = self.ctx.last_y.get_mut(i) {
                *d = m;
            }
            if b == 0 {
                break;
            }
            pos_y += 1;
        }
        if pos_x > 3 {
            let cnt = ((pos_x - 2) >> 1) as u32;
            let t = self.bins_ep(cnt) as usize;
            pos_x = MIN_IN_GROUP.get(pos_x).copied().unwrap_or(0) + t;
        }
        if pos_y > 3 {
            let cnt = ((pos_y - 2) >> 1) as u32;
            let t = self.bins_ep(cnt) as usize;
            pos_y = MIN_IN_GROUP.get(pos_y).copied().unwrap_or(0) + t;
        }
        (pos_x, pos_y)
    }

    /// `xevdm_parse_coef_remain_exgolomb`.
    pub(crate) fn coef_remain(&mut self, rparam: usize) -> Result<i32, Error> {
        let mut prefix = 0i32;
        loop {
            prefix += 1;
            if self.bin_ep() == 0 {
                break;
            }
            if prefix > 40 || self.bs.overrun {
                return Err(Error::Malformed("coefficient remainder too long"));
            }
        }
        prefix -= 1;
        let range = GO_RICE_RANGE.get(rparam).copied().unwrap_or(3);
        if prefix < range {
            let cw = self.bins_ep(rparam as u32) as i32;
            Ok((prefix << rparam) + cw)
        } else {
            let n = (prefix - range) as u32 + rparam as u32;
            if n > 31 {
                return Err(Error::Malformed("coefficient remainder too long"));
            }
            let cw = self.bins_ep(n) as i32;
            Ok(((((1i64 << (prefix - range)) + i64::from(range) - 1) << rparam) as i32).wrapping_add(cw))
        }
    }

    pub(crate) fn dqp(&mut self) -> Result<i32, Error> {
        let dqp = self.unary(Unary::DeltaQp)? as i32;
        if dqp > 0 && self.bin_ep() != 0 {
            return Ok(-dqp);
        }
        Ok(dqp)
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Unary {
    /// Coefficient run, from the model with this index.
    Run(usize),
    Level(usize),
    IntraDir,
    DeltaQp,
}

impl Unary {
    /// First model index and number of models.
    fn slot(self) -> (usize, usize) {
        match self {
            Unary::Run(b) | Unary::Level(b) => (b, 2),
            Unary::IntraDir => (0, 2),
            Unary::DeltaQp => (0, 1),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Model {
    SplitCu,
    AlfCtb,
    BttFlag(u8),
    BttDir(u8),
    BttType,
    Suco(u8),
    Last(bool),
    CbfLuma,
    CbfCb,
    CbfCr,
    CbfAll,
    PredMode(u8),
    IbcFlag(u8),
    ModeCons,
    DirectMode,
    MergeMode,
    BiIdx(u8),
    InterDir(u8),
    Refi(u8),
    Mvd,
    Skip(u8),
}

/// Coefficient-coding models, by index.
#[derive(Clone, Copy)]
pub(crate) enum Cm {
    Sig(usize),
    Gt(usize),
}
