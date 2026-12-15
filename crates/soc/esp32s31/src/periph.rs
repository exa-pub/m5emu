//! ESP32-S31 peripherals at the addresses of `register/soc/reg_base.h`: the HP blocks in
//! 0x2030_0000..0x2058_B000 and the LP ones in 0x2070_0000..0x2082_0000, one 4 KB block each,
//! numbered from 0x2000_0000. The blocks are the ESP32-P4's and the C5/C6's IP; where the S31
//! moved registers inside a block (the cache controller, the GPIO matrix, the LP system and
//! clock/reset blocks, the interrupt matrix's 169 sources) the model here says so.

use emu_core::{ClockDomain, ClockTree};
use esp_periph::{device_set, mmio, Device, DeviceSet, Dispatch, Misc, RegRam, WriteEffect};
use esp_periph::{Aes, Rsa, Sha, Efuse, Gpio, GpSpi, Rng, SpiMem, Systimer, TimerGroup, Uart, UartLayout, UsbSerialJtag};
use esp_periph::{RST_POWERON, RST_SW_SYS};
use esp32c5::periph::{Clic, SpiMemC5};

/// The model counts in cycles of a 320 MHz CPU clock (`Kconfig.cpu`: 240 or 320 MHz; ESP-IDF's
/// default for the S31 is the higher one).
pub const CPU_HZ: u64 = 320_000_000;
pub const PERIPH_BASE: u32 = 0x2000_0000;
pub const PERIPH_END: u32 = 0x2082_0000;
/// The CLIC of the core making the access (`soc/clic_reg.h`: 0x1080_0000 and the per-interrupt
/// registers at 0x1080_1000).
pub const CLIC_BASE: u32 = 0x1080_0000;
pub const CLIC_END: u32 = 0x1080_2000;

/// Interrupt sources: the order of `INTERRUPT_CORE0_*_INT_MAP_REG` (`interrupt_core0_reg.h`,
/// `include/soc/interrupts.h`). Only the first 128 can be raised by a model (the shared
/// peripheral set carries 128 status bits).
pub mod src {
    pub const USB_DEVICE: usize = 2; pub const SDIO_HOST: usize = 3; pub const SPI2: usize = 4;
    pub const I2S0: usize = 6; pub const UART0: usize = 9; pub const UART1: usize = 10;
    pub const I2C0: usize = 23; pub const I2C1: usize = 24;
    pub const TG0_T0: usize = 25; pub const TG1_T0: usize = 28;
    pub const SYSTIMER_T0: usize = 33; pub const SYSTIMER_T1: usize = 34; pub const SYSTIMER_T2: usize = 35;
    pub const AHB_DMA_IN0: usize = 36; pub const AHB_DMA_OUT0: usize = 41;
    pub const GPIO: usize = 61;
    /// `CPU_INTR_FROM_CPU_0..3`: the FreeRTOS yield and cross-core calls
    pub const FROM_CPU0: usize = 65;
    pub const COUNT: usize = 169;
}

/// The interrupt matrix of both cores (`DR_REG_INTR0_BASE` 0x2058_5000, core 1 at +0x800): one
/// map register per source with the CLIC line (6 bits), the status words at 0x2A8.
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
            _ => self.ram.read(off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        let (core, o) = ((off >> 11) as usize & 1, off & 0x7ff);
        match o { o if o < src::COUNT as u32 * 4 => self.map[core][(o / 4) as usize] = v & 0x3f, _ => self.ram.write(off, v) }
        WriteEffect::INTMAP
    }
}

