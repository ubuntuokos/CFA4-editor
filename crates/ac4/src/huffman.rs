// SPDX-License-Identifier: GPL-3.0-or-later
//! Huffman codebooks of ETSI TS 103 190-1 annex A (ASF part).
//!
//! Each codebook is a pair of tables (code length, code word); a symbol is the
//! index into that pair. Codes are read MSB first.

use crate::error::{Error, Result};
use crate::tables;
use cfa4_bitstream::BitReader;
use std::sync::OnceLock;

/// A binary decoding tree built from a (length, codeword) table pair.
pub(crate) struct Codebook {
    /// `nodes[n] = [child0, child1]`; a negative value `-(sym+1)` is a leaf,
    /// `0` is "no child", a positive value is the index of the next node.
    nodes: Vec<[i32; 2]>,
}

impl Codebook {
    fn build(lens: &[u8], cws: &[u32]) -> Codebook {
        let mut nodes: Vec<[i32; 2]> = vec![[0, 0]];
        for (sym, (&len, &cw)) in lens.iter().zip(cws).enumerate() {
            if len == 0 || len > 32 {
                continue;
            }
            let mut node = 0usize;
            for bit_idx in (0..len).rev() {
                let bit = ((cw >> bit_idx) & 1) as usize;
                if bit_idx == 0 {
                    nodes[node][bit] = -(sym as i32 + 1);
                } else {
                    let next = nodes[node][bit];
                    if next > 0 {
                        node = next as usize;
                    } else if next == 0 {
                        nodes.push([0, 0]);
                        let idx = nodes.len() - 1;
                        nodes[node][bit] = idx as i32;
                        node = idx;
                    } else {
                        // A shorter code is a prefix of this one: tables are
                        // prefix-free, so this cannot happen for valid data.
                        break;
                    }
                }
            }
        }
        Codebook { nodes }
    }

    /// Decodes one symbol (the index into the codebook tables).
    pub(crate) fn decode(&self, br: &mut BitReader<'_>) -> Result<usize> {
        let mut node = 0usize;
        loop {
            let bit = br.read_bit()? as usize;
            let next = self.nodes.get(node).ok_or(Error::Malformed("huffman node"))?[bit];
            if next < 0 {
                return Ok((-next - 1) as usize);
            }
            if next == 0 {
                return Err(Error::Malformed("invalid huffman code"));
            }
            node = next as usize;
        }
    }
}

macro_rules! book {
    ($fn:ident, $len:ident, $cw:ident) => {
        pub(crate) fn $fn() -> &'static Codebook {
            static CELL: OnceLock<Codebook> = OnceLock::new();
            CELL.get_or_init(|| Codebook::build(&tables::$len, &tables::$cw))
        }
    };
}

book!(scalefac, HCB_SCALEFAC_LEN, HCB_SCALEFAC_CW);
book!(snf, HCB_SNF_LEN, HCB_SNF_CW);
book!(hcb1, HCB_1_LEN, HCB_1_CW);
book!(hcb2, HCB_2_LEN, HCB_2_CW);
book!(hcb3, HCB_3_LEN, HCB_3_CW);
book!(hcb4, HCB_4_LEN, HCB_4_CW);
book!(hcb5, HCB_5_LEN, HCB_5_CW);
book!(hcb6, HCB_6_LEN, HCB_6_CW);
book!(hcb7, HCB_7_LEN, HCB_7_CW);
book!(hcb8, HCB_8_LEN, HCB_8_CW);
book!(hcb9, HCB_9_LEN, HCB_9_CW);
book!(hcb10, HCB_10_LEN, HCB_10_CW);
book!(hcb11, HCB_11_LEN, HCB_11_CW);

/// Parameters of a spectral codebook (tables A.2 to A.15).
pub(crate) struct SpecBook {
    pub book: &'static Codebook,
    /// Number of spectral lines per codeword (CB_DIM).
    pub dim: usize,
    pub unsigned: bool,
    pub cb_mod: i32,
    pub cb_mod2: i32,
    pub cb_mod3: i32,
    pub cb_off: i32,
}

/// Spectral codebook `cb` (1..=11) or `None`.
pub(crate) fn spec_book(cb: u8) -> Option<SpecBook> {
    let (book, dim, unsigned, m, m2, m3, off) = match cb {
        1 => (hcb1(), 4, false, 3, 9, 27, 1),
        2 => (hcb2(), 4, false, 3, 9, 27, 1),
        3 => (hcb3(), 4, true, 3, 9, 27, 0),
        4 => (hcb4(), 4, true, 3, 9, 27, 0),
        5 => (hcb5(), 2, false, 9, 0, 0, 4),
        6 => (hcb6(), 2, false, 9, 0, 0, 4),
        7 => (hcb7(), 2, true, 8, 0, 0, 0),
        8 => (hcb8(), 2, true, 8, 0, 0, 0),
        9 => (hcb9(), 2, true, 13, 0, 0, 0),
        10 => (hcb10(), 2, true, 13, 0, 0, 0),
        11 => (hcb11(), 2, true, 17, 0, 0, 0),
        _ => return None,
    };
    Some(SpecBook { book, dim, unsigned, cb_mod: m, cb_mod2: m2, cb_mod3: m3, cb_off: off })
}
