//! The 32-bit address space of the VM.
//!
//! The original VM stores native pointers in its 32-bit `Cell`s and in
//! reference fields, which is why it only works as a 32-bit program.  The
//! port never hands a host pointer to Sedona code.  Every Sedona reference is
//! a `u32` address into one contiguous block of VM-managed memory:
//!
//! ```text
//!   0x0000_0000 .. CODE_BASE        unmapped; address 0 is null
//!   CODE_BASE   .. +codeSize        the scode image (vm->codeBaseAddr)
//!   after code  .. end              the heap: everything the C code gets from
//!                                   malloc() or keeps in static storage - the
//!                                   static data segment, Sys.malloc blocks,
//!                                   Type.malloc instances, main's args and the
//!                                   strings natives return
//! ```
//!
//! Because code, data and heap live in the same block, a field access is the
//! same operation whatever the reference points at: subtract `CODE_BASE`,
//! bounds check, read little-endian bytes.  Block indices convert exactly as
//! in sedona.h: `block2addr(cb, block) = cb + (block << 2)`.
//!
//! The image is little-endian (see `vmInit`, the magic check doubles as an
//! endian check), so all multi-byte accesses are little-endian regardless of
//! the host.
//!
//! An access outside of the block is what would be a segmentation fault in
//! the C VM.  Here reads return 0, writes are dropped, and the first bad
//! address is latched in `fault`; the interpreter checks the latch before
//! every instruction (see `vm.rs`), and a nested vmCall entered with the latch
//! set (a native faulted before calling back into the VM) returns at once,
//! leaving it for the caller's interpreter to report.

use std::collections::BTreeMap;

/// Address of the first byte of the scode image.
pub const CODE_BASE: u32 = 0x0001_0000;

/// Addresses at and above this value are never handed out by `malloc`; the
/// natives use them for opaque handles (e.g. the `FILE*` of FileStore).
pub const HANDLE_BASE: u32 = 0xFF00_0000;

/// Sedona block size in bytes (SCODE_BLOCK_SIZE).
pub const SCODE_BLOCK_SIZE: u8 = 4;

/// Size of a Sedona reference in bytes (`sizeof(void*)` of the original
/// 32-bit build).
pub const REF_SIZE: u8 = 4;

const HEAP_ALIGN: u32 = 8;

/// Convert a code base address and block index to an address
/// (`#define block2addr(cb, block) ((cb) + (block<<2))`).
#[inline(always)]
pub fn block2addr(cb: u32, block: u16) -> u32 {
    cb.wrapping_add((block as u32) << 2)
}

pub struct Memory {
    /// byte `i` is address `CODE_BASE + i`
    bytes: Vec<u8>,
    code_size: u32,
    /// free heap blocks: address -> size (never adjacent, always coalesced)
    free: BTreeMap<u32, u32>,
    /// live heap blocks: address -> size
    live: BTreeMap<u32, u32>,
    /// first invalid address accessed since the latch was last cleared
    pub fault: Option<u32>,
}

impl Memory {
    /// Create an address space holding the given scode image.
    pub fn new(code: &[u8]) -> Memory {
        let mut bytes = code.to_vec();
        // the heap starts on the next aligned address after the image
        let pad = (HEAP_ALIGN as usize - bytes.len() % HEAP_ALIGN as usize) % HEAP_ALIGN as usize;
        bytes.resize(bytes.len() + pad, 0);
        Memory {
            bytes,
            code_size: code.len() as u32,
            free: BTreeMap::new(),
            live: BTreeMap::new(),
            fault: None,
        }
    }

    /// Base address of the scode image (vm->codeBaseAddr).
    #[inline(always)]
    pub fn code_base(&self) -> u32 {
        CODE_BASE
    }

    /// Size of the scode image in bytes (vm->codeSize).
    pub fn code_size(&self) -> u32 {
        self.code_size
    }

    /// One past the highest mapped address.
    pub fn end(&self) -> u32 {
        CODE_BASE + self.bytes.len() as u32
    }

    //////////////////////////////////////////////////////////////////////
    // Checked access
    //////////////////////////////////////////////////////////////////////

    #[inline(always)]
    fn index(addr: u32) -> usize {
        // addresses below CODE_BASE wrap to huge indices and fail the
        // bounds check, so one comparison covers both ends
        addr.wrapping_sub(CODE_BASE) as usize
    }

    #[inline(always)]
    fn chunk<const N: usize>(&self, addr: u32) -> Option<&[u8; N]> {
        self.bytes.get(Self::index(addr)..)?.first_chunk::<N>()
    }

    #[inline(always)]
    fn chunk_mut<const N: usize>(&mut self, addr: u32) -> Option<&mut [u8; N]> {
        self.bytes.get_mut(Self::index(addr)..)?.first_chunk_mut::<N>()
    }

