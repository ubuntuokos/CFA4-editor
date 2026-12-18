// SPDX-License-Identifier: GPL-3.0-or-later AND BSD-3-Clause
//! Initial values of the context models of the Main profile (`init_*` of `xevdm_tbl.c`),
//! first row for I and P slices, second row for B slices. Generated from xevd v0.8.0.

#![allow(dead_code, clippy::unreadable_literal)]

pub(crate) const INIT_SKIP_FLAG: [[i16; 2]; 2] = [[0, 0], [711, 233]];
pub(crate) const INIT_DIRECT_MODE_FLAG: [[i16; 1]; 2] = [[0], [0]];
pub(crate) const INIT_MERGE_MODE_FLAG: [[i16; 1]; 2] = [[0], [464]];
pub(crate) const INIT_INTER_DIR: [[i16; 2]; 2] = [[0, 0], [242, 80]];
pub(crate) const INIT_INTRA_LUMA_PRED_MPM_FLAG: [[i16; 1]; 2] = [[263], [225]];
pub(crate) const INIT_INTRA_LUMA_PRED_MPM_IDX: [[i16; 1]; 2] = [[436], [724]];
pub(crate) const INIT_INTRA_CHROMA_PRED_MODE: [[i16; 1]; 2] = [[465], [560]];
pub(crate) const INIT_INTRA_DIR: [[i16; 2]; 2] = [[0, 0], [0, 0]];
pub(crate) const INIT_PRED_MODE: [[i16; 3]; 2] = [[64, 0, 0], [481, 16, 368]];
pub(crate) const INIT_REFI: [[i16; 2]; 2] = [[0, 0], [288, 0]];
pub(crate) const INIT_MERGE_IDX: [[i16; 5]; 2] = [[0, 0, 0, 496, 496], [18, 128, 146, 37, 69]];
pub(crate) const INIT_MVP_IDX: [[i16; 3]; 2] = [[0, 0, 0], [0, 0, 0]];
pub(crate) const INIT_BI_IDX: [[i16; 2]; 2] = [[0, 0], [49, 17]];
pub(crate) const INIT_MVD: [[i16; 1]; 2] = [[0], [18]];
pub(crate) const INIT_CBF_ALL: [[i16; 1]; 2] = [[0], [794]];
pub(crate) const INIT_CBF_LUMA: [[i16; 1]; 2] = [[664], [368]];
pub(crate) const INIT_CBF_CB: [[i16; 1]; 2] = [[384], [416]];
pub(crate) const INIT_CBF_CR: [[i16; 1]; 2] = [[320], [288]];
pub(crate) const INIT_DQP: [[i16; 1]; 2] = [[4], [4]];
pub(crate) const INIT_RUN: [[i16; 24]; 2] = [
    [48, 112, 128, 0, 321, 82, 419, 160, 385, 323, 353, 129, 225, 193, 387, 389, 453, 227, 453, 161, 421, 161, 481, 225],
    [129, 178, 453, 97, 583, 259, 517, 259, 453, 227, 871, 355, 291, 227, 195, 97, 161, 65, 97, 33, 65, 1, 1003, 227],
];
pub(crate) const INIT_LAST: [[i16; 2]; 2] = [[421, 337], [33, 790]];
pub(crate) const INIT_LEVEL: [[i16; 24]; 2] = [
    [416, 98, 128, 66, 32, 82, 17, 48, 272, 112, 52, 50, 448, 419, 385, 355, 161, 225, 82, 97, 210, 0, 416, 224],
    [805, 775, 775, 581, 355, 389, 65, 195, 48, 33, 224, 225, 775, 227, 355, 161, 129, 97, 33, 65, 16, 1, 841, 355],
];
pub(crate) const INIT_SPLIT_CU_FLAG: [[i16; 1]; 2] = [[0], [0]];
pub(crate) const INIT_IBC_FLAG: [[i16; 2]; 2] = [[0, 0], [711, 233]];
pub(crate) const INIT_MMVD_FLAG: [[i16; 1]; 2] = [[0], [194]];
pub(crate) const INIT_MMVD_MERGE_IDX: [[i16; 3]; 2] = [[0, 0, 0], [49, 129, 82]];
pub(crate) const INIT_MMVD_DISTANCE_IDX: [[i16; 7]; 2] = [[0, 0, 0, 0, 0, 0, 0], [179, 5, 133, 131, 227, 64, 128]];
pub(crate) const INIT_MMVD_DIRECTION_IDX: [[i16; 2]; 2] = [[0, 0], [161, 33]];
pub(crate) const INIT_MMVD_GROUP_IDX: [[i16; 2]; 2] = [[0, 0], [453, 48]];
pub(crate) const INIT_MODE_CONS: [[i16; 3]; 2] = [[64, 0, 0], [481, 16, 368]];
pub(crate) const INIT_AFFINE_MVP_IDX: [[i16; 1]; 2] = [[0], [161]];
pub(crate) const INIT_MVR_IDX: [[i16; 4]; 2] = [[0, 0, 0, 496], [773, 101, 421, 199]];
pub(crate) const INIT_SIG_COEFF_FLAG: [[i16; 47]; 2] = [
    [
        387, 98, 233, 346, 717, 306, 233, 37, 321, 293, 244, 37, 329, 645, 408, 493, 164, 781, 101, 179, 369, 871, 585, 244, 361, 147, 416, 408, 628, 352, 406,
        502, 566, 466, 54, 97, 521, 113, 147, 519, 36, 297, 132, 457, 308, 231, 534,
    ],
    [
        66, 34, 241, 321, 293, 113, 35, 83, 226, 519, 553, 229, 751, 224, 129, 133, 162, 227, 178, 165, 532, 417, 357, 33, 489, 199, 387, 939, 133, 515, 32,
        131, 3, 305, 579, 323, 65, 99, 425, 453, 291, 329, 679, 683, 391, 751, 51,
    ],
];
pub(crate) const INIT_COEFF_ABS_LEVEL_GREATERAB_FLAG: [[i16; 18]; 2] = [
    [40, 225, 306, 272, 85, 120, 389, 664, 209, 322, 291, 536, 338, 709, 54, 244, 19, 566],
    [38, 352, 340, 19, 305, 258, 18, 33, 209, 773, 517, 406, 719, 741, 613, 295, 37, 498],
];
pub(crate) const INIT_LAST_SIG_COEFF_X_PREFIX: [[i16; 21]; 2] = [
    [762, 310, 288, 828, 342, 451, 502, 51, 97, 416, 662, 890, 340, 146, 20, 337, 468, 975, 216, 66, 54],
    [892, 84, 581, 600, 278, 419, 372, 568, 408, 485, 338, 632, 666, 732, 17, 178, 180, 585, 581, 34, 257],
];
pub(crate) const INIT_LAST_SIG_COEFF_Y_PREFIX: [[i16; 21]; 2] = [
    [81, 440, 4, 534, 406, 226, 370, 370, 259, 38, 598, 792, 860, 312, 88, 662, 924, 161, 248, 20, 54],
    [470, 376, 323, 276, 602, 52, 340, 600, 376, 378, 598, 502, 730, 538, 17, 195, 504, 378, 320, 160, 572],
];
pub(crate) const INIT_BTT_SPLIT_FLAG: [[i16; 15]; 2] =
    [[145, 560, 528, 308, 594, 560, 180, 500, 626, 84, 406, 662, 320, 36, 340], [536, 726, 594, 66, 338, 528, 258, 404, 464, 98, 342, 370, 384, 256, 65]];
