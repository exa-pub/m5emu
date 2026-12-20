//! What the ESP32-S3's caches in front of flash and PSRAM look like and what a miss costs, read
//! off the registers firmware programs. The chip has two caches, both shared by the CPUs: the
//! ICache serves instruction fetch from the instruction window (0x4200_0000), the DCache loads
//! and stores through the data window (0x3C00_0000). A hit costs nothing extra; a miss stalls
//! the CPU while the cache line is read over the MSPI bus, and a DCache line that holds data
//! written to PSRAM is written back before it is replaced.
//!
//! Geometry, from EXTMEM (`soc/esp32s3/register/soc/extmem_reg.h`):
//!   ICACHE_CTRL (0x60): WAY_MODE bit 1 (4 / 8 ways), SIZE_MODE bit 2 (16 / 32 KiB),
//!                       BLOCKSIZE_MODE bit 3 (16 / 32-byte lines)
//!   DCACHE_CTRL (0x00): SIZE_MODE bit 2 (32 / 64 KiB), BLOCKSIZE_MODE bits 3..4 (16 / 32 / 64)
//! The DCache has no way bit in that register; it is taken to have 8 ways, the default of
//! `CONFIG_ESP32S3_DCACHE_ASSOCIATED_WAYS` — a guess.
//!
//! Price of a line, from SPI0 (`spi_mem_reg.h`): command, address, dummy and data phases,
//! each in SPI clocks for the number of lines it is carried on, at the SPI clock the dividers
//! make of the MSPI core clock (`mspi_timing_ll_set_core_clock`, `_set_flash_clock`,
//! `_set_psram_clock` in `hal/mspi_ll.h`). Flash reads are set up by SPI_MEM_CTRL (the FREAD_*
//! and F*_OCT bits, `spimem_flash_ll_set_read_mode`), USER/USER1/USER2 (command length, address
//! length, dummy clocks, `spimem_flash_ll_set_dummy`) and DDR; PSRAM by CACHE_SCTRL, SRAM_CMD,
//! SRAM_DRD_CMD/SRAM_DWR_CMD and SMEM_DDR (`hal/psram_ctrlr_ll.h`). In DDR mode a clock carries
//! two bits per line and the dummy count is in clock edges (ESP-IDF programs
//! `OCT_PSRAM_RD_DUMMY_BITLEN = 2 * (10 - 1)` for a latency of 10 clocks).
//!
//! Sources, ESP-IDF at commit 2ef4b3a9 (https://github.com/espressif/esp-idf/tree/2ef4b3a9efb42740056f535aa2ff3312f8434c38):
//! components/soc/esp32s3/register/soc/{extmem_reg.h, spi_mem_reg.h, system_reg.h},
//! components/esp_hal_mspi/esp32s3/include/hal/{mspi_ll.h, spimem_flash_ll.h, psram_ctrlr_ll.h},
//! components/esp_psram/esp32s3/esp_psram_impl_octal.c, components/esp_system/port/soc/esp32s3/Kconfig.cache.
//!
//! Not modelled: the time a miss waits for the other CPU's miss or for a DMA transfer on the
//! same bus, cache maintenance (invalidate, write-back, preload, lock), wrap-around bursts, and
//! the CS setup and hold clocks around a transfer, which is what `OVERHEAD` stands for.

/// Cycles a miss costs besides the SPI transfer: the request, CS setup and hold, the restart.
/// A guess, the same as the classic ESP32's.
pub const OVERHEAD: u32 = 12;

/// Size in bytes, ways, line size in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub struct Geometry { pub bytes: u32, pub ways: u32, pub line: u32 }
impl Geometry {
    pub fn icache(ctrl: u32) -> Geometry {
        Geometry { bytes: if ctrl & (1 << 2) != 0 { 32 << 10 } else { 16 << 10 }, ways: if ctrl & (1 << 1) != 0 { 8 } else { 4 }, line: if ctrl & (1 << 3) != 0 { 32 } else { 16 } }
    }
    pub fn dcache(ctrl: u32) -> Geometry {
        Geometry { bytes: if ctrl & (1 << 2) != 0 { 64 << 10 } else { 32 << 10 }, ways: 8, line: 16 << ((ctrl >> 3) & 3).min(2) }
    }
}
impl std::fmt::Display for Geometry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "{} KiB {}-way {}-byte lines", self.bytes >> 10, self.ways, self.line) }
}