    /// The `len` bytes at `addr`, or None if any of them is unmapped.
    /// Zero bytes are always there, whatever the address: C passes such a
    /// pointer to memset/memmove/fwrite/send/read with a zero length, which
    /// never touch it.
    pub fn slice(&self, addr: u32, len: usize) -> Option<&[u8]> {
        if len == 0 {
            return Some(&[]);
        }
        self.bytes.get(Self::index(addr)..)?.get(..len)
    }

    /// The `len` bytes at `addr`, or None if any of them is unmapped.
    pub fn slice_mut(&mut self, addr: u32, len: usize) -> Option<&mut [u8]> {
        if len == 0 {
            return Some(&mut []);
        }
        self.bytes.get_mut(Self::index(addr)..)?.get_mut(..len)
    }

    /// Is the whole range mapped?
    pub fn is_valid(&self, addr: u32, len: usize) -> bool {
        self.slice(addr, len).is_some()
    }

    #[cold]
    #[inline(never)]
    fn bad(&mut self, addr: u32) {
        if self.fault.is_none() {
            self.fault = Some(addr);
        }
    }

    /// Latch a fault for the given address (used by natives which detect
    /// the invalid range themselves).
    pub fn set_fault(&mut self, addr: u32) {
        self.bad(addr)
    }

    //////////////////////////////////////////////////////////////////////
    // Load / store (the one path for every field access)
    //////////////////////////////////////////////////////////////////////

    #[inline(always)]
    pub fn load_u8(&mut self, addr: u32) -> u8 {
        match self.bytes.get(Self::index(addr)) {
            Some(b) => *b,
            None => {
                self.bad(addr);
                0
            }
        }
    }

    #[inline(always)]
    pub fn load_u16(&mut self, addr: u32) -> u16 {
        match self.chunk::<2>(addr) {
            Some(b) => u16::from_le_bytes(*b),
            None => {
                self.bad(addr);
                0
            }
        }
    }

    #[inline(always)]
    pub fn load_u32(&mut self, addr: u32) -> u32 {
        match self.chunk::<4>(addr) {
            Some(b) => u32::from_le_bytes(*b),
            None => {
                self.bad(addr);
                0
            }
        }
    }

    #[inline(always)]
    pub fn load_u64(&mut self, addr: u32) -> u64 {
        match self.chunk::<8>(addr) {
            Some(b) => u64::from_le_bytes(*b),
            None => {
                self.bad(addr);
                0
            }
        }
    }

    #[inline(always)]
    pub fn store_u8(&mut self, addr: u32, val: u8) {
        match self.bytes.get_mut(Self::index(addr)) {
            Some(b) => *b = val,
            None => self.bad(addr),
        }
    }

    #[inline(always)]
    pub fn store_u16(&mut self, addr: u32, val: u16) {
        match self.chunk_mut::<2>(addr) {
            Some(b) => *b = val.to_le_bytes(),
            None => self.bad(addr),
        }
    }

    #[inline(always)]
    pub fn store_u32(&mut self, addr: u32, val: u32) {
        match self.chunk_mut::<4>(addr) {
            Some(b) => *b = val.to_le_bytes(),
            None => self.bad(addr),
        }
    }

    #[inline(always)]
    pub fn store_u64(&mut self, addr: u32, val: u64) {
        match self.chunk_mut::<8>(addr) {
            Some(b) => *b = val.to_le_bytes(),
            None => self.bad(addr),
        }
    }

    //////////////////////////////////////////////////////////////////////
    // Bulk access for natives
    //////////////////////////////////////////////////////////////////////

    /// The bytes of the null terminated C string at `addr`, without the
    /// terminator.  An unmapped address latches a fault and yields "";
    /// a string running off the end of memory stops there (and faults).
    pub fn cstr(&mut self, addr: u32) -> &[u8] {
        let start = Self::index(addr);
        if start >= self.bytes.len() {
            self.bad(addr);
            return &[];
        }
        match self.bytes[start..].iter().position(|&b| b == 0) {
            Some(n) => &self.bytes[start..start + n],
            None => {
                self.bad(self.end());
                &self.bytes[start..]
            }
        }
    }

    /// Owned copy of the C string at `addr`.
    pub fn cstr_vec(&mut self, addr: u32) -> Vec<u8> {
        self.cstr(addr).to_vec()
    }

    /// Copy `data` into memory at `addr`; faults (writing nothing) if the
    /// range is not mapped.
    pub fn write_bytes(&mut self, addr: u32, data: &[u8]) {
        match self.slice_mut(addr, data.len()) {
            Some(dst) => dst.copy_from_slice(data),
            None => self.bad(addr),
        }
    }

