//! Big-endian byte writer with length-prefixed sections.

#[derive(Default)]
pub(crate) struct W(pub(crate) Vec<u8>);

impl W {
    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }
    pub(crate) fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    pub(crate) fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    pub(crate) fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    pub(crate) fn bytes(&mut self, v: &[u8]) {
        self.0.extend_from_slice(v);
    }
    pub(crate) fn zeros(&mut self, n: usize) {
        self.0.resize(self.0.len() + n, 0);
    }
    /// Overwrite four bytes at `at` (a no-op past the end).
    pub(crate) fn patch32(&mut self, at: usize, v: u32) {
        if let Some(s) = self.0.get_mut(at..at + 4) {
            s.copy_from_slice(&v.to_be_bytes());
        }
    }
    /// Start a section whose 32-bit length (the bytes after the field) is filled in by
    /// [`W::end32`].
    pub(crate) fn begin32(&mut self) -> usize {
        let at = self.len();
        self.u32(0);
        at
    }
    pub(crate) fn end32(&mut self, at: usize) {
        let n = self.len().saturating_sub(at + 4);
        self.patch32(at, u32::try_from(n).unwrap_or(u32::MAX));
    }
    /// A section with a 16-bit length.
    pub(crate) fn begin16(&mut self) -> usize {
        let at = self.len();
        self.u16(0);
        at
    }
    pub(crate) fn end16(&mut self, at: usize) {
        let n = self.len().saturating_sub(at + 2);
        if let Some(s) = self.0.get_mut(at..at + 2) {
            s.copy_from_slice(&u16::try_from(n).unwrap_or(u16::MAX).to_be_bytes());
        }
    }
    /// A section with an 8-bit length.
    pub(crate) fn begin8(&mut self) -> usize {
        let at = self.len();
        self.u8(0);
        at
    }
    pub(crate) fn end8(&mut self, at: usize) {
        let n = self.len().saturating_sub(at + 1);
        if let Some(s) = self.0.get_mut(at) {
            *s = u8::try_from(n).unwrap_or(u8::MAX);
        }
    }
}
