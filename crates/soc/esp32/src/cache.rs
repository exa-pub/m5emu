//! The cache between the CPUs and the external memories. Internal SRAM answers in the cycle it
//! is asked; flash and PSRAM hang on an SPI bus and are reached through a cache of 32-byte
//! lines — 32 KiB, two ways. A hit costs nothing extra; a miss stalls the CPU while the line is
//! read over SPI, and when the line it replaces holds data written to PSRAM, that line is
//! written back first. This is where "PSRAM is slow" comes from, and why it is slow in bursts.
//!
//! What is modelled is the data side: loads and stores to flash-mapped constants, to literals
//! in flash-mapped code, and to PSRAM. Instruction fetch is not (the CPU core decodes code
//! once and does not ask the bus again), so code running from flash is priced as if it were
//! always cached. The chip has a cache per CPU; this is one cache for both. Prices are derived
//! from the SPI clock and read mode the firmware programmed, not measured on hardware.
pub const LINE: u32 = 32;
const SETS: usize = 512;
const DIRTY: u32 = 1 << 31;
/// Cycles a miss costs besides the SPI transfer: the request, the hand-over, the restart.
const OVERHEAD: u32 = 12;

/// SPI clocks to move one cache line, per kind of transfer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub struct Prices { pub flash_fill: u32, pub psram_fill: u32, pub psram_flush: u32 }

/// How flash is read (SPI_CTRL of the cache's SPI controller), as SPI clocks for one 32-byte
/// line: command, address, dummy clocks, then the data on as many lines as the mode uses.
pub fn flash_line_clocks(ctrl: u32) -> u32 {
    let (qio, dio, qout, dout, fast) = (ctrl & (1 << 24) != 0, ctrl & (1 << 23) != 0, ctrl & (1 << 20) != 0, ctrl & (1 << 14) != 0, ctrl & (1 << 13) != 0);
    if qio { 8 + 6 + 6 + 64 } else if qout { 8 + 24 + 8 + 64 } else if dio { 8 + 12 + 4 + 128 } else if dout { 8 + 24 + 8 + 128 } else if fast { 8 + 24 + 8 + 256 } else { 8 + 24 + 256 }
}
/// PSRAM in quad mode: read is command (2 clocks), address (6), dummy (6), 64 clocks of data;
/// a write has no dummy clocks.
pub const PSRAM_READ_CLOCKS: u32 = 2 + 6 + 6 + 64;
pub const PSRAM_WRITE_CLOCKS: u32 = 2 + 6 + 64;
/// SPI clock in MHz from SPI_CLOCK: the 80 MHz APB clock itself, or divided.
pub fn spi_mhz(clock: u32) -> u32 {
    if clock & (1 << 31) != 0 { return 80; }
    let (pre, n) = ((clock >> 18) & 0x1fff, (clock >> 12) & 0x3f);
    (80 / ((pre + 1) * (n + 1))).max(1)
}
impl Prices {
    /// `cpu_mhz`: the CPU clock the penalties are counted in.
    pub fn from_registers(ctrl: u32, clock: u32, cpu_mhz: u32) -> Prices {
        let cycles = |clocks: u32| clocks * cpu_mhz / spi_mhz(clock) + OVERHEAD;
        Prices { flash_fill: cycles(flash_line_clocks(ctrl)), psram_fill: cycles(PSRAM_READ_CLOCKS), psram_flush: cycles(PSRAM_WRITE_CLOCKS) }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, emu_snap::Snap)]
pub struct Stats { pub hits: u64, pub flash_misses: u64, pub psram_misses: u64, pub writebacks: u64, pub cycles: u64 }

#[derive(emu_snap::Snap)]
pub struct ExtCache {
    /// per set, most recently used first: line number + 1 (0 = empty), bit 30 = PSRAM, bit 31 = dirty
    sets: Vec<[u32; 2]>,
    pub stats: Stats,
}
impl Default for ExtCache { fn default() -> Self { Self::new() } }