/// The registers a price is computed from: SPI0 (by offset) and the system clock selection.
pub trait Registers {
    fn spi0(&self, offset: u32) -> u32;
    /// SYSTEM_CPU_PER_CONF (0x10) and SYSTEM_SYSCLK_CONF (0x60)
    fn system(&self, offset: u32) -> u32;
}

/// How one transfer is carried: SPI clocks per phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub struct Transfer { pub clocks: u32, pub mhz: u32 }
impl Transfer {
    /// CPU cycles the transfer stalls a CPU running at `cpu_mhz` for.
    pub fn cycles(self, cpu_mhz: u32) -> u32 { self.clocks * cpu_mhz / self.mhz.max(1) + OVERHEAD }
}

/// Clocks of one phase of `bits` on `lanes` lines, two bits a clock per line in DDR.
fn phase(bits: u32, lanes: u32, ddr: bool) -> u32 { bits.div_ceil(lanes * if ddr { 2 } else { 1 }) }

/// The MSPI core clock: SPI_MEM_CORE_CLK_SEL of PLL 480 MHz or 320 MHz (SYSTEM_PLL_FREQ_SEL),
/// while the system runs from the PLL (SYSTEM_SOC_CLK_SEL = 1). From the crystal it is taken to
/// be the crystal's 40 MHz — a guess; the ROM's boot-time reads are not priced anyway.
pub fn core_mhz(r: &impl Registers) -> u32 {
    if (r.system(0x60) >> 10) & 3 != 1 { return 40; }
    let pll480 = r.system(0x10) & (1 << 2) != 0;
    match (r.spi0(0xec) & 3, pll480) { (0, _) | (1, false) => 80, (1, true) => 120, (2, _) => 160, (3, true) => 240, (3, false) => 80, _ => unreachable!() }
}
/// The CPU clock in Hz (ESP32-S3 TRM v1.6, §7.2.3, table 7-3; ESP-IDF v5.5
/// components/hal/esp32s3/include/hal/clk_tree_ll.h, `clk_ll_cpu_get_src`,
/// `clk_ll_cpu_get_freq_mhz_from_pll`, `clk_ll_cpu_get_divider`): SYSTEM_SYSCLK_CONF.SOC_CLK_SEL
/// (bits 10..11) picks the 40 MHz crystal (0), the PLL (1) or the 17.5 MHz RC_FAST oscillator (2),
/// the first and last divided by PRE_DIV_CNT + 1 (bits 0..9). From the PLL,
/// SYSTEM_CPU_PER_CONF.CPUPERIOD_SEL (bits 0..1) gives 80, 160 or — with the 480 MHz PLL
/// (PLL_FREQ_SEL, bit 2) — 240 MHz; ESP-IDF treats 240 from the 320 MHz PLL as invalid, taken
/// here as 160.
pub fn cpu_hz(r: &impl Registers) -> u64 {
    let (sysclk, per) = (r.system(0x60), r.system(0x10));
    let div = u64::from(sysclk & 0x3ff) + 1;
    match (sysclk >> 10) & 3 {
        0 => 40_000_000 / div,
        1 => match (per & 3, per & (1 << 2) != 0) { (0, _) => 80_000_000, (2 | 3, true) => 240_000_000, _ => 160_000_000 },
        _ => 17_500_000 / div,
    }
}
/// SPI clock from a SPI_MEM_CLOCK-shaped register: the core clock itself or divided by N + 1.
fn spi_mhz(core: u32, clock: u32) -> u32 { if clock & (1 << 31) != 0 { core } else { (core / (((clock >> 16) & 0xff) + 1)).max(1) } }

