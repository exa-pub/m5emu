//! ESP32-C6 peripherals.
//!
//! The data-path IP is the C3's — UART, USB-Serial/JTAG, systimer, timer groups, GPIO, the SPI
//! flash controller, SHA/AES/RSA have the same register layouts — so those models come from
//! `esp-periph`. Written here: the address map, the interrupt matrix with its PLIC/INTPRI
//! front-ends, the L1 cache controller, the always-on LP blocks (reset cause, software reset,
//! RTC timer, store registers, watchdog), PCR, PMU and the RNG.

use crate::radio::Ieee802154;
use crate::wifi::{ModemBb, WifiMac};
use emu_core::{ClockDomain, ClockTree};
use esp_periph::{fabric::{Clocks, Fabric, Part}, pcnt::Pcnt};
use esp_periph::mac_time::MacTimeBlock;
use esp_periph::regi2c::AnalogRegs;
use esp_periph::{device_set, mmio, Device, DeviceSet, Dispatch, Misc, RegRam, WriteEffect, NO_SOURCE};
use esp_periph::{Aes, Efuse, Gdma, Gpio, GpSpi, Ledc, LedcLayout, Mcpwm, Rsa, Sha, SpiMem, Systimer, TimerGroup, Uart, UartLayout, uart::UartPads, UsbSerialJtag};
use esp_periph::{RST_POWERON, RST_SW_CPU, RST_SW_SYS};

pub const CPU_HZ: u64 = 160_000_000;
pub const PERIPH_BASE: u32 = 0x6000_0000;
pub const PERIPH_END: u32 = 0x6010_0000;
/// The CPU-subsystem window: PLIC (machine 0x000, user 0x400) and CLINT (0x800, 0xc00).
pub const CPU_SUB_BASE: u32 = 0x2000_1000;
pub const CPU_SUB_END: u32 = 0x2000_2000;

/// Interrupt sources, numbered by the order of the `INTMTX_CORE0_*_MAP_REG` registers (which is
/// also `soc/interrupts.h`'s order on this chip). Only the sources we can assert are listed.
pub mod src {
    pub const WIFI_MAC: usize = 0; pub const WIFI_PWR: usize = 2;
    /// the BLE baseband (`ble_bb.rs`): `r_ble_phy_init` allocates source 4 for `r_ble_phy_isr`
    pub const BT_MAC: usize = 4;
    pub const LP_TIMER: usize = 7; pub const ZB_MAC: usize = 12; pub const PMU: usize = 13; pub const EFUSE: usize = 14;
    pub const LP_RTC_TIMER: usize = 15; pub const LP_WDT: usize = 18;
    /// software interrupts, raised by writing `INTPRI_CPU_INTR_FROM_CPU_n`: the FreeRTOS yield
    pub const FROM_CPU0: usize = 22;
    /// `INTMTX_CORE0_SLC0_INTR_MAP_REG` at 0x100
    pub const SLC0: usize = 64;
    pub const GPIO: usize = 30; pub const MSPI: usize = 40; pub const I2S: usize = 41;
    pub const UART0: usize = 43; pub const UART1: usize = 44; pub const LEDC: usize = 45;
    pub const USB_SERIAL_JTAG: usize = 48; pub const RMT: usize = 49; pub const I2C_EXT0: usize = 50;
    pub const TG0_T0: usize = 51; pub const TG0_T1: usize = 52; pub const TG0_WDT: usize = 53;
    pub const TG1_T0: usize = 54; pub const TG1_T1: usize = 55; pub const TG1_WDT: usize = 56;
    pub const SYSTIMER_T0: usize = 57; pub const SYSTIMER_T1: usize = 58; pub const SYSTIMER_T2: usize = 59;
    pub const MCPWM0: usize = 61;
    pub const DMA_IN_CH0: usize = 66; pub const DMA_OUT_CH0: usize = 69; pub const GPSPI2: usize = 72;
    pub const AES: usize = 73; pub const SHA: usize = 74; pub const RSA: usize = 75; pub const ECC: usize = 76;
    pub const COUNT: usize = 77;
}

/// The interrupt matrix (`INTMTX`, 0x60010000): 77 peripheral sources, each mapped to one of the
/// 31 CPU interrupt lines.
#[derive(emu_snap::Snap)]
pub struct IntMatrix {
    pub map: [u32; src::COUNT],
    /// INT_STATUS_REG_0 to 2: the asserted sources, set as the registers are read
    pub status: [u32; 4],
    ram: RegRam,
}
impl Default for IntMatrix { fn default() -> Self { Self::new() } }
impl IntMatrix {
    pub fn new() -> Self { IntMatrix { map: [0; src::COUNT], status: [0; 4], ram: RegRam::new() } }
    pub fn read(&self, off: u32) -> u32 {
        match off {
            off if off < src::COUNT as u32 * 4 => self.map[(off / 4) as usize],
            0x134..=0x13c => self.status[(off as usize - 0x134) / 4],
            _ => self.ram.fallback_read(off),
        }
    }
    pub fn write(&mut self, off: u32, v: u32) {
        match off {
            off if off < src::COUNT as u32 * 4 => self.map[(off / 4) as usize] = v & 0x1f,
            0x134..=0x13c => {}
            _ => self.ram.fallback_write(off, v),
        }
    }
}
impl Device for IntMatrix {
    fn read(&mut self, off: u32) -> u32 { IntMatrix::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { IntMatrix::write(self, off, v); WriteEffect::NONE }
}

/// The CPU interrupt controller: enable, type, priority and threshold per line, reachable as
/// the PLIC (0x20001000, what ESP-IDF drives) and as INTPRI (0x600C5000, the same state with the
/// C3's register order plus the four software-interrupt latches). A line is taken when it is
/// enabled, its priority is at or above the threshold, and `mstatus.MIE` is set; the CPU then
/// vectors to `mtvec + 4*line`. Level lines follow the source; edge lines latch until cleared.
#[derive(emu_snap::Snap)]
pub struct Intc {
    pub lines: esp_periph::intmtx::Lines,
    /// INTPRI_CPU_INTR_FROM_CPU_0..3
    pub sw_int: u32,
    ram: RegRam,
}
impl Default for Intc { fn default() -> Self { Self::new() } }
impl Intc {
    pub fn new() -> Self { Intc { lines: Default::default(), sw_int: 0, ram: RegRam::new() } }

