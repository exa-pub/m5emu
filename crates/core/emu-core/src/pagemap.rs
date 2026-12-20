//! A software TLB and the write versions of guest memory, for a bus whose memory is a few host
//! buffers (SRAM, ROM, flash, PSRAM, ...), each named by a small source number.
//!
//! The bus resolves an address the way it always did and remembers the answer here
//! (`PageMap::insert`); later accesses to the same mapping are one table lookup (`get`). Every
//! 256-byte page of every buffer has a version counter that moves whenever a byte of it may have
//! changed, so a block cache can tell whether code it decoded is still what is in memory
//! (`Bus::page_versions`). Generated code probes the same table and bumps the same counters
//! (`Bus::fast_mem`). What the bus must do for that to hold:
//! - CPU stores through a mapping call `bump` (or go through generated code, which does);
//! - anything else that writes a buffer — loaders, DMA, flash programming — calls `written`;
//! - a change of what a guest address maps to (an MMU write) calls `remapped` for the sources
//!   the MMU can map, which forgets the TLB and moves every version of those sources;
//! - a buffer that is replaced or resized calls `resize`.
//!
//! Versions are per backing page, not per guest address, so aliases of one buffer (the C3's
//! IRAM and DRAM views of its SRAM, the P4's cached and uncached windows) share them.
use crate::bus::{tlb_index, FastMem, TlbEntry, PREV_PAGE_BYTES, TLB_ENTRIES, VPAGE_SHIFT};

/// Sources a page map can version.
pub const MAX_SOURCES: usize = 16;
const VPAGE: usize = 1 << VPAGE_SHIFT;
const VPAGE_MASK: usize = VPAGE - 1;

pub struct PageMap {
    tlb: Vec<TlbEntry>,
    /// one counter per page of every source, then one that never moves (unmapped pcs)
    ver: Vec<u32>,
    base: [u32; MAX_SOURCES],
    pages: [u32; MAX_SOURCES],
}

/// A cache of the bus's own map: a snapshot does not hold it. Loaded over, it forgets every
/// mapping and moves every version, as after a remap of all sources.
impl emu_snap::Snap for PageMap {
    fn snap(&mut self, s: &mut emu_snap::Snapper) { if s.loading() { self.remapped(u32::MAX); } }
}

impl PageMap {
    /// A map for sources of these sizes in bytes (source `i` is `sizes[i]` long).
    pub fn new(sizes: &[usize]) -> Self {
        let mut p = PageMap { tlb: vec![TlbEntry::EMPTY; TLB_ENTRIES], ver: Vec::new(), base: [0; MAX_SOURCES], pages: [0; MAX_SOURCES] };
        p.resize(sizes);
        p
    }

    /// Size the version table to the sources again (after a buffer was replaced). Every version
    /// takes a value none had before, so nothing decoded earlier still matches.
    pub fn resize(&mut self, sizes: &[usize]) {
        assert!(sizes.len() <= MAX_SOURCES, "too many memory sources");
        let fresh = self.ver.iter().copied().max().map_or(0, |m| m.wrapping_add(1));
        let mut b = 0u32;
        self.base = [0; MAX_SOURCES];
        self.pages = [0; MAX_SOURCES];
        for (i, &n) in sizes.iter().enumerate() {
            self.base[i] = b;
            self.pages[i] = n.div_ceil(VPAGE) as u32;
            b += self.pages[i];
        }
        self.ver = vec![fresh; b as usize + 1];
        self.clear_tlb();
    }

    /// The mapping of `addr`, if it is in the table.
    #[inline(always)]
    pub fn get(&self, addr: u32) -> Option<TlbEntry> {
        let e = self.tlb[tlb_index(addr)];
        (addr >= e.lo && addr < e.hi).then_some(e)
    }