/// Reading one line of `line` bytes from flash.
pub fn flash_read(r: &impl Registers, line: u32) -> Transfer {
    let (ctrl, user, user1, user2) = (r.spi0(0x08), r.spi0(0x18), r.spi0(0x1c), r.spi0(0x20));
    let ddr = r.spi0(0xe0) & 1 != 0;
    let bit = |n: u32| ctrl & (1 << n) != 0;
    let (qio, dio, quad, dual, fast) = (bit(24), bit(23), bit(20), bit(14), bit(13));
    let cmd_lanes = if bit(9) { 8 } else if bit(8) { 4 } else if bit(7) { 2 } else { 1 };
    let addr_lanes = if bit(6) { 8 } else if qio { 4 } else if dio { 2 } else { 1 };
    let data_lanes = if bit(5) { 8 } else if qio || quad { 4 } else if dio || dual { 2 } else { 1 };
    let cmd = phase((user2 >> 28) + 1, cmd_lanes, ddr && cmd_lanes == 8);
    let addr = phase((user1 >> 26) + 1, addr_lanes, ddr);
    // a fast read (FASTRD_MODE, which every mode but the slow 0x03 read sets) has its dummy
    // clocks, USR_DUMMY_CYCLELEN + 1, and the timing tuning's extra ones
    let timing = r.spi0(0xa8);
    let extra = if timing & (1 << 1) != 0 { (timing >> 2) & 7 } else { 0 };
    let dummy_n = if fast || user & (1 << 29) != 0 { (user1 & 0x3f) + 1 + extra } else { 0 };
    let dummy = if ddr { dummy_n.div_ceil(2) } else { dummy_n };
    let data = phase(line * 8, data_lanes, ddr);
    Transfer { clocks: cmd + addr + dummy + data, mhz: spi_mhz(core_mhz(r), r.spi0(0x14)) }
}

/// Reading (`write` false) or writing back one line of `line` bytes of PSRAM.
pub fn psram(r: &impl Registers, line: u32, write: bool) -> Transfer {
    let (sctrl, scmd) = (r.spi0(0x40), r.spi0(0x44));
    let ddr = r.spi0(0xe4) & 1 != 0;
    let (qpi, dpi, opi) = (sctrl & (1 << 2) != 0, sctrl & (1 << 1) != 0, sctrl & (1 << 21) != 0);
    let lanes = |oct: u32, quad: u32, dual: u32| if opi || scmd & (1 << oct) != 0 { 8 } else if qpi || scmd & (1 << quad) != 0 { 4 } else if dpi || scmd & (1 << dual) != 0 { 2 } else { 1 };
    let (cmd_on, cmd_reg) = if write { (sctrl & (1 << 20) != 0, r.spi0(0x4c)) } else { (sctrl & (1 << 5) != 0, r.spi0(0x48)) };
    let cmd_lanes = lanes(21, 17, 13);
    let cmd = if cmd_on { phase(((cmd_reg >> 28) & 0xf) + 1, cmd_lanes, ddr && cmd_lanes == 8) } else { 0 };
    let addr = phase(((sctrl >> 14) & 0x3f) + 1, lanes(20, 16, 12), ddr);
    let dummy_n = if write {
        if sctrl & (1 << 3) != 0 { ((sctrl >> 22) & 0x3f) + 1 } else { 0 }
    } else if sctrl & (1 << 4) != 0 { ((sctrl >> 6) & 0x3f) + 1 } else { 0 };
    let dummy = if ddr { dummy_n.div_ceil(2) } else { dummy_n };
    let data = if write { phase(line * 8, lanes(19, 15, 11), ddr) } else { phase(line * 8, lanes(18, 14, 10), ddr) };
    Transfer { clocks: cmd + addr + dummy + data, mhz: spi_mhz(core_mhz(r), r.spi0(0x50)) }
}

/// Prices in CPU cycles of the transfers a cache miss makes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, emu_snap::Snap)]
pub struct Prices { pub icache_fill: u32, pub flash_fill: u32, pub psram_fill: u32, pub psram_flush: u32 }