    /// `memmove(dest, src, num)`; faults (moving nothing) if either range
    /// is not mapped.
    pub fn memmove(&mut self, dest: u32, src: u32, num: usize) {
        if num == 0 {
            return;
        }
        if !self.is_valid(src, num) {
            return self.bad(src);
        }
        if !self.is_valid(dest, num) {
            return self.bad(dest);
        }
        let s = Self::index(src);
        self.bytes.copy_within(s..s + num, Self::index(dest));
    }

    //////////////////////////////////////////////////////////////////////
    // Heap
    //////////////////////////////////////////////////////////////////////

    /// `malloc(size)` followed by `memset(mem, 0, size)`: returns the
    /// address of a zeroed block, or 0 (NULL) if the address space is
    /// exhausted.  Like C's malloc, a zero size yields a unique block.
    pub fn malloc(&mut self, size: u32) -> u32 {
        // glibc's malloc refuses anything above PTRDIFF_MAX, which is
        // 2^31-1 in the i386 build
        if size > i32::MAX as u32 {
            return 0;
        }
        // round up to the heap alignment, at least one unit
        let need = size.max(1).div_ceil(HEAP_ALIGN) * HEAP_ALIGN;

        // first fit in the free list
        let found = self.free.iter().find(|(_, &sz)| sz >= need).map(|(&a, &sz)| (a, sz));
        let addr = match found {
            Some((addr, sz)) => {
                self.free.remove(&addr);
                if sz > need {
                    self.free.insert(addr + need, sz - need);
                }
                addr
            }
            None => {
                // grow the block; reuse a free block at the very end
                let end = self.end();
                let (addr, grow) = match self.free.iter().next_back().map(|(&a, &sz)| (a, sz)) {
                    Some((a, sz)) if a + sz == end => (a, need - sz),
                    _ => (end, need),
                };
                if (end as u64) + (grow as u64) > HANDLE_BASE as u64 {
                    return 0;
                }
                if self.bytes.try_reserve(grow as usize).is_err() {
                    return 0;
                }
                self.free.remove(&addr);
                self.bytes.resize(self.bytes.len() + grow as usize, 0);
                addr
            }
        };

        // zero it (recycled blocks hold old contents)
        if let Some(block) = self.slice_mut(addr, need as usize) {
            block.fill(0);
        }
        self.live.insert(addr, need);
        addr
    }

    /// `free(mem)`.  Freeing null is a no-op; freeing an address that was
    /// not returned by `malloc` (undefined behaviour in C) is ignored.
    /// Returns true if a block was released.
    pub fn free(&mut self, addr: u32) -> bool {
        let Some(mut size) = self.live.remove(&addr) else {
            return false;
        };
        let mut start = addr;
        // coalesce with the following free block
        if let Some(next) = self.free.remove(&(start + size)) {
            size += next;
        }
        // coalesce with the preceding free block
        if let Some((&prev, &prev_size)) = self.free.range(..start).next_back() {
            if prev + prev_size == start {
                self.free.remove(&prev);
                start = prev;
                size += prev_size;
            }
        }
        self.free.insert(start, size);
        true
    }

