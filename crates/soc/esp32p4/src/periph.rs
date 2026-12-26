//! ESP32-P4 peripherals, at the addresses of `register/hw_ver1/soc/reg_base.h`: the HP
//! peripherals in 0x5000_0000..0x5010_0000 and the LP ones in 0x5011_0000..0x5013_0000, one 4 KB
//! block each, numbered from 0x5000_0000.
//!
//! Beside the shared models: HP_SYS's software interrupts, HP_SYS_CLKRST's update strobes, PLL
//! calibration and the clocks of the UARTs, I2S and LEDC (mirrored into their models), the LP
//! blocks (`LpAon`), the cache controller's operations and sizes, the flash and PSRAM MSPI (the
//! HEX PSRAM's mode registers, both MMUs), the GPIO matrix's layout (`P4Gpio`), GP-SPI2 with its
//! data through the AXI DMA (`esp32c5::periph::AxiDma`, the C5's GDMA model behind the AXI
//! layout of `axi_dma_reg.h`), I2C0/1 and LP I2C, the RMT's transmitters (`P4Rmt`), the SAR and
//! LP SAR ADCs (`Adc`, `LpAdc`), the SD/MMC host (`esp_periph::sdmmc`), the USB OTG HS core (the
//! shared DWC2 model), and the display and camera blocks (`dsi.rs`, `dma2d.rs`, `ppa.rs`,
//! `csi.rs`).

use emu_core::{ClockDomain, ClockTree};
use esp_periph::{fabric::{Clocks, Fabric, Part}, pcnt::Pcnt};
use esp_periph::{device_set, mmio, Device, DeviceSet, Dispatch, Misc, RegRam, WriteEffect, NO_SOURCE};
use esp_periph::{Aes, Rsa, Sha, Efuse, Gpio, GpSpi, Ledc, LedcLayout, Mcpwm, Rng, SpiMem, Systimer, TimerGroup, Uart, UartLayout, uart::UartPads, UsbSerialJtag};
use esp_periph::{RST_POWERON, RST_SW_CPU, RST_SW_SYS};
use esp32c5::periph::{Clic, Clint, SpiMemC5};

/// The model counts in cycles of the 360 MHz CPU clock of silicon before v3 (`Kconfig.cpu`).
pub const CPU_HZ: u64 = 360_000_000;

/// Where HP_SYS_CLKRST keeps each I2S port's clocks, receive then transmit: (register offset,
/// low bit, width) of the clock enable, source select, integer divider DIV_N and the fractional
/// DIV_X, DIV_Y, DIV_Z, DIV_YN1 (PERI_CLK_CTRL11..19, ESP-IDF 2ef4b3a9
/// `components/soc/esp32p4/register/hw_ver3/soc/hp_sys_clkrst_struct.h`, the same in hw_ver1;
/// written by `i2s_ll_tx_set_raw_clk_div` and its kin in
/// [esp_hal_i2s/esp32p4/include/hal/i2s_ll.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_hal_i2s/esp32p4/include/hal/i2s_ll.h)).
const I2S_CLOCKS: [[[(u32, u32, u32); 7]; 2]; 3] = [
    [[(0x44, 24, 1), (0x44, 25, 2), (0x48, 0, 8), (0x48, 8, 9), (0x48, 17, 9), (0x4c, 0, 9), (0x4c, 9, 1)],
     [(0x4c, 10, 1), (0x4c, 11, 2), (0x4c, 13, 8), (0x4c, 21, 9), (0x50, 0, 9), (0x50, 9, 9), (0x50, 18, 1)]],
    [[(0x50, 20, 1), (0x50, 21, 2), (0x50, 23, 8), (0x54, 0, 9), (0x54, 9, 9), (0x54, 18, 9), (0x54, 27, 1)],
     [(0x54, 28, 1), (0x54, 29, 2), (0x58, 0, 8), (0x58, 8, 9), (0x58, 17, 9), (0x5c, 0, 9), (0x5c, 9, 1)]],
    [[(0x5c, 11, 1), (0x5c, 12, 2), (0x5c, 14, 8), (0x5c, 22, 9), (0x60, 0, 9), (0x60, 9, 9), (0x60, 18, 1)],
     [(0x60, 19, 1), (0x60, 20, 2), (0x60, 22, 8), (0x64, 0, 9), (0x64, 9, 9), (0x64, 18, 9), (0x64, 27, 1)]],
];
pub const PERIPH_BASE: u32 = 0x5000_0000;
pub const PERIPH_END: u32 = 0x5013_0000;
/// The CLIC of the core making the access (`soc/clic_reg.h`: 0x2080_0000 and the per-interrupt
/// registers at 0x2080_1000).
pub const CLIC_BASE: u32 = 0x2080_0000;
pub const CLIC_END: u32 = 0x2080_2000;
/// The CLINT of the core making the access, and at +0x1_0000 the other core's (TRM table 2.8-2).
pub const CLINT_BASE: u32 = 0x2000_0000;
pub const CLINT_END: u32 = 0x2002_0000;
/// The CPU's own blocks (`DR_REG_HPCPUTCP_BASE`): trace, bus monitor, the cache controller at +0x10000.
pub const TCP_BASE: u32 = 0x3FF0_0000;
pub const TCP_END: u32 = 0x3FF2_0000;

/// Interrupt sources: the order of `INTERRUPT_CORE0_*_INT_MAP_REG` (`interrupt_core0_reg.h`).
pub mod src {
    pub const LP_RTC: usize = 0; pub const LP_WDT: usize = 1; pub const LP_TIMER0: usize = 2; pub const PMU0: usize = 6; pub const LP_I2C: usize = 11; pub const USB_DEVICE: usize = 22;
    /// I2S0..2 (0x6C..0x74), the AHB DMA's IN channels 0..2 (0xE0..) and OUT channels 0..2 (0xEC..)
    pub const I2S0: usize = 27; pub const AHB_DMA_IN0: usize = 56; pub const AHB_DMA_OUT0: usize = 59;
    /// the AXI DMA's IN channels 0..2 and OUT channels 0..2 (`ETS_AXI_PDMA_IN_CH0_INTR_SOURCE`.., `soc/interrupts.h`)
    pub const AXI_DMA_IN0: usize = 62; pub const AXI_DMA_OUT0: usize = 65;
    pub const SDIO_HOST: usize = 23; pub const GDMA: usize = 24; pub const PPA: usize = 96; pub const USB_OTG: usize = 93;
    /// `DMA2D_IN_CH0`, then IN_CH1, OUT_CH0..2 (map registers 0x1A0..0x1B0); on v3 also
    /// `DMA2D_IN_CH2` and `DMA2D_OUT_CH3`, numbered after their map registers (0x214, 0x218)
    pub const DMA2D_IN0: usize = 104; pub const DMA2D_IN2: usize = 133;
    /// `INTERRUPT_CORE0_RMT_INT_MAP_REG` at 0xAC
    pub const RMT: usize = 43;
    pub const SPI2: usize = 25; pub const UART0: usize = 31; pub const UART1: usize = 32; pub const I2C0: usize = 44;
    pub const TG0_T0: usize = 46; pub const TG1_T0: usize = 49;
    pub const SYSTIMER_T0: usize = 53; pub const SYSTIMER_T1: usize = 54; pub const SYSTIMER_T2: usize = 55;
    pub const GPIO: usize = 74;
    /// `INTERRUPT_CORE0_LEDC_INT_MAP_REG` at 0xD0 (`interrupt_core0_reg.h`)
    pub const LEDC: usize = 52;
    /// `INTERRUPT_CORE0_PWM0_INT_MAP_REG` at 0x98, PWM1 at 0x9C
    pub const PWM0: usize = 38;
    /// `HP_SYSTEM_CPU_INT_FROM_CPU_0..3`: the FreeRTOS yield and cross-core calls
    pub const FROM_CPU0: usize = 79;
    /// sources 128..132 do not exist; v3's 133..135 have their map registers after the status words
    pub const COUNT: usize = 136;
}

