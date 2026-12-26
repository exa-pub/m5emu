//! ESP32-S31 peripherals at the addresses of `register/soc/reg_base.h`: the HP blocks in
//! 0x2030_0000..0x2058_B000 and the LP ones in 0x2070_0000..0x2082_0000, one 4 KB block each,
//! numbered from 0x2000_0000. The blocks are the ESP32-P4's and the C5/C6's IP; where the S31
//! moved registers inside a block (the cache controller, the GPIO matrix, the LP system and
//! clock/reset blocks, the interrupt matrix's 169 sources) the model here says so.
//!
//! Blocks of `reg_base.h`: the P4's system blocks (HP_SYS 0x2058_6000, HP_SYS_CLKRST, LP_SYS
//! 0x2070_0000, LP_AONCLKRST, the flash and PSRAM MSPI at 0x2050_0000 and 0x2050_2000, an
//! interrupt matrix per core at 0x2058_5000 and +0x800), with the S3's LCD_CAM and RMT, USB OTG
//! HS, USB-Serial/JTAG at 0x2039_1000, UART0 at 0x2038_A000, the systimer at 0x2039_9000, the
//! eFuse at 0x2071_5000, the AHB DMA (`S31AhbDma`) and the AXI DMA at 0x2034_8000 (the P4's
//! layout; GP-SPI2 is its peripheral 1, GP-SPI3 2, `hal/gdma_channel.h`), and the modem: the front
//! end's calibration handshakes (the C5's `modem.rs`, the same IP), the analog I2C master and the
//! 802.11 MAC (`S31WifiMac`). The trace and bus-monitor blocks read back as written.

use emu_core::{ClockDomain, ClockTree};
use esp_periph::{fabric::{Clocks, Fabric, Part}, pcnt::Pcnt};
use esp_periph::mac_time::MacTimeBlock;
use esp_periph::{device_set, mmio, Device, DeviceSet, Dispatch, Misc, RegRam, WriteEffect, NO_SOURCE};
use esp_periph::{Aes, Rsa, Sha, Efuse, Gpio, GpSpi, Ledc, LedcLayout, Rng, SpiMem, Systimer, TimerGroup, Uart, UartLayout, uart::UartPads, UsbSerialJtag};
use esp_periph::{RST_POWERON, RST_SW_CPU, RST_SW_SYS};
use esp32c5::periph::{Clic, Clint, SpiMemC5};

/// The model counts in cycles of a 320 MHz CPU clock (`Kconfig.cpu`: 240 or 320 MHz; ESP-IDF's
/// default for the S31 is the higher one).
pub const CPU_HZ: u64 = 320_000_000;
pub const PERIPH_BASE: u32 = 0x2000_0000;
pub const PERIPH_END: u32 = 0x2082_0000;
/// The CLIC of the core making the access (`soc/clic_reg.h`: 0x1080_0000 and the per-interrupt
/// registers at 0x1080_1000).
pub const CLIC_BASE: u32 = 0x1080_0000;
pub const CLIC_END: u32 = 0x1080_2000;
/// The CLINT of the core making the access, and at +0x1_0000 the other core's, as on the P4
/// (esp-pacs `CLINT`, `CLINT_OTHER_CORE`:
/// <https://github.com/esp-rs/esp-pacs/blob/13ec0a8/esp32s31/src/lib.rs>).
pub const CLINT_BASE: u32 = 0x1000_0000;
pub const CLINT_END: u32 = 0x1002_0000;

/// Interrupt sources: the order of `INTERRUPT_CORE0_*_INT_MAP_REG` (`interrupt_core0_reg.h`,
/// `include/soc/interrupts.h`). Only the first 128 can be raised by a model (the shared
/// peripheral set carries 128 status bits).
pub mod src {
    pub const USB_DEVICE: usize = 2; pub const USB_OTGHS: usize = 99; pub const SDIO_HOST: usize = 3; pub const SPI2: usize = 4; pub const SPI3: usize = 5;
    pub const I2S0: usize = 6; pub const UART0: usize = 9; pub const UART1: usize = 10;
    pub const I2C0: usize = 23; pub const I2C1: usize = 24;
    pub const TG0_T0: usize = 25; pub const TG1_T0: usize = 28;
    pub const SYSTIMER_T0: usize = 33; pub const SYSTIMER_T1: usize = 34; pub const SYSTIMER_T2: usize = 35;
    pub const AHB_DMA_IN0: usize = 36; pub const AHB_DMA_OUT0: usize = 41;
    /// the AXI DMA's IN channels 0..2 and OUT channels 0..2 (`ETS_AXI_PDMA_IN_CH0_INTR_SOURCE`..)
    pub const AXI_DMA_IN0: usize = 48; pub const AXI_DMA_OUT0: usize = 51;
    pub const LCD_CAM: usize = 13;
    /// `ETS_LEDC0_INTR_SOURCE`, LEDC1 the next
    pub const LEDC0: usize = 31;
    pub const RMT: usize = 22;
    pub const GPIO: usize = 61;
    /// `ETS_MODEM_WIFI_MAC_INTR_SOURCE`
    pub const WIFI_MAC: usize = 120;
    /// `ETS_MODEM_WIFI_PWR_INTR_SOURCE`
    pub const WIFI_PWR: usize = 122;
    /// `CPU_INTR_FROM_CPU_0..3`: the FreeRTOS yield and cross-core calls
    pub const FROM_CPU0: usize = 65;
    pub const COUNT: usize = 169;
}