/// Both caches' geometry and the prices of their misses as the registers stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub struct Config { pub icache: Geometry, pub dcache: Geometry, pub prices: Prices, pub flash: Transfer, pub psram: Transfer }
impl Config {
    pub fn read(r: &impl Registers, icache_ctrl: u32, dcache_ctrl: u32) -> Config {
        let (icache, dcache) = (Geometry::icache(icache_ctrl), Geometry::dcache(dcache_ctrl));
        let (flash, psram_read) = (flash_read(r, dcache.line), psram(r, dcache.line, false));
        let mhz = (cpu_hz(r) / 1_000_000).max(1) as u32;
        let prices = Prices {
            icache_fill: flash_read(r, icache.line).cycles(mhz),
            flash_fill: flash.cycles(mhz),
            psram_fill: psram_read.cycles(mhz),
            psram_flush: psram(r, dcache.line, true).cycles(mhz),
        };
        Config { icache, dcache, prices, flash, psram: psram_read }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// SPI0 registers at their reset values (`spi_mem_reg.h`), the system on the 480 MHz PLL.
    struct Regs(std::collections::HashMap<u32, u32>);
    impl Regs {
        fn reset() -> Regs {
            Regs([(0x08, 0x002c_a000), (0x14, 0x0003_0103), (0x18, 1 << 31), (0x1c, 0x5c00_0007), (0x20, 0x7000_0000),
                  (0x40, 0x0055_c070), (0x50, 0x0003_0103), (0xec, 0)].into_iter().collect())
        }
        fn set(mut self, off: u32, v: u32) -> Regs { self.0.insert(off, v); self }
    }
    impl Registers for Regs {
        fn spi0(&self, off: u32) -> u32 { self.0.get(&off).copied().unwrap_or(0) }
        fn system(&self, off: u32) -> u32 { match off { 0x10 => 1 << 2, 0x60 => 1 << 10, _ => 0 } }
    }

    #[test]
    fn geometry_follows_the_extmem_mode_bits() {
        assert_eq!(Geometry::icache(0), Geometry { bytes: 16 << 10, ways: 4, line: 16 });
        assert_eq!(Geometry::icache(0b1110), Geometry { bytes: 32 << 10, ways: 8, line: 32 });
        assert_eq!(Geometry::dcache(1 << 3), Geometry { bytes: 32 << 10, ways: 8, line: 32 });
        assert_eq!(Geometry::dcache((2 << 3) | (1 << 2)), Geometry { bytes: 64 << 10, ways: 8, line: 64 });
    }

    #[test]
    fn a_flash_line_costs_its_phases_at_the_programmed_clock() {
        // reset: fast read on one line at 80 MHz / 4: 8 + 24 + 8 dummy + 256 data clocks
        let r = Regs::reset();
        assert_eq!(flash_read(&r, 32), Transfer { clocks: 8 + 24 + 8 + 256, mhz: 20 });
        // quad I/O (0xEB) at 80 MHz, 4 dummy clocks as ESP-IDF sets for QIO: 8 + 6 + 4 + 64
        let r = r.set(0x08, (1 << 24) | (1 << 13)).set(0x14, 1 << 31).set(0x1c, (23 << 26) | 3);
        assert_eq!(flash_read(&r, 32), Transfer { clocks: 82, mhz: 80 });
        assert_eq!(flash_read(&r, 32).cycles(240), 82 * 3 + OVERHEAD);
        assert_eq!(flash_read(&r, 32).cycles(80), 82 + OVERHEAD, "at 80 MHz a CPU cycle is three times as long");
        // the 120 MHz core clock divided by one
        let r = r.set(0xec, 1);
        assert_eq!(flash_read(&r, 16).mhz, 120);
    }

    #[test]
    fn psram_quad_and_octal_ddr() {
        // QPI as esp_psram_impl_ap_quad.c sets it: 8-bit command, 24-bit address, 6 dummy, all on 4 lines, 40 MHz
        let sctrl = (1 << 2) | (1 << 5) | (1 << 20) | (1 << 4) | (5 << 6) | (23 << 14);
        let r = Regs::reset().set(0x40, sctrl).set(0x48, 7 << 28).set(0x4c, 7 << 28).set(0x50, 1 << 16);
        assert_eq!(psram(&r, 32, false), Transfer { clocks: 2 + 6 + 6 + 64, mhz: 40 });
        assert_eq!(psram(&r, 32, true), Transfer { clocks: 2 + 6 + 64, mhz: 40 });
        // octal DDR: 16-bit command, 32-bit address, 18 dummy edges, 32 bytes, 80 MHz from 160 / 2
        let sctrl = (1 << 21) | (1 << 5) | (1 << 20) | (1 << 4) | (17 << 6) | (31 << 14);
        let r = Regs::reset().set(0x40, sctrl).set(0x48, 15 << 28).set(0xe4, 1).set(0xec, 2).set(0x50, 1 << 16);
        assert_eq!(psram(&r, 32, false), Transfer { clocks: 1 + 2 + 9 + 16, mhz: 80 });
    }
}