pub(crate) const INIT_BTT_SPLIT_DIR: [[i16; 5]; 2] = [[0, 417, 389, 99, 0], [0, 128, 81, 49, 0]];
pub(crate) const INIT_BTT_SPLIT_TYPE: [[i16; 1]; 2] = [[257], [225]];
pub(crate) const INIT_AFFINE_FLAG: [[i16; 2]; 2] = [[0, 0], [320, 210]];
pub(crate) const INIT_AFFINE_MODE: [[i16; 1]; 2] = [[0], [225]];
pub(crate) const INIT_AFFINE_MRG: [[i16; 5]; 2] = [[0, 0, 0, 0, 0], [193, 129, 32, 323, 0]];
pub(crate) const INIT_AFFINE_MVD_FLAG: [[i16; 2]; 2] = [[0, 0], [547, 645]];
pub(crate) const INIT_SUCO_FLAG: [[i16; 14]; 2] = [[0, 0, 0, 0, 0, 0, 545, 0, 481, 515, 0, 32, 0, 0], [0, 0, 0, 0, 0, 0, 577, 0, 481, 2, 0, 97, 0, 0]];
pub(crate) const INIT_ALF_CTB_FLAG: [[i16; 1]; 2] = [[0], [0]];
pub(crate) const INIT_ATS_INTRA_CU: [[i16; 1]; 2] = [[999], [1003]];
pub(crate) const INIT_ATS_MODE: [[i16; 1]; 2] = [[512], [673]];
pub(crate) const INIT_ATS_CU_INTER_FLAG: [[i16; 2]; 2] = [[0, 0], [0, 0]];
pub(crate) const INIT_ATS_CU_INTER_QUAD_FLAG: [[i16; 1]; 2] = [[0], [0]];
pub(crate) const INIT_ATS_CU_INTER_HOR_FLAG: [[i16; 3]; 2] = [[0, 0, 0], [0, 0, 0]];
pub(crate) const INIT_ATS_CU_INTER_POS_FLAG: [[i16; 1]; 2] = [[0], [0]];