/// The interrupt matrix of both cores (`DR_REG_INTR0_BASE` 0x2058_5000, core 1 at +0x800): one
/// map register per source with the CLIC line (6 bits), the status words at 0x2A8.
#[derive(emu_snap::Snap)]
pub struct IntMatrix { pub map: [[u32; src::COUNT]; 2], pub status: [u32; 4], ram: RegRam }
impl Default for IntMatrix { fn default() -> Self { Self::new() } }
impl IntMatrix {
    pub fn new() -> Self { IntMatrix { map: [[0; src::COUNT]; 2], status: [0; 4], ram: RegRam::new() } }
    pub fn lines(&self, core: usize, status: &[u32; 4]) -> u64 {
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
            o if o < src::COUNT as u32 * 4 => self.map[core][(o / 4) as usize],
            0x2a8..=0x2b4 => self.status[((o - 0x2a8) / 4) as usize],
            0x2b8 | 0x2bc => 0,
            _ => self.ram.fallback_read(off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        let (core, o) = ((off >> 11) as usize & 1, off & 0x7ff);
        match o { o if o < src::COUNT as u32 * 4 => self.map[core][(o / 4) as usize] = v & 0x3f, _ => self.ram.fallback_write(off, v) }
        WriteEffect::INTMAP
    }
}

/// HP_SYSTEM (0x2058_6000): configuration reads back; `CPU_INT_FROM_CPU_0..3` (0x10..0x1C, as on
/// the P4) are the four software interrupts, sources 65..68.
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

/// HP_SYS_CLKRST (0x2058_7000, `hp_sys_clkrst_reg.h`): configuration reads back; the update
/// strobes (`SOC_CLK_UPDATE` in ROOT_CLK_CTRL0 0x14, `SDIO_LS_CLK_EDGE_CFG_UPDATE` in 0xC4, both
/// bit 0) complete at once and the PLL calibrations report done (`*_CAL_END`, the even bits 0..10
/// of ANA_PLL_CTRL0 0x174). `HPCORE1_CTRL0` (0x20)
/// holds core 1: CPU_CLK_EN (bit 1, reset 0) and GLOBAL_RST_EN (bit 2, reset 1); the app starts
/// core 1 by enabling its clock and releasing its reset.
#[derive(emu_snap::Snap)]
pub struct ClkRst { pub ram: RegRam }
impl Default for ClkRst { fn default() -> Self { Self::new() } }
impl ClkRst {
    pub fn new() -> Self { let mut ram = RegRam::new(); ram.write(0x20, 1 << 2); ram.write(0x114, 0x921); ram.write(0x118, 8 << 1 | 1); ram.write(0x11c, 0x921); ClkRst { ram } }
    /// Core 1's clock enable and reset, from `HPCORE1_CTRL0`.
    pub fn core1(&self) -> (bool, bool) { let v = self.ram.read(0x20); (v & 2 != 0, v & 4 != 0) }
}
impl Device for ClkRst {
    fn read(&mut self, off: u32) -> u32 {
        let v = self.ram.read(off);
        match off {
            0x14 | 0xc4 => v & !1,      // ROOT_CLK_CTRL0.SOC_CLK_UPDATE, SDIO_HOST_FUNC_CTRL0's edge update
            0x174 => v | 0x555,         // ANA_PLL_CTRL0: PLLA, CPU, SDIO, BB, MSPI and the PLL calibrations end
            0x20 | 0xe8..=0x108 | 0x114..=0x11c | 0x148 | 0x150 => v,
            _ => self.ram.fallback_read(off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off { 0x14 | 0xc4 | 0x174 | 0x20 | 0xe8..=0x108 | 0x114..=0x11c | 0x148 | 0x150 => self.ram.write(off, v), _ => self.ram.fallback_write(off, v) }
        WriteEffect::NONE
    }
}

/// The always-on LP blocks as one device, each 4 KB block at its own offset from LP_SYS
/// (0x2070_0000): LP_SYS (software reset in `SYS_CTRL` 0x8 bit 1, core 1's boot address at
/// 0x164, as on the P4), LP_AONCLKRST (0x1000: each HP core's reset cause in bits 6:1 of 0x30
/// and 0x34, the crystal's 40 MHz in `HP_CLK_CTRL` 0x48 bits 6:0, `lp_clkrst_reg.h`), and the RTC timer (0x10_0000: `UPDATE` bit 27 of 0x10 latches the
/// count into 0x14/0x18, `rtc_timer_reg.h`).
/// The RTC watchdog (`esp_periph::rwdt`) is the RTC_WDT block (0x10_1000, `lp_wdt_reg.h`). Each
/// block has its own storage.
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
    fn slot(off: u32) -> usize { if off >= RTC_WDT { 3 } else if off >= RTC_TIMER { 2 } else { ((off >> 12) as usize).min(1) } }
    fn ram(&self, off: u32) -> &RegRam { &self.rams[Self::slot(off)] }
    fn ram_mut(&mut self, off: u32) -> &mut RegRam { &mut self.rams[Self::slot(off)] }
}
const RTC_TIMER: u32 = 0x10_0000;
const RTC_WDT: u32 = 0x10_1000;
impl Device for LpAon {
    fn read(&mut self, off: u32) -> u32 {
        match off {
            o if (RTC_WDT..=RTC_WDT + 0x18).contains(&o) => self.wdt.read(o - RTC_WDT).unwrap_or(0),
            o if o == RTC_WDT + 0x24 => (self.wdt.int_raw as u32) << 31,      // LP_WDT_INT_RAW.LP_WDT
            0x1030 | 0x1034 => (self.ram(off).read(off) & !(0x3f << 1)) | (self.reset_cause & 0x3f) << 1,
            // HP_CLK_CTRL: CLK_XTAL_FREQ [6:0], read-only, 40 (MHz)
            0x1048 => (self.ram(off).read(off) & !0x7f) | 40,
            o if o == RTC_TIMER + 0x10 => self.ram(off).read(off) & !(1 << 27),
            o if o == RTC_TIMER + 0x14 => self.time_latch as u32,
            o if o == RTC_TIMER + 0x18 => (self.time_latch >> 32) as u32,
            o if (RTC_TIMER..=RTC_TIMER + 0x44).contains(&o) && self.alarms.read(o - RTC_TIMER).is_some() => self.alarms.read(o - RTC_TIMER).unwrap(),
            0x0008 | 0x0164 => self.ram(off).read(off),
            _ => self.ram(off).fallback_read(off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off {
            o if (RTC_TIMER..=RTC_TIMER + 0x44).contains(&o) && self.alarms.write(o - RTC_TIMER, v, self.slow_ticks) => {}
            0x0008 if v & 2 != 0 => { self.reset_cause = RST_SW_SYS; self.sw_reset = true; self.ram_mut(off).write(off, v & !2); }
            // HPCORE0_RESET_CTRL.HPCORE0_SW_RESET: how `esp_restart` and a panic end. Core 0's restarts
            // the chip here, peripherals included; HPCORE1_RESET_CTRL.HPCORE1_SW_RESET that core alone.
            0x103c if v & 1 << 20 != 0 => { if !self.sw_reset { self.reset_cause = RST_SW_CPU; self.sw_reset = true; } self.ram_mut(off).fallback_write(off, v & !(1 << 20)); }
            0x1040 => { self.core1_pulse |= v & 1 << 20 != 0; self.ram_mut(off).fallback_write(off, v & !(1 << 20)); }
            o if o == RTC_TIMER + 0x10 => { if v & (1 << 27) != 0 { self.time_latch = self.slow_ticks; } self.ram_mut(off).write(off, v); }
            o if (RTC_WDT..=RTC_WDT + 0x18).contains(&o) => { self.wdt.write(o - RTC_WDT, v); }
            o if o == RTC_WDT + 0x30 => if v & (1 << 31) != 0 { self.wdt.int_raw = false; },   // LP_WDT_INT_CLR
            0x0008 | 0x0164 | 0x1030 | 0x1034 | 0x1048 => self.ram_mut(off).write(off, v),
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

/// The cache controller (`register/soc/cache_reg.h`, at 0x2C00_0000): the P4's, with the L1
/// registers 4 bytes further on. Freeze, lock, sync, preload and autoload complete at once;
/// configuration reads back; the size registers hold their reset values (L1 ICache 32 KB, DCache
/// 64 KB, L2 256 KB, all with 64-byte lines).
#[derive(emu_snap::Snap)]
pub struct Cache { ram: RegRam }
impl Default for Cache { fn default() -> Self { Self::new() } }
impl Cache {
    pub fn new() -> Self {
        let mut ram = RegRam::new();
        for (off, v) in [(0x10, 1 << 4), (0x14, 1 << 3), (0x18, 1 << 7), (0x1c, 1 << 3), (0x20, 1 << 8), (0x24, 1 << 3), (0x27c, 1 << 10), (0x280, 1 << 3)] { ram.write(off, v); }
        Cache { ram }
    }
    pub fn read(&self, off: u32) -> u32 {
        let v = self.ram.read(off);
        match off {
            // L1_CACHE_FREEZE_CTRL: each of the five caches' DONE (bits 2, 6, 10, 14, 18) follows its ENA (0, 4, ...)
            0x030 => (v & !0x4_4444) | (v & 0x1_1111) << 2,
            0x28c => if v & (1 << 20) != 0 { v | 1 << 22 } else { v & !(1 << 22) },   // L2_CACHE_FREEZE_CTRL
            0x08c => (v & !3) | 1 << 2,                                                // LOCK_CTRL
            0x09c => (v & !0xf) | 1 << 4,                                              // SYNC_CTRL
            0x0ac | 0x0b8 | 0x0c4 | 0x0d0 | 0x0dc | 0x2a8 => (v & !1) | 1 << 1,        // *_PRELOAD_CTRL
            0x0e8 | 0x0fc | 0x110 | 0x124 | 0x138 | 0x2b4 => v | 1 << 1,               // *_AUTOLOAD_CTRL
            _ => v,
        }
    }
    pub fn write(&mut self, off: u32, v: u32) { self.ram.write(off, v) }
}

/// The GPIO matrix (0x2058_3000, `register/soc/gpio_reg.h`): the shared model behind the S31's
/// register layout, all 62 pins (the shared model's S3 offsets cover the first 49; the others are reached directly). The strapping word is at 0x00 (0x08: boot from SPI
/// flash, see below); the output, enable, input and status words of bank 0 and 1
/// are moved to where the shared model has them; the pin, input-select and output-select
/// registers start at 0xF4, 0x2F4 and 0xAF4. Anything else reads back as written.
/// The strapping word reads 0x10: the ROM boots from flash when bit 4 is set and takes 0x08
/// (bits 4:3 = 01) as download mode (`ets_main`, 0x2F80_4728 in `esp32s31_rev0_rom.elf`), unlike
/// `boot_mode.h`'s `IS_1XXX`.
#[derive(emu_snap::Snap)]
pub struct S31Gpio { pub g: Gpio, ram: RegRam }
impl S31Gpio {
    /// GPIO 0-61 (`SOC_GPIO_PIN_COUNT`)
    pub const PINS: u8 = 62;
    pub fn new() -> Self { let mut g = Gpio::with_pins(Self::PINS); g.latch_straps(0x10); g.input_select = 0x200; g.constant_one = 0x80; S31Gpio { g, ram: RegRam::new() } }
    /// The shared model's offset of an S31 register.
    fn map(off: u32) -> Option<u32> {
        Some(match off {
            0x00 => 0x38,
            0x04 | 0x08 | 0x0c | 0x10 | 0x14 | 0x18 => off,
            0x34 => 0x20, 0x38 => 0x24, 0x3c => 0x28, 0x40 => 0x2c, 0x44 => 0x30, 0x48 => 0x34,
            0x64 => 0x3c, 0x68 => 0x40,
            0x74 | 0x78 | 0x7c => off - 0x74 + 0x44, 0x80 | 0x84 | 0x88 => off - 0x80 + 0x50,     // STATUS, W1TS, W1TC
            0xf4..=0x1b4 => off - 0xf4 + 0x74,
            0x2f4..=0x6f0 => off - 0x2f4 + 0x154,
            0xaf4..=0xbb4 => off - 0xaf4 + 0x554,
            _ => return None,
        })
    }
    /// The level of peripheral input signal `sig` as the matrix routes it: GPIO_FUNCn_IN_SEL has
    /// IN_SEL [7:0], IN_INV_SEL 8 and SIG_IN_SEL 9 (`gpio_reg.h`), the constant inputs are 80h
    /// (one) and C0h (zero) (`gpio_pins.h`). `None` when it comes through the IO MUX.
    fn signal_in(&self, sig: usize) -> Option<bool> {
        let sel = *self.g.func_in_sel.get(sig)?;
        if sel & 0x200 == 0 { return None; }
        let level = match sel & 0xff { 0x80 => true, 0xc0 => false, pin => self.g.level(pin as u8) };
        Some(level ^ (sel & 0x100 != 0))
    }
}
impl Default for S31Gpio { fn default() -> Self { Self::new() } }
impl Device for S31Gpio {
    fn read(&mut self, off: u32) -> u32 {
        match off {
            // GPIO_INT_n, and GPIO_INT_n1 with the pads above 31
            0xa4..=0xb0 => self.g.interrupt_status((off as usize - 0xa4) / 4) as u32,
            0xb4..=0xc0 => (self.g.interrupt_status((off as usize - 0xb4) / 4) >> 32) as u32,
            // the pin and output-select registers of all 62 pins (`pin[63]`, `func_out_sel_cfg[63]`)
            0x1b8..=0x1ec => self.g.pin_config(((off - 0xf4) / 4) as u8),
            0xbb8..=0xbec => self.g.func_out_sel.get(((off - 0xaf4) / 4) as usize).copied().unwrap_or(0x100),
            _ => match Self::map(off) { Some(o) => self.g.read(o), None => self.ram.fallback_read(off) },
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off {
            0xa4..=0xc0 => {}
            0x1b8..=0x1ec => self.g.set_pin_config(((off - 0xf4) / 4) as u8, v),
            0xbb8..=0xbec => self.g.set_out_sel(((off - 0xaf4) / 4) as u8, v),
            _ => match Self::map(off) { Some(o) => self.g.write(o, v), None => self.ram.fallback_write(off, v) },
        }
        WriteEffect::NONE
    }
    fn irq_sources(&self) -> u64 { Device::irq_sources(&self.g) }
}

/// I2S0/1 (0x2038_7000, `register/soc/i2s_reg.h`): the S3's model (`esp_periph::I2s`), whose
/// configuration, FIFO-reset and update bits sit at the same offsets (RX_CONF 0x20, TX_CONF 0x24,
/// `TX_UPDATE`/`RX_UPDATE` bit 8, ...). The S31 has its RX recombination registers at 0x30..0x40,
/// where the S3 keeps its clock dividers: those read back as written and do not reach the model.
/// The clocks live in HP_SYS_CLKRST and are mirrored in (`Peripherals::write32`); the frames move
/// through the AHB DMA (`i2s.rs`). The frame geometry is in the moved layout (`I2sLayout::Moved`,
/// RX_PDM2PCM_CONF at 0x4C).
#[derive(emu_snap::Snap)]
pub struct S31I2s { pub i2s: esp_periph::I2s, recomb: RegRam }
impl S31I2s { pub fn new() -> Self { S31I2s { i2s: esp_periph::I2s::moved(CPU_HZ, 0x44, Some(0x4c), true), recomb: RegRam::new() } } }
impl Default for S31I2s { fn default() -> Self { Self::new() } }
impl Device for S31I2s {
    fn read(&mut self, off: u32) -> u32 { if (0x30..=0x40).contains(&off) { self.recomb.fallback_read(off) } else { Device::read(&mut self.i2s, off) } }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        if (0x30..=0x40).contains(&off) { self.recomb.fallback_write(off, v); WriteEffect::NONE } else { Device::write(&mut self.i2s, off, v) }
    }
    fn irq_sources(&self) -> u64 { Device::irq_sources(&self.i2s) }
}

/// eFuse: the shared controller with the S31's read registers (`register/soc/efuse_reg.h`):
/// BLOCK0 is eight words from 0x30 (RD_REPEAT_DATA0..7: secure version, anti-rollback, all
/// zero), the MAC is in RD_MAC_SYS0/1 (0x50/0x54), and the chip revision in RD_MAC_SYS3 (0x5C:
/// wafer minor [21:18], major [23:22]) reads 0.0, the revision of the S31 images in circulation
/// (v0.0..v0.99). The shared model's C-series MAC and block-version words are cleared.
pub fn efuse(mac: [u8; 6]) -> Efuse {
    let mut e = Efuse::new(mac).with_cmd(0x1d8);
    for off in [0x44, 0x48, 0x6c] { e.write(off, 0); }
    e.write(0x50, u32::from_be_bytes([mac[2], mac[3], mac[4], mac[5]]));
    e.write(0x54, (mac[0] as u32) << 8 | mac[1] as u32);
    e
}

/// The AHB DMA (0x2034_3000, `register/soc/ahb_dma_reg.h`): the C5's model (`esp32c5::periph::AhbDma`:
/// the C6's GDMA with control-only link registers and full-width descriptor addresses) behind the
/// S31's layout, which differs in where things are: interrupt registers of RX channel n at
/// 0x10 × n and of TX channel n at 0x50 + 0x10 × n; RX channel n's registers from 0x100 + 0x100 × n
/// and TX channel n's from 0x180 + 0x100 × n, each with its descriptor address at +0x14 (on the C5
/// at 0x3AC/0x3B8 + 4n), and a DONE_DES_ADDR word at +0x24 before the descriptor registers.
/// Peripheral ids differ too: the S31 numbers I2S0's four DMA lanes 1..4 and I2S1's 5..8
/// (`AHB_DMA_PERI_IN_SEL_CH0`), which the model connects to I2S port 0 and 1 as the C5's id 3 and
/// a free id 4. Five channels exist; the model has the C5's three, so channels 3 and 4 only read
/// back (ESP-IDF allocates from channel 0).
#[derive(emu_snap::Snap)]
pub struct S31AhbDma { pub dma: esp32c5::periph::AhbDma, ram: RegRam }
impl Default for S31AhbDma { fn default() -> Self { Self::new() } }
impl S31AhbDma {
    pub fn new() -> Self { S31AhbDma { dma: esp32c5::periph::AhbDma::new(), ram: RegRam::new() } }
    /// The RMT's peripheral id (`SOC_GDMA_TRIG_PERIPH_RMT0`), the model's too.
    pub const RMT: u32 = 10;
    /// The model's peripheral id for I2S port `n`.
    pub const fn i2s_peri(n: usize) -> u32 { 3 + n as u32 }
    /// The C5 offset of an S31 register, or None when it only reads back.
    fn map(off: u32) -> Option<u32> {
        match off {
            0x00..=0x2f => Some(off),                       // RX ch0..2 interrupts
            0x50..=0x7f => Some(off - 0x20),                // TX ch0..2 interrupts
            0x100..=0x3ff => {
                let (n, k) = ((off - 0x100) / 0x100, (off - 0x100) % 0x100);
                let (tx, k) = if k >= 0x80 { (true, k - 0x80) } else { (false, k) };
                let base = 0x70 + 0xc0 * n + if tx { 0x60 } else { 0 };
                match k {
                    0x00..=0x10 => Some(base + k),
                    0x14 => Some(if tx { 0x3b8 } else { 0x3ac } + 4 * n),
                    0x18..=0x20 => Some(base + k - 4),
                    0x28..=0x38 => Some(base + k - 8),
                    _ => None,
                }
            }
            _ => None,
        }
    }
    /// An S31 peripheral id as the model connects it.
    fn peri_in(v: u32) -> u32 { match v & 0x3f { 1..=4 => Self::i2s_peri(0), 5..=8 => Self::i2s_peri(1), Self::RMT => Self::RMT, 0x3f => 0x3f, _ => 0x3e } }
}
impl Device for S31AhbDma {
    fn read(&mut self, off: u32) -> u32 {
        match Self::map(off) {
            // PERI_SEL reads back what the S31 driver wrote
            Some(_) if off >= 0x100 && (off - 0x100) % 0x80 == 0x38 => self.ram.read(off),
            Some(o) => Device::read(&mut self.dma, o),
            None => self.ram.fallback_read(off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match Self::map(off) {
            Some(o) if off >= 0x100 && (off - 0x100) % 0x80 == 0x38 => { self.ram.write(off, v); Device::write(&mut self.dma, o, Self::peri_in(v)) }
            Some(o) => Device::write(&mut self.dma, o, v),
            None => { self.ram.fallback_write(off, v); WriteEffect::NONE }
        }
    }
    fn irq_sources(&self) -> u64 { Device::irq_sources(&self.dma) }
}

/// The 802.11 MAC (`DR_REG_WIFI_MAC_BASE` 0x2010_4000): the C6's model (`esp32c6::wifi::WifiMac`)
/// with the S31's registers from 0xCC0 on one word further than the C6's: the S31's library
/// (`HAL_MAC_ESP32AX_764`) drives the `hal_init` handshake at +0xDE0 (the C6's +0xDDC) and starts
/// transmit queue 0 at +0xD70 (the C6's +0xD6C), read off its polling loop and its writes. Where
/// the shift begins between the receive registers (the C6's, which the S31 fills as they are) and
/// the queues is a guess, as is the rest of the map.
#[derive(emu_snap::Snap)]
pub struct S31WifiMac { pub mac: esp32c6::wifi::WifiMac }
impl Default for S31WifiMac {
    fn default() -> Self { let mut mac = esp32c6::wifi::WifiMac::new(); mac.sram_high = 0x2F00_0000; S31WifiMac { mac } }
}
impl S31WifiMac {
    /// The C6 model's offset for an S31 offset. ESP-IDF v6.1's `libpp.a` for the S31 and for the C5
    /// (whose MAC this model serves unchanged) use the same functions on the same registers up to
    /// `+0xC98` (`mac_txrx_init`, `hal_mac_rx_get_last_dscr`, `hal_mac_interrupt_get_event`); from
    /// `+0xCA0` up to `+0xEB8` each sits one word further on the S31 (`dbg_read_rx_misc` 0xCA4 for
    /// 0xCA0, `hal_mac_clr_txq_state` 0xCB0/0xCB8 for 0xCAC/0xCB4, `hal_mac_get_txq_state`
    /// 0xCB4/0xCBC for 0xCB0/0xCB8, `hal_mac_txq_enable` 0xD70 - 16n for 0xD6C - 16n, `hal_init`
    /// 0xDE0 for 0xDDC, `hal_agreement_*_extra_softap_rx_ba` 0xEA4..0xEB8 for 0xEA0..0xEB4).
    /// **Guess**: that the word at `+0xC9C`, which neither library touches, is where the shift
    /// begins. Beyond `+0xEB8` the libraries diverge further (the transmit-result block, `wifi.rs`).
    fn map(off: u32) -> u32 { if (0xca0..0xf00).contains(&off) { off - 4 } else { off } }
}
impl Device for S31WifiMac {
    fn read(&mut self, off: u32) -> u32 { Device::read(&mut self.mac, Self::map(off)) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { Device::write(&mut self.mac, Self::map(off), v) }
    fn irq_sources(&self) -> u64 { Device::irq_sources(&self.mac) }
    fn debug(&mut self, on: bool) { Device::debug(&mut self.mac, on) }
}

/// LCD_CAM (0x2039_6000, `register/soc/lcd_cam_reg.h`), its LCD in RGB mode: the panel is refreshed
/// from the AXI DMA out-channel bound to LCD0 at the pixel clock (`lcd.rs`), and each frame's end
/// raises VSYNC_END (`LC_DMA_INT_RAW` bit 0, `LCD_LL_EVENT_VSYNC_END`). The S3's LCD with the
/// registers rearranged (ESP-IDF v6.1 `hal/lcd_ll.h` for the S31): LCD_RGB_MODE_EN is LCD_MISC bit
/// 3 (the S3's LCD_CTRL bit 31); the active and total heights are in LCD_RGB_VERTICAL (0x1C, 16
/// bits each, less one), the widths in LCD_RGB_HORIZONTAL (0x20); LCD_START is LCD_USER bit 27,
/// LCD_RESET bit 28 and LCD_UPDATE bit 21 (both clear themselves), and the bytes a pixel takes from
/// the DMA are LCD_BYTE_MODE + 1 (bits 20:19, `lcd_ll_set_dma_read_stride`). The pixel clock is
/// the LCD clock (`Peripherals::lcd_pclk_hz`) over LCD_CLKCNT_N + 1, or the LCD clock itself with
/// LCD_CLK_EQU_SYSCLK (LCD_CLOCK bits 5:0 and 6, `lcd_ll_set_pixel_clock_prescale`). The panel
/// starts a frame when LCD_START is written and runs on frame after frame (as with
/// LCD_NEXT_FRAME_EN, which ESP-IDF sets). Not modelled: i80 mode, the camera, the colour
/// converter, underruns; anything else reads back as written.
#[derive(emu_snap::Snap)]
pub struct S31LcdCam {
    pub ram: RegRam,
    pub int_raw: u32,
    pub int_ena: u32,
    /// the frame on the bus: CPU cycles since its start, bytes the panel took of it
    cycles: u64,
    taken: u64,
    pub fifo: std::collections::VecDeque<u8>,
    pub line: Vec<u8>,
    pub frames: u64,
}
impl Default for S31LcdCam { fn default() -> Self { Self::new() } }
impl S31LcdCam {
    /// What the panel takes at a time: a few µs of pixels
    pub const CHUNK: u64 = 512;
    pub fn new() -> Self { S31LcdCam { ram: RegRam::new(), int_raw: 0, int_ena: 0, cycles: 0, taken: 0, fifo: Default::default(), line: Vec::new(), frames: 0 } }
    pub(crate) fn user(&self) -> u32 { self.ram.read(0x14) }
    /// LCD_START with LCD_RGB_MODE_EN.
    pub fn rgb_running(&self) -> bool { self.user() & (1 << 27) != 0 && self.ram.read(0x18) & (1 << 3) != 0 }
    /// (active width, active height, bytes per pixel, CPU cycles per frame) at pixel clock `lcd_hz`
    /// before the LCD_CLOCK divider.
    pub fn geometry(&self, lcd_hz: f64) -> Option<(u32, u32, u32, u64)> {
        let (v, h, clock) = (self.ram.read(0x1c), self.ram.read(0x20), self.ram.read(0x00));
        let (va, vt, ha, ht) = ((v & 0xffff) + 1, (v >> 16) + 1, (h & 0xffff) + 1, (h >> 16) + 1);
        let bpp = ((self.user() >> 19) & 3) + 1;
        let pclk = if clock & (1 << 6) != 0 { lcd_hz } else { lcd_hz / ((clock & 0x3f) + 1) as f64 };
        if pclk < 1.0 { return None; }
        let frame_cycles = ((ht as u64 * vt as u64) as f64 * CPU_HZ as f64 / pclk) as u64;
        Some((ha, va, bpp, frame_cycles.max(1)))
    }
    /// Advance the frame by `cycles`; the bytes the panel takes now (0 until a chunk is due).
    /// Depends only on the time since the frame began, so it is additive.
    pub fn take_due(&mut self, cycles: u64, frame_bytes: u64, frame_cycles: u64) -> u64 {
        self.cycles += cycles;
        let target = (self.cycles as u128 * frame_bytes as u128 / frame_cycles as u128) as u64;
        let due = target.saturating_sub(self.taken);
        if due < Self::CHUNK { return 0; }
        self.taken += due;
        // a whole frame's time and bytes are behind: start the count again
        while self.cycles >= frame_cycles && self.taken >= frame_bytes { self.cycles -= frame_cycles; self.taken -= frame_bytes; }
        due
    }
    /// CPU cycles until the panel takes its next chunk.
    pub fn cycles_until_chunk(&self, frame_bytes: u64, frame_cycles: u64) -> u64 {
        let need = (self.taken + Self::CHUNK) as u128 * frame_cycles as u128;
        (need.div_ceil(frame_bytes.max(1) as u128) as u64).saturating_sub(self.cycles)
    }
    fn restart(&mut self) { self.cycles = 0; self.taken = 0; self.line.clear(); self.fifo.clear(); }
}
impl Device for S31LcdCam {
    fn read(&mut self, off: u32) -> u32 {
        match off { 0x64 => self.int_ena, 0x68 => self.int_raw, 0x6c => self.int_raw & self.int_ena, 0x00 | 0x14 | 0x18 | 0x1c | 0x20 => self.ram.read(off), _ => self.ram.fallback_read(off) }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off {
            0x14 => {
                let was = self.rgb_running();
                // LCD_UPDATE and LCD_RESET clear themselves; LCD_RESET stops the LCD
                self.ram.write(off, v & !(1 << 21 | 1 << 28));
                if v & (1 << 28) != 0 { self.ram.write(off, v & !(1 << 21 | 1 << 27 | 1 << 28)); self.restart(); }
                if !was && self.rgb_running() { self.restart(); }
            }
            0x18 => {
                let was = self.rgb_running();
                self.ram.write(off, v & !(1 << 27));
                if v & (1 << 27) != 0 { self.fifo.clear(); }                 // LCD_AFIFO_RESET
                if !was && self.rgb_running() { self.restart(); }
            }
            0x64 => self.int_ena = v,
            0x70 => self.int_raw &= !v,
            0x00 | 0x1c | 0x20 => self.ram.write(off, v),
            _ => self.ram.fallback_write(off, v),
        }
        WriteEffect::NONE
    }
    fn irq_sources(&self) -> u64 { (self.int_raw & self.int_ena != 0) as u64 }
}

/// The SAR ADC controller (0x2081_5000, `register/soc/adc_reg.h`), as far as a one-shot conversion
/// goes (`adc_oneshot_ll_start` / `_get_event` / `_get_raw_result` of ESP-IDF v6.1): SAR1_TRIGGER_START
/// (CTRL0 bit 1) or SAR2_TRIGGER_START (CTRL1 bit 1) finishes the conversion at once and raises
/// SAR1_DONE (INT_RAW bit 31) or SAR2_DONE (bit 30), which INT_CLR (0x70) clears. The result
/// (SAR1_DATA_STATUS 0x40, SAR2 0x44) reads 0: no pad voltage is modelled (a **guess** for what a
/// pad reads; the S31's raw codes fall as the voltage rises, so 0 is the top of the range: an idle
/// key ladder). Anything else reads back as written.
#[derive(emu_snap::Snap)]
pub struct S31Adc { ram: RegRam, int_raw: u32 }
impl Default for S31Adc { fn default() -> Self { S31Adc { ram: RegRam::new(), int_raw: 0 } } }
impl Device for S31Adc {
    fn read(&mut self, off: u32) -> u32 {
        match off { 0x40 | 0x44 => 0, 0x68 => self.int_raw, 0x6c => self.int_raw & self.ram.read(0x64), 0x00 | 0x04 | 0x64 => self.ram.read(off), _ => self.ram.fallback_read(off) }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off {
            0x00 | 0x04 => { if v & 2 != 0 { self.int_raw |= if off == 0 { 1 << 31 } else { 1 << 30 }; } self.ram.write(off, v & !2); }
            0x70 => self.int_raw &= !v,
            0x64 => self.ram.write(off, v),
            _ => self.ram.fallback_write(off, v),
        }
        WriteEffect::NONE
    }
}

/// A timer group at reset, clocked by the crystal.
fn timer_group() -> TimerGroup {
    let mut g = TimerGroup::with_wdt(2, (40, 80));
    for i in 0..2 { g.set_timer_clock(i, 40_000_000); }
    g
}

#[derive(emu_snap::Snap)]
pub struct Peripherals {
    /// a light sleep that powered the CPUs down has ended: core 0 is in reset for a round
    pub core0_reset: bool,
    /// the signals between the peripherals and the pads (`esp_periph::fabric`), and the I2S clocks on
    /// them
    pub fabric: Fabric,
    pub i2s_clocks: Clocks,
    /// PCNT, the pulse counters
    pub pcnt: [Pcnt; 2],
    pub uart: [Uart; 2],
    pub usb: UsbSerialJtag,
    /// USB OTG HS (`DR_REG_USB_OTGHS_BASE` 0x2030_0000) with no cable: the shared DWC2 model, so that
    /// the ROM's download mode, which starts it beside the other ports, finds its FIFOs flushed
    pub otg: esp_periph::Dwc2,
    pub systimer: Systimer,
    pub timg: [TimerGroup; 2],
    pub gpio_s31: S31Gpio,
    pub io_mux: RegRam,
    pub i2c: esp_periph::i2c::I2c,
    pub i2c1: esp_periph::i2c::I2c,
    pub i2s: [S31I2s; 2],
    /// the AHB DMA (`S31AhbDma`): I2S frames move through it
    pub ahb_dma: S31AhbDma,
    /// the modem's front end (MODEM_BASE 0x2010_0000): the C5's calibration handshakes
    /// (`esp32c5::modem`), the same block of the same IP generation
    pub modem: esp32c5::modem::Modem,
    /// the MAC's TSF, TBTT and TSF timers
    pub wifi_time: MacTimeBlock,
    pub wifi_mac: S31WifiMac,
    /// the HP analog I2C master in the modem block (0x2010_F800, `DR_REG_I2C_ANA_MST_BASE`), the
    /// C6's, through which the PHY reaches its RF registers (`phy_chip_i2c_readReg`, 0x2F82_9FFA)
    pub i2c_ana_mst: esp32c6::periph::AnaMst,
    pub efuse: Efuse,
    pub flash0: SpiMemC5,
    pub flash1: SpiMemC5,
    pub psram0: SpiMemC5,
    pub psram1: SpiMemC5,
    pub spi2: GpSpi,
    pub spi3: GpSpi,
    /// the AXI DMA (0x2034_8000, `esp32c5::periph::AxiDma`): GP-SPI2 and GP-SPI3 move their data through it
    pub axi_dma: esp32c5::periph::AxiDma,
    /// LCD_CAM's LCD in RGB mode (`S31LcdCam`), its pixels through the AXI DMA
    pub lcd_cam: S31LcdCam,
    /// the SAR ADC (`S31Adc`): one-shot conversions
    pub adc: S31Adc,
    /// the RMT (0x2035_5000): the S3's register map (`register/soc/rmt_reg.h`: CONF0 at 0x20, STATUS
    /// at 0x50, the interrupt words at 0x70, TX_LIM at 0xA0, the symbol memory `RMTMEM` at +0x800,
    /// 48 words per channel), so the S3's model (`esp_periph::Rmt`, four TX channels) as it is
    pub rmt: esp_periph::Rmt,
    /// the SD/MMC host (0x2034_2000, `register/soc/sdmmc_reg.h`: the P4's registers), whose two
    /// slots reach their cards through the IO MUX only (`write32`)
    pub sdmmc: esp_periph::sdmmc::Sdmmc,
    /// LEDC0 and LEDC1 (0x2039_2000, 0x2039_C000): each the P4's LEDC (`ledc_reg.h`: the same
    /// registers to LEDC_CONF at 0x170, 8 channels, 4 timers of 20 bits), channel 0's output
    /// matrix signal 126 and 230 (`LEDCn_LS_SIG_OUT_PAD_OUT0_IDX`); their clocks are
    /// HP_SYS_CLKRST's (`ledc_clocks`)
    pub ledc: [Ledc; 2],
    pub aes: Aes,
    pub sha: Sha,
    pub rsa: Rsa,
    pub ecc: esp_periph::ecc::Ecc,
    pub intmtx: IntMatrix,
    pub hp_sys: HpSys,
    pub clkrst: ClkRst,
    pub lp: LpAon,
    /// REGDMA (`esp_periph::regdma`)
    pub pau: esp_periph::regdma::Pau,
    /// sleep and wake-up (`esp_periph::pmu`)
    pub pmu: esp_periph::pmu::Pmu,
    /// UARTs that received during the sleep, as wake-up sources
    pub pmu_events: u32,
    pub rng: Rng,
    /// the analog I2C master (`LP_I2C_ANA_MST`, 0x2081_3000): the C6's register layout
    pub ana_mst: esp32c6::periph::AnaMst,
    /// the temperature sensor (`TSENS`, 0x2081_8000), the P4's block
    pub tsens: esp_periph::sar_adc::Tsens,
    pub clic: [Clic; 2],
    pub clint: [Clint; 2],
    pub cache: Cache,
    /// trace, bus monitor, memory monitors (0x2D00_0000..0x2D00_5000)
    pub debug_blocks: RegRam,
    pub misc: Misc,
    pub spi_exec: bool,
    clock: ClockTree<4>,
    last_status: [u32; 4],
}

device_set! { Peripherals; inline always; clock: (clock) CPU_HZ, [(ClockDomain::Systimer, 20), (ClockDomain::Apb, 4), (ClockDomain::RtcSlow, 2133), (ClockDomain::Cpu, 1)];
    0x389 "PCNT0" (pcnt[0]) => [114];
    0x39d "PCNT1" (pcnt[1]) => [115];
    0x385 "I2C0" (i2c) => [src::I2C0];
    0x343 "AHB_DMA" (ahb_dma) => [src::AHB_DMA_OUT0, src::AHB_DMA_OUT0 + 1, src::AHB_DMA_OUT0 + 2, NO_SOURCE, NO_SOURCE, src::AHB_DMA_IN0, src::AHB_DMA_IN0 + 1, src::AHB_DMA_IN0 + 2, NO_SOURCE, NO_SOURCE];
    0x100 "MODEM0" (modem) => [];
    // the PHY's `phy_wait_i2c_sdm_stable` (mask ROM, 0x2F82_3E76) counts µs on the free-running
    // counter at the start of this block too, and gives up on the modulator after 0x270F
    0x10d "WIFI_TIME" (wifi_time) delta -0x800 @ 0x800..=0xfff => [src::WIFI_PWR];
    0x104 "WIFI_MAC" (wifi_mac) => [src::WIFI_MAC];
    0x10f "I2C_ANA_MST" (i2c_ana_mst) delta -0x800 @ 0x800..=0xfff => [];
    0x387 "I2S0" (i2s[0]) => [src::I2S0];
    0x388 "I2S1" (i2s[1]) => [src::I2S0 + 1];
    0x386 "I2C1" (i2c1) => [src::I2C1];
    0x38a "UART0" (uart[0]) => [src::UART0];
    0x38b "UART1" (uart[1]) => [src::UART1];
    0x38f "SPI2" (spi2) => [src::SPI2];
    0x390 "SPI3" (spi3) => [src::SPI3];
    0x348 "AXI_DMA" (axi_dma) => [src::AXI_DMA_OUT0, src::AXI_DMA_OUT0 + 1, src::AXI_DMA_OUT0 + 2, NO_SOURCE, NO_SOURCE, src::AXI_DMA_IN0, src::AXI_DMA_IN0 + 1, src::AXI_DMA_IN0 + 2, NO_SOURCE, NO_SOURCE];
    0x396 "LCD_CAM" (lcd_cam) => [src::LCD_CAM];
    0x355 "RMT" (rmt) => [src::RMT];
    0x342 "SDMMC" (sdmmc) => [src::SDIO_HOST];
    0x392 "LEDC0" (ledc[0]) => [src::LEDC0];
    0x39c "LEDC1" (ledc[1]) => [src::LEDC0 + 1];
    0x300 "USB_OTGHS" (otg) => [src::USB_OTGHS];
    0x301 "USB_OTGHS" alias (otg) delta 0x1000 => [];
    0x302 "USB_OTGHS" alias (otg) delta 0x2000 => [];
    0x303 "USB_OTGHS" alias (otg) delta 0x3000 => [];
    0x304 "USB_OTGHS" alias (otg) delta 0x4000 => [];
    0x391 "USB_SERIAL_JTAG" (usb) => [src::USB_DEVICE];
    0x399 "SYSTIMER" (systimer) => [src::SYSTIMER_T0, src::SYSTIMER_T1, src::SYSTIMER_T2];
    0x500 "FLASH_SPI0" (flash0) => [];
    0x501 "FLASH_SPI1" (flash1) => [];
    0x502 "PSRAM_MSPI0" (psram0) => [];
    0x503 "PSRAM_MSPI1" (psram1) => [];
    0x508 "AES" (aes) => [55];
    0x509 "SHA" (sha) => [];
    0x50a "RSA" (rsa) => [54];
    0x50b "ECC" (ecc) => [57];
    // T1 and WDT follow T0 as on the P4 (ESP-IDF's S31 interrupts.h is not public; guess from the gap to TG1_T0)
    0x580 "TIMG0" (timg[0]) => [src::TG0_T0, src::TG0_T0 + 1, src::TG0_T0 + 2];
    0x581 "TIMG1" (timg[1]) => [src::TG1_T0, src::TG1_T0 + 1, src::TG1_T0 + 2];
    0x582 "IO_MUX" (io_mux) => [];
    0x583 "GPIO" (gpio_s31) => [src::GPIO, src::GPIO + 1, src::GPIO + 2, src::GPIO + 3];
    0x585 "INTMTX" (intmtx) => [];
    0x586 "HP_SYS" (hp_sys) => [src::FROM_CPU0, src::FROM_CPU0 + 1, src::FROM_CPU0 + 2, src::FROM_CPU0 + 3];
    0x587 "HP_SYS_CLKRST" (clkrst) => [];
    0x700 "LP_SYS" (lp) => [];
    // its interrupts (137, 141) are beyond the sources modelled
    0x341 "PAU" (pau) => [116];
    0x704 "PMU" (pmu) => [];
    0x701 "LP_AONCLKRST" alias (lp) delta 0x1000 => [];
    0x800 "RTC_TIMER" alias (lp) delta 0x10_0000 => [];
    0x801 "RTC_WDT" alias (lp) delta 0x10_1000 => [];
    0x813 "LP_I2C_ANA_MST" (ana_mst) => [];
    0x818 "TSENS" (tsens) => [];
    // SW_CRC_RANDOM_DATA and its synchronized copy, which ESP-IDF reads (`WDEV_RND_REG`), and the
    // conditioned output SW_RANDOM_DATA; the block's other registers read back. SW_DATA_VALID
    // stays 0: its health tests and the request for a conditioned word are not modelled.
    0x814 "TRNG" (rng) @ 0x44..=0x4b => [];
    0x814 "TRNG_SW" alias (rng) @ 0x3c..=0x3f => [];
    0x815 "ADC" (adc) => [];
    0x715 "EFUSE" (efuse) => [];
}

impl DeviceSet for Peripherals {
    const BASE: u32 = PERIPH_BASE;
    fn regspec() -> &'static [esp_periph::regcheck::RegSpec] { esp_periph::regspec!("regspec.txt") }
    fn block_name(block: u32) -> &'static str { Peripherals::block_name(block) }
    fn misc(&self) -> &Misc { &self.misc }
    fn misc_mut(&mut self) -> &mut Misc { &mut self.misc }
    fn pre_access(&mut self, block: u32, off: u32, write: bool) {
        if block == 0x583 && !write && matches!(off, 0x64 | 0x68) { self.show_signals(); }                   // GPIO_IN, IN1
        if block == 0x814 { self.rng.now = self.clock.cycles() as u32; }
    }
}

/// The PCNTs' inputs: `PCNT0_SIG_CH0_IN0_IDX` and on, by channel and then by unit.
const PCNT0_INPUTS: &[(u32, u32, u32)] = &[(63, 4, 32), (141, 1, 0), (145, 1, 1), (149, 1, 2), (153, 1, 3), (142, 1, 4), (146, 1, 5), (150, 1, 6), (154, 1, 7), (143, 1, 8), (147, 1, 9), (151, 1, 10), (155, 1, 11), (144, 1, 12), (148, 1, 13), (152, 1, 14), (156, 1, 15)];
const PCNT1_INPUTS: &[(u32, u32, u32)] = &[(37, 4, 32), (204, 1, 0), (208, 1, 1), (72, 1, 2), (76, 1, 3), (205, 1, 4), (209, 1, 5), (73, 1, 6), (77, 1, 7), (206, 1, 8), (210, 1, 9), (74, 1, 10), (78, 1, 11), (207, 1, 12), (211, 1, 13), (75, 1, 14), (79, 1, 15)];

impl Peripherals {
    pub fn new(mac: [u8; 6]) -> Self {
        Peripherals {
            core0_reset: false,
            fabric: Fabric::new(CPU_HZ, (251, 5)), i2s_clocks: Clocks::new(12, CPU_HZ), pcnt: [Pcnt::new(4, 4).with_conf3(), Pcnt::new(4, 4).with_conf3()],
            uart: [Uart::new(UartLayout::C6), Uart::new(UartLayout::C6)], usb: UsbSerialJtag::new(CPU_HZ).with_line_registers(),
            // usb_otghs_reg.h's reset values
            otg: esp_periph::Dwc2::with_ids([0x4f54_430a, 0, 0x239f_fed2, 0x0380_46e8, 0xde11_aa30]), systimer: Systimer::new(),
            timg: [timer_group(), timer_group()], gpio_s31: S31Gpio::new(), io_mux: RegRam::new(),
            i2c: esp_periph::i2c::I2c::new().with_bus_time(40_000_000), i2c1: esp_periph::i2c::I2c::new().with_bus_time(40_000_000),
            i2s: [S31I2s::new(), S31I2s::new()], ahb_dma: S31AhbDma::new(), modem: esp32c5::modem::Modem::new(), wifi_time: MacTimeBlock::new(&esp_periph::mac_time::S31, CPU_HZ), wifi_mac: S31WifiMac::default(), tsens: Default::default(), i2c_ana_mst: Default::default(), efuse: efuse(mac),
            flash0: SpiMemC5(SpiMem::new(false)), flash1: SpiMemC5(SpiMem::new(true)),
            psram0: SpiMemC5(SpiMem::new(false)), psram1: SpiMemC5(SpiMem { psram_mr: esp_periph::spi_mem::MR_S31, ..SpiMem::new(true) }),
            spi2: GpSpi::new(), spi3: GpSpi::new(), axi_dma: esp32c5::periph::AxiDma::new(), lcd_cam: S31LcdCam::new(), adc: S31Adc::default(), rmt: esp_periph::Rmt::new(CPU_HZ), sdmmc: esp_periph::sdmmc::Sdmmc::new(), ledc: [Self::ledc(0), Self::ledc(1)], aes: Aes::new(), sha: Sha::new(), rsa: Rsa::new(), ecc: esp_periph::ecc::Ecc::new(esp_periph::ecc::ECC_C5), intmtx: IntMatrix::new(), hp_sys: HpSys::new(), clkrst: ClkRst::new(), lp: LpAon::new(), pmu: esp_periph::pmu::Pmu::new(esp_periph::pmu::PMU_S31), pau: esp_periph::regdma::Pau::new(esp_periph::regdma::PAU_C5), pmu_events: 0, rng: Rng::new(), ana_mst: esp32c6::periph::AnaMst::new(),
            clic: [Clic::new(3), Clic::new(3)], clint: Default::default(), cache: Cache::new(), debug_blocks: RegRam::new(),
            misc: Misc::new(), spi_exec: false, clock: Self::new_clock(), last_status: [0; 4],
        }
    }

    pub fn block_name(block: u32) -> &'static str {
        match block {
            0x300..=0x33f => "USB_OTGHS", 0x341 => "PAU", 0x342 => "SDMMC", 0x343 => "AHB_DMA", 0x344 => "JPEG", 0x345 => "PPA",
            0x346 | 0x347 => "DMA2D", 0x348 => "AXI_DMA", 0x350..=0x353 => "GMAC", 0x354 => "PVT", 0x355 => "RMT", 0x356 => "BITSCRAMBLER",
            0x357 => "ASRC", 0x359 => "CNNT_SYS", 0x381..=0x384 => "MCPWM", 0x385 => "I2C0", 0x386 => "I2C1", 0x387 => "I2S0",
            0x388 => "I2S1", 0x389 => "PCNT0", 0x38a => "UART0", 0x38b => "UART1", 0x38c => "UART2", 0x38d => "UART3",
            0x38e => "PARL_IO", 0x38f => "SPI2", 0x390 => "SPI3", 0x391 => "USB_SERIAL_JTAG", 0x392 => "LEDC0", 0x393 => "SOC_ETM",
            0x394 | 0x395 => "TWAIFD", 0x396 => "LCD_CAM", 0x398 => "UHCI0", 0x399 => "SYSTIMER", 0x39a => "ZERO_DET",
            0x39b => "CORDIC", 0x39c => "LEDC1", 0x39d => "PCNT1", 0x500 => "FLASH_SPI0", 0x501 => "FLASH_SPI1",
            0x502 => "PSRAM_MSPI0", 0x503 => "PSRAM_MSPI1", 0x504 => "TEE/APM", 0x505 => "HP_PERI0_PMS", 0x506 => "KEYMNG",
            0x508 => "AES", 0x509 => "SHA", 0x50a => "RSA", 0x50b => "ECC", 0x50c => "DS", 0x50d => "HMAC", 0x50e => "ECDSA",
            0x50f => "RMA", 0x510 => "ICM_SYS", 0x511 => "AXI_PERF_MON", 0x580 => "TIMG0", 0x581 => "TIMG1", 0x582 => "IO_MUX",
            0x583 => "GPIO", 0x584 => "IOMUX_MSPI_PIN", 0x585 => "INTMTX", 0x586 => "HP_SYS", 0x587 => "HP_SYS_CLKRST",
            0x588 => "CNNT_IO_MUX", 0x589 => "HP_ALIVE_SYS", 0x58a => "HP_PERI1_PMS", 0x700 => "LP_SYS", 0x701 => "LP_AONCLKRST",
            0x702 => "LP_ANA", 0x703 => "HUK", 0x704 => "PMU", 0x705 => "TOUCH_AON", 0x706 => "LP_PERI_PMS/LP_TEE/LP_APM",
            0x710 => "LP_PERICLKRST", 0x712 => "LP_IO_MUX", 0x713 => "LP_GPIO", 0x714 => "LP_INTR", 0x715 => "EFUSE",
            0x800 => "RTC_TIMER", 0x801 => "RTC_WDT", 0x802 | 0x803 => "RTCLOCKCALI", 0x804 => "LP_PWR", 0x805 => "LP_ADI",
            0x810 => "LP_UART", 0x811 => "LP_I2C", 0x812 => "LP_SPI", 0x813 => "LP_I2C_ANA_MST", 0x814 => "TRNG", 0x815 => "ADC",
            0x816 => "TOUCH_SENS", 0x817 => "LP_MAILBOX", 0x818 => "TSENS", 0x819 => "LP_AHB_PDMA", 0x81a => "LP_DAC",
            _ => "?",
        }
    }

    /// Core `n` is stalled by software: PMU_CPU_SW_STALL (0x1ec) holds 0x86 for it (core 0 [31:24],
    /// core 1 [23:16], `cpu_utility_ll_stall_cpu`); HP_SYSTEM_CPU_CORESTALLED_ST (0x64) shows it.
    pub fn stalled(&self, n: usize) -> bool { self.pmu.reg(self.pmu.layout.stall) >> (24 - 8 * n) & 0xff == 0x86 }

    pub fn read32(&mut self, addr: u32) -> u32 {
        if addr == 0x2058_6064 { return self.stalled(0) as u32 | (self.stalled(1) as u32) << 1; }
        // SDHOST CDETECT: the card detect inputs SD_CARD_DETECT_N_1/2_PAD_IN (126/127,
        // `gpio_sig_map.h`) as the GPIO matrix routes them
        if addr == 0x2034_2050 { for s in 0..2 { self.sdmmc.card_detect_n[s] = self.gpio_s31.signal_in(126 + s); } }
        mmio::read32(self, addr)
    }
    /// A register write that may change where the signals go, or a level.
    fn signals_written(&mut self, addr: u32, v: u32) {
        let addr = addr.wrapping_sub(PERIPH_BASE);
        let off = addr & 0xfff;
        match addr >> 12 {
            0x583 => if off >= 0xf4 {
                self.fabric.dirty = true;
                self.uart_pads().route();
            }
            0x582 => if let Some(pin) = off.checked_sub(0x0).map(|o| o / 4).filter(|&n| n < 62) {
                self.gpio_s31.g.set_pad(pin as u8, v);
                self.gpio_s31.g.set_input_enable(pin as u8, v & 1 << 9 != 0);              // FUN_IE
            }
            0x355 | 0x389 | 0x39d => self.fabric.dirty = true,
            0x587 => { self.fabric.dirty = true; self.i2s_clocked(); self.uart_clocks(); }
            0x38a | 0x38b if off == 0x20 => self.fabric.dirty = true,          // CONF0.AUTOBAUD_EN
            0x387 | 0x388 => self.i2s_clocked(),
            0x392 | 0x39c => {}
            _ => return,
        }
        self.settle_signals();
    }
    /// The clocks the I2S units put out now. MCLK is not modelled.
    fn i2s_clocked(&mut self) {
        for (unit, tx, bck, ws) in [(&self.i2s[0].i2s, true, 25, 27), (&self.i2s[0].i2s, false, 29, 30), (&self.i2s[1].i2s, true, 31, 33), (&self.i2s[1].i2s, false, 35, 36)] {
            let hz = unit.side(tx).clocks_hz(if tx { unit.tx_running() } else { unit.rx_running() });
            self.i2s_clocks.set_hz(bck - 25, hz.0);
            self.i2s_clocks.set_hz(ws - 25, hz.1);
        }
    }
    /// The UARTs' source clocks.
    fn uart_clocks(&mut self) {
        for n in 0..2 {
            let hz = {
            // UARTn_CTRL0: CLK_SRC_SEL 6:5, SCLK_DIV_NUM 15:8, _NUMERATOR 23:16, _DENOMINATOR 31:24
            let c = self.clkrst.read(0x88 + 4 * n as u32);
            esp_soc::cpu_clock::divided([40_000_000, 17_500_000, 80_000_000, 0][(c >> 5 & 3) as usize], (c >> 8 & 0xff) + 1, c >> 16 & 0xff, c >> 24)
        };
            self.uart[n].set_source(hz, CPU_HZ, 20);
        }
    }
    /// The UARTs as the pads connect them.
    fn uart_pads(&mut self) -> UartPads<'_, 2> {
        let [uart0, uart1] = &mut self.uart;
        UartPads { uarts: [uart0, uart1], gpio: &self.gpio_s31.g, signals: [10, 13] }
    }
    /// Let the signals between the peripherals and the pads follow what happened up to now.
    #[inline]
    fn settle_signals(&mut self) {
        if self.fabric.watched() { self.settle_fabric(); } else { self.gpio_s31.g.input_changes.clear(); }
    }
    /// The pads as a read finds them: signals nobody follows are only brought up to date here.
    #[inline]
    fn show_signals(&mut self) { if self.fabric.active() && !self.fabric.watched() { self.settle_fabric(); } }
    #[inline(never)]
    fn settle_fabric(&mut self) {
        let Peripherals { fabric, gpio_s31: S31Gpio { g: gpio, .. }, ledc: [ledc0, ledc1], i2s_clocks, rmt, pcnt: [pcnt0, pcnt1], uart: [uart0, uart1], clock, .. } = self;
        // (`soc/gpio_sig_map.h`)
        fabric.settle(gpio, &mut [
            Part { outputs: (126, 8), inputs: &[], device: ledc0 },
            Part { outputs: (230, 8), inputs: &[], device: ledc1 },
            Part { outputs: (246, 4), inputs: &[(246, 4, 0)], device: rmt },
            Part { outputs: (25, 12), inputs: &[], device: i2s_clocks },
            Part { outputs: (0, 0), inputs: PCNT0_INPUTS, device: pcnt0 },
            Part { outputs: (0, 0), inputs: PCNT1_INPUTS, device: pcnt1 },
            Part { outputs: (10, 1), inputs: &[(10, 1, 0)], device: uart0 },
            Part { outputs: (13, 1), inputs: &[(13, 1, 0)], device: uart1 },
        ], clock.cycles());
    }

    pub fn write32(&mut self, addr: u32, v: u32) {
        self.write_register(addr, v);
        self.signals_written(addr, v);
    }

    fn write_register(&mut self, addr: u32, v: u32) {
        // SDHOST CMD.START: slot 0 is on GPIO 24, 25, 20 to 23 as IO MUX function 0, slot 1 on
        // GPIO 39, 40, 35 to 38 as function 4; no signal of the matrix carries a card's lines
        // (IDF `esp_hal_sd/esp32s31/include/soc/sdmmc_pins.h`, `sdmmc_periph.c`)
        if addr == 0x2034_202c && v & (1 << 31) != 0 {
            let func = |p: &Self, pin: u32| (p.io_mux.read(4 * pin) >> 12) & 7;
            let on = [(24, 25, 0), (39, 40, 4)].map(|(clk, cmd, f)| func(self, clk) == f && func(self, cmd) == f);
            self.sdmmc.route(|p| match (p.clk, p.cmd) { (24, 25) if on[0] => Some(0), (39, 40) if on[1] => Some(1), _ => None });
        }
        // I2Cn CTR.TRANS_START (bit 5), before the command list runs: the controller drives the
        // pads whose GPIO_FUNCn_OUT_SEL_CFG (0xAF4 + 4n) selects its SCL and SDA signals, 68/69
        // for I2C0 and 70/71 for I2C1 (`include/soc/gpio_sig_map.h`, `register/soc/gpio_reg.h`)
        if (addr == 0x2038_5004 || addr == 0x2038_6004) && v & (1 << 5) != 0 {
            let base = if addr == 0x2038_5004 { 68 } else { 70 };
            let pad = |p: &mut Self, sig: u32| (0..63u8).find(|&n| Device::read(&mut p.gpio_s31, 0xaf4 + 4 * n as u32) & 0x1ff == sig);
            let (scl, sda) = (pad(self, base), pad(self, base + 1));
            let i2c = if addr == 0x2038_5004 { &mut self.i2c } else { &mut self.i2c1 };
            if i2c.has_pinned_devices() { i2c.set_pins(sda.zip(scl)); }
        }
        if mmio::write32(self, addr, v).contains(WriteEffect::SPI_EXEC) { self.spi_exec = true; }
        if addr == 0x2058_7148 { self.ledc_clocks(v); }
        if addr == 0x2058_70BC { self.rmt.set_hp_clock(v); }     // RMT_CTRL0
        if (0x2058_7114..=0x2058_711c).contains(&addr) { self.timer_group_clocks(); }
        // HP_SYS_CLKRST_I2Sn_{RX,TX}_CTRL0 and _DIV_CTRL0 (0xE8..0xF4 for I2S0, 0xFC..0x108 for I2S1,
        // `hp_sys_clkrst_reg.h`): clock enable [0], source [2:1] (0 XTAL, 1 APLL, 2 RC_FAST, 3
        // external, `esp32s31/include/hal/i2s_ll.h`), divider N [10:3]; X [8:0], Y [17:9], Z [26:18],
        // YN1 [27]. The S3's model reads CLKM_CONF (DIV_NUM [7:0], ACTIVE 26, SEL [28:27]: 0 XTAL)
        // at 0x30/0x34 and DIV_CONF (z, y, x, yn1) at 0x38/0x3C of its own block, which the S31
        // uses for other registers, so they are written to the model directly.
        // The APLL's coefficients are LP_AONCLKRST_APLL_DIV (0x50, OUT_DIV [7:3]) and _APLL_SDM (0x64)
        // (`clk_ll_apll_set_config`, `esp_hal_clock/esp32s31` of v6.1).
        if (0x2058_70e8..=0x2058_7108).contains(&addr) || matches!(addr, 0x2070_1050 | 0x2070_1064) {
            let r = |p: &mut Self, o: u32| Device::read(&mut p.clkrst, o);
            let (div, sdm) = (Device::read(&mut self.lp, 0x1050), Device::read(&mut self.lp, 0x1064));
            let apll = esp_periph::regi2c::apll_hz(40_000_000, (div >> 3) & 0x1f, sdm & 0x3f_ffff);
            for (port, base) in [(0usize, 0xe8u32), (1, 0xfc)] {
                let (rx, rxd, tx, txd) = (r(self, base), r(self, base + 4), r(self, base + 8), r(self, base + 12));
                let sel = |c: u32| match (c >> 1) & 3 { 0 => 0, _ => 3 };
                self.i2s[port].i2s.apll_hz = if [rx, tx].iter().any(|c| (c >> 1) & 3 == 1) { apll } else { 0 };
                let clkm = |c: u32| ((c >> 3) & 0xff) | (c & 1) << 26 | sel(c) << 27;
                let div = |d: u32| ((d >> 18) & 0x1ff) | ((d >> 9) & 0x1ff) << 9 | (d & 0x1ff) << 18 | ((d >> 27) & 1) << 27;
                for (o, w) in [(0x30, clkm(rx)), (0x34, clkm(tx)), (0x38, div(rxd)), (0x3c, div(txd))] { Device::write(&mut self.i2s[port].i2s, o, w); }
            }
        }
    }

    pub fn tick(&mut self, cycles: u64) {
        self.core0_reset = false;                            // the machine has seen it
        if self.pmu.busy() { return self.sleep_tick(cycles); }
        Dispatch::tick(self, cycles);
        self.take_wdt_resets();
        self.uart_pads().deliver();
        self.i2s_clocks.tick(cycles);
        if self.fabric.watched() || !self.gpio_s31.g.input_changes.is_empty() { self.settle_signals(); }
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
        if esp_periph::pmu::gpio_wakes(&self.gpio_s31.g) { active |= l.gpio; }
        if Dispatch::source_status(self)[3] & 1 << (src::WIFI_MAC - 96) != 0 { active |= l.wifi; }
        let deep = self.pmu.step(active);
        if std::mem::take(&mut self.pmu.cpus_lost) {
            // the ROM goes to the wake stub, ESP-IDF's `rv_core_critical_regs_restore`, on this cause;
            // core 0 lets core 1 follow (HPCORE1_CTRL0)
            self.lp.reset_cause = if self.pmu.reg(l.dig_power) >> 31 != 0 { esp_periph::pmu::RST_DEEPSLEEP } else { esp_periph::pmu::RST_CPU_PWR_DOWN };
            self.core0_reset = true;
            let v = self.clkrst.ram.read(0x20);
            self.clkrst.ram.write(0x20, v | 1 << 2);
        }
        if deep && !self.lp.sw_reset { self.lp.sw_reset = true; self.lp.reset_cause = esp_periph::pmu::RST_DEEPSLEEP; }
    }
    /// Something arrived at UART `n`: its edges wake a sleeping chip.
    pub fn uart_wakes(&mut self, n: usize) { if self.pmu.busy() && n < 2 { self.pmu_events |= self.pmu.layout.uart[n]; } }
    /// HP_SYS_CLKRST_TIMERGRPn_CTRL0 (0x114, 0x11C): from bit 3 for T0, T1 and the watchdog the source
    /// [1:0] (0 XTAL, 1 RC_FAST, 2 PLL_F80M, `esp_hal_timg/esp32s31/include/hal/timer_ll.h`) and the
    /// enable 2. TIMERGRP0_TGRT_CTRL0 (0x118): the clock the calibration measures [4:1], numbered by
    /// `soc_clk_freq_calculation_src_t` (`soc/clk_tree_defs.h`), and its divider - 1 [20:5].
    fn timer_group_clocks(&mut self) {
        let hz = |c: u32| if c & 4 == 0 { 0 } else { match c & 3 { 0 => 40_000_000, 1 => 17_500_000, 2 => 80_000_000, _ => 0 } };
        let cal = self.clkrst.ram.read(0x118);
        let measured = match cal >> 1 & 0xf {
            0 => 500_000_000, 1 => 480_000_000, 2 | 12 | 13 => CPU_HZ, 4 | 6 => 100_000_000, 5 | 10 => 40_000_000,
            7 => esp_periph::timg::RC_FAST_HZ, 8 => esp_periph::RTC_SLOW_HZ,
            _ => 0,                          // the audio PLL, the 32 kHz crystal and the UART0 pad's clock
        } / u64::from((cal >> 5 & 0xffff) + 1);
        for (n, off) in [(0usize, 0x114), (1, 0x11c)] {
            let c = self.clkrst.ram.read(off) >> 3;
            let g = &mut self.timg[n];
            g.set_timer_clock(0, hz(c));
            g.set_timer_clock(1, hz(c >> 3));
            g.set_wdt_clock(hz(c >> 6));
            g.cal_hz = [measured; 4];
        }
    }
    /// LEDC `n` at reset: it counts in the bus's APB ticks (a quarter of the CPU clock).
    fn ledc(n: usize) -> Ledc { let mut l = Ledc::new(LedcLayout::P4).with_signal_base([126, 230][n]); l.tick_hz = CPU_HZ / 4; l }
    /// The LEDCs' clocks from HP_SYS_CLKRST_LEDC_CTRL0 (0x148): LEDC0's reset 1, source [4:3]
    /// and enable 5, LEDC1's at 7, [10:9] and 11; source 0 XTAL, 1 RC_FAST, 2 the PLL's 80 MHz
    /// (`hp_sys_clkrst_reg.h`; `ledc_ll_set_slow_clk_sel`). A reset bit written set resets the
    /// block.
    fn ledc_clocks(&mut self, written: u32) {
        let c = Device::read(&mut self.clkrst, 0x148);
        for (n, at) in [(0usize, 0u32), (1, 6)] {
            if written & (1 << (at + 1)) != 0 { self.ledc[n] = Self::ledc(n); }
            self.ledc[n].external_clock_hz = if c & (1 << (at + 5)) == 0 { 0 } else { match (c >> (at + 3)) & 3 { 0 => 40_000_000, 1 => 17_500_000, 2 => 80_000_000, _ => 0 } };
        }
    }
    /// The PWM signal on `pin`: an LEDC channel's (`Soc::pwm_output`).
    pub fn pwm_output(&self, pin: u8) -> Option<(f64, u32)> { self.ledc.iter().find_map(|l| l.output(&self.gpio_s31.g, pin)) }
    /// A timer group's watchdog that reset the chip: the reset the SoC takes next.
    fn take_wdt_resets(&mut self) {
        for g in 0..2 {
            if let Some(system) = self.timg[g].wdt_reset.take() {
                if !self.lp.sw_reset { self.lp.sw_reset = true; // CORE_MWDT0 and 1, but one CPU_MWDT for both groups (`soc/reset_reasons.h`)
                    self.lp.reset_cause = esp_periph::mwdt::reset_cause(if system { g } else { 0 }, system); }
            }
        }
    }

    /// The LCD clock, Hz (`HP_SYS_CLKRST_LCDCAM_LCD_CTRL0` 0x150, `lcd_ll_select_clk_src` and
    /// `lcd_ll_set_group_clock_coeff` of ESP-IDF v6.1): source 0 XTAL (40 MHz), 1 PLL_F160M, 2 the
    /// APLL (taken at 160 MHz: its frequency is not modelled here), 3 off; over N + 1 (bits 10:3)
    /// plus numerator (18:11) over denominator (26:19).
    pub fn lcd_clock_hz(&self) -> f64 {
        let v = self.clkrst.ram.read(0x150);
        let src = match v & 3 { 0 => 40e6, 1 | 2 => 160e6, _ => return 0.0 };
        let (n, b, a) = (((v >> 3) & 0xff) + 1, (v >> 11) & 0xff, (v >> 19) & 0xff);
        src / (n as f64 + if a != 0 { b as f64 / a as f64 } else { 0.0 })
    }
    /// CPU cycles until LCD_CAM's panel takes its next chunk, `pending` cycles of device time
    /// still to be delivered; None while the RGB mode does not run.
    pub fn lcd_deadline(&self, pending: u64) -> Option<u64> {
        let lcd = &self.lcd_cam;
        if !lcd.rgb_running() { return None; }
        let (ha, va, bpp, frame_cycles) = lcd.geometry(self.lcd_clock_hz())?;
        Some(lcd.cycles_until_chunk((ha * va * bpp) as u64, frame_cycles).saturating_sub(pending))
    }
    pub fn cycles_until_timer(&self) -> u32 {
        let clocks = self.i2s_clocks.until_ps().map_or(u32::MAX, |ps| (ps as u128 * CPU_HZ as u128 / 1_000_000_000_000).clamp(1, u32::MAX as u128) as u32);
        Dispatch::cycles_until_deadline(self).min(clocks)
    }

    /// Re-derive both CLICs' external lines from the sources.
    pub fn refresh_lines(&mut self) -> bool {
        let st = Dispatch::source_status(self);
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
        lp.write(0x103c, 1 << 20);
        assert_eq!((lp.sw_reset, lp.reset_cause), (true, RST_SW_CPU));
        assert_eq!(lp.read(0x103c) & 1 << 20, 0, "the bit is a strobe");
    }
    /// What `gpio_ll_get_intr_status` and `gpio_ll_clear_intr_status` of ESP-IDF v6.1 use.
    #[test]
    fn a_gpio_interrupt_reports_its_pin_and_is_cleared() {
        let mut g = S31Gpio::new();
        for (pin, status, clear) in [(5u8, 0xa4, 0x7c), (40, 0xb4, 0x88)] {
            g.write(0xf4 + 4 * pin as u32, 1 << 13 | 1 << 7);       // INTR0, rising edge
            g.g.set_input(pin, false);
            g.g.set_input(pin, true);
            assert_eq!((g.read(status), g.g.irq()), (1 << (pin % 32), true));
            g.write(clear, 1 << (pin % 32));
            assert_eq!((g.read(status), g.g.irq()), (0, false));
        }
    }
    /// INT_ENA's bits 13 to 16 pick GPIO_INT_0 to 3, a source each; esp-hal gives core 1 the second.
    #[test]
    fn a_pins_enable_bit_picks_the_interrupt() {
        let mut g = S31Gpio::new();
        g.g.set_input(40, true);
        for n in 0..4 {
            g.write(0xf4 + 4 * 40, 1 << (13 + n) | 5 << 7);         // high level
            assert_eq!(g.irq_sources(), 1 << n);
            for m in 0..4 { assert_eq!((g.read(0xa4 + 4 * m), g.read(0xb4 + 4 * m)), (0, if m == n { 1 << 8 } else { 0 })); }
        }
    }
    #[test]
    fn the_rmt_reaches_its_dma_channel() {
        assert_eq!(S31AhbDma::peri_in(10), S31AhbDma::RMT);
        assert!((0..2).all(|n| S31AhbDma::i2s_peri(n) != S31AhbDma::RMT));
    }
    #[test]
    fn the_mac_registers_of_the_s31_library_reach_the_c5_model() {
        // hal_mac_rx_get_last_dscr, hal_mac_interrupt_get_event, mac_txrx_init: unchanged
        for off in [0x08c, 0xc48, 0xc70, 0xc98] { assert_eq!(S31WifiMac::map(off), off); }
        // hal_mac_get_txq_state (type 2), hal_mac_clr_txq_state, hal_mac_txq_enable (queue 0), hal_init
        for (s31, c5) in [(0xcbc, 0xcb8), (0xcb8, 0xcb4), (0xd70, 0xd6c), (0xde0, 0xddc)] { assert_eq!(S31WifiMac::map(s31), c5); }
        let mut m = S31WifiMac::default();
        m.write(0xd70, 1 << 31 | 0x5_6088);
        assert_eq!(m.mac.tx_pending, vec![(0, 0x5_6088)]);
        m.mac.tx_done(0);
        assert_eq!(m.read(0xcbc) & 1, 1, "queue 0's completion where the S31's library reads it");
        m.write(0xcb8, 1);
        assert_eq!(m.read(0xcbc) & 1, 0);
    }

    #[test]
    fn each_core_has_its_own_routes() {
        let mut p = Peripherals::new([0; 6]);
        p.write32(0x2058_5000 + 4 * src::FROM_CPU0 as u32, 16 + 3);              // core 0: FROM_CPU_0 -> CPU interrupt 3
        p.write32(0x2058_5800 + 4 * (src::FROM_CPU0 as u32 + 1), 16 + 4);        // core 1: FROM_CPU_1 -> 4
        p.clic[0].write(0x1000 + 19 * 4, 1 << 8 | 0x20 << 24);
        p.clic[1].write(0x1000 + 20 * 4, 1 << 8 | 0x20 << 24);
        p.write32(0x2058_6014, 1);                                               // FROM_CPU_1
        p.refresh_lines();
        assert_eq!(p.clic[0].pending(), None);
        assert_eq!(p.clic[1].pending().map(|i| i & 0xfff), Some(20));
    }

    #[test]
    fn the_strapping_word_says_spi_boot() {
        let mut p = Peripherals::new([0; 6]);
        assert_eq!(p.read32(0x2058_3000) & 0x1f, 0x10);
    }
}
