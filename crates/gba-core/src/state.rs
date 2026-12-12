//! Whole-machine state snapshots.
//!
//! A snapshot holds every bit of mutable machine state that is not derived
//! from the cartridge image: the CPU with its banked registers, each RAM, the
//! I/O space, the timer and DMA latches, the video phase, the audio hardware
//! and the cartridge's backup medium. The image itself is not in it - pairing
//! a state with a ROM is the caller's business, and `Machine::load_state`
//! only checks that the sizes still agree.
//!
//! The encoding is fixed-layout little-endian with no self-description: a
//! state is read by the build that wrote it, and a `VERSION` bump rejects
//! older states instead of migrating them. That is the right trade for a
//! file a player can always recreate by saving again, and it keeps the
//! per-module code to a list of fields in a fixed order.
//!
//! Nothing here allocates on the read path beyond the buffers the machine
//! already owns, and every read is bounds-checked: a truncated or foreign
//! file must come back as an error, never as a panic (release builds abort
//! on panic) and never as a half-restored machine - see `Machine::load_state`
//! for how that last part is guaranteed.

/// Tag at the head of every snapshot, so a foreign file is rejected before
/// anything is read out of it.
pub const MAGIC: [u8; 4] = *b"RCGS";
/// Bumped whenever the field order or set changes. Old states then fail to
/// load with a clear message rather than restoring nonsense.
pub const VERSION: u32 = 1;

/// Appends fields to a snapshot.
#[derive(Default)]
pub struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    pub fn new() -> Writer {
        Writer { buf: Vec::with_capacity(1 << 19) }
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }

    pub fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    pub fn bool(&mut self, v: bool) {
        self.buf.push(v as u8);
    }

    pub fn u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn u64(&mut self, v: u64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn i8(&mut self, v: i8) {
        self.buf.push(v as u8);
    }

    pub fn i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn i64(&mut self, v: i64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn usize(&mut self, v: usize) {
        self.u32(v as u32);
    }

    /// A byte block with its length, so the reader can check it against the
    /// size the machine expects.
    pub fn bytes(&mut self, v: &[u8]) {
        self.u32(v.len() as u32);
        self.buf.extend_from_slice(v);
    }

    pub fn u16s(&mut self, v: &[u16]) {
        self.u32(v.len() as u32);
        for &x in v {
            self.buf.extend_from_slice(&x.to_le_bytes());
        }
    }
}

/// Reads a snapshot back. Every method is bounds-checked and returns the
/// first failure as a message naming what ran out.
pub struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

type R<T> = Result<T, String>;

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8]) -> Reader<'a> {
        Reader { buf, pos: 0 }
    }

    pub fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }

    fn take(&mut self, n: usize) -> R<&'a [u8]> {
        let end = self.pos.checked_add(n).ok_or("state: length overflow")?;
        if end > self.buf.len() {
            return Err(format!(
                "state is truncated: wanted {n} bytes at offset {}, {} left",
                self.pos,
                self.buf.len() - self.pos
            ));
        }
        let slice = &self.buf[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    pub fn u8(&mut self) -> R<u8> {
        Ok(self.take(1)?[0])
    }

    pub fn bool(&mut self) -> R<bool> {
        Ok(self.u8()? != 0)
    }

    pub fn u16(&mut self) -> R<u16> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    pub fn u32(&mut self) -> R<u32> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn u64(&mut self) -> R<u64> {
        let b = self.take(8)?;
        let mut a = [0u8; 8];
        a.copy_from_slice(b);
        Ok(u64::from_le_bytes(a))
    }

    pub fn i8(&mut self) -> R<i8> {
        Ok(self.u8()? as i8)
    }

    pub fn i32(&mut self) -> R<i32> {
        Ok(self.u32()? as i32)
    }

    pub fn i64(&mut self) -> R<i64> {
        Ok(self.u64()? as i64)
    }

    pub fn usize(&mut self) -> R<usize> {
        Ok(self.u32()? as usize)
    }

    /// A length-prefixed block, borrowed from the snapshot.
    pub fn bytes(&mut self) -> R<&'a [u8]> {
        let n = self.u32()? as usize;
        self.take(n)
    }

    /// A block that must be exactly as long as the buffer it is going into.
    /// A state whose RAM is a different size than this build's is not a
    /// state for this build.
    pub fn bytes_exact(&mut self, what: &str, want: usize) -> R<&'a [u8]> {
        let got = self.bytes()?;
        if got.len() != want {
            return Err(format!(
                "state's {what} is {} bytes, this machine's is {want}",
                got.len()
            ));
        }
        Ok(got)
    }

    pub fn into_vec(&mut self) -> R<Vec<u8>> {
        Ok(self.bytes()?.to_vec())
    }

    pub fn u16s(&mut self, out: &mut Vec<u16>) -> R<()> {
        let n = self.u32()? as usize;
        let raw = self.take(n * 2)?;
        out.clear();
        out.reserve(n);
        for pair in raw.chunks_exact(2) {
            out.push(u16::from_le_bytes([pair[0], pair[1]]));
        }
        Ok(())
    }
}