    /// Size of the live heap block starting at `addr`, if there is one.
    pub fn block_size(&self, addr: u32) -> Option<u32> {
        self.live.get(&addr).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_addresses() {
        assert_eq!(block2addr(CODE_BASE, 0), CODE_BASE);
        assert_eq!(block2addr(CODE_BASE, 1), CODE_BASE + 4);
        assert_eq!(block2addr(CODE_BASE, 0xffff), CODE_BASE + 0x3fffc);
    }

    #[test]
    fn code_is_mapped_at_code_base_little_endian() {
        let mut m = Memory::new(&[0x07, 0xBA, 0xD0, 0x5E, 1, 2, 3, 4, 5]);
        assert_eq!(m.code_size(), 9);
        assert_eq!(m.load_u32(CODE_BASE), 0x5ED0BA07);
        assert_eq!(m.load_u16(CODE_BASE + 1), 0xD0BA);
        assert_eq!(m.load_u8(CODE_BASE + 8), 5);
        assert_eq!(m.load_u64(CODE_BASE), 0x04030201_5ED0BA07);
        assert_eq!(m.fault, None);
    }

    #[test]
    fn null_and_out_of_range_fault() {
        let mut m = Memory::new(&[1, 2, 3, 4]);
        assert_eq!(m.load_u32(0), 0);
        assert_eq!(m.fault, Some(0));
        m.fault = None;
        m.store_u8(8, 1);
        assert_eq!(m.fault, Some(8));
        m.fault = None;
        // last mapped byte is fine, a wide read across the end is not
        let end = m.end();
        assert_eq!(m.load_u8(end - 1), 0);
        assert_eq!(m.fault, None);
        assert_eq!(m.load_u32(end - 2), 0);
        assert_eq!(m.fault, Some(end - 2));
        m.fault = None;
        assert_eq!(m.load_u8(0xffff_ffff), 0);
        assert_eq!(m.fault, Some(0xffff_ffff));
        // only the first fault is latched
        m.load_u8(4);
        assert_eq!(m.fault, Some(0xffff_ffff));
    }

    #[test]
    fn stores_round_trip() {
        let mut m = Memory::new(&[0; 16]);
        let a = m.malloc(32);
        m.store_u8(a, 0xab);
        m.store_u16(a + 2, 0x1234);
        m.store_u32(a + 4, 0xdeadbeef);
        m.store_u64(a + 8, 0x0102030405060708);
        assert_eq!(m.load_u8(a), 0xab);
        assert_eq!(m.load_u16(a + 2), 0x1234);
        assert_eq!(m.load_u32(a + 4), 0xdeadbeef);
        assert_eq!(m.load_u64(a + 8), 0x0102030405060708);
        assert_eq!(m.slice(a + 4, 4).unwrap(), &[0xef, 0xbe, 0xad, 0xde]);
        // unaligned access works too
        m.store_u32(a + 17, 0x11223344);
        assert_eq!(m.load_u32(a + 17), 0x11223344);
        assert_eq!(m.fault, None);
    }

    #[test]
    fn malloc_is_zeroed_aligned_and_reuses_freed_blocks() {
        let mut m = Memory::new(&[0xff; 10]);
        let a = m.malloc(10);
        assert_ne!(a, 0);
        assert_eq!(a % 8, 0);
        assert!(a >= CODE_BASE + 10);
        assert_eq!(m.slice(a, 10).unwrap(), &[0; 10]);
        let b = m.malloc(1);
        let c = m.malloc(100);
        assert!(b >= a + 10 && c >= b + 1);
        m.write_bytes(a, &[7; 10]);
        assert!(m.free(a));
        assert!(!m.free(a));
        assert!(!m.free(0));
        assert!(!m.free(a + 1));
        // same size comes back at the same address, zeroed again
        let a2 = m.malloc(10);
        assert_eq!(a2, a);
        assert_eq!(m.slice(a2, 10).unwrap(), &[0; 10]);
        // zero sized blocks are distinct
        let z1 = m.malloc(0);
        let z2 = m.malloc(0);
        assert_ne!(z1, 0);
        assert_ne!(z1, z2);
        assert_eq!(m.fault, None);
    }

    #[test]
    fn free_coalesces() {
        let mut m = Memory::new(&[0; 8]);
        let a = m.malloc(16);
        let b = m.malloc(16);
        let c = m.malloc(16);
        let _d = m.malloc(16);
        m.free(a);
        m.free(c);
        m.free(b);
        // a+b+c is one 48 byte hole now
        assert_eq!(m.malloc(48), a);
        // a free block at the end of memory is extended, not leaked
        let e = m.malloc(8);
        m.free(e);
        let end = m.end();
        let f = m.malloc(64);
        assert_eq!(f, e);
        assert_eq!(m.end(), end + 56);
    }

    #[test]
    fn malloc_refuses_absurd_sizes() {
        let mut m = Memory::new(&[0; 8]);
        // (size_t)-1 as Sys.malloc(-1) would pass
        assert_eq!(m.malloc(0xffff_ffff), 0);
        assert_eq!(m.malloc(HANDLE_BASE), 0);
        // Sys.malloc(0xF0000000) and anything above PTRDIFF_MAX
        assert_eq!(m.malloc(0xF000_0000), 0);
        assert_eq!(m.malloc(0x8000_0000), 0);
        assert_eq!(m.fault, None);
    }

    #[test]
    fn zero_length_ranges_are_always_mapped() {
        let mut m = Memory::new(&[0; 8]);
        // memset/memmove/fwrite of 0 bytes never touch the pointer
        assert_eq!(m.slice(0, 0), Some(&[][..]));
        assert!(m.slice_mut(0xffff_fff0, 0).is_some());
        m.memmove(0, 0xdead_0000, 0);
        m.write_bytes(0, &[]);
        assert_eq!(m.fault, None);
        assert_eq!(m.slice(0, 1), None);
    }

    #[test]
    fn cstr_and_memmove() {
        let mut m = Memory::new(b"hello\0world\0");
        assert_eq!(m.cstr(CODE_BASE), b"hello");
        assert_eq!(m.cstr(CODE_BASE + 6), b"world");
        assert_eq!(m.cstr(CODE_BASE + 5), b"");
        // overlapping move
        m.memmove(CODE_BASE + 1, CODE_BASE, 4);
        assert_eq!(m.cstr(CODE_BASE), b"hhell");
        assert_eq!(m.fault, None);
        assert_eq!(m.cstr(0), b"");
        assert_eq!(m.fault, Some(0));
        m.fault = None;
        m.memmove(0, CODE_BASE, 4);
        assert_eq!(m.fault, Some(0));
    }
}