    /// INTPRI register order.
    pub fn intpri_read(&self, off: u32) -> u32 {
        match off {
            0x00 => self.lines.enable, 0x04 => self.lines.int_type, 0x08 => self.lines.level | self.lines.edge_pending,
            0x0c..=0x88 => self.lines.pri[((off - 0x0c) / 4) as usize], 0x8c => self.lines.thresh,
            0x90..=0x9c => (self.sw_int >> ((off - 0x90) / 4)) & 1,
            0xa8 => 0,
            _ => self.ram.fallback_read(off),
        }
    }
    pub fn intpri_write(&mut self, off: u32, v: u32) {
        match off {
            0x00 => self.lines.enable = v, 0x04 => self.lines.int_type = v,
            0x0c..=0x88 => self.lines.pri[((off - 0x0c) / 4) as usize] = v & 0xf, 0x8c => self.lines.thresh = v & 0xf,
            0x90..=0x9c => { let b = (off - 0x90) / 4; if v & 1 != 0 { self.sw_int |= 1 << b } else { self.sw_int &= !(1 << b) } }
            0xa8 => self.lines.edge_pending &= !v,
            _ => self.ram.fallback_write(off, v),
        }
    }
    /// PLIC register order: enable, type, clear, EIP status, 32 priorities, then the threshold at
    /// 0x90 (the interrupt handler raises it to the taken line's priority + 1 before enabling
    /// nesting) and the claim register. The user-level copy at 0x400 is accepted and ignored.
    pub fn plic_read(&self, off: u32) -> u32 {
        match off {
            0x00 => self.lines.enable, 0x04 => self.lines.int_type, 0x08 => 0, 0x0c => self.lines.level | self.lines.edge_pending,
            0x10..=0x8c => self.lines.pri[((off - 0x10) / 4) as usize], 0x90 => self.lines.thresh,
            0x94 => self.lines.pending().unwrap_or(0),          // CLAIM: the line being taken
            _ => self.ram.read(off),
        }
    }
    pub fn plic_write(&mut self, off: u32, v: u32) {
        match off {
            0x00 => self.lines.enable = v, 0x04 => self.lines.int_type = v, 0x08 => self.lines.edge_pending &= !v,
            0x10..=0x8c => self.lines.pri[((off - 0x10) / 4) as usize] = v & 0xf, 0x90 => self.lines.thresh = v & 0xff,
            _ => self.ram.write(off, v),
        }
    }
}
impl Device for Intc {
    fn read(&mut self, off: u32) -> u32 { Intc::intpri_read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { Intc::intpri_write(self, off, v); WriteEffect::NONE }
    fn irq_sources(&self) -> u64 { (self.sw_int & 0xf) as u64 }
}

/// The L1 cache controller. As on the C3 only the "operation finished" bits matter: the ROM and
/// the bootloader kick a sync/lock/preload and poll for done.
#[derive(emu_snap::Snap)]
pub struct Cache { ram: RegRam }
impl Default for Cache { fn default() -> Self { Self::new() } }
impl Cache {
    pub fn new() -> Self { Cache { ram: RegRam::new() } }
    pub fn read(&self, off: u32) -> u32 {
        let v = self.ram.read(off);
        match off {
            0x02c => if v & (1 << 16) != 0 { v | (1 << 18) } else { v & !(1 << 18) },   // FREEZE_CTRL: DONE follows ENA
            0x088 => v | (1 << 2),                 // LOCK_CTRL: LOCK_DONE
            0x098 => v | (1 << 4),                 // SYNC_CTRL: SYNC_DONE
            0x0d8 => v | (1 << 1),                 // PRELOAD_CTRL: PRELOAD_DONE
            0x134 => v | (1 << 1),                 // AUTOLOAD_CTRL: AUTOLOAD_DONE
            0x3fc => 0x2207_0400,                  // DATE
            _ => self.ram.fallback_read(off),
        }
    }
    pub fn write(&mut self, off: u32, v: u32) {
        match off { 0x02c | 0x088 | 0x098 | 0x0d8 | 0x134 => self.ram.write(off, v), _ => self.ram.fallback_write(off, v) }
    }
}
impl Device for Cache {
    fn read(&mut self, off: u32) -> u32 { Cache::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { Cache::write(self, off, v); WriteEffect::NONE }
}

/// The always-on LP system blocks, one device: LP_CLKRST at 0x000 (reset cause, CPU reset),
/// LP_AON at 0x400 (the ten STORE registers, the software-reset bits), LP_WDT at 0x800, LP_TIMER
/// at 0xc00 (the RTC counter the app reads for wall time). All of it survives a CPU reset.
#[derive(emu_snap::Snap)]
pub struct LpSys {
    pub ram: RegRam,
    pub reset_cause: u32,
    pub sw_reset: bool,
    /// LP_TIMER: RTC slow-clock ticks since power-on and the value latched by an UPDATE
    pub slow_ticks: u64,
    pub time_latch: u64,
    /// LP_WDT: the RTC watchdog (`esp_periph::rwdt`), CONFIG0..WPROTECT at 0x800..0x818
    pub wdt: esp_periph::rwdt::Rwdt,
    /// LP_TIMER's alarms (0xc00..0xc44 without the counter's registers)
    pub alarms: esp_periph::pmu::LpAlarms,
}
impl Default for LpSys { fn default() -> Self { Self::new() } }
impl LpSys {
    pub const CLKRST: u32 = 0x000; pub const AON: u32 = 0x400; pub const WDT: u32 = 0x800; pub const TIMER: u32 = 0xc00;
    pub fn new() -> Self { LpSys { ram: RegRam::new(), reset_cause: RST_POWERON, sw_reset: false, slow_ticks: 0, time_latch: 0, wdt: Self::new_wdt(), alarms: Default::default() } }
    /// LP_WDT_CONFIG0..4 and LP_WDT_WPROTECT at reset (C6 and C5 SVDs; the P4's and S31's too)
    pub fn new_wdt() -> esp_periph::rwdt::Rwdt { esp_periph::rwdt::Rwdt::new_boot([0x0001_3214, 0x0003_0d40, 0x0001_3880, 0xfff, 0xfff], 0) }
    /// Advance the RTC timer and the watchdog by slow-clock ticks.
    pub fn tick_slow(&mut self, ticks: u64, asleep: bool) {
        self.slow_ticks += ticks;
        self.alarms.tick(self.slow_ticks);
        if let Some(cause) = if asleep { self.wdt.tick_asleep(ticks) } else { self.wdt.tick(ticks) } { if !self.sw_reset { self.request_reset(cause); } }
    }
    pub fn request_reset(&mut self, cause: u32) { self.reset_cause = cause; self.sw_reset = true; }
    pub fn read(&self, off: u32) -> u32 {
        match off {
            0x010 => (self.ram.read(off) & !0x1f) | (self.reset_cause & 0x1f),   // LP_CLKRST_RESET_CAUSE
            0xc14 => self.time_latch as u32, 0xc18 => (self.time_latch >> 32) as u32,   // LP_TIMER_MAIN_BUF0
            0xc10 => self.ram.read(off) & !(1 << 28),                                   // MAIN_TIMER_UPDATE self-clears
            0x3fc | 0x7fc | 0xbfc | 0xffc => 0x2207_0400,
            0xc00..=0xc44 if self.alarms.read(off - 0xc00).is_some() => self.alarms.read(off - 0xc00).unwrap(),
            0x400..=0x424 | 0x440 => self.ram.read(off),                                        // LP_AON_STORE0..9: kept over a reset
            0x800..=0x818 => self.wdt.read(off - 0x800).unwrap_or(0),
            0x824 | 0x828 => (self.wdt.int_raw as u32) << 31 & if off == 0x828 { self.ram.read(0x82c) } else { !0 },   // INT_RAW / INT_ST .LP_WDT
            _ => self.ram.fallback_read(off),
        }
    }
    pub fn write(&mut self, off: u32, v: u32) {
        match off {
            0x434 => { if v & (1 << 31) != 0 { self.request_reset(RST_SW_SYS); } self.ram.write(off, v & !(1 << 31)); }   // LP_AON_SYS_CFG.HPSYS_SW_RESET
            0x438 => { if v & (1 << 28) != 0 { self.request_reset(RST_SW_CPU); } self.ram.write(off, v & !(1 << 28)); }   // LP_AON_CPUCORE0_CFG.CPU_CORE0_SW_RESET
            0xc10 => { if v & (1 << 28) != 0 { self.time_latch = self.slow_ticks; } self.ram.write(off, v); }
            0x440 if v & (1 << 14) != 0 => self.ram.write(off, v & !(1 << 14 | 0xff)),      // LP_AON_EXT_WAKEUP_CNTL.STATUS_CLR
            0xc00..=0xc44 if self.alarms.write(off - 0xc00, v, self.slow_ticks) => {}
            0x010 | 0x400..=0x424 | 0x440 | 0x82c => self.ram.write(off, v),
            0x800..=0x818 => { self.wdt.write(off - 0x800, v); }
            0x830 => if v & (1 << 31) != 0 { self.wdt.int_raw = false; },                // INT_CLR.LP_WDT
            _ => self.ram.fallback_write(off, v),
        }
    }
}
impl Device for LpSys {
    fn read(&mut self, off: u32) -> u32 { LpSys::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { LpSys::write(self, off, v); WriteEffect::NONE }
    fn clock(&self) -> Option<ClockDomain> { Some(ClockDomain::RtcSlow) }
    fn tick(&mut self, ticks: u64) { self.tick_slow(ticks, false); }
    fn has_deadline(&self) -> bool { true }
    fn next_deadline(&self) -> Option<u64> { self.wdt.ticks_until().into_iter().chain(self.alarms.ticks_until(self.slow_ticks)).min() }
    /// LP_TIMER's alarm, the RTC watchdog
    fn irq_sources(&self) -> u64 { self.alarms.irq() as u64 | ((self.wdt.int_raw && self.ram.read(0x82c) >> 31 != 0) as u64) << 1 }
}
impl LpSys {
    /// EXT1: the pads LP_AON_EXT_WAKEUP_CNTL selects ([22:15], LP_IO 0..7 being GPIO 0..7) that
    /// are at their wake-up level ([30:23]), kept in STATUS [7:0].
    pub fn ext1_wakes(&mut self, gpio: &Gpio) -> bool {
        let c = self.ram.read(0x440);
        let hit = c >> 15 & 0xff & !(c >> 23 ^ gpio.input as u32);
        self.ram.write(0x440, c | hit);
        hit != 0
    }
}

/// The C6's SPI flash controller is the shared `SpiMem` plus a few status registers of its own:
/// the ROM's `SPI_init` waits for the AXI FIFOs to report empty (AXI_ERR_ADDR, 0x170) before
/// touching the flash.
#[derive(emu_snap::Snap)]
pub struct SpiMemC6(pub SpiMem);
impl Device for SpiMemC6 {
    fn read(&mut self, off: u32) -> u32 {
        match off {
            0x170 => 0xfc00_0000,                  // ALL_AXI_TRANS_AFIFO_EMPTY and every AFIFO empty/idle bit
            _ => Device::read(&mut self.0, off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { Device::write(&mut self.0, off, v) }
    fn debug(&mut self, on: bool) { Device::debug(&mut self.0, on) }
}

/// The analog I2C master (regi2c): two hosts, each a CTRL word — [7:0] slave block, [15:8]
/// register, [23:16] data, [24] write, [25] busy — through which the ROM, IDF and the PHY blob
/// reach the PLL, bias, ADC and RF trim registers (`esp_periph::regi2c`). Two more things the
/// blobs poll for must come back set: `ANA_CONF0.BBPLL_CAL_DONE`, and the RF block's (0x63) status
/// bits — its registers read as 0xff until written, which is what the PHY's calibration loops
/// wait for.
#[derive(emu_snap::Snap)]
pub struct AnaMst { ram: RegRam, regs: AnalogRegs }
impl Default for AnaMst { fn default() -> Self { Self::new() } }
impl AnaMst {
    pub fn new() -> Self { AnaMst { ram: RegRam::new(), regs: Default::default() } }
    /// With `value` in register `reg` of `block` from the power-on.
    pub fn with_reset(mut self, block: u32, reg: u32, value: u8) -> Self { self.regs.request(block | reg << 8 | (value as u32) << 16 | 1 << 24); self }
    pub fn apll_hz(&self, xtal: u64) -> Option<u64> { self.regs.apll_hz(xtal) }
    fn ctrl_read(&self, off: u32) -> u32 {
        let c = self.ram.read(off);
        // the RF block (0x63): register 0 is the sigma-delta modulator status the PHY's
        // `wait_i2c_sdm_stable` polls for 0x5b; the other status registers read all-ones
        self.regs.answer(c, match c & 0xffff { 0x0063 => 0x5b, k if k & 0xff == 0x63 => 0xff, _ => 0 })
    }
}
impl Device for AnaMst {
    fn read(&mut self, off: u32) -> u32 {
        match off {
            0x00 | 0x04 => self.ctrl_read(off),
            0x18 => self.ram.read(off) | (1 << 24),
            _ => self.ram.fallback_read(off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        if off == 0x00 || off == 0x04 { self.regs.request(v); }
        match off { 0x00 | 0x04 | 0x18 => self.ram.write(off, v), _ => self.ram.fallback_write(off, v) }
        WriteEffect::NONE
    }
}

/// ASSIST_DEBUG: the ROM enables PC recording at boot and, after a reset, prints the last
/// recorded PC as `Saved PC` — the instruction after the store that requested the reset.
#[derive(emu_snap::Snap)]
pub struct AssistDebug { pub saved_pc: u32, ram: RegRam }
impl Default for AssistDebug { fn default() -> Self { Self::new() } }
impl AssistDebug {
    pub fn new() -> Self { AssistDebug { saved_pc: 0, ram: RegRam::new() } }
}
impl Device for AssistDebug {
    fn read(&mut self, off: u32) -> u32 { match off { 0x48 => self.saved_pc, _ => self.ram.fallback_read(off) } }   // CORE_0_RCD_PDEBUGPC
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { self.ram.fallback_write(off, v); WriteEffect::NONE }
}

pub use esp_periph::rmt_compact::RmtCompact as RmtC6;

/// The C6's GDMA: three channels with the S3's per-channel registers but the interrupt registers
/// gathered at the front of the block (IN at 0x00 + 0x10n, OUT at 0x30 + 0x10n) and the channel
/// blocks starting at 0x70. Mapped onto the shared model; descriptors live in SRAM.
#[derive(emu_snap::Snap)]
pub struct GdmaC6 { pub gdma: Gdma, ram: RegRam }
impl Default for GdmaC6 { fn default() -> Self { Self::new() } }
impl GdmaC6 {
    pub fn new() -> Self { let mut g = Gdma::new(); g.addr_base = 0x4080_0000; g.fifo_empty = esp_periph::gdma::FIFO_AHB; GdmaC6 { gdma: g, ram: RegRam::new() } }
    fn map(off: u32) -> Option<u32> {
        // the shared (S3) layout per channel: IN conf0 0x00, conf1 0x04, [int 0x08..0x14], fifo 0x18, pop 0x1c,
        // link 0x20, state 0x24, suc_eof 0x28, err_eof 0x2c, dscr 0x30, bf0 0x34, bf1 0x38, pri 0x44, peri_sel 0x48;
        // OUT the same at +0x60. The C6 orders a channel block conf0, conf1, fifo, push, link, state, eof, eof_bfr, dscr, bf0, bf1, pri, peri_sel.
        const T: [u32; 13] = [0x00, 0x04, 0x18, 0x1c, 0x20, 0x24, 0x28, 0x2c, 0x30, 0x34, 0x38, 0x44, 0x48];
        if off < 0x30 { return Some((off / 0x10) * 0xc0 + 0x08 + off % 0x10); }
        if off < 0x60 { let o = off - 0x30; return Some((o / 0x10) * 0xc0 + 0x68 + o % 0x10); }
        if off == 0x64 { return Some(0x3c8); }
        if (0x70..0x70 + 3 * 0xc0).contains(&off) {
            let rel = off - 0x70; let (n, k) = (rel / 0xc0, rel % 0xc0);
            if k <= 0x30 { return Some(n * 0xc0 + T[(k / 4) as usize]); }
            if (0x60..=0x90).contains(&k) { return Some(n * 0xc0 + 0x60 + T[((k - 0x60) / 4) as usize]); }
        }
        None
    }
}
impl Device for GdmaC6 {
    fn read(&mut self, off: u32) -> u32 { match Self::map(off) { Some(o) => self.gdma.read(o), None => self.ram.fallback_read(off) } }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { match Self::map(off) { Some(o) => self.gdma.write(o, v), None => self.ram.fallback_write(off, v) } WriteEffect::NONE }
    fn irq_sources(&self) -> u64 { Device::irq_sources(&self.gdma) }
    fn debug(&mut self, on: bool) { self.gdma.dbg = on; }
}

/// PCR: peripheral clock and reset control. Configuration reads back; the hardware-fixed clock
/// tree fields read their silicon values, because the clock code derives the current CPU
/// frequency from them (SOC_ROOT → HP_ROOT is a fixed ÷3 on the PLL path, XTAL is 40 MHz, the
/// PLL is 480 MHz) and asserts on a divider it cannot explain.
#[derive(emu_snap::Snap)]
pub struct Pcr { ram: RegRam }
impl Default for Pcr { fn default() -> Self { Self::new() } }
impl Pcr {
    pub fn new() -> Self {
        let mut p = Pcr { ram: RegRam::new() };
        p.ram.write(0x11c, 0x300);          // AHB_FREQ_CONF: AHB_HS_DIV_NUM = 3
        p.ram.write(0x128, 0x1f);           // PLL_DIV_CLK_EN: every PLL-derived clock on
        for o in [0x40, 0x44, 0x4c, 0x50] { p.ram.write(o, 1 << 22); }   // TIMERGROUPn_{TIMER,WDT}_CLK_CONF: on, from the crystal
        p.ram.write(0x1c, 3 << 8);          // MSPI_CLK_CONF: MSPI_FAST_HS_DIV_NUM resets to 3 (pcr_reg.h)
        p
    }
    pub fn read(&self, off: u32) -> u32 {
        let v = self.ram.read(off);
        match off {
            0x110 => (v & 0x00ff_0000) | 40 << 24 | 2 << 8,   // SYSCLK_CONF: CLK_XTAL_FREQ 40, HS_DIV_NUM 2, LS_DIV_NUM 0 (all HRO)
            0x114 => v | 0x5,                                  // CPU_WAITI_CONF: CPUPERIOD_SEL 1, PLL_FREQ_SEL 1 (HRO)
            0x124 => 480 << 8 | 20,                            // SYSCLK_FREQ_QUERY_0: PLL 480 MHz, FOSC 20 MHz
            0xffc => 0x2207_0400,
            o if Self::used(o) => v,
            _ => self.ram.fallback_read(off),
        }
    }
    /// The configuration words the models take their clocks from (UART0/1, LEDC, I2S, MCPWM, the
    /// timer groups: `Peripherals`) and the reset values set in `new`.
    fn used(off: u32) -> bool { matches!(off, 0x004 | 0x010 | 0x01c | 0x034 | 0x038 | 0x040 | 0x044 | 0x04c | 0x050 | 0x070..=0x07c | 0x09c | 0x0a0 | 0x11c | 0x128) }
}
impl Device for Pcr {
    fn read(&mut self, off: u32) -> u32 { Pcr::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off { 0x110 | 0x114 => self.ram.write(off, v), o if Self::used(o) => self.ram.write(off, v), _ => self.ram.fallback_write(off, v) }
        WriteEffect::NONE
    }
}

/// LPPERI + 0x8 is the hardware RNG (`WDEV_RND_REG` on this chip). The model is the shared
/// xorshift32 in `esp_periph::rng`; re-exported here so `esp32c6::periph::Rng` keeps working.
pub use esp_periph::Rng;

/// Seed the efuse block the way this C6 reads back (a Waveshare ESP32-C6-LCD-1.47, MAC
/// dc:1e:d5:6e:8c:dc, `hw/c6-efuse.txt`): wafer v0.1, package 1, block revision v0.3, embedded
/// flash present. BLK1 word 3 (bits 96..127) holds WAFER_VERSION_MINOR (bit 114, 4 bits),
/// WAFER_VERSION_MAJOR (118), PKG_VERSION (120), BLK_VERSION_MINOR (123), BLK_VERSION_MAJOR (126);
/// word 4 holds FLASH_CAP (128) and FLASH_VENDOR (133). The bootloader prints the wafer and block
/// revisions on every boot and refuses an app whose `min_chip_rev` is above the wafer version.
pub fn efuse_c6(mac: [u8; 6], rev_major: u32, rev_minor: u32, pkg: u32, blk_major: u32, blk_minor: u32) -> Efuse {
    let mut e = Efuse::new(mac);
    e.write(0x48, (mac[0] as u32) << 8 | mac[1] as u32 | 0xfffe << 16);       // BLK1 word 1: MAC high, MAC_EXT ff:fe
    e.write(0x50, (rev_minor & 0xf) << 18 | (rev_major & 3) << 22 | (pkg & 7) << 24 | (blk_minor & 7) << 27 | (blk_major & 3) << 30);
    e.write(0x54, 1 | 1 << 5);                                                 // FLASH_CAP = 1 (4 MB), FLASH_VENDOR = 1
    e.write(0x6c, 0);                                                          // (the S3 layout's BLK_VERSION_MAJOR lives elsewhere here)
    e
}

/// A timer group at reset: the crystal clocks its timer and watchdog. RTC_CALI_CLK_SEL measures 0
/// or 3 the RC_SLOW, 1 the RC_FAST (divided by 32 from chip v0.1 on, `rtc_time.c`) and 2 the 32 kHz
/// clock of PCR_32K_SEL, where no board has its crystal.
fn timer_group() -> TimerGroup {
    let mut g = TimerGroup::with_wdt(1, (40, 80));
    g.set_timer_clock(0, 40_000_000);
    g.cal_hz = [esp_periph::RTC_SLOW_HZ, esp_periph::timg::RC_FAST_HZ / 32, 0, esp_periph::RTC_SLOW_HZ];
    g
}

#[derive(emu_snap::Snap)]
pub struct Peripherals {
    /// the signals between the peripherals and the pads (`esp_periph::fabric`), and the I2S clocks on
    /// them
    pub fabric: Fabric,
    pub i2s_clocks: Clocks,
    /// PCNT, the pulse counters
    pub pcnt: Pcnt,
    pub adc: esp_periph::sar_adc::SarAdc,
    pub uart: [Uart; 2],
    pub usb: UsbSerialJtag,
    pub systimer: Systimer,
    pub timg: [TimerGroup; 2],
    pub gpio: Gpio,
    pub io_mux: RegRam,
    pub i2c: esp_periph::i2c::I2c,
    pub efuse: Efuse,
    pub spi0: SpiMemC6,
    pub spi1: SpiMemC6,
    pub sha: Sha,
    pub aes: Aes,
    pub rsa: Rsa,
    pub ecc: esp_periph::ecc::Ecc,
    pub rmt: RmtC6,
    pub gdma: GdmaC6,
    pub spi2: GpSpi,
    pub radio: Ieee802154,
    /// the modem baseband block: the PHY library's channel-switch handshake (`wifi.rs`)
    pub modem_bb: ModemBb,
    /// the 802.11 MAC, as far as the WiFi library has asked for it (`wifi.rs`)
    pub wifi_mac: WifiMac,
    /// the MAC's TSF, TBTT and TSF timers
    pub wifi_time: MacTimeBlock,
    /// the SDIO slave: the far end of a host's SD slot when the chip is a co-processor
    pub sdio: esp_periph::sdio_slave::SdioSlave,
    /// the BLE controller's block cipher (0x600A9400, `ble_sec.rs`)
    pub ble_sec: crate::ble_sec::BleSec,
    /// the modem's LP timer (0x600AE000, `modem_lp_timer.rs`): the BLE controller's sleep clock
    pub modem_lp_timer: crate::modem_lp_timer::ModemLpTimer,
    /// the BLE baseband (0x600A1000, `ble_bb.rs`), clocked from the firmware's first access
    pub ble_bb: crate::ble_bb::BleBb,
    pub intmtx: IntMatrix,
    pub intc: Intc,
    pub cache: Cache,
    pub lpsys: LpSys,
    /// REGDMA (`esp_periph::regdma`)
    pub pau: esp_periph::regdma::Pau,
    /// sleep and wake-up (0x600B0000, `esp_periph::pmu`)
    pub pmu: esp_periph::pmu::Pmu,
    /// UARTs that received during the sleep, as wake-up sources
    pub pmu_events: u32,
    pub pcr: Pcr,
    pub ana_mst: AnaMst,
    pub assist_debug: AssistDebug,
    pub rng: Rng,
    /// CLINT_MINT_SIP: the machine software interrupt, core-local interrupt 3
    pub msip: bool,
    /// the CPU-subsystem window behind the PLIC: user-level PLIC and the CLINT's timer, unmodelled
    pub cpu_sub: RegRam,
    /// register RAM behind unmodelled blocks, first-touch logging, pc attribution
    pub misc: Misc,
    pub spi_exec: bool,
    clock: ClockTree<4>,
    last_status: [u32; 4],
    pub ledc: Ledc,
    /// I2S0 (0x6000C000): the S3's model; its clock dividers are mirrored in from PCR
    pub i2s: esp_periph::I2s,
    pub mcpwm: Mcpwm,
}

// Every peripheral, where it sits (4 KB block number from 0x60000000), and its interrupt sources.
device_set! { Peripherals; inline always; clock: (clock) CPU_HZ, [(ClockDomain::Systimer, 10), (ClockDomain::Apb, 2), (ClockDomain::RtcSlow, 1067), (ClockDomain::Cpu, 1)];
    0x12 "PCNT" (pcnt) => [62];
    0x04 "I2C0" (i2c) => [src::I2C_EXT0];
    0x0e "APB_SARADC" (adc) => [];
    0x00 "UART0" (uart[0]) => [src::UART0];
    0x01 "UART1" (uart[1]) => [src::UART1];
    0x02 "SPI0" (spi0) => [];
    0x03 "SPI1" (spi1) => [];
    0x06 "RMT" (rmt) => [src::RMT];
    0x07 "LEDC" optional (ledc) => [src::LEDC];
    0x0c "I2S0" (i2s) => [src::I2S];
    0x08 "TIMG0" (timg[0]) => [src::TG0_T0, NO_SOURCE, src::TG0_WDT];
    0x09 "TIMG1" (timg[1]) => [src::TG1_T0, NO_SOURCE, src::TG1_WDT];
    0x0a "SYSTIMER" (systimer) => [src::SYSTIMER_T0, src::SYSTIMER_T1, src::SYSTIMER_T2];
    0x0f "USB_SERIAL_JTAG" (usb) => [src::USB_SERIAL_JTAG];
    0x10 "INTMTX" (intmtx) => [];
    0x14 "MCPWM" optional (mcpwm) => [src::MCPWM0];
    0x16 "HINF" (sdio) => [src::SLC0];
    0x17 "SLC" alias (sdio) delta 0x1000 => [];
    0x18 "SLCHOST" alias (sdio) delta 0x2000 => [];
    // three channels; the model numbers its sources out 0..4 then in 0..4
    0x80 "GDMA" (gdma) => [src::DMA_OUT_CH0, src::DMA_OUT_CH0 + 1, src::DMA_OUT_CH0 + 2, NO_SOURCE, NO_SOURCE, src::DMA_IN_CH0, src::DMA_IN_CH0 + 1, src::DMA_IN_CH0 + 2, NO_SOURCE, NO_SOURCE];
    0x81 "SPI2" (spi2) => [src::GPSPI2];
    0x88 "AES" (aes) => [src::AES];
    0x89 "SHA" (sha) => [];
    0x8a "RSA" (rsa) => [src::RSA];
    0x8b "ECC" (ecc) => [76];
    0x90 "IO_MUX" (io_mux) => [];
    0x91 "GPIO" (gpio) => [src::GPIO, src::GPIO + 1];                // GPIO, GPIO_NMI
    0x96 "PCR" (pcr) => [];
    0xa0 "MODEM_BB" (modem_bb) => [];
    0xa1 "BLE_BB" optional (ble_bb) => [src::BT_MAC];
    0xa3 "IEEE802154" (radio) => [src::ZB_MAC];
    0xa4 "WIFI_MAC" (wifi_mac) => [src::WIFI_MAC];
    0xad "WIFI_TIME" (wifi_time) => [src::WIFI_PWR];
    0xa9 "BLE_SEC" (ble_sec) delta -0x400 @ 0x400..=0x4ff => [];
    0xae "MODEM_LP_TIMER" (modem_lp_timer) @ 0x000..=0x7ff => [];
    0xaf "I2C_ANA_MST" (ana_mst) delta -0x800 @ 0x800..=0xfff => [];
    0x93 "PAU" (pau) => [32];
    0xb0 "PMU" (pmu) @ 0x000..=0x3ff => [src::PMU];
    // the four LP blocks below are one device
    0xb0 "LP_CLKRST" (lpsys) delta -0x400 @ 0x400..=0x7ff => [src::LP_RTC_TIMER, src::LP_WDT];
    0xb0 "EFUSE" (efuse) delta -0x800 @ 0x800..=0xbff => [];
    0xb0 "LP_TIMER" alias (lpsys) @ 0xc00..=0xfff => [];
    0xb1 "LP_AON" alias (lpsys) delta 0x400 @ 0x000..=0x3ff => [];
    0xb1 "LP_WDT" alias (lpsys) delta -0x400 @ 0xc00..=0xfff => [];
    0xb2 "LPPERI_RNG" (rng) @ 0x808..=0x80b => [];
    0xc2 "ASSIST_DEBUG" (assist_debug) => [];
    0xc5 "INTPRI" (intc) => [src::FROM_CPU0, src::FROM_CPU0 + 1, src::FROM_CPU0 + 2, src::FROM_CPU0 + 3];
    0xc8 "CACHE" (cache) => [];
}

impl DeviceSet for Peripherals {
    const BASE: u32 = PERIPH_BASE;
    fn regspec() -> &'static [esp_periph::regcheck::RegSpec] { esp_periph::regspec!("regspec.txt") }
    fn block_name(block: u32) -> &'static str { Peripherals::block_name(block) }
    fn misc(&self) -> &Misc { &self.misc }
    fn misc_mut(&mut self) -> &mut Misc { &mut self.misc }
    fn pre_access(&mut self, block: u32, off: u32, write: bool) {
        if block == 0x91 && !write && matches!(off, 0x3c | 0x40) { self.show_signals(); }                   // GPIO_IN, IN1
        if block == 0x10 && !write && (0x134..=0x13c).contains(&off) { self.intmtx.status = self.source_status(); }
        if block == 0x0e { self.adc.now_cycles = self.clock.cycles(); self.show_signals(); self.adc.analog.pads = { let (high, half, _) = self.gpio.analog_levels(); (high, half) }; }
        if block == 0xb2 { self.rng.now = self.clock.cycles() as u32; }
        if block == 0xa3 { self.radio.log_unknown = self.misc.log_unknown; }
        if block == 0xa1 && !self.ble_bb.enabled() { self.ble_bb.enable_at(self.clock.cycles() / 10); mmio::Dispatch::refresh_optional(self, 0xa1); }
    }
}

impl Peripherals {
    pub fn new(mac: [u8; 6]) -> Self {
        Peripherals {
            fabric: Fabric::new(CPU_HZ, (97, 4)), i2s_clocks: Clocks::new(5, CPU_HZ), pcnt: Pcnt::new(4, 2),
            adc: esp_periph::sar_adc::SarAdc::new(true, CPU_HZ),
            uart: [Uart::new(UartLayout::C6), Uart::new(UartLayout::C6)], usb: UsbSerialJtag::new(CPU_HZ).with_line_registers(), systimer: Systimer::new(),
            timg: [timer_group(), timer_group()], gpio: { let mut g = Gpio::new(); g.func_out_sel.fill(128); g.output_mask = 0xff; g.constant_one = 0x38; g }, io_mux: RegRam::new(), i2c: esp_periph::i2c::I2c::new().with_bus_time(40_000_000), ledc: Ledc::new(LedcLayout::C6), i2s: esp_periph::I2s::new(CPU_HZ), mcpwm: Mcpwm::new(87, 8),
            efuse: efuse_c6(mac, 0, 1, 1, 0, 3),
            spi0: SpiMemC6({ let mut s = SpiMem::new(false); s.has_psram = false; s }),
            spi1: SpiMemC6({ let mut s = SpiMem::new(true); s.has_psram = false; s }),   // no PSRAM on the C6
            sha: Sha::new(), aes: Aes::new(), rsa: Rsa::new(), ecc: esp_periph::ecc::Ecc::new(esp_periph::ecc::ECC_C6),
            rmt: RmtC6::new(CPU_HZ), gdma: GdmaC6::new(), spi2: GpSpi::new(), radio: Ieee802154::new(), modem_bb: ModemBb::new(), wifi_mac: WifiMac::new(), wifi_time: MacTimeBlock::new(&esp_periph::mac_time::C6, CPU_HZ), sdio: esp_periph::sdio_slave::SdioSlave::new(esp_periph::sdio_slave::link()), ble_sec: crate::ble_sec::BleSec::new(), modem_lp_timer: crate::modem_lp_timer::ModemLpTimer::new(CPU_HZ / 10 / 100_000, crate::modem_lp_timer::ARM_C6), ble_bb: crate::ble_bb::BleBb::new(CPU_HZ / 10 / 1_000_000),
            intmtx: IntMatrix::new(), intc: Intc::new(), cache: Cache::new(), lpsys: LpSys::new(), pmu: esp_periph::pmu::Pmu::new(esp_periph::pmu::PMU_C6), pau: esp_periph::regdma::Pau::new(esp_periph::regdma::PAU_C6), pmu_events: 0, pcr: Pcr::new(), ana_mst: AnaMst::new(), assist_debug: AssistDebug::new(),
            rng: Rng::new(), msip: false, cpu_sub: RegRam::new(),
            misc: Misc::new(), spi_exec: false, clock: Self::new_clock(),
            last_status: [0; 4],
        }
    }

    pub fn block_name(block: u32) -> &'static str {
        match block {
            0x00 => "UART0", 0x01 => "UART1", 0x02 => "SPI0", 0x03 => "SPI1", 0x04 => "I2C0", 0x05 => "UHCI0",
            0x06 => "RMT", 0x07 => "LEDC", 0x08 => "TIMG0", 0x09 => "TIMG1", 0x0a => "SYSTIMER", 0x0b => "TWAI0",
            0x0c => "I2S", 0x0d => "TWAI1", 0x0e => "APB_SARADC", 0x0f => "USB_SERIAL_JTAG", 0x10 => "INTMTX",
            0x11 => "ATOMIC", 0x12 => "PCNT", 0x13 => "SOC_ETM", 0x14 => "MCPWM", 0x15 => "PARL_IO", 0x16 => "HINF",
            0x17 => "SLC", 0x18 => "SLCHOST", 0x19 => "PVT_MONITOR", 0x80 => "GDMA", 0x81 => "SPI2", 0x88 => "AES",
            0x89 => "SHA", 0x8a => "RSA", 0x8b => "ECC_MULT", 0x8c => "DS", 0x8d => "HMAC", 0x90 => "IO_MUX",
            0x91 => "GPIO", 0x92 => "MEM_MONITOR", 0x93 => "PAU", 0x95 => "HP_SYSTEM", 0x96 => "PCR", 0x98 => "TEE",
            0x99 => "HP_APM", 0x9f => "MISC", 0xa0 => "MODEM_BB", 0xa3 => "IEEE802154", 0xa4 => "WIFI_MAC", 0xa9 => "MODEM_SYSCON", 0xaf => "I2C_ANA_MST", 0xb0 => "PMU/LP_CLKRST/EFUSE/LP_TIMER",
            0xb1 => "LP_AON/LP_UART/LP_I2C/LP_WDT", 0xb2 => "LP_IO/LP_I2C_ANA/LPPERI/LP_ANA_PERI",
            0xb3 => "LP_TEE/LP_APM/OTP_DEBUG", 0xc0 => "TRACE", 0xc2 => "ASSIST_DEBUG", 0xc5 => "INTPRI", 0xc8 => "CACHE",
            _ => "?",
        }
    }

    pub fn uart_route(&self, port: usize) -> esp_soc::uart::UartRoute {
        let clock = self.pcr.read(4 + port as u32 * 12);
        esp_soc::uart::UartPins::C6.route(port, &self.gpio, &self.io_mux,
            self.uart[port].baud(clock, 20_000_000))
    }

    /// Something arrived at UART `n`: its edges wake a sleeping chip.
    pub fn uart_wakes(&mut self, n: usize) { if self.pmu.busy() { self.pmu_events |= self.pmu.layout.uart[n.min(1)]; } }

    pub fn uart_pin_input(&mut self, input: &esp_soc::uart::UartInput) {
        let routes: [_; 2] = std::array::from_fn(|port| self.uart_route(port));
        esp_soc::uart::uart_pin_input(&mut self.uart, input, &routes);
    }

    pub fn read32(&mut self, addr: u32) -> u32 { mmio::read32(self, addr) }

    fn i2c_pin(&self, signal: usize) -> Option<u8> {
        esp_soc::pins::ChipPins::C6.routes(&self.gpio, &self.io_mux).i2c_pin(signal)
    }

    /// A register write that may change where the signals go, or a level.
    fn signals_written(&mut self, addr: u32, v: u32) {
        let addr = addr.wrapping_sub(PERIPH_BASE);
        let off = addr & 0xfff;
        match addr >> 12 {
            0x91 => if off >= 0x74 {
                self.fabric.dirty = true;
                self.uart_pads().route();
            }
            0x90 => if let Some(pin) = off.checked_sub(0x4).map(|o| o / 4).filter(|&n| n < 31) {
                self.gpio.set_pad(pin as u8, v);
                self.gpio.set_input_enable(pin as u8, v & 1 << 9 != 0);              // FUN_IE
            }
            0x06 | 0x12 | 0x14 => self.fabric.dirty = true,
            0x96 => { self.fabric.dirty = true; self.i2s_clocked(); self.uart_clocks(); }
            0x00 | 0x01 if off == 0x20 => self.fabric.dirty = true,          // CONF0.AUTOBAUD_EN
            0x0c => self.i2s_clocked(),
            0x07 => {}
            _ => return,
        }
        self.settle_signals();
    }
    /// The clocks the I2S units put out now. MCLK is not modelled.
    fn i2s_clocked(&mut self) {
        for (unit, tx, bck, ws) in [(&self.i2s, true, 13, 14), (&self.i2s, false, 16, 17)] {
            let hz = unit.side(tx).clocks_hz(if tx { unit.tx_running() } else { unit.rx_running() });
            self.i2s_clocks.set_hz(bck - 13, hz.0);
            self.i2s_clocks.set_hz(ws - 13, hz.1);
        }
    }
    /// The UARTs' source clocks.
    fn uart_clocks(&mut self) {
        for n in 0..2 {
            let hz = Uart::sclk_hz(self.pcr.read(4 + 12 * n as u32), [0, 80_000_000, 17_500_000, 40_000_000]);
            self.uart[n].set_source(hz, CPU_HZ, 10);
        }
    }
    /// The UARTs as the pads connect them.
    fn uart_pads(&mut self) -> UartPads<'_, 2> {
        let [uart0, uart1] = &mut self.uart;
        UartPads { uarts: [uart0, uart1], gpio: &self.gpio, signals: [6, 9] }
    }
    /// Let the signals between the peripherals and the pads follow what happened up to now.
    #[inline]
    fn settle_signals(&mut self) {
        if self.fabric.watched() { self.settle_fabric(); } else { self.gpio.input_changes.clear(); }
    }
    /// The pads as a read finds them: signals nobody follows are only brought up to date here.
    #[inline]
    fn show_signals(&mut self) { if self.fabric.active() && !self.fabric.watched() { self.settle_fabric(); } }
    #[inline(never)]
    fn settle_fabric(&mut self) {
        let Peripherals { fabric, gpio, ledc, i2s_clocks, rmt, mcpwm, pcnt, uart: [uart0, uart1], clock, .. } = self;
        // (`soc/gpio_sig_map.h`)
        fabric.settle(gpio, &mut [
            Part { outputs: (0, 6), inputs: &[], device: ledc },
            Part { outputs: (71, 2), inputs: &[(71, 2, 0)], device: &mut rmt.rmt },
            Part { outputs: (87, 6), inputs: &[(87, 9, 0)], device: mcpwm },
            Part { outputs: (13, 5), inputs: &[], device: i2s_clocks },
            Part { outputs: (0, 0), inputs: &[(101, 16, 0)], device: pcnt },
            Part { outputs: (6, 1), inputs: &[(6, 1, 0)], device: uart0 },
            Part { outputs: (9, 1), inputs: &[(9, 1, 0)], device: uart1 },
        ], clock.cycles());
        self.refresh_optional(0x14);
    }

    pub fn write32(&mut self, addr: u32, v: u32) {
        self.write_register(addr, v);
        self.signals_written(addr, v);
    }

    fn write_register(&mut self, addr: u32, v: u32) {
        if addr == 0x6000_4004 && v & (1 << 5) != 0 && self.i2c.has_pinned_devices() {
            self.i2c.set_pins(self.i2c_pin(46).zip(self.i2c_pin(45)));
        }
        if addr == PERIPH_BASE + 0x96034 && v & 2 != 0 { self.ledc = Ledc::new(LedcLayout::C6); }
        if addr == PERIPH_BASE + 0x9609c && v & 2 != 0 { self.mcpwm = Mcpwm::new(87, 8); }
        if mmio::write32(self, addr, v).contains(WriteEffect::SPI_EXEC) { self.spi_exec = true; }
        if addr == PERIPH_BASE + 0x96034 || addr == PERIPH_BASE + 0x96038 {
            let conf = self.pcr.read(0x34); let clock = self.pcr.read(0x38);
            self.ledc.external_clock_hz = if conf & 3 != 1 || clock & (1 << 22) == 0 { 0 } else { match (clock >> 20) & 3 { 1 => 80_000_000, 2 => 17_500_000, 3 => 40_000_000, _ => 0 } };
            self.refresh_optional(0x07);
        }
        // PCR_RMT_SCLK_CONF: DIV_A [5:0], DIV_B [11:6], DIV_NUM [19:12], SEL [21:20], EN [22]
        // (`rmt_ll_set_group_clock_src`)
        if addr == PERIPH_BASE + 0x96030 && v & (1 << 22) != 0 {
            let source = match (v >> 20) & 3 { 1 => 80_000_000, 2 => 17_500_000, 3 => 40_000_000, _ => 0 };
            self.rmt.rmt.set_group_clock(source, (v >> 12) & 0xff, v & 0x3f, (v >> 6) & 0x3f);
        }
        // PCR_TIMERGROUPn_{TIMER,WDT}_CLK_CONF (0x40, 0x44; 0x4c, 0x50): SEL [21:20], EN [22]
        // (`timer_ll_set_clock_source`, `mwdt_ll_set_clock_source`)
        if let Some(n) = match addr.wrapping_sub(PERIPH_BASE + 0x96000) { 0x40 | 0x44 => Some(0), 0x4c | 0x50 => Some(1), _ => None } {
            let hz = |c: u32| if c & (1 << 22) == 0 { 0 } else { match (c >> 20) & 3 { 0 => 40_000_000, 1 => 80_000_000, 2 => 17_500_000, _ => 0 } };
            self.timg[n].set_timer_clock(0, hz(self.pcr.read(0x40 + 0xc * n as u32)));
            self.timg[n].set_wdt_clock(hz(self.pcr.read(0x44 + 0xc * n as u32)));
        }
        // PCR_I2S_{TX,RX}_CLKM_CONF (0x70, 0x78): DIV_NUM [19:12], SEL [21:20], EN [22]; the
        // *_DIV_CONF (0x74, 0x7c) have the S3's x/y/z/yn1 layout (esp32c6 pcr_reg.h). The model
        // reads them in its own CLKM_CONF layout (DIV_NUM [7:0], ACTIVE 26, SEL [28:27]) at 0x34/0x3c
        // and 0x30/0x38, as on the C5.
        if let Some(o) = match addr.wrapping_sub(PERIPH_BASE + 0x96000) { 0x70 => Some(0x34), 0x74 => Some(0x3c), 0x78 => Some(0x30), 0x7c => Some(0x38), _ => None } {
            let w = if o == 0x34 || o == 0x30 { ((v >> 12) & 0xff) | ((v >> 22) & 1) << 26 | ((v >> 20) & 3) << 27 } else { v };
            Device::write(&mut self.i2s, o, w);
        }
        if addr == PERIPH_BASE + 0x9609c || addr == PERIPH_BASE + 0x960a0 {
            let conf = self.pcr.read(0x9c); let clock = self.pcr.read(0xa0);
            let source = match (clock >> 20) & 3 { 1 => 160_000_000, 2 => 40_000_000, 3 => 17_500_000, _ => 0 };
            self.mcpwm.source_hz = source / (((clock >> 12) & 0xff) + 1) as u64;
            self.mcpwm.capture_hz = self.mcpwm.source_hz;                 // `SOC_MCPWM_CAPTURE_CLK_FROM_GROUP`
            self.mcpwm.clock_enabled = conf & 3 == 1 && clock & (1 << 22) != 0 && source != 0;
            self.refresh_optional(0x14);
        }
    }

    /// The CPU-subsystem window (0x20001000): the machine-level PLIC is the interrupt controller,
    /// with the CLINT's software interrupt at +0x800. The user-level PLIC and the CLINT's timers read
    /// back what was written.
    pub fn cpu_sub_read(&mut self, off: u32) -> u32 {
        match off { 0..0x400 => self.intc.plic_read(off), 0x800 => self.msip as u32, _ => self.cpu_sub.read(off) }
    }
    pub fn cpu_sub_write(&mut self, off: u32, v: u32) {
        match off { 0..0x400 => self.intc.plic_write(off, v), 0x800 => self.msip = v & 1 != 0, _ => self.cpu_sub.write(off, v) }
    }

    /// Advance every clocked device by `cycles` CPU cycles (16 MHz systimer, 80 MHz APB-domain
    /// timers, the RTC slow clock), with delivered-tick accounting so a slow clock never drifts.
    pub fn tick(&mut self, cycles: u64) {
        if self.pmu.busy() { return self.sleep_tick(cycles); }
        Dispatch::tick(self, cycles);
        self.take_wdt_resets();
        self.uart_pads().deliver();
        self.i2s_clocks.tick(cycles);
        if self.fabric.watched() || !self.gpio.input_changes.is_empty() { self.settle_signals(); }
    }
    /// Time while the chip sleeps: the crystal and the PLL are off, only the LP domain counts, and
    /// a source that is active ends it (`esp_periph::pmu`).
    #[inline(never)]
    fn sleep_tick(&mut self, cycles: u64) {
        let mut slow = 0;
        self.clock.advance(&Self::CLOCKS, cycles, |d, t| if d == ClockDomain::RtcSlow { slow = t });
        self.lpsys.tick_slow(slow, true);
        let l = self.pmu.layout;
        let mut active = std::mem::take(&mut self.pmu_events);
        if self.lpsys.alarms.fired() { active |= l.lp_timer; }
        if esp_periph::pmu::gpio_wakes(&self.gpio) { active |= l.gpio; }
        if self.pmu.enabled() & l.ext1 != 0 && self.lpsys.ext1_wakes(&self.gpio) { active |= l.ext1; }
        if self.source_status()[0] & 1 << src::WIFI_MAC != 0 { active |= l.wifi; }
        if self.pmu.step(active) && !self.lpsys.sw_reset { self.lpsys.request_reset(esp_periph::pmu::RST_DEEPSLEEP); }
    }
    /// A timer group's watchdog that reset the chip: the reset the SoC takes next.
    fn take_wdt_resets(&mut self) {
        for g in 0..2 {
            if let Some(system) = self.timg[g].wdt_reset.take() {
                if !self.lpsys.sw_reset { self.lpsys.sw_reset = true; self.lpsys.reset_cause = esp_periph::mwdt::reset_cause(g, system); }
            }
        }
    }

    /// CPU cycles until the earliest device deadline (systimer, TIMG, the radio's air-time and
    /// timer countdowns, a running RMT channel);
    /// `u32::MAX` when nothing is armed. What a host that skips idle time may skip.
    pub fn cycles_until_timer(&self) -> u32 {
        let clocks = self.i2s_clocks.until_ps().map_or(u32::MAX, |ps| (ps as u128 * CPU_HZ as u128 / 1_000_000_000_000).clamp(1, u32::MAX as u128) as u32);
        Dispatch::cycles_until_deadline(self).min(clocks)
    }

    /// Which interrupt sources are asserted right now.
    pub fn source_status(&self) -> [u32; 4] { Dispatch::source_status(self) }

    /// The interrupt the hart is offered: a line of the PLIC, or, below every one of them, the
    /// CLINT's machine software interrupt, which no threshold masks (TRM 1.7.1).
    pub fn interrupt(&self) -> Option<u32> {
        self.intc.lines.pending().or(self.msip.then(|| riscv_rv32::state::local_irq(3)))
    }

    /// Refresh the interrupt matrix; returns true if any source changed.
    pub fn refresh_lines(&mut self) -> bool {
        let st = self.source_status();
        let changed = st != self.last_status;
        self.last_status = st;
        self.intc.lines.update(&self.intmtx.map, &st);
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// PCR_RMT_SCLK_CONF: the crystal over 10 makes a frame of 100 ticks last 25 us, and the
    /// transmitter's STATUS has the C6's fields.
    #[test]
    fn the_rmt_runs_from_the_clock_the_pcr_selects() {
        let mut p = Peripherals::new([0; 6]);
        p.write32(0x6009_6030, 1 << 22 | 3 << 20 | 9 << 12);
        p.write32(0x6000_6400, 50 | 1 << 15 | 50 << 16);
        p.write32(0x6000_6404, 0);
        p.write32(0x6000_6010, 1 << 16 | 1 << 8 | 1);
        let us = CPU_HZ / 1_000_000;
        p.tick(20 * us);
        assert_eq!((p.read32(0x6000_6038) & 1, p.read32(0x6000_6028) >> 9 & 7), (0, 2));
        p.tick(6 * us);
        assert_eq!((p.read32(0x6000_6038) & 1, p.read32(0x6000_6028) & 0x3ffff), (1, 2), "ended, MEM_RADDR_EX past the marker");
    }

    /// esp-hal's `SoftwareInterrupt::raise` waits until the status word shows the source.
    #[test]
    fn the_matrix_shows_the_asserted_sources() {
        let mut p = Peripherals::new([0; 6]);
        let status = |p: &mut Peripherals| [0x134, 0x138, 0x13c].map(|o| p.read32(0x6001_0000 + o));
        assert_eq!(status(&mut p), [0; 3]);
        p.write32(0x600c_5090, 1);                  // INTPRI_CPU_INTR_FROM_CPU_0
        assert_eq!(status(&mut p), [1 << src::FROM_CPU0, 0, 0]);
        p.write32(0x6001_0134, 0);                  // read-only
        assert_eq!(status(&mut p), [1 << src::FROM_CPU0, 0, 0]);
        p.write32(0x600c_5090, 0);
        assert_eq!(status(&mut p), [0; 3]);
    }
}