/// The interrupt matrix of both cores (`DR_REG_INTR_BASE` 0x500D_6000, core 1 at +0x800): one map
/// register per source with the CLIC line (6 bits), the status words at 0x200; v3's three later
/// sources have their map registers at 0x214..0x21C and their status word at 0x220
/// (`register/hw_ver3/soc/interrupt_core0_reg.h`).
#[derive(emu_snap::Snap)]
pub struct IntMatrix { pub map: [[u32; src::COUNT]; 2], pub status: [u32; 5], ram: RegRam }
impl Default for IntMatrix { fn default() -> Self { Self::new() } }
impl IntMatrix {
    pub fn new() -> Self { IntMatrix { map: [[0; src::COUNT]; 2], status: [0; 5], ram: RegRam::new() } }
    pub fn lines(&self, core: usize, status: &[u32; 5]) -> u64 {
        let mut lines = 0u64;
        for (w, &word) in status.iter().enumerate() {
            let mut bits = word;
            while bits != 0 {
                let s = w * 32 + bits.trailing_zeros() as usize;
                bits &= bits - 1;
                if s < src::COUNT { lines |= 1u64 << (self.map[core][s] & 0x3f); }
            }
        }
        lines
    }
}
impl Device for IntMatrix {
    fn read(&mut self, off: u32) -> u32 {
        let (core, o) = ((off >> 11) as usize & 1, off & 0x7ff);
        match o {
            o if o < 128 * 4 => self.map[core][(o / 4) as usize],
            0x214..=0x21c => self.map[core][(133 + (o - 0x214) / 4) as usize],
            0x200..=0x20c => self.status[((o - 0x200) / 4) as usize],
            0x220 => self.status[4],
            0x3fc => 0x0220_1150,
            _ => self.ram.fallback_read(off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        let (core, o) = ((off >> 11) as usize & 1, off & 0x7ff);
        match o {
            o if o < 128 * 4 => self.map[core][(o / 4) as usize] = v & 0x3f,
            0x214..=0x21c => self.map[core][(133 + (o - 0x214) / 4) as usize] = v & 0x3f,
            _ => self.ram.fallback_write(off, v),
        }
        WriteEffect::INTMAP
    }
}

/// HP_SYS (0x500E_5000): configuration reads back; `CPU_INT_FROM_CPU_0..3` (0x10..0x1c) are
/// the four software interrupts, sources 79..82.
#[derive(emu_snap::Snap)]
pub struct HpSys { pub sw_int: u32, ram: RegRam }
impl Default for HpSys { fn default() -> Self { Self::new() } }
impl HpSys { pub fn new() -> Self { HpSys { sw_int: 0, ram: RegRam::new() } } }
impl Device for HpSys {
    fn read(&mut self, off: u32) -> u32 { match off { 0x10..=0x1c => (self.sw_int >> ((off - 0x10) / 4)) & 1, _ => self.ram.fallback_read(off) } }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off {
            0x10..=0x1c => { let b = (off - 0x10) / 4; if v & 1 != 0 { self.sw_int |= 1 << b } else { self.sw_int &= !(1 << b) } }
            _ => self.ram.fallback_write(off, v),
        }
        WriteEffect::NONE
    }
    fn irq_sources(&self) -> u64 { (self.sw_int & 0xf) as u64 }
}

/// HP_SYS_CLKRST (0x500E_6000, `hp_sys_clkrst_reg.h`): clock configuration reads back; the
/// divider-update strobes (`SOC_CLK_DIV_UPDATE` 0x04 bit 4, `SDIO_LS_CLK_EDGE_CFG_UPDATE` 0x38
/// bit 8) complete at once and the PLL calibrations report done (0xBC: `*_CAL_END`).
#[derive(emu_snap::Snap)]
pub struct ClkRst { pub ram: RegRam }
impl Default for ClkRst { fn default() -> Self { Self::new() } }
impl ClkRst {
    /// PERI_CLK_CTRL20 (0x94, the MCPWMs' and timer group 0's clocks) leaves reset at 0xC900_0000,
    /// PERI_CLK_CTRL21 (0x98, timer group 1's) at 0x5240_0000 (`hp_sys_clkrst_reg.h`).
    pub fn new() -> Self { let mut ram = RegRam::new(); ram.write(0x94, 0xc900_0000); ram.write(0x98, 0x5240_0000); ClkRst { ram } }
}
impl Device for ClkRst {
    fn read(&mut self, off: u32) -> u32 {
        let v = self.ram.read(off);
        match off { 0x04 => v & !(1 << 4), 0x38 => v & !(1 << 8), 0xbc => v | 0x155, 0x50..=0x5c | 0x68..=0x70 | 0x94 | 0x98 | 0x9c | 0xc4 => v, _ => self.ram.fallback_read(off) }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off { 0x04 | 0x38 | 0xbc | 0x50..=0x5c | 0x68..=0x70 | 0x94 | 0x98 | 0x9c | 0xc4 => self.ram.write(off, v), _ => self.ram.fallback_write(off, v) }
        WriteEffect::NONE
    }
}

/// The source clock UART `n` (0 or 1) transmits with, after its divider: the source select
/// (UART0 PERI_CLK_CTRL110 [25:24], UART1 CTRL111 [25:24]: 0 XTAL, 1 RC_FAST, 2 PLL_F80M) and
/// `sclk_div_num` + 1 (UART0 CTRL111 [7:0], UART1 CTRL112 [7:0]); both reset to 0, XTAL undivided
/// (`hp_sys_clkrst_reg.h`; `uart_ll_set_sclk` and `uart_ll_get_baudrate` in ESP-IDF v5.5.4's
/// `components/hal/esp32p4/include/hal/uart_ll.h`, 735507283d5b). RC_FAST is about 17.5 MHz
/// (`SOC_CLK_RC_FAST_FREQ_APPROX`).
pub fn uart_sclk_hz(clkrst: &ClkRst, n: usize) -> u64 {
    let sel = (clkrst.ram.read(0x68 + 4 * n as u32) >> 24) & 3;
    let div = (clkrst.ram.read(0x6c + 4 * n as u32) & 0xff) as u64 + 1;
    let src: u64 = match sel { 0 => 40_000_000, 1 => 17_500_000, 2 => 80_000_000, _ => return 0 };
    src / div
}

/// The always-on LP blocks as one device, each 4 KB block at its own offset: LP_SYS (0x0000,
/// software reset in `SYS_CTRL` bit 1, core 1's boot address at 0x164, the scratch registers),
/// LP_CLKRST (0x1000, the reset cause of both HP cores at 0x10 bits 12:7 and 19:14), LP_TIMER
/// (0x2000, the RTC counter latched by `UPDATE` bit 28 into 0x14/0x18) and LP_WDT (0x6000, the
/// RTC watchdog, `esp_periph::rwdt`). Each block has its own storage.
#[derive(emu_snap::Snap)]
pub struct LpAon { pub rams: [RegRam; 4], pub reset_cause: u32, pub sw_reset: bool, /** HPCORE1_SW_RESET was written */ pub core1_pulse: bool, pub slow_ticks: u64, pub time_latch: u64, pub wdt: esp_periph::rwdt::Rwdt,
                   /// the LP timer's alarms
                   pub alarms: esp_periph::pmu::LpAlarms }
impl Default for LpAon { fn default() -> Self { Self::new() } }
impl LpAon {
    pub fn new() -> Self { LpAon { rams: Default::default(), reset_cause: RST_POWERON, sw_reset: false, core1_pulse: false, slow_ticks: 0, time_latch: 0, wdt: esp32c6::periph::LpSys::new_wdt(), alarms: Default::default() } }
    /// Advance the RTC counter, its alarms and the watchdog by slow-clock ticks.
    pub fn tick_slow(&mut self, ticks: u64, asleep: bool) {
        self.slow_ticks += ticks;
        self.alarms.tick(self.slow_ticks);
        let reset = if asleep { self.wdt.tick_asleep(ticks) } else { self.wdt.tick(ticks) };
        if let Some(cause) = reset { if !self.sw_reset { self.sw_reset = true; self.reset_cause = cause; } }
    }
    pub fn core1_boot_addr(&self) -> u32 { self.rams[0].read(0x164) }
    fn ram(&self, off: u32) -> &RegRam { &self.rams[((off >> 12) as usize).min(3)] }
    fn ram_mut(&mut self, off: u32) -> &mut RegRam { &mut self.rams[((off >> 12) as usize).min(3)] }
}
impl Device for LpAon {
    fn read(&mut self, off: u32) -> u32 {
        match off {
            0x6000..=0x6018 => self.wdt.read(off - 0x6000).unwrap_or(0),
            0x6024 => (self.wdt.int_raw as u32) << 31,                         // LP_WDT_INT_RAW.LP_WDT
            0x1010 => (self.ram(off).read(off) & !(0x3f << 7 | 0x3f << 14)) | (self.reset_cause & 0x3f) << 7 | (self.reset_cause & 0x3f) << 14,
            0x2010 => self.ram(off).read(off) & !(1 << 28),
            0x2014 => self.time_latch as u32, 0x2018 => (self.time_latch >> 32) as u32,
            o if (0x2000..=0x2044).contains(&o) && self.alarms.read(o - 0x2000).is_some() => self.alarms.read(o - 0x2000).unwrap(),
            0x0008 | 0x0164 => self.ram(off).read(off),
            _ => self.ram(off).fallback_read(off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off {
            o if (0x2000..=0x2044).contains(&o) && self.alarms.write(o - 0x2000, v, self.slow_ticks) => {}
            0x0008 if v & 2 != 0 => { self.reset_cause = RST_SW_SYS; self.sw_reset = true; self.ram_mut(off).write(off, v & !2); }
            // HPCPU_RESET_CTRL0.HPCORE0_SW_RESET: how `esp_restart` and a panic end. Core 0's restarts
            // the chip here, peripherals included; HPCORE1_SW_RESET (29) that core alone.
            0x1014 => {
                if v & 1 << 13 != 0 && !self.sw_reset { self.reset_cause = RST_SW_CPU; self.sw_reset = true; }
                self.core1_pulse |= v & 1 << 29 != 0;
                self.ram_mut(off).fallback_write(off, v & !(1 << 13 | 1 << 29));
            }
            0x2010 => { if v & (1 << 28) != 0 { self.time_latch = self.slow_ticks; } self.ram_mut(off).write(off, v); }
            0x0008 | 0x0164 | 0x1010 => self.ram_mut(off).write(off, v),
            0x6000..=0x6018 => { self.wdt.write(off - 0x6000, v); }
            0x6030 => if v & (1 << 31) != 0 { self.wdt.int_raw = false; },            // LP_WDT_INT_CLR
            _ => self.ram_mut(off).fallback_write(off, v),
        }
        WriteEffect::NONE
    }
    fn clock(&self) -> Option<ClockDomain> { Some(ClockDomain::RtcSlow) }
    fn tick(&mut self, ticks: u64) { self.tick_slow(ticks, false); }
    fn has_deadline(&self) -> bool { true }
    fn next_deadline(&self) -> Option<u64> { self.wdt.ticks_until().into_iter().chain(self.alarms.ticks_until(self.slow_ticks)).min() }
    /// the LP timer's first alarm
    fn irq_sources(&self) -> u64 { self.alarms.irq() as u64 }
}

/// The cache controller (`register/hw_ver1/soc/cache_reg.h`, at 0x3FF1_0000): freeze, lock,
/// sync, preload and autoload complete at once; configuration reads back.
#[derive(emu_snap::Snap)]
pub struct Cache { ram: RegRam }
impl Default for Cache { fn default() -> Self { Self::new() } }
impl Cache {
    /// The reset values of the size registers (`cache_reg.h` field defaults): L1 ICache 0x40 and
    /// DCache 0x100 size codes with 64-byte lines, L2 0x400 with 64-byte lines. The ROM reads the
    /// line size from `L2_CACHE_BLOCKSIZE_CONF` (one-hot, × 8 bytes), ESP-IDF aligns DMA buffers to it.
    pub fn new() -> Self {
        let mut ram = RegRam::new();
        for (off, v) in [(0x10, 0x40), (0x14, 0x8), (0x18, 0x100), (0x1c, 0x8), (0x278, 0x400), (0x27c, 0x8)] { ram.write(off, v); }
        Cache { ram }
    }
    pub fn read(&self, off: u32) -> u32 {
        let v = self.ram.read(off);
        match off {
            // L1_CACHE_FREEZE_CTRL: each of the five caches' DONE (bits 2, 6, 10, 14, 18) follows its ENA (0, 4, ...)
            0x02c => (v & !0x4_4444) | (v & 0x1_1111) << 2,
            0x28c => if v & (1 << 20) != 0 { v | 1 << 22 } else { v & !(1 << 22) },   // L2_CACHE_FREEZE_CTRL
            0x088 => (v & !3) | 1 << 2,                                                // LOCK_CTRL
            0x098 => (v & !0xf) | 1 << 4,                                              // SYNC_CTRL
            0x0a8 | 0x0b4 | 0x0c0 | 0x0cc | 0x0d8 | 0x2a8 => (v & !1) | 1 << 1,        // *_PRELOAD_CTRL
            0x0e4 | 0x0f8 | 0x10c | 0x120 | 0x134 | 0x2b4 => v | 1 << 1,               // *_AUTOLOAD_CTRL
            _ => v,
        }
    }
    pub fn write(&mut self, off: u32, v: u32) { self.ram.write(off, v) }
}

/// eFuse: the shared controller, with the P4's chip-revision word `EFUSE_RD_MAC_SYS_2` (0x4c):
/// wafer minor [3:0], major [5:4] (and bit 23 above it), block revision [10:8]/[12:11],
/// PSRAM_CAP [15:13], PKG_VERSION [22:20].
pub fn efuse(mac: [u8; 6], major: u32, minor: u32) -> Efuse {
    let mut e = Efuse::new(mac);
    e.write(0x48, (mac[0] as u32) << 8 | mac[1] as u32);
    e.write(0x4c, (minor & 0xf) | (major & 3) << 4 | ((major >> 2) & 1) << 23 | 1 << 8);
    e
}

/// The SAR ADC controller (0x500D_E000, `register/hw_ver1/soc/adc_reg.h`), as far as the
/// bootloader's entropy source needs it: with the ADC timer running (`CTRL2.TIMER_EN`, 0x004 bit
/// 24) both SAR units report a finished conversion (`INT_RAW` 0x054 bits 31 and 30), which
/// ESP-IDF v5.5's `bootloader_random_enable` waits for. Conversions are not modelled (the data
/// registers read back as written); everything else reads back as written.
#[derive(emu_snap::Snap)]
pub struct Adc { ram: RegRam }
impl Default for Adc { fn default() -> Self { Adc { ram: RegRam::new() } } }
impl Device for Adc {
    fn read(&mut self, off: u32) -> u32 {
        let v = match off { 0x004 | 0x054 => self.ram.read(off), _ => self.ram.fallback_read(off) };
        if off == 0x054 && self.ram.read(0x004) & 1 << 24 != 0 { v | 3 << 30 } else { v }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { match off { 0x004 | 0x054 => self.ram.write(off, v), _ => self.ram.fallback_write(off, v) } WriteEffect::NONE }
}

/// The LP SAR ADC controller (LP_ADC, 0x5012_7000, `register/hw_ver1/soc/lp_adc_reg.h`), whose
/// one-shot path ESP-IDF's `adc_oneshot` drives on the P4: in `MEAS1_CTRL2` (0x0C) for ADC1 and
/// `MEAS2_CTRL2` (0x30) for ADC2, `SAR*_EN_PAD` [30:19] picks the channel, `MEAS*_START_SAR` [17]
/// rising runs one conversion, `MEAS*_DONE_SAR` [16] and `MEAS*_DATA_SAR` [15:0] carry the result;
/// the channel's attenuation is `ATTEN1` (0x14) / `ATTEN2` (0x38) bits [2n+1:2n]. ADC1 channel n is
/// GPIO 16 + n, ADC2 channel n GPIO 49 + n (`soc/esp32p4/include/soc/adc_channel.h`). Conversions
/// take no time. Guess (the SoC README): the code for a voltage follows the C6's calibration
/// curve, as no curve for the P4 is at hand; a raw code set from the host is exact.
#[derive(emu_snap::Snap)]
pub struct LpAdc { ram: RegRam, pub analog: esp_periph::AnalogInputs, ticks: u64 }
impl Default for LpAdc { fn default() -> Self { LpAdc { ram: RegRam::new(), analog: esp_periph::AnalogInputs::new(CPU_HZ).within_range(true), ticks: 0 } } }
impl LpAdc {
    /// The GPIO of ADC `unit` (1 or 2) channel `ch`, if it has one.
    pub fn pin(unit: u32, ch: u32) -> Option<u8> { match unit { 1 if ch < 8 => Some(16 + ch as u8), 2 if ch < 6 => Some(49 + ch as u8), _ => None } }
    pub fn is_adc_pin(pin: u8) -> bool { (16..=23).contains(&pin) || (49..=54).contains(&pin) }
    fn meas(&mut self, off: u32, v: u32) {
        let prev = self.ram.read(off);
        let mut out = v & !0x1_ffff;
        if v & (1 << 17) == 0 { self.ram.write(off, out); return; }
        if prev & (1 << 17) == 0 {
            let unit = if off == 0x30 { 2 } else { 1 };
            let pads = (v >> 19) & 0xfff;
            let ch = pads.trailing_zeros();
            let atten = (self.ram.read(if unit == 2 { 0x38 } else { 0x14 }) >> (2 * ch.min(15))) & 3;
            let code = match (pads != 0).then(|| Self::pin(unit, ch)).flatten() {
                Some(pin) => self.analog.convert(pin, self.ticks * 22, |volts| esp_periph::sar_adc::voltage_code(volts, atten, esp_periph::sar_adc::Calibration::C6)),
                None => 0,
            };
            out |= (1 << 16) | code;
        } else {
            out |= prev & 0x1_ffff;
        }
        self.ram.write(off, out);
    }
}
impl Device for LpAdc {
    fn read(&mut self, off: u32) -> u32 { match off { 0x0c | 0x14 | 0x30 | 0x38 => self.ram.read(off), _ => self.ram.fallback_read(off) } }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off { 0x0c | 0x30 => self.meas(off, v), 0x14 | 0x38 => self.ram.write(off, v), _ => self.ram.fallback_write(off, v) }
        WriteEffect::NONE
    }
    fn clock(&self) -> Option<ClockDomain> { Some(ClockDomain::Systimer) }
    fn tick(&mut self, ticks: u64) { self.ticks += ticks; }
}

/// The P4's GPIO matrix (`register/hw_ver1/soc/gpio_struct.h`): the S3's words up to 0x70, then
/// 57 pin registers from 0x74, the input selections from 0x158 and the output selections from
/// 0x558 (the S3 has 49 pins, its selections from 0x154 and 0x554). 55 pads (GPIO 0-54) on the
/// shared model. Its four interrupts have their status words at 0x5C, 0x64, 0x63C and 0x644, each
/// with the high pads' word behind it.
#[derive(emu_snap::Snap)]
pub struct P4Gpio { pub g: Gpio, ram: esp_periph::RegRam }
impl P4Gpio {
    pub const PINS: u8 = 55;
    pub fn new() -> Self { let mut g = Gpio::with_pins(Self::PINS).with_quiet_signals(58, 61); g.constant_one = 0x3f; P4Gpio { g, ram: esp_periph::RegRam::new() } }
    /// The interrupt whose status word is at `off`.
    fn interrupt(off: u32) -> usize { if off < 0x63c { (off as usize - 0x5c) / 8 } else { 2 + (off as usize - 0x63c) / 8 } }
    pub fn read(&mut self, off: u32) -> u32 {
        match off {
            0x5c | 0x64 | 0x63c | 0x644 => self.g.interrupt_status(Self::interrupt(off)) as u32,
            0x60 | 0x68 | 0x640 | 0x648 => (self.g.interrupt_status(Self::interrupt(off)) >> 32) as u32,
            0x00..=0x58 => self.g.read(off),
            0x74..=0x154 => self.g.pin_config(((off - 0x74) / 4) as u8),
            0x158..=0x554 => self.g.read(off - 4),
            0x558..=0x638 => self.g.func_out_sel.get(((off - 0x558) / 4) as usize).copied().unwrap_or(0x100),
            _ => self.ram.fallback_read(off),
        }
    }
    pub fn write(&mut self, off: u32, v: u32) {
        match off {
            0x5c..=0x68 | 0x63c..=0x648 => {}
            0x00..=0x58 => self.g.write(off, v),
            0x74..=0x154 => self.g.set_pin_config(((off - 0x74) / 4) as u8, v),
            0x158..=0x554 => self.g.write(off - 4, v),
            0x558..=0x638 => self.g.set_out_sel(((off - 0x558) / 4) as u8, v),
            _ => self.ram.fallback_write(off, v),
        }
    }
}
impl Default for P4Gpio { fn default() -> Self { Self::new() } }
impl std::ops::Deref for P4Gpio { type Target = Gpio; fn deref(&self) -> &Gpio { &self.g } }
impl std::ops::DerefMut for P4Gpio { fn deref_mut(&mut self) -> &mut Gpio { &mut self.g } }
impl Device for P4Gpio {
    fn read(&mut self, off: u32) -> u32 { P4Gpio::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { P4Gpio::write(self, off, v); WriteEffect::NONE }
    fn irq_sources(&self) -> u64 { Device::irq_sources(&self.g) }
}

/// RMT (0x500A_2000): the S3's register map (`register/soc/rmt_reg.h`, IDF v5.5: CHnDATA at 0,
/// TX CONF0 of channels 0..3 at 0x20, STATUS at 0x50, INT_RAW/ST/ENA/CLR at 0x70..0x7C, TX_LIM at
/// 0xA0, SYS_CONF at 0xC0, the same fields and interrupt bits) and 48 words of symbol memory per
/// channel at 0x800 (`RMTMEM`), so the S3's transmitter model. Its clock comes from HP_SYS_CLKRST
/// (`Rmt::set_hp_clock`).
#[derive(emu_snap::Snap)]
pub struct P4Rmt(pub esp_periph::Rmt);
impl Device for P4Rmt {
    fn read(&mut self, off: u32) -> u32 { self.0.read(off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { self.0.write(off, v); WriteEffect::NONE }
    fn irq_sources(&self) -> u64 { self.0.irq() as u64 }
    fn clock(&self) -> Option<ClockDomain> { Some(ClockDomain::Cpu) }
    fn tick(&mut self, cycles: u64) { self.0.tick(cycles) }
    fn has_deadline(&self) -> bool { true }
    fn next_deadline(&self) -> Option<u64> { self.0.next_deadline() }
}

/// A timer group at reset, clocked by the crystal; its ticks are a quarter of the CPU clock.
fn timer_group() -> TimerGroup {
    let mut g = TimerGroup::with_wdt(2, (40, 90));
    g.tick_hz = CPU_HZ / 4;
    for i in 0..2 { g.set_timer_clock(i, 40_000_000); }
    g
}

#[derive(emu_snap::Snap)]
pub struct Peripherals {
    /// a light sleep without the TOP domain ended: the cores are in reset for a round, core 1 until
    /// HP_RST_EN0.RST_EN_CORE1_GLOBAL lets it go
    pub cores_reset: bool, pub core1_reset: bool,
    /// the signals between the peripherals and the pads (`esp_periph::fabric`), and the I2S clocks on
    /// them
    pub fabric: Fabric,
    pub i2s_clocks: Clocks,
    /// PCNT, the pulse counters
    pub pcnt: Pcnt,
    pub uart: [Uart; 2],
    pub usb: UsbSerialJtag,
    pub systimer: Systimer,
    pub timg: [TimerGroup; 2],
    pub gpio: P4Gpio,
    pub io_mux: RegRam,
    pub i2c: esp_periph::i2c::I2c,
    pub i2c1: esp_periph::i2c::I2c,
    /// the LP I2C controller (0x5012_2000): HP I2C's registers (`lp_i2c_reg.h` against
    /// `i2c_struct.h`, hw_ver3), a 16-byte FIFO, its pads reached through the LP GPIO matrix
    pub lp_i2c: esp_periph::i2c::I2c,
    /// LP_GPIO (0x5012_A000) and LP_IOMUX (0x5012_B000) as plain registers: the LP GPIO matrix
    /// routes the LP peripherals' signals to GPIO 0..15 (`lp_gpio_reg.h`, `lp_iomux_reg.h`)
    pub lp_gpio: RegRam,
    pub lp_iomux: RegRam,
    /// I2S0..2: the S3's model, its clock dividers mirrored in from HP_SYS_CLKRST
    pub i2s: [esp_periph::I2s; 3],
    /// the AHB DMA (the C5's: GDMA with full-width link address registers)
    pub ahb_dma: esp32c5::periph::AhbDma,
    /// the AXI DMA (`esp32c5::periph::AxiDma`): GP-SPI2 moves its data through it
    pub axi_dma: esp32c5::periph::AxiDma,
    pub efuse: Efuse,
    pub flash0: SpiMemC5,
    pub flash1: SpiMemC5,
    pub psram0: SpiMemC5,
    pub psram1: SpiMemC5,
    pub spi2: GpSpi,
    pub rmt: P4Rmt,
    pub aes: Aes,
    pub sha: Sha,
    pub rsa: Rsa,
    pub ecc: esp_periph::ecc::Ecc,
    pub intmtx: IntMatrix,
    pub hp_sys: HpSys,
    pub clkrst: ClkRst,
    /// LEDC (0x500D_3000) with its gamma RAM at 0x400; its clock is HP_SYS_CLKRST's
    pub ledc: Ledc,
    /// MCPWM0 and MCPWM1 (0x500C_0000, 0x500C_1000, `DR_REG_MCPWMn_BASE`): the C6's register
    /// layout up to 0x124 (`mcpwm_reg.h`), outputs from matrix signals 89 and 95
    /// (`PWMn_CH0_A_PAD_OUT_IDX`); their clocks are HP_SYS_CLKRST's (`mcpwm_clocks`)
    pub mcpwm: [Mcpwm; 2],
    pub lp: LpAon,
    /// REGDMA (`esp_periph::regdma`)
    pub pau: esp_periph::regdma::Pau,
    /// sleep and wake-up (`esp_periph::pmu`)
    pub pmu: esp_periph::pmu::Pmu,
    /// UARTs that received during the sleep, as wake-up sources
    pub pmu_events: u32,
    pub rng: Rng,
    /// the analog I2C master (`LP_I2C_ANA_MST`, 0x5012_4000): the C6's register layout
    /// (`I2C0_CTRL` at 0, data in bits 23:16, `ANA_CONF0` at 0x18); the PLLs' dividers live behind it
    pub ana_mst: esp32c6::periph::AnaMst,
    /// the temperature sensor (`LP_TSENSOR`, 0x5012_F000)
    pub tsens: esp_periph::sar_adc::Tsens,
    pub clic: [Clic; 2],
    pub clint: [Clint; 2],
    /// the SD/MMC host (slot 1 is wired to the Wi-Fi co-processor on most boards)
    pub sdmmc: esp_periph::sdmmc::Sdmmc,
    /// the MIPI-DSI host and bridge, the AXI DMA that feeds it frames, the 2D-DMA (`dsi.rs`)
    pub dsi: crate::dsi::Dsi,
    pub gdma: crate::dsi::DwGdma,
    pub dma2d: crate::dma2d::Dma2d,
    /// the PPA, an engine of the 2D-DMA
    pub ppa: crate::ppa::Ppa,
    /// the MIPI-CSI host and bridge, and the ISP (`csi.rs`)
    pub csi: crate::csi::Csi,
    pub isp: crate::csi::Isp,
    pub adc: Adc,
    pub lp_adc: LpAdc,
    /// USB OTG HS (0x5000_0000): the shared DWC2 model (device mode and register read-back; host
    /// mode is not modelled), so that drivers find the core and its soft reset completes
    pub usb2: esp_periph::Dwc2,
    pub cache: Cache,
    pub tcp: RegRam,
    pub misc: Misc,
    pub spi_exec: bool,
    clock: ClockTree<4>,
    last_status: [u32; 5],
}

device_set! { Peripherals; inline always; clock: (clock) CPU_HZ, [(ClockDomain::Systimer, 22), (ClockDomain::Apb, 4), (ClockDomain::RtcSlow, 2400), (ClockDomain::Cpu, 1)];
    0xc9 "PCNT" (pcnt) => [111];
    0x00 "USB2" (usb2) => [src::USB_OTG];
    0x01 "USB2" alias (usb2) delta 0x1000 => [];
    0x02 "USB2" alias (usb2) delta 0x2000 => [];
    0x03 "USB2" alias (usb2) delta 0x3000 => [];
    0x04 "USB2" alias (usb2) delta 0x4000 => [];
    0x81 "DMAC" (gdma) => [src::GDMA];
    0x83 "SDMMC" (sdmmc) => [src::SDIO_HOST];
    0x8a "AXI_DMA" (axi_dma) => [src::AXI_DMA_OUT0, src::AXI_DMA_OUT0 + 1, src::AXI_DMA_OUT0 + 2, NO_SOURCE, NO_SOURCE, src::AXI_DMA_IN0, src::AXI_DMA_IN0 + 1, src::AXI_DMA_IN0 + 2, NO_SOURCE, NO_SOURCE];
    0x85 "AHB_DMA" (ahb_dma) => [src::AHB_DMA_OUT0, src::AHB_DMA_OUT0 + 1, src::AHB_DMA_OUT0 + 2, NO_SOURCE, NO_SOURCE, src::AHB_DMA_IN0, src::AHB_DMA_IN0 + 1, src::AHB_DMA_IN0 + 2, NO_SOURCE, NO_SOURCE];
    0x87 "PPA" (ppa) => [src::PPA];
    0x88 "DMA2D" (dma2d) => [src::DMA2D_IN0, src::DMA2D_IN0 + 1, src::DMA2D_IN0 + 2, src::DMA2D_IN0 + 3, src::DMA2D_IN0 + 4];
    0x9f "CSI" (csi) => [];
    0xa0 "DSI" (dsi) => [];
    0xa1 "ISP" (isp) => [];
    0x8c "FLASH_SPI0" (flash0) => [];
    0x8d "FLASH_SPI1" (flash1) => [];
    0x8e "PSRAM_MSPI0" (psram0) => [];
    0x8f "PSRAM_MSPI1" (psram1) => [];
    0x90 "AES" (aes) => [69];
    0x91 "SHA" (sha) => [];
    0x92 "RSA" (rsa) => [68];
    0x93 "ECC" (ecc) => [71];
    0xc2 "TIMG0" (timg[0]) => [src::TG0_T0, src::TG0_T0 + 1, src::TG0_T0 + 2];
    0xc3 "TIMG1" (timg[1]) => [src::TG1_T0, src::TG1_T0 + 1, src::TG1_T0 + 2];
    0xc4 "I2C0" (i2c) => [src::I2C0];
    0xc5 "I2C1" (i2c1) => [src::I2C0 + 1];
    0x122 "LP_I2C" (lp_i2c) => [src::LP_I2C];
    0x127 "LP_ADC" (lp_adc) => [];
    0x12a "LP_GPIO" (lp_gpio) => [];
    0x12b "LP_IOMUX" (lp_iomux) => [];
    0xc6 "I2S0" (i2s[0]) => [src::I2S0];
    0xc7 "I2S1" (i2s[1]) => [src::I2S0 + 1];
    0xc8 "I2S2" (i2s[2]) => [src::I2S0 + 2];
    0xca "UART0" (uart[0]) => [src::UART0];
    0xcb "UART1" (uart[1]) => [src::UART1];
    0xd0 "SPI2" (spi2) => [src::SPI2];
    0xa2 "RMT" (rmt) => [src::RMT];
    0xd2 "USB_SERIAL_JTAG" (usb) => [src::USB_DEVICE];
    0xd3 "LEDC" (ledc) => [src::LEDC];
    0xc0 "MCPWM0" (mcpwm[0]) => [src::PWM0];
    0xc1 "MCPWM1" (mcpwm[1]) => [src::PWM0 + 1];
    0xd6 "INTMTX" (intmtx) => [];
    0xde "ADC" (adc) => [];
    0xe0 "GPIO" (gpio) => [src::GPIO, src::GPIO + 1, src::GPIO + 2, src::GPIO + 3];
    0xe1 "IO_MUX" (io_mux) => [];
    0xe2 "SYSTIMER" (systimer) => [src::SYSTIMER_T0, src::SYSTIMER_T1, src::SYSTIMER_T2];
    0xe5 "HP_SYS" (hp_sys) => [src::FROM_CPU0, src::FROM_CPU0 + 1, src::FROM_CPU0 + 2, src::FROM_CPU0 + 3];
    0xe6 "HP_SYS_CLKRST" (clkrst) => [];
    // LP_SYSTEM_REG_RNG_DATA_REG, the hardware random number (`WDEV_RND_REG`, `soc/wdev_reg.h`)
    0x110 "LP_SYS_RNG" (rng) @ 0x1a4..=0x1a7 => [];
    // RNG_DATA of v3 silicon's generator block, which ESP-IDF reads there (`WDEV_RND_REG`,
    // https://github.com/espressif/esp-idf/blob/bd705822bf0032c862422c999a8ef7d89bdff617/components/soc/esp32p4/register/hw_ver3/soc/trng_reg.h);
    // v1's headers know no such block. Its CFG, RSTN and DATE registers read back.
    0x126 "LP_TRNG" alias (rng) @ 0x4..=0x7 => [];
    0x110 "LP_SYS" (lp) => [src::LP_TIMER0];
    0x82 "REGDMA" (pau) => [112];
    0x115 "PMU" (pmu) => [src::PMU0];
    0x111 "LP_CLKRST" alias (lp) delta 0x1000 => [];
    0x112 "LP_TIMER" alias (lp) delta 0x2000 => [];
    0x116 "LP_WDT" alias (lp) delta 0x6000 => [];
    0x124 "LP_I2C_ANA_MST" (ana_mst) => [];
    0x12d "EFUSE" (efuse) => [];
    0x12f "LP_TSENSOR" (tsens) => [];
}

/// LP_GPIO with its reset values where the model reads them: every FUNCn_OUT_SEL_CFG (0xF4 + 4n,
/// n = 0..15) selects 32, no LP signal (`lp_gpio_reg.h`, `LP_GPIO_REG_GPIO_FUNCn_OUT_SEL` default 32).
fn lp_gpio_at_reset() -> RegRam {
    let mut r = RegRam::new();
    for n in 0..16 { r.write(0xf4 + 4 * n, 32 << 3); }
    r
}

impl DeviceSet for Peripherals {
    const BASE: u32 = PERIPH_BASE;
    fn regspec() -> &'static [esp_periph::regcheck::RegSpec] { esp_periph::regspec!("regspec.txt") }
    fn block_name(block: u32) -> &'static str { Peripherals::block_name(block) }
    fn misc(&self) -> &Misc { &self.misc }
    fn misc_mut(&mut self) -> &mut Misc { &mut self.misc }
    fn pre_access(&mut self, block: u32, off: u32, write: bool) {
        if block == 0xe0 && !write && matches!(off, 0x3c | 0x40) { self.show_signals(); }                   // GPIO_IN, IN1
        if matches!((block, off), (0x110, 0x1a4) | (0x126, 4)) { self.rng.now = self.clock.cycles() as u32; }
        if block == 0x127 { self.show_signals(); self.lp_adc.analog.pads = { let (high, half, _) = self.gpio.analog_levels(); (high, half) }; }
    }
}

/// PCNT's inputs: `PCNT_SIG_CH0_PAD_IN0_IDX` and on, by channel and then by unit.
const PCNT_INPUTS: &[(u32, u32, u32)] = &[(63, 4, 32), (141, 1, 0), (145, 1, 1), (149, 1, 2), (153, 1, 3), (142, 1, 4), (146, 1, 5), (150, 1, 6), (154, 1, 7), (143, 1, 8), (147, 1, 9), (151, 1, 10), (155, 1, 11), (144, 1, 12), (148, 1, 13), (152, 1, 14), (156, 1, 15)];

impl Peripherals {
    /// The CPLL makes its 400 MHz from the power-on (TRM v1.0, 12.2; esptool's stub selects it as
    /// it finds it), so the divider ESP-IDF reads back, I2C_CPLL_OC_DIV_7_0, is that of 400 MHz:
    /// 10, or 6 before revision 1.0
    /// (https://github.com/espressif/esp-idf/blob/be3962c13405c525d8c5c5875ab1c0ef4b37b984/components/esp_hal_clock/esp32p4/include/hal/clk_tree_ll.h#L379-L431).
    /// Inferred: no document gives the register's reset value.
    fn ana_mst(rev: (u32, u32)) -> esp32c6::periph::AnaMst { esp32c6::periph::AnaMst::new().with_reset(0x67, 3, if rev.0 >= 1 { 10 } else { 6 }) }
    pub fn new(mac: [u8; 6], rev: (u32, u32)) -> Self {
        Peripherals {
            cores_reset: false, core1_reset: false,
            fabric: Fabric::new(CPU_HZ, (250, 6)), i2s_clocks: Clocks::new(18, CPU_HZ), pcnt: Pcnt::new(4, 9 / 2),
            uart: [0, 1].map(|n| { let mut u = Uart::new(UartLayout::C6); u.set_tx_clock(uart_sclk_hz(&ClkRst::new(), n), CPU_HZ / 22); u }),
            usb: UsbSerialJtag::new(CPU_HZ).with_line_registers(), systimer: Systimer::new().with_rate(44, 45),     // 16 MHz of 360 / 22
            timg: [timer_group(), timer_group()], gpio: { let mut g = P4Gpio::new(); g.latch_straps(0x08); g }, io_mux: RegRam::new(), i2c: esp_periph::i2c::I2c::new().with_bus_time(40_000_000), i2c1: esp_periph::i2c::I2c::new().with_bus_time(40_000_000),
            // RTC_FAST, LP I2C's default source (`LP_I2C_SCLK_DEFAULT`, `clk_tree_defs.h`), is
            // RC_FAST, about 17.5 MHz (`SOC_CLK_RC_FAST_FREQ_APPROX`)
            lp_i2c: esp_periph::i2c::I2c::new().with_bus_time(17_500_000), lp_gpio: lp_gpio_at_reset(), lp_iomux: RegRam::new(), i2s: [0; 3].map(|_| esp_periph::I2s::moved(CPU_HZ, 0x40, Some(0x48), false)), ahb_dma: esp32c5::periph::AhbDma::new(), axi_dma: esp32c5::periph::AxiDma::new(),
            efuse: efuse(mac, rev.0, rev.1),
            flash0: SpiMemC5(SpiMem::new(false)), flash1: SpiMemC5(SpiMem::new(true)),
            psram0: SpiMemC5(SpiMem::new(false)), psram1: SpiMemC5(SpiMem { psram_mr: esp_periph::spi_mem::MR_HEX, ..SpiMem::new(true) }),
            spi2: GpSpi::new(), rmt: P4Rmt(esp_periph::Rmt::new(CPU_HZ)), aes: Aes::new(), sha: Sha::new(), rsa: Rsa::new(), ecc: esp_periph::ecc::Ecc::new(if rev.0 >= 3 { esp_periph::ecc::ECC_C5 } else { esp_periph::ecc::ECC_P4 }), intmtx: IntMatrix::new(), hp_sys: HpSys::new(), clkrst: ClkRst::new(), ledc: Self::ledc(), mcpwm: [Self::mcpwm(0), Self::mcpwm(1)], lp: LpAon::new(), pmu: esp_periph::pmu::Pmu::new(esp_periph::pmu::PMU_P4), pau: esp_periph::regdma::Pau::new(esp_periph::regdma::PAU_P4), pmu_events: 0, rng: Rng::new(), ana_mst: Self::ana_mst(rev), tsens: Default::default(), sdmmc: esp_periph::sdmmc::Sdmmc::new(), dsi: crate::dsi::Dsi::new(), gdma: crate::dsi::DwGdma::new(CPU_HZ), dma2d: crate::dma2d::Dma2d::new(rev.0 >= 3), ppa: Default::default(), csi: Default::default(), isp: Default::default(), adc: Adc::default(), lp_adc: LpAdc::default(), usb2: esp_periph::Dwc2::new(),
            clic: [Clic::new(3), Clic::new(3)], clint: Default::default(), cache: Cache::new(), tcp: RegRam::new(),
            misc: Misc::new(), spi_exec: false, clock: Self::new_clock(), last_status: [0; 5],
        }
    }

    pub fn block_name(block: u32) -> &'static str {
        match block {
            0x00..=0x3f => "USB2", 0x40..=0x7f => "USB11", 0x80 => "USB_WRAP", 0x81 => "DMAC", 0x82 => "REGDMA", 0x83 => "SDMMC",
            0x84 => "H264", 0x85 => "AHB_DMA", 0x86 => "JPEG", 0x87 => "PPA", 0x88 => "DMA2D", 0x89 => "KEYMNG", 0x8a => "AXI_DMA",
            0x8c => "FLASH_SPI0", 0x8d => "FLASH_SPI1", 0x8e => "PSRAM_MSPI0", 0x8f => "PSRAM_MSPI1", 0x90..=0x96 => "CRYPTO",
            0x98..=0x9b => "EMAC", 0x9c => "USBPHY", 0x9d => "DDRPHY", 0x9e => "PVT", 0x9f => "CSI", 0xa0 => "DSI", 0xa1 => "ISP",
            0xa2 => "RMT", 0xa3 => "BITSCRAMBLER", 0xa4 => "AXI_ICM", 0xa5 => "PERI_PMS", 0xa6 => "DMA_PMS", 0xa7 => "H264_DMA2D",
            0xc0 => "MCPWM0", 0xc1 => "MCPWM1", 0xc2 => "TIMG0", 0xc3 => "TIMG1", 0xc4 => "I2C0", 0xc5 => "I2C1", 0xc6 => "I2S0",
            0xc7 => "I2S1", 0xc8 => "I2S2", 0xc9 => "PCNT", 0xca => "UART0", 0xcb => "UART1", 0xcc => "UART2", 0xcd => "UART3",
            0xce => "UART4", 0xcf => "PARIO", 0xd0 => "SPI2", 0xd1 => "SPI3", 0xd2 => "USB_SERIAL_JTAG", 0xd3 => "LEDC", 0xd5 => "ETM",
            0xd6 => "INTMTX", 0xd7..=0xd9 => "TWAI", 0xda => "I3C_MST", 0xdb => "I3C_SLV", 0xdc => "LCD_CAM", 0xde => "ADC",
            0xdf => "UHCI", 0xe0 => "GPIO", 0xe1 => "IO_MUX", 0xe2 => "SYSTIMER", 0xe3 => "MEM_MON", 0xe4 => "AUDIO_ADDC",
            0xe5 => "HP_SYS", 0xe6 => "HP_SYS_CLKRST", 0x100..=0x10f => "LP_ROM/LP_RAM", 0x110 => "LP_SYS", 0x111 => "LP_CLKRST",
            0x112 => "LP_TIMER", 0x113 => "LP_ANALOG_PERI", 0x114 => "LP_HUK", 0x115 => "PMU", 0x116 => "LP_WDT", 0x118 => "LP_MB",
            0x119 => "RTCLOCKCALI", 0x120 => "LP_PERI", 0x121 => "LP_UART", 0x122 => "LP_I2C", 0x123 => "LP_SPI", 0x124 => "LP_I2C_ANA_MST",
            0x125 => "LP_I2S", 0x127 => "LP_ADC", 0x128 => "LP_TOUCH", 0x12a => "LP_GPIO", 0x12b => "LP_IOMUX", 0x12c => "LP_INTR",
            0x12d => "EFUSE", 0x12e => "LP_PERI_PMS", 0x12f => "LP_TSENSOR",
            _ => "?",
        }
    }

    /// The timer groups' clocks: group 0's from bit 22 of PERI_CLK_CTRL20 (0x94), group 1's from
    /// bit 20 of CTRL21 (0x98), for T0, T1 and the watchdog the source [1:0] (0 XTAL, 1 RC_FAST, 2
    /// PLL_F80M, `timer_ll_set_clock_source`) and the enable 2; and in CTRL21 the clock that the
    /// calibration measures (TGRT_CLK_SRC_SEL [3:0], numbered by `rtc_cal_sel_t`, `soc/rtc.h`)
    /// and its divider - 1 [19:4].
    fn timer_group_clocks(&mut self) {
        let (c20, c21) = (self.clkrst.ram.read(0x94), self.clkrst.ram.read(0x98));
        let hz = |c: u32| if c & 4 == 0 { 0 } else { match c & 3 { 0 => 40_000_000, 1 => 17_500_000, 2 => 80_000_000, _ => 0 } };
        let measured = match c21 & 0xf {
            0 => 500_000_000, 1 => 480_000_000, 2 => CPU_HZ,
            7 => esp_periph::timg::RC_FAST_HZ, 8 => esp_periph::RTC_SLOW_HZ, 9 => 32_768, 11 => 8_000_000,
            _ => 0,                          // the audio and SDIO PLLs and the 32 kHz crystal, which are not there
        } / u64::from((c21 >> 4 & 0xffff) + 1);
        for (n, c) in [(0usize, c20 >> 22), (1, c21 >> 20)] {
            let g = &mut self.timg[n];
            g.set_timer_clock(0, hz(c));
            g.set_timer_clock(1, hz(c >> 3));
            g.set_wdt_clock(hz(c >> 6));
            g.cal_hz = [measured; 4];
        }
    }

    /// Core `n` is stalled by software: PMU_CPU_SW_STALL (0x200) holds 0x86 for it (core 0 [31:24],
    /// core 1 [23:16], `cpu_utility_ll_stall_cpu`); HP_SYSTEM_CPU_CORESTALLED_ST (0x64) shows it.
    pub fn stalled(&self, n: usize) -> bool { self.pmu.reg(self.pmu.layout.stall) >> (24 - 8 * n) & 0xff == 0x86 }

    pub fn read32(&mut self, addr: u32) -> u32 {
        // SDHOST CDETECT: the card detect inputs SD_CARD_DETECT_N_1/2_PAD_IN (126/127,
        // `gpio_sig_map.h`) as the GPIO matrix routes them (constant inputs 0x3F and 0x3E,
        // `gpio_pins.h`); ESP-IDF ties them to zero when the board has no detect switch
        if addr == 0x500E_5064 { return self.stalled(0) as u32 | (self.stalled(1) as u32) << 1; }
        if addr == 0x5008_3050 { for s in 0..2 { self.sdmmc.card_detect_n[s] = self.gpio.g.signal_in(126 + s, 0x3f, 0x3e); } }
        mmio::read32(self, addr)
    }
    /// A register write that may change where the signals go, or a level.
    fn signals_written(&mut self, addr: u32, v: u32) {
        let addr = addr.wrapping_sub(PERIPH_BASE);
        let off = addr & 0xfff;
        match addr >> 12 {
            0xe0 => if off >= 0x74 {
                self.fabric.dirty = true;
                self.uart_pads().route();
            }
            0xe1 => if let Some(pin) = off.checked_sub(0x4).map(|o| o / 4).filter(|&n| n < 55) {
                self.gpio.g.set_pad(pin as u8, v);
                self.gpio.g.set_input_enable(pin as u8, v & 1 << 9 != 0);              // FUN_IE
            }
            0xa2 | 0xc9 | 0xc0 | 0xc1 => self.fabric.dirty = true,
            0xe6 => { self.fabric.dirty = true; self.i2s_clocked(); self.uart_clocks(); }
            0xca | 0xcb if off == 0x20 => self.fabric.dirty = true,          // CONF0.AUTOBAUD_EN
            0xc6 | 0xc7 | 0xc8 => self.i2s_clocked(),
            0xd3 => {}
            _ => return,
        }
        self.settle_signals();
    }
    /// The clocks the I2S units put out now. MCLK is not modelled.
    fn i2s_clocked(&mut self) {
        for (unit, tx, bck, ws) in [(&self.i2s[0], true, 25, 27), (&self.i2s[0], false, 29, 30), (&self.i2s[1], true, 31, 33), (&self.i2s[1], false, 35, 36), (&self.i2s[2], true, 37, 39), (&self.i2s[2], false, 41, 42)] {
            let hz = unit.side(tx).clocks_hz(if tx { unit.tx_running() } else { unit.rx_running() });
            self.i2s_clocks.set_hz(bck - 25, hz.0);
            self.i2s_clocks.set_hz(ws - 25, hz.1);
        }
    }
    /// The UARTs' source clocks.
    fn uart_clocks(&mut self) {
        for n in 0..2 {
            let hz = uart_sclk_hz(&self.clkrst, n);
            self.uart[n].set_source(hz, CPU_HZ, 22);
        }
    }
    /// The UARTs as the pads connect them.
    fn uart_pads(&mut self) -> UartPads<'_, 2> {
        let [uart0, uart1] = &mut self.uart;
        UartPads { uarts: [uart0, uart1], gpio: &self.gpio.g, signals: [10, 13] }
    }
    /// Let the signals between the peripherals and the pads follow what happened up to now.
    #[inline]
    fn settle_signals(&mut self) {
        if self.fabric.watched() { self.settle_fabric(); } else { self.gpio.g.input_changes.clear(); }
    }
    /// The pads as a read finds them: signals nobody follows are only brought up to date here.
    #[inline]
    fn show_signals(&mut self) { if self.fabric.active() && !self.fabric.watched() { self.settle_fabric(); } }
    #[inline(never)]
    fn settle_fabric(&mut self) {
        let Peripherals { fabric, gpio: P4Gpio { g: gpio, .. }, ledc, i2s_clocks, rmt: P4Rmt(rmt), mcpwm: [pwm0, pwm1], pcnt, uart: [uart0, uart1], clock, .. } = self;
        // (`soc/gpio_sig_map.h`)
        fabric.settle(gpio, &mut [
            Part { outputs: (126, 8), inputs: &[], device: ledc },
            Part { outputs: (246, 4), inputs: &[(246, 4, 0)], device: rmt },
            Part { outputs: (89, 6), inputs: &[(89, 9, 0)], device: pwm0 },
            Part { outputs: (95, 6), inputs: &[(98, 9, 0)], device: pwm1 },
            Part { outputs: (25, 18), inputs: &[], device: i2s_clocks },
            Part { outputs: (0, 0), inputs: PCNT_INPUTS, device: pcnt },
            Part { outputs: (10, 1), inputs: &[(10, 1, 0)], device: uart0 },
            Part { outputs: (13, 1), inputs: &[(13, 1, 0)], device: uart1 },
        ], clock.cycles());
    }

    pub fn write32(&mut self, addr: u32, v: u32) {
        self.write_register(addr, v);
        self.signals_written(addr, v);
    }

    fn write_register(&mut self, addr: u32, v: u32) {
        // SDHOST CMD with START_CMD (bit 31): the cards on board pins answer in the slot whose
        // clock and command reach them. Slot 0 has only the IO MUX: CLK on GPIO 43 and CMD on
        // GPIO 44 in function 0 (FUNC_GPIO43_SD1_CCLK_PAD, FUNC_GPIO44_SD1_CCMD_PAD; MCU_SEL is
        // bits 14:12 of IO_MUX_GPIOn at 4 + 4n, `register/hw_ver3/soc/io_mux_reg.h`). Slot 1 goes
        // through the GPIO matrix: SD_CARD_CCLK_2_PAD_OUT_IDX = 0, SD_CARD_CCMD_2_PAD_OUT_IDX = 1
        // (`include/soc/gpio_sig_map.h`).
        if addr == 0x5008_302c && v & (1 << 31) != 0 {
            let mcu_sel = |p: &mut Self, pin: u8| (p.io_mux.read(4 + 4 * pin as u32) >> 12) & 7;
            let slot0 = (mcu_sel(self, 43), mcu_sel(self, 44)) == (0, 0);
            let out = self.gpio.g.func_out_sel;
            let sig = |pin: u8| out.get(pin as usize).map(|s| s & 0x1ff);
            self.sdmmc.route(|p| if slot0 && (p.clk, p.cmd) == (43, 44) { Some(0) } else if sig(p.clk) == Some(0) && sig(p.cmd) == Some(1) { Some(1) } else { None });
        }
        // I2Cn CTR.TRANS_START (bit 5), before the command list runs: the controller drives the pads whose GPIO_FUNCn_OUT_SEL_CFG
        // (0x558 + 4n) selects its SCL and SDA signals, 68/69 for I2C0 and 70/71 for I2C1
        // (`include/soc/gpio_sig_map.h`, `register/hw_ver1/soc/gpio_reg.h`)
        if (addr == 0x500C_4004 || addr == 0x500C_5004) && v & (1 << 5) != 0 {
            let base = if addr == 0x500C_4004 { 68 } else { 70 };
            let pad = |p: &mut Self, sig: u32| (0..57u8).find(|&n| p.gpio.read(0x558 + 4 * n as u32) & 0x1ff == sig);
            let (scl, sda) = (pad(self, base), pad(self, base + 1));
            let i2c = if addr == 0x500C_4004 { &mut self.i2c } else { &mut self.i2c1 };
            if i2c.has_pinned_devices() { i2c.set_pins(sda.zip(scl)); }
        }
        // LP_I2C CTR.TRANS_START: the pads among GPIO 0..15 that LP_IOMUX gives to the LP side
        // (PADn bit 4, MUX_SEL, at 8 + 4n) and whose LP_GPIO_FUNCn_OUT_SEL_CFG (0xF4 + 4n, OUT_SEL
        // bits 8:3) selects LP_I2C_SCL_PAD_OUT_IDX = 0 or LP_I2C_SDA_PAD_OUT_IDX = 1
        // (`lp_gpio_sig_map.h`; IDF's `s_lp_i2c_pins_config` routes them so)
        if addr == 0x5012_2004 && v & (1 << 5) != 0 {
            let pad = |p: &Self, sig: u32| (0..16u8).find(|&n| p.lp_iomux.read(8 + 4 * n as u32) & (1 << 4) != 0 && (p.lp_gpio.read(0xf4 + 4 * n as u32) >> 3) & 0x3f == sig);
            let (scl, sda) = (pad(self, 0), pad(self, 1));
            if self.lp_i2c.has_pinned_devices() { self.lp_i2c.set_pins(sda.zip(scl)); }
        }
        if mmio::write32(self, addr, v).contains(WriteEffect::SPI_EXEC) { self.spi_exec = true; }
        // HP_SYS_CLKRST_PERI_CLK_CTRL22 (0x9C): LEDC_CLK_SRC_SEL [1:0] (0 XTAL, 1 RC_FAST, 2
        // PLL_F80M, `ledc_ll_set_slow_clk_sel`), LEDC_CLK_EN 2; HP_RST_EN1 (0xC4) bit 29 resets it
        if addr == 0x500E_60C0 && v & 1 << 8 == 0 { self.core1_reset = false; }
        if addr == 0x500E_609C {
            let c = self.clkrst.read(0x9c);
            self.ledc.external_clock_hz = if c & 4 == 0 { 0 } else { match c & 3 { 0 => 40_000_000, 1 => 17_500_000, 2 => 80_000_000, _ => 0 } };
            // the RMT's in the same register, from bit 3 on
            self.rmt.0.set_hp_clock(v);
        }
        if addr == 0x500E_60C4 && v & (1 << 29) != 0 {
            let hz = self.ledc.external_clock_hz;
            self.ledc = Self::ledc();
            self.ledc.external_clock_hz = hz;
        }
        // HP_RST_EN1 bits 24 and 25 reset MCPWM0 and MCPWM1 (`HP_SYS_CLKRST_REG_RST_EN_PWMn`)
        if addr == 0x500E_60C4 {
            for n in 0..2 { if v & (1 << (24 + n)) != 0 { self.mcpwm[n] = Self::mcpwm(n); } }
        }
        // HP_RST_EN2 resets the crypto blocks, whose keys and operands go with it: CRYPTO 14 (all),
        // AES 16, SHA 18, RSA 21, ECC 22 (`HP_SYS_CLKRST_REG_RST_EN_*`)
        if addr == 0x500E_60C8 {
            let reset = |bit: u32| v & (1 << 14 | 1 << bit) != 0;
            if reset(16) { self.aes = Aes::new(); }
            if reset(18) { self.sha = Sha::new(); }
            if reset(21) { self.rsa = Rsa::new(); }
            if reset(22) { self.ecc.reset(); }
        }
        if addr == 0x500E_6094 || addr == 0x500E_60C4 { self.mcpwm_clocks(); }
        if addr == 0x500E_6094 || addr == 0x500E_6098 { self.timer_group_clocks(); }
        // HP_SYS_CLKRST_PERI_CLK_CTRL110..112 (0x68..0x70): UART0's and UART1's source and divider
        if (0x500E_6068..=0x500E_6070).contains(&addr) {
            self.uart_clocks();
        }
        if (0x500E_6044..=0x500E_6064).contains(&addr) || matches!(addr, 0x5012_4000 | 0x5012_4004) { self.i2s_clock_select(); }
    }
    /// HP_SYS_CLKRST_PERI_CLK_CTRL11..19 (0x44..0x64) hold the clocks of I2S0..2 (`I2S_CLOCKS`).
    /// The model reads the S3's CLKM_CONF (DIV_NUM [7:0], ACTIVE 26, SEL [28:27]: 0 XTAL, 2
    /// PLL_F160M, 3 `apll_hz`) at 0x30/0x34 and DIV_CONF (z [8:0], y [17:9], x [26:18], yn1 27) at
    /// 0x38/0x3C. The P4's source 0 is XTAL, 1 APLL, 2 external, 3 PLL_F160M (`i2s_ll_get_clk_src`).
    fn i2s_clock_select(&mut self) {
        let apll = self.ana_mst.apll_hz(40_000_000).unwrap_or(0);
        for (port, dirs) in I2S_CLOCKS.iter().enumerate() {
            let mut words = [0u32; 4];
            let mut from_apll = false;
            for (d, f) in dirs.iter().enumerate() {
                let mut get = |k: usize| { let (o, lo, w) = f[k]; (self.clkrst.read(o) >> lo) & ((1 << w) - 1) };
                let source = get(1);
                from_apll |= source == 1;
                words[d] = get(2) | get(0) << 26 | match source { 0 => 0, 3 => 2, _ => 3 } << 27;   // CLKM_CONF
                words[2 + d] = get(5) | get(4) << 9 | get(3) << 18 | get(6) << 27;                  // CLKM_DIV_CONF
            }
            self.i2s[port].apll_hz = if from_apll { apll } else { 0 };
            for (o, w) in [(0x30, words[0]), (0x34, words[1]), (0x38, words[2]), (0x3c, words[3])] { Device::write(&mut self.i2s[port], o, w); }
        }
    }

    pub fn tick(&mut self, cycles: u64) {
        self.cores_reset = false;                            // the machine has seen it
        if self.pmu.busy() { return self.sleep_tick(cycles); }
        Dispatch::tick(self, cycles);
        self.take_wdt_resets();
        self.uart_pads().deliver();
        self.i2s_clocks.tick(cycles);
        if self.fabric.watched() || !self.gpio.g.input_changes.is_empty() { self.settle_signals(); }
    }
    /// Time while the chip sleeps: the crystal and the PLL are off, only the LP domain counts, and
    /// a source that is active ends it (`esp_periph::pmu`).
    #[inline(never)]
    fn sleep_tick(&mut self, cycles: u64) {
        let mut slow = 0;
        self.clock.advance(&Self::CLOCKS, cycles, |d, t| if d == ClockDomain::RtcSlow { slow = t });
        self.lp.tick_slow(slow, true);
        let l = self.pmu.layout;
        let mut active = std::mem::take(&mut self.pmu_events);
        if self.lp.alarms.fired() { active |= l.lp_timer; }
        if esp_periph::pmu::gpio_wakes(&self.gpio) { active |= l.gpio; }
        if esp_periph::Device::read(&mut self.pmu, 0x1ec) & 0xffff & !(esp_periph::Device::read(&mut self.pmu, 0x1e8) ^ self.gpio.input as u32) != 0 { active |= l.ext1; }
        let deep = self.pmu.step(active);
        if std::mem::take(&mut self.pmu.cpus_lost) {
            // the ROM goes to the wake stub, ESP-IDF's `rv_core_critical_regs_restore`, on this cause;
            // core 0 lets core 1 follow (HP_RST_EN0.RST_EN_CORE1_GLOBAL)
            self.lp.reset_cause = esp_periph::pmu::RST_DEEPSLEEP;
            (self.cores_reset, self.core1_reset) = (true, true);
        }
        if deep && !self.lp.sw_reset { self.lp.sw_reset = true; self.lp.reset_cause = esp_periph::pmu::RST_DEEPSLEEP; }
    }
    /// Something arrived at UART `n`: its edges wake a sleeping chip.
    pub fn uart_wakes(&mut self, n: usize) { if self.pmu.busy() && n < 2 { self.pmu_events |= self.pmu.layout.uart[n]; } }
    /// A timer group's watchdog that reset the chip: the reset the SoC takes next.
    fn take_wdt_resets(&mut self) {
        for g in 0..2 {
            if let Some(system) = self.timg[g].wdt_reset.take() {
                if !self.lp.sw_reset { self.lp.sw_reset = true; // one cause for both groups (`soc/reset_reasons.h`: CORE_MWDT, CPU_MWDT)
                    self.lp.reset_cause = esp_periph::mwdt::reset_cause(0, system); }
            }
        }
    }

    /// The LEDC at reset: it counts in the bus's APB ticks (a quarter of the CPU clock).
    fn ledc() -> Ledc { let mut l = Ledc::new(LedcLayout::P4); l.tick_hz = CPU_HZ / 4; l }
    /// The PWM signal on `pin`: the LEDC's or an MCPWM generator's (`Soc::pwm_output`).
    pub fn pwm_output(&self, pin: u8) -> Option<(f64, u32)> {
        self.ledc.output(&self.gpio, pin).or_else(|| self.mcpwm.iter().find_map(|m| m.output(&self.gpio, pin)))
    }
    /// MCPWM `n` at reset, counting in the bus's APB ticks like the LEDC; its clock is applied
    /// by `mcpwm_clocks`.
    fn mcpwm(n: usize) -> Mcpwm { let mut m = Mcpwm::new([89, 95][n], 9); m.tick_hz = CPU_HZ / 4; m }
    /// The MCPWM groups' clocks from HP_SYS_CLKRST_PERI_CLK_CTRL20 (0x94): MCPWM0's source [1:0],
    /// enable 2 and divider [10:3], MCPWM1's at [12:11], 13 and [21:14]; source 0 XTAL, 1 RC_FAST,
    /// 2 PLL_F160M, the group clock the source over divider + 1 (`mcpwm_ll.h`
    /// `mcpwm_ll_group_set_clock_source`, `mcpwm_ll_group_set_clock_prescale`).
    fn mcpwm_clocks(&mut self) {
        let c = Device::read(&mut self.clkrst, 0x94);
        for (n, at) in [(0usize, 0u32), (1, 11)] {
            let source = match (c >> at) & 3 { 0 => 40_000_000, 1 => 17_500_000, 2 => 160_000_000, _ => 0 };
            let m = &mut self.mcpwm[n];
            m.source_hz = source / (((c >> (at + 3)) & 0xff) + 1) as u64;
            m.capture_hz = m.source_hz;                 // `SOC_MCPWM_CAPTURE_CLK_FROM_GROUP`
            m.clock_enabled = c & (1 << (at + 2)) != 0 && source != 0;
        }
    }
    pub fn cycles_until_timer(&self) -> u32 {
        let clocks = self.i2s_clocks.until_ps().map_or(u32::MAX, |ps| (ps as u128 * CPU_HZ as u128 / 1_000_000_000_000).clamp(1, u32::MAX as u128) as u32);
        Dispatch::cycles_until_deadline(self).min(clocks)
    }

    /// Re-derive both CLICs' external lines from the sources.
    pub fn refresh_lines(&mut self) -> bool {
        let s4 = Dispatch::source_status(self);
        // v3's 2D-DMA channels beyond the first five are sources 133 and 134
        let st = [s4[0], s4[1], s4[2], s4[3], ((self.dma2d.irq_bits() >> 5) as u32 & 3) << (src::DMA2D_IN2 - 128)];
        self.intmtx.status = st;
        let before = [self.clic[0].pending(), self.clic[1].pending()];
        for core in 0..2 { let lines = self.clint[core].lines(self.intmtx.lines(core, &st)); self.clic[core].set_lines(lines); }
        let changed = st != self.last_status || before != [self.clic[0].pending(), self.clic[1].pending()];
        self.last_status = st;
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// `cpu_utility_ll_reset_cpu`, the last act of `esp_restart` and of a panic.
    #[test]
    fn a_software_reset_of_core_0_restarts_the_chip_with_its_own_cause() {
        let mut lp = LpAon::new();
        lp.write(0x1014, 1 << 13);
        assert_eq!((lp.sw_reset, lp.reset_cause), (true, RST_SW_CPU));
        assert_eq!(lp.read(0x1014) & 1 << 13, 0, "the bit is a strobe");
    }
    /// A point on P-192, checked with WORK_MODE 2 where each revision has it, its coordinates in
    /// the operand memories after K.
    #[test]
    fn the_ecc_registers_are_those_of_the_revision() {
        let (x, y) = ([0x82ff_1012, 0xf4ff_0afd, 0x43a1_8800, 0x7cbf_20eb, 0xb030_90f6, 0x188d_a80e], [0x1e79_4811, 0x73f9_77a1, 0x6b24_cdd5, 0x6310_11ed, 0xffc8_da78, 0x0719_2b95]);
        for (rev, stride, mode) in [((1, 0), 0x20, 2 << 4), ((3, 0), 0x30, 2 << 5)] {
            let mut p = Peripherals::new([0; 6], rev);
            for (n, v) in [x, y].iter().enumerate() { for (k, &w) in v.iter().enumerate() { p.ecc.write(0x100 + (n as u32 + 1) * stride + 4 * k as u32, w); } }
            p.ecc.write(0x1c, mode | 1);
            assert_eq!(p.ecc.read(0x1c) >> 29 & 1, 1, "revision {rev:?}");
        }
    }
    /// esp-hal ends an AES-GCM operation with a reset of the block and expects no key in it.
    #[test]
    fn a_reset_of_the_aes_block_clears_its_key() {
        let mut p = Peripherals::new([0; 6], (3, 0));
        let key = |p: &mut Peripherals| esp_periph::Device::read(&mut p.aes, 0);
        esp_periph::Device::write(&mut p.aes, 0, 0xa55a_5aa5);
        p.write32(0x500e_60c8, 1 << 18);
        assert_eq!(key(&mut p), 0xa55a_5aa5);
        p.write32(0x500e_60c8, 1 << 16);
        assert_eq!(key(&mut p), 0);
    }
    /// `adc_oneshot_read` on ADC2 channel 3 (GPIO 52): EN_PAD and START in MEAS2_CTRL2, then DONE
    /// and DATA; a host-set raw code comes back as it is, START low drops DONE.
    #[test]
    fn lp_adc_one_shot_conversions_finish_at_once() {
        let mut a = LpAdc::default();
        assert!(a.analog.set_raw(52, 1234));
        Device::write(&mut a, 0x30, 1 << (19 + 3));
        Device::write(&mut a, 0x30, 1 << (19 + 3) | 1 << 17);
        assert_eq!(Device::read(&mut a, 0x30) & 0x1_ffff, 1 << 16 | 1234);
        assert_eq!(a.analog.observation(52).generation, 1);
        Device::write(&mut a, 0x30, 0);
        assert_eq!(Device::read(&mut a, 0x30) & (1 << 16), 0);
        // ADC1 channel 0 is GPIO 16, at 0 V
        Device::write(&mut a, 0x0c, 1 << 19 | 1 << 17);
        assert_eq!(Device::read(&mut a, 0x0c) & 0x1_ffff, 1 << 16);
        assert_eq!((LpAdc::pin(1, 7), LpAdc::pin(2, 6)), (Some(23), None));
    }
    /// The UARTs' source clocks follow HP_SYS_CLKRST: XTAL undivided at reset.
    #[test]
    fn uart_source_clock_follows_hp_sys_clkrst() {
        let mut c = ClkRst::new();
        assert_eq!(uart_sclk_hz(&c, 0), 40_000_000);
        Device::write(&mut c, 0x68, 2 << 24);
        Device::write(&mut c, 0x6c, 1 | 1 << 24);
        assert_eq!((uart_sclk_hz(&c, 0), uart_sclk_hz(&c, 1)), (40_000_000, 17_500_000), "PLL_F80M / 2 for UART0; RC_FAST for UART1 (CTRL111 [25:24])");
    }
    #[test]
    fn the_axi_dma_layout_reaches_the_ahb_model() {
        // OUT ch0 as ESP-IDF's SPI driver programs it: PERI_SEL, LINK2 (the address), LINK1 START
        assert_eq!(esp32c5::periph::AxiDma::map(0x17c), Some(0x70 + 0x60 + 0x30));
        assert_eq!(esp32c5::periph::AxiDma::map(0x15c), Some(0x3b8));
        assert_eq!(esp32c5::periph::AxiDma::map(0x158), Some(0x70 + 0x60 + 0x10));
        assert_eq!(esp32c5::periph::AxiDma::map(0x144), Some(0x30 + 0x0c), "OUT_INT_CLR_CH0");
        assert_eq!(esp32c5::periph::AxiDma::map(0x68 + 0x24), Some(0x3ac + 4), "IN_LINK2_CH1");
        assert_eq!(esp32c5::periph::AxiDma::map(0x48), None, "the CRC registers read back");
        let mut d = esp32c5::periph::AxiDma::new();
        d.write(0x17c, 1);
        d.write(0x15c, 0x4ff3_c500);
        d.write(0x158, 1 << 1);
        let ch = &d.dma.inner.gdma.out[0];
        assert!(ch.running && ch.peri_sel == 1 && ch.desc == 0x4ff3_c500);
    }

    #[test]
    fn each_core_has_its_own_routes() {
        let mut p = Peripherals::new([0; 6], (1, 0));
        p.write32(PERIPH_BASE + 0xd6000 + 4 * src::FROM_CPU0 as u32, 16 + 3);              // core 0: FROM_CPU_0 -> CPU interrupt 3
        p.write32(PERIPH_BASE + 0xd6800 + 4 * (src::FROM_CPU0 as u32 + 1), 16 + 4);        // core 1: FROM_CPU_1 -> 4
        p.clic[0].write(0x1000 + 19 * 4, 1 << 8 | 0x20 << 24);
        p.clic[1].write(0x1000 + 20 * 4, 1 << 8 | 0x20 << 24);
        p.write32(PERIPH_BASE + 0xe5014, 1);                                               // FROM_CPU_1
        p.refresh_lines();
        assert_eq!(p.clic[0].pending(), None);
        assert_eq!(p.clic[1].pending().map(|i| i & 0xfff), Some(20));
    }

    /// A WS2812 frame as the led_strip driver sends it: symbols in channel 0's memory, TX_END
    /// enabled, TX_START; the frame ends, its interrupt reaches source 43 and the bits are kept.
    #[test]
    fn the_rmt_ends_a_frame_and_raises_its_source() {
        let mut p = Peripherals::new([0; 6], (1, 0));
        let rmt = PERIPH_BASE + 0xa2000;
        for (i, sym) in [0x0008_8018u32, 0x0018_8008, 0].iter().enumerate() { p.write32(rmt + 0x800 + 4 * i as u32, *sym); }
        p.write32(rmt + 0x78, 1);                              // INT_ENA: CH0_TX_END
        p.write32(rmt + 0x20, 1 << 16 | 1 << 8 | 1);           // one memory block, divider 1, TX_START
        p.tick(10_000);
        assert_eq!(p.read32(rmt + 0x74) & 1, 1, "INT_ST: TX_END of channel 0");
        p.refresh_lines();
        assert_ne!(p.intmtx.status[src::RMT / 32] & 1 << (src::RMT % 32), 0);
        assert_eq!(p.rmt.0.done.pop(), Some((0, vec![true, false])), "a long high is a one, a short high a zero");
    }

    /// Each of INT_ENA's bits 13 to 16 has a source and status words of its own; esp-hal gives core 1
    /// the second.
    #[test]
    fn a_pins_enable_bit_picks_the_interrupt() {
        let mut p = Peripherals::new([0; 6], (3, 0));
        let gpio = PERIPH_BASE + 0xe0000;
        for (n, status) in [0x5c, 0x64, 0x63c, 0x644].into_iter().enumerate() {
            for pin in [23u32, 40] {
                p.write32(gpio + 0x74 + 4 * pin, 1 << (13 + n) | 5 << 7);            // high level
                p.gpio.set_input(pin as u8, true);
                p.refresh_lines();
                for other in 0..4 { assert_eq!(p.intmtx.status[(src::GPIO + other) / 32] >> ((src::GPIO + other) % 32) & 1, (other == n) as u32, "interrupt {n}, source {other}"); }
                assert_eq!((p.read32(gpio + status), p.read32(gpio + status + 4)), if pin < 32 { (1 << pin, 0) } else { (0, 1 << (pin - 32)) });
                p.write32(gpio + 0x74 + 4 * pin, 0);
            }
        }
    }
    /// `rng_ll_enable` and `esp_random` for v3 silicon.
    #[test]
    fn the_v3_random_numbers_come_from_the_trng_block() {
        let mut p = Peripherals::new([0; 6], (3, 0));
        let trng = PERIPH_BASE + 0x126000;
        p.write32(trng, 0x3ff);
        assert_eq!(p.read32(trng), 0x3ff, "CFG");
        let words: std::collections::HashSet<u32> = (0..8).map(|_| p.read32(trng + 4)).collect();
        assert_eq!(words.len(), 8);
    }

    #[test]
    fn the_chip_revision_is_in_mac_sys_2() {
        let mut e = efuse([0; 6], 3, 1);
        assert_eq!(Device::read(&mut e, 0x4c) & 0x3f, 0x31);
    }

    /// `clk_ll_cpll_get_freq_mhz` on a chip whose CPLL nothing has set up: esptool's stub runs the
    /// CPU from it, a reset over USB leaves it selected, and the next bootloader asks.
    #[test]
    fn the_cpll_runs_at_400_mhz_from_the_power_on() {
        for (rev, div) in [((3, 1), 10), ((0, 1), 6)] {
            let mut p = Peripherals::new([0; 6], rev);
            p.ana_mst.write(0, 0x67 | 3 << 8);
            assert_eq!(p.ana_mst.read(0) >> 16 & 0xff, div);
        }
    }
}