impl ExtCache {
    pub fn new() -> Self { ExtCache { sets: vec![[0; 2]; SETS], stats: Stats::default() } }
    pub fn reset(&mut self) { self.sets.fill([0; 2]); }
    /// The tag array and hit counter for generated code (`emu_core::bus::MruTags`).
    pub fn mru_tags(&mut self, psram_src: u32) -> emu_core::bus::MruTags {
        emu_core::bus::MruTags { sets: self.sets.as_mut_ptr() as *mut u32, hits: &mut self.stats.hits, set_mask: SETS as u32 - 1, line_shift: LINE.trailing_zeros(), psram_src, psram_bit: 1 << 30 }
    }
    /// An access to byte `offset` of flash or PSRAM. Returns the cycles the CPU stalls.
    #[inline]
    pub fn access(&mut self, psram: bool, offset: u32, write: bool, prices: impl FnOnce() -> Prices) -> u32 {
        let line = offset / LINE;
        let tag = (line + 1) | if psram { 1 << 30 } else { 0 };
        let set = &mut self.sets[line as usize % SETS];
        let dirty = if write && psram { DIRTY } else { 0 };
        if set[0] & !DIRTY == tag { set[0] |= dirty; self.stats.hits += 1; return 0; }
        if set[1] & !DIRTY == tag { set.swap(0, 1); set[0] |= dirty; self.stats.hits += 1; return 0; }
        let p = prices();
        let mut cost = if psram { self.stats.psram_misses += 1; p.psram_fill } else { self.stats.flash_misses += 1; p.flash_fill };
        if set[1] & DIRTY != 0 { self.stats.writebacks += 1; cost += p.psram_flush; }
        set[1] = set[0];
        set[0] = tag | dirty;
        self.stats.cycles += cost as u64;
        cost
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const P: Prices = Prices { flash_fill: 100, psram_fill: 200, psram_flush: 50 };

    #[test]
    fn a_line_is_paid_for_once_and_two_lines_share_a_set() {
        let mut c = ExtCache::new();
        assert_eq!(c.access(false, 0x1000, false, || P), 100);
        assert_eq!(c.access(false, 0x101f, false, || P), 0, "the same 32-byte line");
        assert_eq!(c.access(false, 0x1020, false, || P), 100, "the next line");
        // three lines that fall into one set: the least recently used goes
        let stride = LINE * SETS as u32;
        assert_eq!(c.access(false, 0x1000 + stride, false, || P), 100);
        assert_eq!(c.access(false, 0x1000, false, || P), 0);
        assert_eq!(c.access(false, 0x1000 + 2 * stride, false, || P), 100);
        assert_eq!(c.access(false, 0x1000 + stride, false, || P), 100, "it was evicted");
        assert_eq!(c.stats.hits, 2);
    }

    #[test]
    fn evicting_a_written_psram_line_costs_its_write_back() {
        let mut c = ExtCache::new();
        let stride = LINE * SETS as u32;
        assert_eq!(c.access(true, 0, true, || P), 200);
        assert_eq!(c.access(true, stride, false, || P), 200);
        assert_eq!(c.access(true, 2 * stride, false, || P), 250, "the dirty line is written back first");
        assert_eq!(c.access(true, 3 * stride, false, || P), 200, "the clean one is simply dropped");
        assert_eq!(c.access(false, 0, false, || P), 100, "flash offset 0 is another line than PSRAM offset 0");
        assert_eq!((c.stats.psram_misses, c.stats.flash_misses, c.stats.writebacks), (4, 1, 1));
    }

    #[test]
    fn prices_follow_the_programmed_clock_and_read_mode() {
        // quad I/O at 80 MHz: 84 clocks are 252 CPU cycles
        let fast = Prices::from_registers(1 << 24, 1 << 31, 240);
        assert_eq!((fast.flash_fill, fast.psram_fill, fast.psram_flush), (252 + OVERHEAD, 234 + OVERHEAD, 216 + OVERHEAD));
        // dual I/O at 40 MHz: 152 clocks are 912 cycles
        let slow = Prices::from_registers(1 << 23, 1 << 12, 240);
        assert_eq!(slow.flash_fill, 912 + OVERHEAD);
        assert_eq!(spi_mhz(3 << 12), 20);
    }
}
