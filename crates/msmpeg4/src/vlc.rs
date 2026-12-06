//! MSB-first bit reader and prefix-code tables (the readers of FFmpeg's `get_bits.h` / `vlc.h`
//! re-expressed: bits past the end read as zeros, a damaged code consumes nothing).

#[derive(Clone)]
pub(crate) struct Bits<'a> {
    data: &'a [u8],
    pub(crate) pos: usize,
}

impl<'a> Bits<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Self {
        Bits { data, pos: 0 }
    }

    /// The next `n` (at most 32) bits without consuming them; zeros past the end.
    pub(crate) fn peek(&self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        let byte = self.pos >> 3;
        let mut v = 0u64;
        for k in 0..5 {
            v = v << 8 | u64::from(self.data.get(byte + k).copied().unwrap_or(0));
        }
        ((v >> (40 - (self.pos & 7) as u32 - n)) & ((1u64 << n) - 1)) as u32
    }

    pub(crate) fn get(&mut self, n: u32) -> u32 {
        let v = self.peek(n);
        self.pos += n as usize;
        v
    }

    pub(crate) fn get1(&mut self) -> bool {
        self.get(1) != 0
    }

    pub(crate) fn skip(&mut self, n: usize) {
        self.pos += n;
    }

    /// Bits left (negative once the reader ran past the end).
    pub(crate) fn left(&self) -> isize {
        (self.data.len() * 8) as isize - self.pos as isize
    }

    /// FFmpeg's `decode012`: `0` -> 0, `10` -> 1, `11` -> 2.
    pub(crate) fn decode012(&mut self) -> u32 {
        if !self.get1() { 0 } else { 1 + u32::from(self.get1()) }
    }
}

/// A prefix code read MSB first: a primary lookup table and a list for the long codes.
pub(crate) struct Vlc {
    max: u8,
    bits: u8,
    /// `(symbol, length)` per `bits`-bit prefix; length 0 for prefixes of longer codes.
    table: Vec<(u16, u8)>,
    long: Vec<(u32, u8, u16)>,
}

impl Vlc {
    /// A code from `(code, length)` pairs; the symbol is the index. Entries of length 0 are unused.
    pub(crate) fn new(codes: &[(u32, u8)]) -> Vlc {
        let max = codes.iter().map(|c| c.1).max().unwrap_or(1).clamp(1, 32);
        let bits = max.min(10);
        let mut table = vec![(0u16, 0u8); 1 << bits];
        let mut long = Vec::new();
        for (sym, &(code, len)) in codes.iter().enumerate() {
            if len == 0 || len > 32 {
                continue;
            }
            if len <= bits {
                let first = (code << (bits - len)) as usize;
                if let Some(slots) = table.get_mut(first..first + (1 << (bits - len))) {
                    for e in slots {
                        *e = (sym as u16, len);
                    }
                }
            } else {
                long.push((code, len, sym as u16));
            }
        }
        Vlc { max, bits, table, long }
    }

    /// The symbol, or `None` for a code that is not in the table (nothing is consumed).
    pub(crate) fn get(&self, b: &mut Bits<'_>) -> Option<usize> {
        let w = b.peek(u32::from(self.max));
        let (sym, len) = self.table.get((w >> (self.max - self.bits)) as usize).copied()?;
        if len != 0 {
            b.skip(len as usize);
            return Some(sym as usize);
        }
        for &(code, len, sym) in &self.long {
            if w >> (self.max - len) == code {
                b.skip(len as usize);
                return Some(sym as usize);
            }
        }
        None
    }
}