    /// Remember that guest `[lo, hi)` is the bytes of source `src` from offset `off`, which start
    /// at host address `base` (the buffer's pointer plus `off`). The range must lie in one 64 KiB
    /// page of guest addresses, and `lo` and `off` must both start a 256-byte page (generated code
    /// finds the version of an access as `vbase + ((addr - lo) >> 8)`). The pointer must stay valid
    /// until the next `clear_tlb`, `remapped` or `resize`.
    pub fn insert(&mut self, lo: u32, hi: u32, base: *mut u8, off: u32, src: u32, writable: bool) -> TlbEntry {
        debug_assert!(hi > lo && (lo >> 16) == ((hi - 1) >> 16));
        debug_assert!(off as usize & VPAGE_MASK == 0 && lo as usize & VPAGE_MASK == 0);
        // generated code bumps the versions of this range without a check of its own
        assert!((src as usize) < MAX_SOURCES && (off as usize + (hi - lo) as usize) <= self.pages[src as usize] as usize * VPAGE,
            "a TLB entry past its source's page versions");
        let e = TlbEntry { lo, hi, base, off, src, writable: writable as u16, code: 1, vbase: self.base[src as usize] + (off >> VPAGE_SHIFT),
                           #[cfg(target_arch = "wasm32")] span: 0 }.with_span();
        self.tlb[tlb_index(lo)] = e;
        e
    }

    /// Forget every mapping (the bus's map changed in a way versions need not show).
    pub fn clear_tlb(&mut self) { for e in self.tlb.iter_mut() { *e = TlbEntry::EMPTY; } }

    /// What a guest address maps to changed for these sources (a bit each): forget the table
    /// and move every version of them, since code decoded through the old mapping is gone.
    pub fn remapped(&mut self, sources: u32) {
        self.clear_tlb();
        for s in 0..MAX_SOURCES {
            if sources & (1 << s) == 0 { continue; }
            let (a, b) = (self.base[s] as usize, (self.base[s] + self.pages[s]) as usize);
            for v in &mut self.ver[a..b] { *v = v.wrapping_add(1); }
        }
    }

    /// A CPU store of `len` bytes at `addr` through mapping `e`.
    #[inline(always)]
    pub fn bump(&mut self, e: &TlbEntry, addr: u32, len: u32) {
        let rel = (addr - e.lo) as usize;
        let p = e.vbase as usize + (rel >> VPAGE_SHIFT);
        self.ver[p] = self.ver[p].wrapping_add(1);
        let last = e.vbase as usize + ((rel + len as usize - 1) >> VPAGE_SHIFT);
        if last != p { self.ver[last] = self.ver[last].wrapping_add(1); }
        // an instruction that starts in the page before may end in the bytes written
        if rel & VPAGE_MASK < PREV_PAGE_BYTES as usize && p > 0 { self.ver[p - 1] = self.ver[p - 1].wrapping_add(1); }
    }

    /// `len` bytes at offset `off` of source `src` were written behind the CPU's back.
    pub fn written(&mut self, src: u32, off: usize, len: usize) {
        if len == 0 || src as usize >= MAX_SOURCES { return; }
        let (base, pages) = (self.base[src as usize] as usize, self.pages[src as usize] as usize);
        // bytes past the end of the source hold no code: only the pages inside it move
        if off >= pages << VPAGE_SHIFT { return; }
        let (first, last) = (off >> VPAGE_SHIFT, (off.saturating_add(len - 1) >> VPAGE_SHIFT).min(pages.saturating_sub(1)));
        for p in first..=last { if let Some(v) = self.ver.get_mut(base + p) { *v = v.wrapping_add(1); } }
        if off & VPAGE_MASK < PREV_PAGE_BYTES as usize && first > 0 { let i = base + first - 1; self.ver[i] = self.ver[i].wrapping_add(1); }
    }

    /// The version index of the byte at `addr` of mapping `e`.
    #[inline(always)]
    pub fn page_of(e: &TlbEntry, addr: u32) -> u32 { e.vbase + ((addr - e.lo) >> VPAGE_SHIFT) }
    /// The index whose version never moves, for pcs nothing maps.
    pub fn unmapped(&self) -> u32 { self.ver.len() as u32 - 1 }
    #[inline(always)]
    pub fn versions(&self) -> &[u32] { &self.ver }
    pub fn fast_mem(&mut self) -> FastMem { FastMem { tlb: self.tlb.as_ptr(), page_ver: self.ver.as_mut_ptr() } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_move_the_pages_they_touch_and_the_one_before() {
        let mut buf = vec![0u8; 0x1000];
        let mut m = PageMap::new(&[0x1000, 0x800]);
        let e = m.insert(0x4000_0000, 0x4000_1000, buf.as_mut_ptr(), 0, 0, true);
        assert_eq!(m.get(0x4000_0ffc).map(|e| e.lo), Some(0x4000_0000));
        assert!(m.get(0x4000_1000).is_none());
        let v0 = m.versions().to_vec();
        m.bump(&e, 0x4000_0101, 4);                       // page 1, near its start: page 0 too
        assert_eq!((m.versions()[0], m.versions()[1], m.versions()[2]), (v0[0] + 1, v0[1] + 1, v0[2]));
        m.bump(&e, 0x4000_01fe, 4);                       // straddles pages 1 and 2
        assert_eq!((m.versions()[1], m.versions()[2]), (v0[1] + 2, v0[2] + 1));
        assert_eq!(PageMap::page_of(&e, 0x4000_0abc), 0xa);
        // the second source starts after the first's 16 pages
        m.written(1, 0x100, 1);
        assert_eq!(m.versions()[17], v0[17] + 1);
        let before = m.versions().to_vec();
        m.remapped(1 << 1);
        assert!(m.get(0x4000_0000).is_none());
        assert_eq!(m.versions()[0], before[0]);
        assert!(m.versions()[16..24].iter().zip(&before[16..24]).all(|(a, b)| *a == b + 1));
        assert_eq!(m.versions()[m.unmapped() as usize], before[m.unmapped() as usize]);
        let old = m.versions().to_vec();
        m.resize(&[0x1000]);
        assert!(m.versions().iter().all(|v| !old.contains(v)));
    }

    /// A DMA write past a source's end (a guest address beyond its RAM) moves nothing, and never
    /// another source's pages.
    #[test]
    fn writes_past_a_sources_end_move_nothing() {
        let mut m = PageMap::new(&[0x1000, 0x800]);
        let v0 = m.versions().to_vec();
        m.written(0, 0x1000, 16);
        m.written(0, 0xff_ffff, 1);
        m.written(0, usize::MAX - 2, 8);
        assert_eq!(m.versions(), &v0[..]);
        m.written(0, 0xffc, 16);
        assert_eq!(m.versions()[15], v0[15] + 1);
        assert_eq!(m.versions()[16], v0[16], "the second source's first page");
    }
}