/// HP_SYSTEM (0x2058_6000): configuration reads back; `CPU_INT_FROM_CPU_0..3` (0x10..0x1C, as on
/// the P4) are the four software interrupts, sources 65..68.
pub struct HpSys { pub sw_int: u32, ram: RegRam }
impl Default for HpSys { fn default() -> Self { Self::new() } }
impl HpSys { pub fn new() -> Self { HpSys { sw_int: 0, ram: RegRam::new() } } }
impl Device for HpSys {
    fn read(&mut self, off: u32) -> u32 { match off { 0x10..=0x1c => (self.sw_int >> ((off - 0x10) / 4)) & 1, _ => self.ram.read(off) } }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off {
            0x10..=0x1c => { let b = (off - 0x10) / 4; if v & 1 != 0 { self.sw_int |= 1 << b } else { self.sw_int &= !(1 << b) } }
            _ => self.ram.write(off, v),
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
pub struct ClkRst { pub ram: RegRam }
impl Default for ClkRst { fn default() -> Self { Self::new() } }
impl ClkRst {
    pub fn new() -> Self { let mut ram = RegRam::new(); ram.write(0x20, 1 << 2); ClkRst { ram } }
    /// Core 1's clock enable and reset, from `HPCORE1_CTRL0`.
    pub fn core1(&self) -> (bool, bool) { let v = self.ram.read(0x20); (v & 2 != 0, v & 4 != 0) }
}
impl Device for ClkRst {
    fn read(&mut self, off: u32) -> u32 {
        let v = self.ram.read(off);
        match off {
            0x14 | 0xc4 => v & !1,      // ROOT_CLK_CTRL0.SOC_CLK_UPDATE, SDIO_HOST_FUNC_CTRL0's edge update
            0x174 => v | 0x555,         // ANA_PLL_CTRL0: PLLA, CPU, SDIO, BB, MSPI and the PLL calibrations end
            _ => v,
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { self.ram.write(off, v); WriteEffect::NONE }
}

/// The always-on LP blocks as one device, each 4 KB block at its own offset from LP_SYS
/// (0x2070_0000): LP_SYS (software reset in `SYS_CTRL` 0x8 bit 1, core 1's boot address at
/// 0x164, as on the P4), LP_AONCLKRST (0x1000: each HP core's reset cause in bits 6:1 of 0x30
/// and 0x34, the crystal's 40 MHz in `HP_CLK_CTRL` 0x48 bits 6:0, `lp_clkrst_reg.h`), and the RTC timer (0x10_0000: `UPDATE` bit 27 of 0x10 latches the
/// count into 0x14/0x18, `rtc_timer_reg.h`).
pub struct LpAon { pub ram: RegRam, pub reset_cause: u32, pub sw_reset: bool, pub slow_ticks: u64, pub time_latch: u64 }
impl Default for LpAon { fn default() -> Self { Self::new() } }
impl LpAon {
    pub fn new() -> Self { LpAon { ram: RegRam::new(), reset_cause: RST_POWERON, sw_reset: false, slow_ticks: 0, time_latch: 0 } }
    pub fn core1_boot_addr(&self) -> u32 { self.ram.read(0x164) }
}
const RTC_TIMER: u32 = 0x10_0000;
impl Device for LpAon {
    fn read(&mut self, off: u32) -> u32 {
        match off {
            0x1030 | 0x1034 => (self.ram.read(off) & !(0x3f << 1)) | (self.reset_cause & 0x3f) << 1,
            // HP_CLK_CTRL: CLK_XTAL_FREQ [6:0], read-only, 40 (MHz)
            0x1048 => (self.ram.read(off) & !0x7f) | 40,
            o if o == RTC_TIMER + 0x10 => self.ram.read(off) & !(1 << 27),
            o if o == RTC_TIMER + 0x14 => self.time_latch as u32,
            o if o == RTC_TIMER + 0x18 => (self.time_latch >> 32) as u32,
            _ => self.ram.read(off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off {
            0x0008 if v & 2 != 0 => { self.reset_cause = RST_SW_SYS; self.sw_reset = true; self.ram.write(off, v & !2); }
            o if o == RTC_TIMER + 0x10 => { if v & (1 << 27) != 0 { self.time_latch = self.slow_ticks; } self.ram.write(off, v); }
            _ => self.ram.write(off, v),
        }
        WriteEffect::NONE
    }
    fn clock(&self) -> Option<ClockDomain> { Some(ClockDomain::RtcSlow) }
    fn tick(&mut self, ticks: u64) { self.slow_ticks += ticks; }
}

/// The cache controller (`register/soc/cache_reg.h`, at 0x2C00_0000): the P4's, with the L1
/// registers 4 bytes further on. Freeze, lock, sync, preload and autoload complete at once;
/// configuration reads back; the size registers hold their reset values (L1 ICache 32 KB, DCache
/// 64 KB, L2 256 KB, all with 64-byte lines).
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
/// register layout, for the first 49 pins. The strapping word is at 0x00 (0x08: boot from SPI
/// flash, see below); the output, enable, input and status words of bank 0 and 1
/// are moved to where the shared model has them; the pin, input-select and output-select
/// registers start at 0xF4, 0x2F4 and 0xAF4. Anything else reads back as written.
/// The strapping word reads 0x10: the ROM boots from flash when bit 4 is set and takes 0x08
/// (bits 4:3 = 01) as download mode (`ets_main`, 0x2F80_4728 in `esp32s31_rev0_rom.elf`), unlike
/// `boot_mode.h`'s `IS_1XXX`.
pub struct S31Gpio { pub g: Gpio, ram: RegRam }
impl S31Gpio {
    pub fn new() -> Self { let mut g = Gpio::new(); g.strap = 0x10; S31Gpio { g, ram: RegRam::new() } }
    /// The shared model's offset of an S31 register.
    fn map(off: u32) -> Option<u32> {
        Some(match off {
            0x00 => 0x38,
            0x04 | 0x08 | 0x0c | 0x10 | 0x14 | 0x18 => off,
            0x34 => 0x20, 0x38 => 0x24, 0x3c => 0x28, 0x40 => 0x2c, 0x44 => 0x30, 0x48 => 0x34,
            0x64 => 0x3c, 0x68 => 0x40, 0x74 => 0x44, 0x80 => 0x50,
            0xf4..=0x1b4 => off - 0xf4 + 0x74,
            0x2f4..=0x6f0 => off - 0x2f4 + 0x154,
            0xaf4..=0xbb4 => off - 0xaf4 + 0x554,
            _ => return None,
        })
    }
}
impl Default for S31Gpio { fn default() -> Self { Self::new() } }
impl Device for S31Gpio {
    fn read(&mut self, off: u32) -> u32 { match Self::map(off) { Some(o) => self.g.read(o), None => self.ram.read(off) } }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { match Self::map(off) { Some(o) => self.g.write(o, v), None => self.ram.write(off, v) } WriteEffect::NONE }
    fn irq_sources(&self) -> u64 { self.g.irq() as u64 }
}

/// I2S0/1 (0x2038_7000, `register/soc/i2s_reg.h`): the S3's model (`esp_periph::I2s`), whose
/// configuration, FIFO-reset and update bits sit at the same offsets (RX_CONF 0x20, TX_CONF 0x24,
/// `TX_UPDATE`/`RX_UPDATE` bit 8, ...). The S31 has its RX recombination registers at 0x30..0x40,
/// where the S3 keeps its clock dividers: those read back as written and do not reach the model.
/// The clocks themselves live in HP_SYS_CLKRST and are not mirrored in yet, and no DMA moves the
/// frames: the driver's register handshakes complete, audio does not flow.
pub struct S31I2s { pub i2s: esp_periph::I2s, recomb: RegRam }
impl S31I2s { pub fn new() -> Self { S31I2s { i2s: esp_periph::I2s::new(CPU_HZ), recomb: RegRam::new() } } }
impl Default for S31I2s { fn default() -> Self { Self::new() } }
impl Device for S31I2s {
    fn read(&mut self, off: u32) -> u32 { if (0x30..=0x40).contains(&off) { self.recomb.read(off) } else { Device::read(&mut self.i2s, off) } }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        if (0x30..=0x40).contains(&off) { self.recomb.write(off, v); WriteEffect::NONE } else { Device::write(&mut self.i2s, off, v) }
    }
    fn irq_sources(&self) -> u64 { Device::irq_sources(&self.i2s) }
}

/// eFuse: the shared controller with the S31's read registers (`register/soc/efuse_reg.h`):
/// BLOCK0 is eight words from 0x30 (RD_REPEAT_DATA0..7: secure version, anti-rollback, all
/// zero), the MAC is in RD_MAC_SYS0/1 (0x50/0x54), and the chip revision in RD_MAC_SYS3 (0x5C:
/// wafer minor [21:18], major [23:22]) reads 0.0, the revision of the S31 images in circulation
/// (v0.0..v0.99). The shared model's C-series MAC and block-version words are cleared.
pub fn efuse(mac: [u8; 6]) -> Efuse {
    let mut e = Efuse::new(mac);
    for off in [0x44, 0x48, 0x6c] { e.write(off, 0); }
    e.write(0x50, u32::from_be_bytes([mac[2], mac[3], mac[4], mac[5]]));
    e.write(0x54, (mac[0] as u32) << 8 | mac[1] as u32);
    e
}

pub struct Peripherals {
    pub uart: [Uart; 2],
    pub usb: UsbSerialJtag,
    pub systimer: Systimer,
    pub timg: [TimerGroup; 2],
    pub gpio_s31: S31Gpio,
    pub io_mux: RegRam,
    pub i2c: esp_periph::i2c::I2c,
    pub i2c1: esp_periph::i2c::I2c,
    pub i2s: [S31I2s; 2],
    pub efuse: Efuse,
    pub flash0: SpiMemC5,
    pub flash1: SpiMemC5,
    pub psram0: SpiMemC5,
    pub psram1: SpiMemC5,
    pub spi2: GpSpi,
    pub aes: Aes,
    pub sha: Sha,
    pub rsa: Rsa,
    pub intmtx: IntMatrix,
    pub hp_sys: HpSys,
    pub clkrst: ClkRst,
    pub lp: LpAon,
    pub rng: Rng,
    /// the analog I2C master (`LP_I2C_ANA_MST`, 0x2081_3000): the C6's register layout
    pub ana_mst: esp32c6::periph::AnaMst,
    pub clic: [Clic; 2],
    pub cache: Cache,
    /// trace, bus monitor, memory monitors (0x2D00_0000..0x2D00_5000)
    pub debug_blocks: RegRam,
    pub misc: Misc,
    pub spi_exec: bool,
    clock: ClockTree<4>,
    last_status: [u32; 4],
}

device_set! { Peripherals; inline always; clock: (clock) CPU_HZ, [(ClockDomain::Systimer, 20), (ClockDomain::Apb, 4), (ClockDomain::RtcSlow, 2133), (ClockDomain::Cpu, 1)];
    0x385 "I2C0" (i2c) => [src::I2C0];
    0x387 "I2S0" (i2s[0]) => [src::I2S0];
    0x388 "I2S1" (i2s[1]) => [src::I2S0 + 1];
    0x386 "I2C1" (i2c1) => [src::I2C1];
    0x38a "UART0" (uart[0]) => [src::UART0];
    0x38b "UART1" (uart[1]) => [src::UART1];
    0x38f "SPI2" (spi2) => [src::SPI2];
    0x391 "USB_SERIAL_JTAG" (usb) => [src::USB_DEVICE];
    0x399 "SYSTIMER" (systimer) => [src::SYSTIMER_T0, src::SYSTIMER_T1, src::SYSTIMER_T2];
    0x500 "FLASH_SPI0" (flash0) => [];
    0x501 "FLASH_SPI1" (flash1) => [];
    0x502 "PSRAM_MSPI0" (psram0) => [];
    0x503 "PSRAM_MSPI1" (psram1) => [];
    0x508 "AES" (aes) => [];
    0x509 "SHA" (sha) => [];
    0x50a "RSA" (rsa) => [];
    0x580 "TIMG0" (timg[0]) => [src::TG0_T0];
    0x581 "TIMG1" (timg[1]) => [src::TG1_T0];
    0x582 "IO_MUX" (io_mux) => [];
    0x583 "GPIO" (gpio_s31) => [src::GPIO];
    0x585 "INTMTX" (intmtx) => [];
    0x586 "HP_SYS" (hp_sys) => [src::FROM_CPU0, src::FROM_CPU0 + 1, src::FROM_CPU0 + 2, src::FROM_CPU0 + 3];
    0x587 "HP_SYS_CLKRST" (clkrst) => [];
    0x700 "LP_SYS" (lp) => [];
    0x701 "LP_AONCLKRST" alias (lp) delta 0x1000 => [];
    0x800 "RTC_TIMER" alias (lp) delta 0x10_0000 => [];
    0x813 "LP_I2C_ANA_MST" (ana_mst) => [];
    0x814 "TRNG" (rng) => [];
    0x715 "EFUSE" (efuse) => [];
}

impl DeviceSet for Peripherals {
    const BASE: u32 = PERIPH_BASE;
    fn block_name(block: u32) -> &'static str { Peripherals::block_name(block) }
    fn misc(&self) -> &Misc { &self.misc }
    fn misc_mut(&mut self) -> &mut Misc { &mut self.misc }
}

impl Peripherals {
    pub fn new(mac: [u8; 6]) -> Self {
        Peripherals {
            uart: [Uart::new(UartLayout::C6), Uart::new(UartLayout::C6)], usb: UsbSerialJtag::new(CPU_HZ), systimer: Systimer::new(),
            timg: [TimerGroup::new(), TimerGroup::new()], gpio_s31: S31Gpio::new(), io_mux: RegRam::new(),
            i2c: esp_periph::i2c::I2c::new(), i2c1: esp_periph::i2c::I2c::new(),
            i2s: [S31I2s::new(), S31I2s::new()], efuse: efuse(mac),
            flash0: SpiMemC5(SpiMem::new(false)), flash1: SpiMemC5(SpiMem::new(true)),
            psram0: SpiMemC5(SpiMem::new(false)), psram1: SpiMemC5(SpiMem::new(true)),
            spi2: GpSpi::new(), aes: Aes::new(), sha: Sha::new(), rsa: Rsa::new(), intmtx: IntMatrix::new(), hp_sys: HpSys::new(), clkrst: ClkRst::new(), lp: LpAon::new(), rng: Rng::new(), ana_mst: esp32c6::periph::AnaMst::new(),
            clic: [Clic::new(3), Clic::new(3)], cache: Cache::new(), debug_blocks: RegRam::new(),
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

    pub fn read32(&mut self, addr: u32) -> u32 { mmio::read32(self, addr) }
    pub fn write32(&mut self, addr: u32, v: u32) {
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
    }

    pub fn tick(&mut self, cycles: u64) { Dispatch::tick(self, cycles); }
    pub fn cycles_until_timer(&self) -> u32 { Dispatch::cycles_until_deadline(self) }

    /// Re-derive both CLICs' external lines from the sources.
    pub fn refresh_lines(&mut self) -> bool {
        let st = Dispatch::source_status(self);
        self.intmtx.status = st;
        let before = [self.clic[0].pending(), self.clic[1].pending()];
        for core in 0..2 { let lines = self.intmtx.lines(core, &st); self.clic[core].set_lines(lines); }
        let changed = st != self.last_status || before != [self.clic[0].pending(), self.clic[1].pending()];
        self.last_status = st;
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
