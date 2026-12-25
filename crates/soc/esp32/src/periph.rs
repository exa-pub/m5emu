//! The classic ESP32's peripherals. Models that are particular to this chip are here (DPORT
//! with the interrupt matrix and the APP CPU controls, the GPIO and IO_MUX register maps,
//! RTC_CNTL, eFuse, the WiFi MAC); SPI, I2S, the timer groups and the crypto accelerators have
//! their own files; UART and I2C come from `esp-periph` in their classic configuration.
//!
//! Blocks are numbered from 0x3FF0_0000 in 4 KiB steps. The same registers are reachable from
//! 0x6000_0000 (the AHB side of the APB bridge, 0x6000_0000 = 0x3FF4_0000); the bus folds that
//! alias before it gets here. A block nothing models answers from the register description
//! (`src/regspec.txt`, `esp_periph::mmio`): its reset value until written; an address no
//! register has reads what was written.
use crate::crypto::{Aes, Rsa, Sha};
use crate::i2s::I2s;
use crate::rmt::Rmt;
use crate::spi::Spi;
use crate::timg::TimerGroup;
use emu_core::{ClockDomain, ClockTree};
use crate::i2c::I2c32;
use esp_periph::fabric::{Clocks, Fabric, Part};
use esp_periph::pcnt::Pcnt;
use esp_periph::rtc_io::{self, RtcIo};
use esp_periph::sleep::{self, Sleep, Woke};
use esp_periph::{device_set, mmio, Device, DeviceSet, Dispatch, Gpio, Misc, RegRam, Uart, UartLayout, uart::UartPads, WriteEffect};

pub const PERIPH_BASE: u32 = 0x3FF0_0000;
pub const PERIPH_END: u32 = 0x3FF8_0000;
pub const CPU_HZ: u64 = 240_000_000;
/// DMA link registers hold the low 20 bits of an address in this megabyte.
pub const DMA_ADDR_BASE: u32 = 0x3FF0_0000;

// interrupt sources (soc/esp32/include/soc/soc.h, ETS_*_INTR_SOURCE)
pub const SRC_WIFI_MAC: usize = 0;
pub const SRC_RWBT: usize = 6;
pub const SRC_RWBLE: usize = 7;
pub const SRC_TG0_T0: usize = 14;
pub const SRC_TG1_T0: usize = 18;
pub const SRC_GPIO: usize = 22;
pub const SRC_FROM_CPU0: usize = 24;
pub const SRC_SPI0: usize = 28;
pub const SRC_SPI1: usize = 29;
pub const SRC_SPI2: usize = 30;
pub const SRC_SPI3: usize = 31;
pub const SRC_I2S0: usize = 32;
pub const SRC_I2S1: usize = 33;
pub const SRC_UART0: usize = 34;
pub const SRC_UART1: usize = 35;
pub const SRC_UART2: usize = 36;
pub const SRC_PWM0: usize = 39;
pub const SRC_PWM1: usize = 40;
pub const SRC_RTC_CORE: usize = 46;
pub const SRC_RMT: usize = 47;
pub const SRC_I2C0: usize = 49;
pub const SRC_I2C1: usize = 50;
pub const SRC_RSA: usize = 51;
pub const SRC_FRC_TIMER1: usize = 56;
pub const SRC_FRC_TIMER2: usize = 57;
pub const NUM_SOURCES: usize = 69;

// GPIO matrix signals (soc/esp32/include/soc/gpio_sig_map.h)
pub const SIG_HSPICS0: u32 = 11;
pub const SIG_I2CEXT0_SCL: u32 = 29;
pub const SIG_I2CEXT0_SDA: u32 = 30;
pub const SIG_HSPICS1: u32 = 61;
pub const SIG_VSPICS0: u32 = 68;
pub const SIG_I2CEXT1_SCL: u32 = 95;
pub const SIG_I2CEXT1_SDA: u32 = 96;
pub const SIG_RMT_OUT0: u32 = 87;
/// I2S0I_V_SYNC_IDX, the camera VSYNC input (soc/gpio_sig_map.h)
pub const SIG_I2S0I_V_SYNC: u32 = 191;
pub const SIG_GPIO: u32 = 256;
pub const SIG_PWM0_OUT0A: u32 = 32;
pub const SIG_PWM1_OUT0A: u32 = 108;
/// SIG_IN_FUNC224_IDX .. 228: input signals the matrix passes to the output of the same number
pub const SIG_IN_FUNC224: u32 = 224;
pub const SRC_LEDC: usize = 43;
pub const SRC_PCNT: usize = 48;

// ------------------------------------------------------------------ DPORT
/// DPORT: system control. What is modelled: the APP CPU's reset / clock gate / stall / boot
/// address, the cache control handshakes the ROM waits on, the software interrupts, and the
/// interrupt matrix (one 5-bit CPU interrupt number per source and core). The cache MMU tables
/// at 0x3FF1_0000 belong to the bus.
#[derive(emu_snap::Snap)]
pub struct Dport {
    pub ram: RegRam,
    pub map: [[u32; NUM_SOURCES]; 2],
    /// live source status, refreshed before a read of the status registers
    pub status: [u32; 4],
    pub from_cpu: [bool; 4],
    /// APPCPU_CTRL_A (bit 0: held in reset), _B (bit 0: clock enabled), _C (bit 0: stalled), _D (boot address)
    pub appcpu: [u32; 4],
}

impl Default for Dport { fn default() -> Self { Self::new() } }

impl Dport {
    pub fn new() -> Self {
        let mut d = Dport { ram: RegRam::new(), map: [[16; NUM_SOURCES]; 2], status: [0; 4], from_cpu: [false; 4], appcpu: [1, 0, 0, 0] };
        for &(off, v) in &[(0x044u32, 0x8ffu32), (0x05c, 0x8ff), (0x0c0, 0xf9c1_e06f), (0x0cc, 0xfffc_e030), (0x0d0, 0), (0x0d4, 255), (0x0d8, 0x0200_1001)] { d.ram.write(off, v); }
        d
    }
    pub fn read(&self, off: u32) -> u32 {
        match off {
            0x02c..=0x038 => self.appcpu[((off - 0x2c) / 4) as usize],
            0x0dc..=0x0e8 => self.from_cpu[((off - 0xdc) / 4) as usize] as u32,
            0x0ec | 0x0f8 => self.status[0],
            0x0f0 | 0x0fc => self.status[1],
            0x0f4 | 0x100 => self.status[2],
            0x104..=0x214 => self.map[0][((off - 0x104) / 4) as usize],
            0x218..=0x328 => self.map[1][((off - 0x218) / 4) as usize],
            0x3f0 | 0x418 => 1 << 7,                       // PRO / APP_DCACHE_DBUG0: cache state machine idle
            0xffc => 0x0160_5190,
            // CPU_PER_CONF, the cache controls, the Bluetooth low-power clock: kept and used
            0x03c | 0x040 | 0x058 | 0x0d4 | 0x0d8 => self.ram.read(off),
            _ => self.ram.fallback_read(off),
        }
    }
    pub fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off {
            0x02c..=0x034 => self.appcpu[((off - 0x2c) / 4) as usize] = v & 1,
            0x038 => self.appcpu[3] = v,
            // PRO / APP_CACHE_CTRL: a flush requested (bit 4) is done (bit 5) at once
            0x040 | 0x058 => self.ram.write(off, if v & (1 << 4) != 0 { (v & !(1 << 4)) | (1 << 5) } else { v }),
            0x0dc..=0x0e8 => self.from_cpu[((off - 0xdc) / 4) as usize] = v & 1 != 0,
            0x0ec..=0x100 => {}
            0x104..=0x214 => { self.map[0][((off - 0x104) / 4) as usize] = v & 0x1f; return WriteEffect::INTMAP; }
            0x218..=0x328 => { self.map[1][((off - 0x218) / 4) as usize] = v & 0x1f; return WriteEffect::INTMAP; }
            0x03c | 0x0d4 | 0x0d8 => self.ram.write(off, v),
            _ => self.ram.fallback_write(off, v),
        }
        WriteEffect::NONE
    }
}
impl Device for Dport {
    fn read(&mut self, off: u32) -> u32 { Dport::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { Dport::write(self, off, v) }
    fn irq_sources(&self) -> u64 { self.from_cpu.iter().enumerate().fold(0, |m, (i, &on)| m | (on as u64) << i) }
}

// ------------------------------------------------------------------ GPIO and IO_MUX
/// The GPIO matrix with the classic register map (soc/gpio_reg.h): the output / enable / input
/// / status words sit where the shared model has them; the per-CPU interrupt views, the pin
/// configuration and the function-select tables are at this chip's offsets, and a pin's
/// interrupt goes to the PRO CPU through enable bit 15 and to the APP CPU through bit 13.
#[derive(emu_snap::Snap)]
pub struct Gpio32 { pub g: Gpio, pin_cfg: [u32; 40],
                    /// pins whose interrupt is enabled for the PRO CPU and for the APP CPU
                    enabled: [u64; 2] }

impl Default for Gpio32 { fn default() -> Self { Self::new() } }

impl Gpio32 {
    pub fn new() -> Self { let mut g = Gpio::with_pins(40); g.latch_straps(0x13); g.input_select = 0x80; Gpio32 { g, pin_cfg: [0; 40], enabled: [0; 2] } }
    /// Whether an interrupt of a pin enabled for `core` is up: the source reaches each CPU's matrix
    /// as that CPU's own.
    pub fn irq_for(&self, core: usize) -> bool { self.g.irq() && self.status() & self.enabled[core] != 0 }
    /// The status word as the chip shows it: the latched edges, and every pin whose level
    /// interrupt type (4 = low, 5 = high) matches its input now. The shared model raises the
    /// interrupt for such a pin without a status bit; a handler that looks its pin up in STATUS
    /// or PCPU_INT (esp-hal's does) would never find it and never silence it.
    fn status(&self) -> u64 {
        let mut s = self.g.status;
        for pin in 0..40u8 {
            let typ = (self.g.pin[pin as usize] >> 7) & 7;
            if (typ == 4 && !self.g.level(pin)) || (typ == 5 && self.g.level(pin)) { s |= 1 << pin; }
        }
        s
    }
    pub fn read(&mut self, off: u32) -> u32 {
        match off {
            0x044 => self.status() as u32,
            0x050 => (self.status() >> 32) as u32,
            // ACPU_INT, PCPU_INT: the status of the pins enabled for that CPU
            0x060 => (self.status() & self.enabled[1]) as u32, 0x074 => ((self.status() & self.enabled[1]) >> 32) as u32,
            0x068 => (self.status() & self.enabled[0]) as u32, 0x07c => ((self.status() & self.enabled[0]) >> 32) as u32,
            0x000..=0x058 => self.g.read(off),
            0x088..=0x124 => self.pin_cfg[((off - 0x88) / 4) as usize],
            0x130..=0x52c => self.g.read(0x154 + (off - 0x130)),
            0x530..=0x5cc => self.g.read(0x554 + (off - 0x530)),
            _ => { mmio::unmodelled(); 0 }
        }
    }
    pub fn write(&mut self, off: u32, v: u32) {
        match off {
            0x000..=0x058 => self.g.write(off, v),
            0x088..=0x124 => {
                let pin = ((off - 0x88) / 4) as usize;
                self.pin_cfg[pin] = v;
                for (enabled, bit) in self.enabled.iter_mut().zip([15, 13]) { *enabled = *enabled & !(1 << pin) | u64::from(v >> bit & 1) << pin; }
                // either CPU's enable arms the pin: the one GPIO source reaches both matrices
                let armed = v & ((1 << 13) | (1 << 15)) != 0;
                self.g.write(0x74 + (off - 0x88), (v & !(0x1f << 13)) | ((armed as u32) << 13));
            }
            0x130..=0x52c => self.g.write(0x154 + (off - 0x130), v),
            0x530..=0x5cc => self.g.write(0x554 + (off - 0x530), v),
            _ => mmio::unmodelled(),
        }
    }
    /// The pin a peripheral output signal is routed to through the matrix, if any.
    pub fn pin_for_signal(&self, sig: u32) -> Option<u8> { self.g.pin_for_signal(sig).filter(|&p| p < 40) }
    /// A pin driven low as a plain GPIO output (a software chip select).
    pub fn driven_low(&self, pin: u8) -> bool { let m = 1u64 << pin; self.g.enable & m != 0 && self.g.out & m == 0 && self.g.func_out_sel[pin as usize] & 0x1ff == SIG_GPIO }
}
impl Device for Gpio32 {
    fn read(&mut self, off: u32) -> u32 { Gpio32::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { Gpio32::write(self, off, v); WriteEffect::NONE }
    fn irq_sources(&self) -> u64 { self.g.irq() as u64 }
}

/// IO_MUX register offset of each pad (soc/io_mux_reg.h); pads without one are 0.
const IO_MUX_OFFSET: [u16; 40] = [0x44, 0x88, 0x40, 0x84, 0x48, 0x6c, 0x60, 0x64, 0x68, 0x54, 0x58, 0x5c, 0x34, 0x38, 0x30, 0x3c, 0x4c, 0x50, 0x70, 0x74,
                                  0x78, 0x7c, 0x80, 0x8c, 0x90, 0x24, 0x28, 0x2c, 0, 0, 0, 0, 0x1c, 0x20, 0x14, 0x18, 0x04, 0x08, 0x0c, 0x10];
/// Pads whose pull resistors are in the RTC IO block rather than in IO_MUX: (pin, register
/// offset in the RTC block, pull-up bit, pull-down bit) — rtc_io_reg.h / rtc_io_periph.c.
const RTC_PULLS: [(u8, u32, u32, u32); 12] = [
    (25, 0x484, 27, 28), (26, 0x488, 27, 28), (33, 0x48c, 27, 28), (32, 0x48c, 22, 23),
    (4, 0x494, 27, 28), (0, 0x498, 27, 28), (2, 0x49c, 27, 28), (15, 0x4a0, 27, 28),
    (13, 0x4a4, 27, 28), (12, 0x4a8, 27, 28), (14, 0x4ac, 27, 28), (27, 0x4b0, 27, 28),
];

/// Bit of RTC pad n in RTC_CNTL_HOLD_FORCE (`rtc_cntl_reg.h`: ADC1, ADC2, PDAC1, PDAC2, SENSE1..4,
/// TOUCH_PAD0..7, X32P, X32N from bit 0).
const HOLD_FORCE: [u32; 18] = [4, 5, 6, 7, 0, 1, 2, 3, 17, 16, 8, 9, 10, 11, 12, 13, 14, 15];

/// The IO_MUX register offset of pad `pin`.
pub fn io_mux_offset(pin: u8) -> Option<u32> { IO_MUX_OFFSET.get(pin as usize).copied().filter(|&o| o != 0).map(u32::from) }
/// The pad whose IO_MUX register is at `off`.
pub fn io_mux_pin(off: u32) -> Option<u8> { IO_MUX_OFFSET.iter().position(|&o| o != 0 && o as u32 == off).map(|p| p as u8) }

// ------------------------------------------------------------------ RTC_CNTL, RTC IO, SENS
pub const RST_POWERON: u32 = 1;
pub const RST_SW_SYS: u32 = 3;
pub const RST_DEEPSLEEP: u32 = 5;
pub const RST_SW_CPU: u32 = 12;
pub const RST_EXT_CPU: u32 = 14;

/// The RTC domain: RTC_CNTL (0x000), RTC IO (0x400), SENS (0x800). It survives a chip reset.
/// Modelled: the slow-clock counter behind TIME_UPDATE, the reset cause, the software resets
/// in OPTIONS0, deep sleep as a reset with its cause, the retention registers, and the
/// conversion-done bits of the SAR ADC and the touch sensor so their drivers do not spin.
#[derive(emu_snap::Snap)]
pub struct Rtc {
    pub ram: RegRam,
    pub slow_ticks: u64,
    time_latch: u64,
    pub sw_reset: bool,
    /// cause the ROM will read after the reset now pending / last taken
    pub reset_cause: u32,
    /// the APP CPU was reset: OPTIONS0.SW_APPCPU_RST or DPORT_APPCPU_CTRL_A.APPCPU_RESETTING
    pub app_reset: bool,
    /// 12-bit raw result returned for SAR ADC conversions, by pad, where the host set one
    pub adc_raw: [Option<u16>; 40],
    /// what the other pads are at (`Gpio::analog_levels`)
    pads: (u64, u64, u64),
    pub log: bool,
    /// RTC IO at 0x400 (its pad registers are in `ram`), and the chip's sleep
    pub io: RtcIo,
    pub sleep: Sleep,
    /// the RTC pads' levels as `in_levels` last saw them, for a read of RTC_GPIO_IN
    pub io_in: u32,
    /// the RTC watchdog, WDTCONFIG0..WDTWPROTECT at 0x8c..0xa4 (`esp_periph::rwdt`)
    pub wdt: esp_periph::rwdt::Rwdt,
}

impl Default for Rtc { fn default() -> Self { Self::new() } }

impl Rtc {
    pub fn new() -> Self {
        // RTC_CNTL_WDTCONFIG0..4 and WDTWPROTECT at reset (ESP32 SVD)
        let wdt = esp_periph::rwdt::Rwdt::new_esp32([0x0000_4c80, 0x0001_f400, 0x0001_3880, 0xfff, 0xfff], esp_periph::rwdt::WDT_KEY);
        let mut r = Rtc { ram: RegRam::new(), slow_ticks: 0, time_latch: 0, sw_reset: false, reset_cause: RST_POWERON, app_reset: false, adc_raw: [None; 40], pads: (0, 0, 0), io: RtcIo::new(&rtc_io::ESP32), sleep: Sleep::default(), io_in: 0, log: false, wdt };
        r.set_reset_state(RST_POWERON);
        // WAKEUP_STATE, DIG_PWC, DIG_ISO as at reset (`regspec.txt`): the pads' global hold is off
        // (DG_PAD_FORCE_UNHOLD)
        for (off, v) in [(0x38, 0x6000), (0x84, 0x0015_5550), (0x88, 0xaaaa_5000)] { r.ram.write(off, v); }
        r.ram.write(0x70, 0x0000_2210);                    // CLK_CONF: 8 MHz divider and enables as after power-on
        r
    }
    /// RESET_STATE as the ROM reads it: PRO cause, APP cause, both cores on the static vector.
    pub fn set_reset_state(&mut self, pro: u32) {
        let app = if pro == RST_POWERON { RST_EXT_CPU } else { pro };
        self.ram.write(0x34, (pro & 0x3f) | ((app & 0x3f) << 6) | (3 << 12));
    }
    /// SW_CPU_STALL + OPTIONS0: the magic pair that stalls a core (0x86 split over two registers).
    pub fn app_stalled(&self) -> bool { (self.ram.read(0xac) >> 20) & 0x3f == 0x21 && self.ram.read(0x00) & 3 == 2 }
    pub fn read(&mut self, off: u32) -> u32 {
        match off {
            0x00c => self.ram.read(off) | (1 << 30),       // TIME_UPDATE: the latched value is valid
            0x010 => self.time_latch as u32,
            0x014 => (self.time_latch >> 32) as u32 & 0xffff,
            0x13c => 0x1604_280,
            0x400..=0x420 => self.io.read_own(off - 0x400),
            0x424 => self.io_in,
            0x08c..=0x0a4 => self.wdt.read(off - 0x8c).unwrap_or(0),
            0x040 => self.ram.read(off) | (self.wdt.int_raw as u32) << 3,   // INT_RAW.WDT
            // SENS_SAR_MEAS_START1 / 2: conversion done, with the selected pad's value
            0x854 | 0x894 => { let v = self.ram.read(off); let pad = ((v >> 19) & 0xfff).trailing_zeros().min(11) as usize; (v & !0x1_ffff) | (1 << 16) | self.sar_value(off == 0x854, pad) as u32 }
            0x884 => self.ram.read(off) | (1 << 10),       // SENS_SAR_TOUCH_CTRL2: measurement done
            // OPTIONS0, RESET_STATE, INT_ENA / INT_RAW, CLK_CONF, SW_CPU_STALL, the RTC pad pulls: kept and used
            0x000 | 0x018 | 0x034 | 0x038 | 0x03c | 0x070 | 0x0ac | 0x0d0 | 0x100 | 0x104 | 0x484..=0x4b0 => self.ram.read(off),
            _ => self.ram.fallback_read(off),
        }
    }
    /// ADC1 channels 0..7 are pads 36..39 and 32..35; ADC2 channels 0..9 are 4, 0, 2, 15, 13, 12, 14, 27, 25, 26.
    fn sar_value(&self, adc1: bool, channel: usize) -> u16 {
        const ADC1: [usize; 8] = [36, 37, 38, 39, 32, 33, 34, 35];
        const ADC2: [usize; 10] = [4, 0, 2, 15, 13, 12, 14, 27, 25, 26];
        let pad = if adc1 { ADC1.get(channel) } else { ADC2.get(channel) };
        // the DACs drive pads 25 and 26 (RTC_IO_PAD_DAC1 / 2: XPD_DAC bit 18, DAC 26:19)
        if let Some(&p @ (25 | 26)) = pad {
            let dac = self.ram.read(0x484 + 4 * (p as u32 - 25));
            if dac & 1 << 18 != 0 && self.adc_raw[p].is_none() { return ((dac >> 19 & 0xff) * 4095 / 255) as u16; }
        }
        // (a floating pad reads the middle of the scale: a guess)
        pad.map_or(0, |&p| self.adc_raw[p].unwrap_or(if self.pads.0 & 1 << p != 0 { 4095 } else if self.pads.2 & 1 << p != 0 { 0 } else { 2048 }))
    }
    pub fn write(&mut self, off: u32, v: u32) {
        if self.log { eprintln!("[rtc] {:#05x} <- {:#010x}", off, v); }
        match off {
            0x000 => {
                // OPTIONS0: SW_SYS_RST (31) resets the chip, SW_PROCPU_RST (5) the PRO CPU and with it the digital core
                if v & (1 << 31) != 0 { self.sw_reset = true; self.reset_cause = RST_SW_SYS; }
                else if v & (1 << 5) != 0 { self.sw_reset = true; self.reset_cause = RST_SW_CPU; }
                self.app_reset |= v & 1 << 4 != 0;
                self.ram.write(off, v & !((1 << 31) | (1 << 5) | (1 << 4)));
            }
            0x00c => { if v & (1 << 31) != 0 { self.time_latch = self.slow_ticks; } self.ram.write(off, v & !(1 << 31)); }
            0x010 | 0x014 => {}
            // STATE0: SLEEP_EN (31) is acted on by the chip (`Peripherals::write32`)
            0x018 => self.ram.write(off, v & !(1 << 31)),
            0x400..=0x424 => { self.io.write(off - 0x400, v); }
            0x048 => { let raw = self.ram.read(0x40) & !v; self.ram.write(0x40, raw); if v & (1 << 3) != 0 { self.wdt.int_raw = false; } }   // INT_CLR
            0x08c..=0x0a4 => { self.wdt.write(off - 0x8c, v); }
            // EXT_WAKEUP1: STATUS_CLR (18) clears EXT_WAKEUP1_STATUS
            0x0cc => { self.ram.fallback_write(off, v & !(1 << 18)); if v & (1 << 18) != 0 { self.ram.write(0x0d0, 0); } }
            0x0d0 => {}
            0x038 => { let cause = self.ram.read(off) & 0x7ff; self.ram.write(off, v & 0x007f_f800 | cause); }
            0x03c | 0x070 | 0x0ac | 0x100 | 0x484..=0x4b0 | 0x854 | 0x894 => self.ram.write(off, v),
            _ => self.ram.fallback_write(off, v),
        }
    }
    pub fn irq(&self) -> bool { (self.ram.read(0x40) | (self.wdt.int_raw as u32) << 3) & self.ram.read(0x3c) != 0 }
}
impl Device for Rtc {
    fn read(&mut self, off: u32) -> u32 { Rtc::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { Rtc::write(self, off, v); WriteEffect::NONE }
    fn irq_sources(&self) -> u64 { self.irq() as u64 }
    fn clock(&self) -> Option<ClockDomain> { Some(ClockDomain::RtcSlow) }
    fn tick(&mut self, ticks: u64) {
        self.slow_ticks += ticks;
        if self.sleep.asleep { return; }                     // WDT_PAUSE_IN_SLP
        if let Some(cause) = self.wdt.tick(ticks) { if !self.sw_reset { self.sw_reset = true; self.reset_cause = cause; } }
    }
    fn has_deadline(&self) -> bool { true }
    fn next_deadline(&self) -> Option<u64> { self.wdt.ticks_until() }
    fn debug(&mut self, on: bool) { self.log = on; }
}

// ------------------------------------------------------------------ eFuse
/// CRC-8 of the factory MAC as the ROM computes it (polynomial 0x31 reflected, zero start).
pub fn mac_crc8(mac: &[u8; 6]) -> u8 {
    let mut crc = 0u8;
    for &b in mac { crc ^= b; for _ in 0..8 { crc = if crc & 1 != 0 { (crc >> 1) ^ 0x8c } else { crc >> 1 }; } }
    crc
}

/// eFuse controller (soc/efuse_reg.h). BLK0 describes an ESP32-D0WDQ6-V3: revision 3, both
/// cores, Bluetooth present, 240 MHz, no flash encryption or secure boot, default SPI pads,
/// the factory MAC with its checksum. A read or program command reads back busy once, then done
/// (the revision 3 ROM adds the busy bit into a checksum of its reset path).
#[derive(emu_snap::Snap)]
pub struct Efuse { pub ram: RegRam, /// command written and not yet seen busy: the ROM counts on reading it back once
                   cmd: u32 }
impl Efuse {
    pub fn new(mac: [u8; 6]) -> Self {
        let mut ram = RegRam::new();
        ram.write(0x04, u32::from_be_bytes([mac[2], mac[3], mac[4], mac[5]]));
        ram.write(0x08, ((mac_crc8(&mac) as u32) << 16) | ((mac[0] as u32) << 8) | mac[1] as u32);
        ram.write(0x0c, (1 << 15) | (1 << 13));            // CHIP_VER_REV1, CPU frequency rated
        // CK8M_FREQ in 100 kHz, the rate TIMG counts with: `ets_get_detected_xtal_freq` of the ROM takes
        // the crystal's from it and RTCCALICFG1 (value * 15625 * CK8M_FREQ / 40 Hz)
        ram.write(0x10, 85);
        ram.write(0x14, 1 << 20);                          // CHIP_VER_REV2
        Efuse { ram, cmd: 0 }
    }
    /// CHIP_VER_PKG (BLK0 word 3, bits 9..11): which package the die is in.
    pub fn set_package(&mut self, code: u32) { let v = self.ram.read(0x0c); self.ram.write(0x0c, (v & !(7 << 9)) | ((code & 7) << 9)); }
    pub fn read(&mut self, off: u32) -> u32 { match off { 0x104 => std::mem::take(&mut self.cmd), 0x1fc => 0x1604_2600, 0x000..=0x018 | 0x038..=0x094 => self.ram.read(off), _ => self.ram.fallback_read(off) } }
    pub fn write(&mut self, off: u32, v: u32) {
        match off {
            0x000..=0x018 | 0x038..=0x094 => {}            // the read-data registers are the fuses
            0x104 => self.cmd = v & 3,                      // busy for one read, then done
            _ => self.ram.fallback_write(off, v),
        }
    }
}
impl Device for Efuse {
    fn read(&mut self, off: u32) -> u32 { Efuse::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { Efuse::write(self, off, v); WriteEffect::NONE }
}

/// Classic ESP32 (soc/esp32 uart_reg.h): 7-bit thresholds, an 8-bit count.
pub const UART_LAYOUT: UartLayout = UartLayout { thrhd_mask: 0x7f, rxfifo_rst: 1 << 17, rxfifo_cnt_mask: 0xff, autobaud: (0x18, 1, [0x28, 0x2c, 0x30, 0x68, 0x6c], 0xf_ffff), loopback: 1 << 14, fsm: 0x1c, pulse_short: 9 };

// ------------------------------------------------------------------ small blocks
/// UART with the classic receive FIFO pointers (UART_MEM_RX_STATUS): the IDF driver computes
/// how much to read from the write and read addresses rather than from the count. What the
/// host types is queued here and enters the 128-byte FIFO as the firmware drains it, the way
/// a USB bridge delivers a long line over time instead of all at once.
#[derive(emu_snap::Snap)]
pub struct Uart32 { pub u: Uart, read: u32, pending: std::collections::VecDeque<u8> }
impl Default for Uart32 { fn default() -> Self { Self::new() } }
impl Uart32 {
    /// Bytes let into the FIFO at a time: below every driver's "FIFO full" threshold.
    const CHUNK: usize = 64;
    pub fn new() -> Self {
        // the reset values its baud comes from (`regspec.txt`: CLKDIV, CONF0)
        let mut u = Uart::new(UART_LAYOUT);
        for (off, v) in [(0x14, 0x2b6), (0x20, 0x0800_001c)] { u.write(off, v); }
        Uart32 { u, read: 0, pending: Default::default() }
    }
    pub fn host_input(&mut self, data: &[u8]) {
        self.pending.extend(data.iter().copied());
        if self.pending.len() > 1 << 20 { let excess = self.pending.len() - (1 << 20); self.pending.drain(..excess); }
        self.feed();
    }
    /// Move queued input into the FIFO once the firmware has emptied it.
    fn feed(&mut self) {
        if self.u.rx_pending() > 0 || self.pending.is_empty() { return; }
        let n = self.pending.len().min(Self::CHUNK);
        let chunk: Vec<u8> = self.pending.drain(..n).collect();
        self.u.host_input(&chunk);
    }
    pub fn irq(&self) -> bool { self.u.irq() }
}
impl Device for Uart32 {
    fn read(&mut self, off: u32) -> u32 {
        match off {
            0x00 => {
                let had = self.u.rx_pending() > 0;
                let v = self.u.read(off);
                if had { self.read = self.read.wrapping_add(1); self.feed(); }
                v
            }
            // MEM_RX_STATUS: the read address, and the write address as far ahead as bytes wait
            0x60 => ((self.read & 0x7f) << 2) | ((self.read.wrapping_add(self.u.rx_pending() as u32) & 0x7f) << 13),
            _ => self.u.read(off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        self.u.write(off, v);
        if off == 0x20 && self.u.rx_pending() == 0 { self.read = 0; self.feed(); }       // rxfifo_rst
        WriteEffect::NONE
    }
    fn irq_sources(&self) -> u64 { self.u.irq() as u64 }
    fn clock(&self) -> Option<ClockDomain> { self.u.clock() }
    fn tick(&mut self, ticks: u64) { self.u.tick(ticks) }
    fn has_deadline(&self) -> bool { self.u.has_deadline() }
    fn next_deadline(&self) -> Option<u64> { self.u.next_deadline() }
}

/// SLC (0x3FF5_8000), the SDIO slave's DMA, on a bus without an SDIO host: its registers keep what is
/// written, and a link (SLC0/1 RX_LINK, TX_LINK) that was not started has its descriptor engine
/// parked (bit 31, `SLC_SLC0_TXLINK_PARK`,
/// https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32/register/soc/sdio_slc_reg.h).
/// The ROM's download mode stops SLC0's TX link and waits for that.
#[derive(emu_snap::Snap)]
pub struct Slc { ram: RegRam }
impl Slc {
    /// SLC1RX_LINK, whose BT_PACKET (bit 20) is set out of reset
    const RX1: u32 = 0x44;
    pub fn new() -> Self { let mut ram = RegRam::new(); ram.write(Self::RX1, 1 << 20); Slc { ram } }
}
impl Device for Slc {
    fn read(&mut self, off: u32) -> u32 { match off { 0x3c..=0x48 => self.ram.read(off), _ => self.ram.fallback_read(off) } }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off {
            0x3c..=0x48 => {
                const PARK: u32 = 1 << 31;
                let writable = if off == Self::RX1 { 0x701f_ffff } else { 0x700f_ffff };
                // a link without descriptors is parked as soon as it is stopped, until it starts
                let parked = match v { _ if v & 1 << 28 != 0 => PARK, _ if v & 3 << 29 != 0 => 0, _ => self.ram.read(off) & PARK };
                self.ram.write(off, v & writable | parked);
            }
            _ => self.ram.fallback_write(off, v),
        }
        WriteEffect::NONE
    }
}

/// Registers that read back what was written, with a few fixed answers.
#[derive(emu_snap::Snap)]
pub struct Regs { pub ram: RegRam, fixed: &'static [(u32, u32)] }
impl Regs { pub fn new(fixed: &'static [(u32, u32)]) -> Self { Regs { ram: RegRam::new(), fixed } } }
impl Device for Regs {
    fn read(&mut self, off: u32) -> u32 { match self.fixed.iter().find(|(o, _)| *o == off) { Some(&(_, v)) => v, None => self.ram.fallback_read(off) } }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { self.ram.fallback_write(off, v); WriteEffect::NONE }
}

/// ANA (0x3FF4_E000): the analog block, whose first words are the master of the internal I2C
/// bus to the analog circuits (the "regi2c" of ESP-IDF): one word per host, at
/// `(0x1800_3800 + host) << 2` = 0x6000_E000 + 4 * host as the ROM addresses it. A request is
/// `block | reg << 8`, with `data << 16 | 1 << 24` for a write; bit 25 is busy, and a read's
/// answer is in bits 23..16 (`rom_chip_i2c_readReg` and `rom_chip_i2c_writeReg` at 0x4000_4110 and
/// 0x4000_4168 of the ESP32 ROM). The analog registers keep what is written to them; registers
/// never written read 0, except on host 1, which answers FFh (the fixed word this block had before,
/// on which the PHY start-up of older ESP-IDF releases relies — a guess, not from a document).
/// The APLL (block 6Dh, host 3) reports its calibration done (OR_CAL_END, register 3 bit 7) as
/// soon as it is asked: `rtc_clk_apll_enable` writes the calibration delays and then polls that
/// bit (ESP-IDF `soc/esp32/include/soc/regi2c_apll.h`, `hal/esp32/include/hal/clk_tree_ll.h`
/// `clk_ll_apll_calibration_is_done`). The calibration's duration is not modelled. The other words
/// of the block read back what was written, with fixed answers at 44h, 4Ch and C4h.
#[derive(emu_snap::Snap)]
pub struct Ana { regs: Regs, analog: std::collections::HashMap<(u8, u8), u8> }
impl Default for Ana { fn default() -> Self { Self::new() } }
impl Ana {
    pub fn new() -> Self { Ana { regs: Regs::new(&[(0x44, 0xffff_ffff), (0x4c, 0xffff_ffff), (0xc4, 0xffff_ffff)]), analog: Default::default() } }
    /// The value of analog register `reg` of `block` on the internal bus.
    pub fn analog(&self, block: u8, reg: u8) -> Option<u8> { self.analog.get(&(block, reg)).copied() }
    /// The APLL's output with the 40 MHz crystal, from the coefficients the firmware wrote:
    /// xtal × (4 + sdm2 + sdm1 / 256 + sdm0 / 65536) / ((o_div + 2) × 2), sdm2 in register 7
    /// bits 5..0, sdm1 in 8, sdm0 in 9, o_div in register 4 bits 4..0 (ESP-IDF `regi2c_apll.h`,
    /// `rtc_clk_apll_coeff_calc`). None until the firmware has set them. Whether the APLL is
    /// powered (RTC_CNTL_ANA_CONF) is not looked at.
    pub fn apll_hz(&self) -> Option<f64> {
        let reg = |r| self.analog(0x6d, r);
        let (sdm2, o_div) = (reg(7)? & 0x3f, reg(4)? & 0x1f);
        let (sdm1, sdm0) = (reg(8).unwrap_or(0), reg(9).unwrap_or(0));
        Some(40e6 * (4.0 + sdm2 as f64 + sdm1 as f64 / 256.0 + sdm0 as f64 / 65536.0) / ((o_div as f64 + 2.0) * 2.0))
    }
}
impl Device for Ana {
    fn read(&mut self, off: u32) -> u32 {
        if off >= 0x20 { return self.regs.read(off); }
        let req = self.regs.ram.read(off);
        let (block, reg) = (req as u8, (req >> 8) as u8);
        let mut data = self.analog(block, reg).unwrap_or(if off == 0x04 { 0xff } else { 0 });
        if (block, reg) == (0x6d, 3) { data |= 0x80; }                 // APLL OR_CAL_END
        (req & 0xffff) | (data as u32) << 16
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        if off >= 0x20 { return self.regs.write(off, v & !(1 << 25)); }
        if v & (1 << 24) != 0 { self.analog.insert((v as u8, (v >> 8) as u8), (v >> 16) as u8); }
        self.regs.ram.write(off, v & !(1 << 25));
        WriteEffect::NONE
    }
}

/// WDEV: the hardware random number generator at 0x144 (xorshift here, stirred by time). Real
/// silicon draws on radio noise; here the seed comes from the world (`SocBus::set_world`), so a
/// run repeats for a given seed. The host's clock is not read.
#[derive(emu_snap::Snap)]
pub struct Wdev { state: u64, ram: RegRam, pub now_cycles: u64 }
impl Default for Wdev { fn default() -> Self { Self::new() } }
impl Wdev {
    pub fn new() -> Self { Self::seeded(0) }
    /// A generator from `seed`.
    pub fn seeded(seed: u64) -> Self { Wdev { state: seed | 0x9E37_79B9_7F4A_7C15, ram: RegRam::new(), now_cycles: 0 } }
    /// Go on with `old`'s sequence: a chip reset does not restart the noise source.
    pub fn continue_from(&mut self, old: &Wdev) { self.state = old.state; }
}
impl Device for Wdev {
    fn read(&mut self, off: u32) -> u32 {
        if off != 0x144 { return self.ram.fallback_read(off); }
        self.state ^= self.now_cycles;
        self.state ^= self.state << 13; self.state ^= self.state >> 7; self.state ^= self.state << 17;
        (self.state >> 16) as u32
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { self.ram.fallback_write(off, v); WriteEffect::NONE }
}

// ------------------------------------------------------------------ WiFi MAC (0x3FF7_3000)
/// The 802.11 MAC the closed `libpp` / `libnet80211` drive. Espressif never documented it; the
/// layout is the one esp32-open-mac reverse-engineered on this chip, and the behaviour follows
/// `esp-soc`'s model of the same IP on the ESP32-S3 (whose registers are these, shifted).
///   RX: descriptor ring base at 0x088 (next 0x08c, last 0x090); a descriptor is
///       `size:12 length:12 _:6 has_data:1 owner:1`, buffer, next.
///   TX: slot n has PLCP0 at 0xd20 - 8n = (descriptor & 0xfffff) | flags; bits 31:30 start it.
///   Interrupts: events at 0xc48 (bit 7 TX done, bits 2 / 5 / 24 RX), cleared through 0xc4c;
///       per-slot completion at 0xcc8, cleared through 0xcc4; errors 0xcc0 / 0xcbc.
#[derive(emu_snap::Snap)]
pub struct WifiMac {
    pub ram: RegRam,
    pub log: bool,
    pub events: u32,
    pub txq_complete: u32,
    pub txq_error: u32,
    pub tx_pending: Vec<(u8, u32)>,
    /// transmissions on the air: (µs the exchange ends, slot, acknowledged)
    pub tx_completing: Vec<(u64, u8, world::TxOutcome)>,
    pub rx_base: u32, pub rx_next: u32, pub rx_last: u32,
    pub now_cycles: u64,
    /// the access point, the network behind it and the counters, shared with the other chips
    pub air: world::wifi::Station,
}
impl Default for WifiMac { fn default() -> Self { Self::new() } }
impl WifiMac {
    pub fn new() -> Self { WifiMac { ram: RegRam::new(), log: false, events: 0, txq_complete: 0, txq_error: 0, tx_pending: Vec::new(), tx_completing: Vec::new(), rx_base: 0, rx_next: 0, rx_last: 0, now_cycles: 0, air: Default::default() } }
    pub fn irq(&self) -> bool { self.events != 0 }
    fn slot_of(off: u32) -> Option<u8> { if off <= 0xd20 && (0xd20 - off) % 8 == 0 && (0xd20 - off) / 8 < 5 { Some(((0xd20 - off) / 8) as u8) } else { None } }
    /// The station's own address as the driver programmed it into filter slot 0 (0x040 / 0x044).
    pub fn mac_addr(&self, slot: u32) -> [u8; 6] {
        let (lo, hi) = (self.ram.read(0x40 + 8 * slot), self.ram.read(0x44 + 8 * slot));
        let l = lo.to_le_bytes(); let h = hi.to_le_bytes();
        [l[0], l[1], l[2], l[3], h[0], h[1]]
    }
    pub fn read(&mut self, off: u32) -> u32 {
        let v = match off {
            0x084 => self.ram.read(off) & !1,
            // RX_DESCR_NEXT reads 0x3FF0_0000 when the list has run out (rx_next 0): the WiFi
            // library's `wDev_AppendRxBlocks` compares it with exactly that value to see that it
            // has to restart the list itself (docs/wifi-driver-reverse.md §2 of m5grokbot)
            0x088 => self.rx_base & 0xf_ffff, 0x08c => DMA_ADDR_BASE | (self.rx_next & 0xf_ffff), 0x090 => self.rx_last,
            0xc48 => self.events,
            0xd24 => self.ram.read(off) | 1,                // hal_init: the driver sets bit 1 and waits for bit 0
            0xc00 => (self.now_cycles / 240) as u32,          // the MAC's microsecond clock: timeouts of the older WiFi library are counted on it
            0xcc0 => self.txq_error,
            0xcc8 => self.txq_complete,
            0x040..=0x04c => self.ram.read(off),             // the address filters: kept and used
            _ => self.ram.fallback_read(off),
        };
        if self.log { eprintln!("[wifi] rd {:#05x} -> {:#010x}", off, v); }
        v
    }
    pub fn write(&mut self, off: u32, v: u32) {
        if self.log { eprintln!("[wifi] wr {:#05x} <- {:#010x}", off, v); }
        match off {
            0x088 => {
                // where the hardware restarts when the ring runs dry; its current pointer is its own
                self.rx_base = DMA_ADDR_BASE | (v & 0xf_ffff);
                if self.rx_next == 0 { self.rx_next = self.rx_base; }
                self.ram.write(off, v);
            }
            // a reload does not restart a list that has run out: the driver does that by writing
            // the base (`wDev_AppendRxBlocks`: reload, then RX_DESCR_NEXT == 0x3FF0_0000 →
            // `hal_mac_rx_set_base(last.next)`). Restarting at the old base here made the MAC
            // write into a descriptor software still held.
            0x084 => { self.ram.write(off, v & !1); }
            0xc4c => self.events &= !v,
            0xcbc => self.txq_error &= !v,
            0xcc4 => self.txq_complete &= !v,
            o if Self::slot_of(o).is_some() => {
                self.ram.write(off, v);
                if v & (3 << 30) != 0 { self.tx_pending.push((Self::slot_of(o).unwrap(), DMA_ADDR_BASE | (v & 0xf_ffff))); }
            }
            0x040..=0x04c | 0xd24 => self.ram.write(off, v),
            _ => self.ram.fallback_write(off, v),
        }
    }
    /// The hardware finished sending the frame queued in `slot`.
    pub fn tx_done(&mut self, slot: u8) {
        self.txq_complete |= 1 << slot;
        self.events |= 1 << 7;
        let o = 0xd20 - 8 * slot as u32;
        let v = self.ram.read(o);
        self.ram.write(o, v & !(3 << 30));
    }
}
impl Device for WifiMac {
    fn read(&mut self, off: u32) -> u32 { WifiMac::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { WifiMac::write(self, off, v); WriteEffect::NONE }
    fn irq_sources(&self) -> u64 { self.irq() as u64 }
    fn debug(&mut self, on: bool) { self.log = on; }
}

// ------------------------------------------------------------------ all together
#[derive(emu_snap::Snap)]
pub struct Peripherals {
    pub dport: Dport,
    pub aes: Aes,
    pub rsa: Rsa,
    pub sha: Sha,
    pub uart: [Uart32; 3],
    /// SPI0 (cache), SPI1 (flash commands), SPI2 = HSPI, SPI3 = VSPI
    pub spi: [Spi; 4],
    pub gpio: Gpio32,
    pub fe: Regs,
    pub frc: crate::frc::Frc,
    pub rtc: Rtc,
    pub io_mux: RegRam,
    pub ana: Ana,
    pub i2s: [I2s; 2],
    pub i2c: [I2c32; 2],
    pub pcnt: Pcnt,
    pub rmt: Rmt,
    /// The two motor-control PWM units: the shared model of `esp-periph` (the later chips kept
    /// the classic register layout). Unit 0's outputs are matrix signals 32..37.
    pub mcpwm: [esp_periph::mcpwm::Mcpwm; 2],
    pub ledc: crate::ledc::Ledc,
    pub slc: Slc,
    pub efuse: Efuse,
    pub timg: [TimerGroup; 2],
    pub apb_ctrl: Regs,
    pub wifi: WifiMac,
    pub phya: Regs,
    pub wdev: Wdev,
    /// the Bluetooth baseband core; it joins the device set at the firmware's first access
    pub btcore: crate::btdm::BtCore,
    /// register RAM behind unmodelled blocks, first-touch logging, pc attribution
    pub misc: Misc,
    clock: ClockTree<4>,
    last_status: [u32; 4],
    pub intmatrix_dirty: bool,
    /// the signals between the peripherals and the pads (`esp_periph::fabric`)
    pub fabric: Fabric,
    /// the I2S clocks on the pads: matrix output signals 23 (I2S0O_BCK) to 28 (I2S0I_WS), and
    /// 164 and 165 (I2S1I_BCK, I2S1I_WS)
    i2s_clocks: [Clocks; 2],
    /// the controller has been routed to pads at some point
    i2c_used: [bool; 2],
}

device_set! { Peripherals; clock: (clock) CPU_HZ, [(ClockDomain::Systimer, 15), (ClockDomain::Apb, 3), (ClockDomain::RtcSlow, 1600), (ClockDomain::Cpu, 1)];
    0x00 "DPORT" (dport) => [SRC_FROM_CPU0, SRC_FROM_CPU0 + 1, SRC_FROM_CPU0 + 2, SRC_FROM_CPU0 + 3];
    0x01 "AES" (aes) => [];
    0x02 "RSA" (rsa) => [SRC_RSA];
    0x03 "SHA" (sha) => [];
    0x40 "UART0" (uart[0]) => [SRC_UART0];
    0x42 "SPI1" (spi[1]) => [SRC_SPI1];
    0x43 "SPI0" (spi[0]) => [SRC_SPI0];
    0x44 "GPIO" (gpio) => [SRC_GPIO];
    0x46 "FE" (fe) => [];
    0x47 "FRC_TIMER" (frc) => [SRC_FRC_TIMER1, SRC_FRC_TIMER2];
    0x48 "RTC_CNTL" (rtc) => [SRC_RTC_CORE];
    0x49 "IO_MUX" (io_mux) => [];
    0x4e "ANA" (ana) => [];
    0x4f "I2S0" (i2s[0]) => [SRC_I2S0];
    0x50 "UART1" (uart[1]) => [SRC_UART1];
    0x53 "I2C0" (i2c[0]) => [SRC_I2C0];
    0x56 "RMT" (rmt) => [SRC_RMT];
    0x57 "PCNT" (pcnt) => [SRC_PCNT];
    0x58 "SLC" (slc) => [];
    0x59 "LEDC" (ledc) => [SRC_LEDC];
    0x5e "PWM0" (mcpwm[0]) => [SRC_PWM0];
    0x5a "EFUSE" (efuse) => [];
    0x5f "TIMG0" (timg[0]) => [SRC_TG0_T0, SRC_TG0_T0 + 1, SRC_TG0_T0 + 2, SRC_TG0_T0 + 3];
    0x60 "TIMG1" (timg[1]) => [SRC_TG1_T0, SRC_TG1_T0 + 1, SRC_TG1_T0 + 2, SRC_TG1_T0 + 3];
    0x64 "SPI2" (spi[2]) => [SRC_SPI2];
    0x65 "SPI3" (spi[3]) => [SRC_SPI3];
    0x66 "APB_CTRL" (apb_ctrl) => [];
    0x67 "I2C1" (i2c[1]) => [SRC_I2C1];
    0x6c "PWM1" (mcpwm[1]) => [SRC_PWM1];
    0x6d "I2S1" (i2s[1]) => [SRC_I2S1];
    0x6e "UART2" (uart[2]) => [SRC_UART2];
    0x71 "RWBT" optional (btcore) => [SRC_RWBT, SRC_RWBLE];
    0x73 "WIFI_MAC" (wifi) => [SRC_WIFI_MAC];
    0x74 "PHYA" (phya) => [];
    0x75 "WDEV" (wdev) => [];
}

impl DeviceSet for Peripherals {
    const BASE: u32 = PERIPH_BASE;
    fn regspec() -> &'static [esp_periph::regcheck::RegSpec] { esp_periph::regspec!("regspec.txt") }
    fn block_name(block: u32) -> &'static str { Peripherals::block_name(block) }
    fn misc(&self) -> &Misc { &self.misc }
    fn misc_mut(&mut self) -> &mut Misc { &mut self.misc }
    fn pre_access(&mut self, block: u32, off: u32, write: bool) {
        if block == 0x48 && !write && matches!(off, 0x424 | 0x854 | 0x894) { self.show_signals(); }
        match block {
            0x00 if !write && (0xec..=0x100).contains(&off) => self.dport.status = self.source_status(),
            0x44 if !write && matches!(off, 0x3c | 0x40) => self.show_signals(),
            0x48 if !write && matches!(off, 0x854 | 0x894) => self.rtc.pads = self.gpio.g.analog_levels(),
            0x48 if !write && off == 0x424 => self.rtc.io_in = self.rtc.io.levels(&self.gpio.g) << 14,
            0x73 => self.wifi.now_cycles = self.clock.cycles(),
            0x75 => self.wdev.now_cycles = self.clock.cycles(),
            // the Bluetooth core costs nothing until the firmware first touches it
            0x71 if !self.btcore.enabled() => { self.btcore.enable_at(self.clock.cycles()); mmio::Dispatch::refresh_optional(self, 0x71); }
            // the low-power clock it sleeps on: DPORT_BT_LPCK_DIV_INT / _FRAC; the RTC slow clock is 150 kHz here
            0x71 if write && off == 0x030 => self.btcore.set_lp_clock(crate::btdm::lp_clock_hz(self.dport.ram.read(0x0d4), self.dport.ram.read(0x0d8), CPU_HZ / 1600)),
            _ => {}
        }
    }
}

impl Peripherals {
    /// The CPU clock the clock registers select, in Hz (ESP32 TRM v5.0, §3.2.3, table 3-3; ESP-IDF
    /// v5.5 components/hal/esp32/include/hal/clk_tree_ll.h, `clk_ll_cpu_get_src`,
    /// `clk_ll_cpu_get_freq_mhz_from_pll`, `clk_ll_cpu_get_divider`):
    /// RTC_CNTL_CLK_CONF.SOC_CLK_SEL (bits 27..28) picks the crystal (0), the PLL (1), RC_FAST (2)
    /// or the APLL (3). From the PLL, DPORT_CPU_PER_CONF.CPUPERIOD_SEL gives 80, 160 or 240 MHz;
    /// from the crystal (40 MHz on every board here) or the 8 MHz RC_FAST oscillator,
    /// APB_CTRL_SYSCLK_CONF.PRE_DIV_CNT + 1 divides it. The APLL's frequency is not modelled: it
    /// is taken as the PLL's 80 MHz setting (a guess; no firmware here runs the CPU from it).
    pub fn cpu_hz(&self) -> u64 {
        let div = u64::from(self.apb_ctrl.ram.read(0x00) & 0x3ff) + 1;
        match (self.rtc.ram.read(0x70) >> 27) & 3 {
            0 => 40_000_000 / div,
            2 => 8_000_000 / div,
            1 => [80_000_000, 160_000_000, 240_000_000, 240_000_000][(self.dport.ram.read(0x3c) & 3) as usize],
            _ => 80_000_000,
        }
    }
    pub fn new(mac: [u8; 6]) -> Self {
        let i2c = [I2c32::new(), I2c32::new()];
        Peripherals {
            dport: Dport::new(), aes: Aes::new(), rsa: Rsa::new(), sha: Sha::new(), uart: [Uart32::new(), Uart32::new(), Uart32::new()],
            spi: [Spi::new(0), Spi::new(1), Spi::new(2), Spi::new(3)], gpio: Gpio32::new(),
            fe: Regs::new(&[(0x7c, 0xffff_ffff)]), frc: crate::frc::Frc::new(), rtc: Rtc::new(), io_mux: RegRam::new(),
            ana: Ana::new(),
            i2s: [I2s::new(0), I2s::new(1)], i2c, pcnt: Pcnt::new(8, 3), rmt: Rmt::new(), mcpwm: [0, 1].map(Self::new_mcpwm), ledc: crate::ledc::Ledc::new(), slc: Slc::new(), efuse: Efuse::new(mac), timg: [TimerGroup::new(), TimerGroup::new()],
            // APB_CTRL_DATE: the top bit marks silicon revision 3
            apb_ctrl: Regs::new(&[(0x7c, 0x9604_2000)]), wifi: WifiMac::new(), phya: Regs::new(&[]), wdev: Wdev::new(), btcore: Default::default(),
            misc: Misc::new(), clock: Self::new_clock(), last_status: [0; 4], intmatrix_dirty: false, fabric: Fabric::new(CPU_HZ, (SIG_IN_FUNC224, 5)), i2s_clocks: [Clocks::new(6, CPU_HZ), Clocks::new(2, CPU_HZ)], i2c_used: [false; 2],
        }
    }

    fn new_mcpwm(unit: usize) -> esp_periph::mcpwm::Mcpwm {
        let mut m = esp_periph::mcpwm::Mcpwm::new([SIG_PWM0_OUT0A, SIG_PWM1_OUT0A][unit], 9);
        m.clock_enabled = true;
        m.status_is_next = false;
        m
    }
    /// A register write that may change where the signals go, or a level.
    #[inline]
    fn signals_written(&mut self, block: u32, off: u32, v: u32) {
        match block {
            // PWM0 / PWM1 and PCNT held in reset (DPORT_PERIP_RST_EN bits 17, 20 and 10, dport_reg.h)
            0x00 if off == 0x0c4 => {
                for (unit, bit) in [17, 20].iter().enumerate() { if v & 1 << bit != 0 { self.mcpwm[unit] = Self::new_mcpwm(unit); } }
                if v & 1 << 10 != 0 { self.pcnt = Pcnt::new(8, 3); }
                if v & 1 << 9 != 0 { self.rmt = Rmt::new(); }
                if v & 1 << 11 != 0 { self.ledc = crate::ledc::Ledc::new(); }
                self.fabric.dirty = true;
            }
            // DPORT_APPCPU_CTRL_A.APPCPU_RESETTING: a core that runs starts again also when the bit
            // is cleared at once (esp-hal's `start_app_core`)
            0x00 if off == 0x02c && v & 1 != 0 => self.rtc.app_reset = true,
            // the pads' interrupts, the matrix; what counts or is captured
            0x44 if off >= 0x88 => { self.fabric.dirty = true; self.uart_pads().route(); }
            0x48 if (0x400..0x4c0).contains(&off) => { self.rtc.io.apply(&self.rtc.ram, 0x400, &mut self.gpio.g); self.apply_holds(); }
            0x48 if off == 0x088 => self.apply_holds(),
            0x48 if off == 0x018 && v & 1 << 31 != 0 => {
                let pads = self.rtc.io.levels(&self.gpio.g);
                // digital pads hold by themselves through deep sleep (DG_PAD_AUTOHOLD_EN)
                if self.rtc.ram.read(0x084) & 1 << 31 != 0 && self.rtc.ram.read(0x088) & 1 << 11 != 0 { let v = self.rtc.ram.read(0x088); self.rtc.ram.write(0x088, v | 1 << 9); self.apply_holds(); }
                let raised = self.rtc.sleep.enter(&sleep::ESP32, &mut self.rtc.ram, self.rtc.slow_ticks, pads, &self.gpio.g);
                let raw = self.rtc.ram.read(0x40);
                self.rtc.ram.write(0x40, raw | raised);
            }
            0x56 if off < 0x800 => self.fabric.dirty = true,
            0x57 | 0x5e | 0x6c => self.fabric.dirty = true,
            0x40 | 0x50 | 0x6e if off == 0x18 => self.fabric.dirty = true,
            0x40 | 0x50 | 0x6e if off == 0x20 => { self.uart_clocks(); return; }      // CONF0 TICK_REF_ALWAYS_ON
            0x4f | 0x6d => {
                for (unit, tx, bck, ws) in [(0, true, 23, 25), (0, false, 27, 28), (1, true, 24, 26), (1, false, 164, 165)] {
                    let i2s = &self.i2s[unit];
                    let hz = i2s.side(tx).clocks_hz(if tx { i2s.tx_running() } else { i2s.rx_running() });
                    let (clocks, first) = if bck < 164 { (&mut self.i2s_clocks[0], 23) } else { (&mut self.i2s_clocks[1], 164) };
                    clocks.set_hz(bck - first, hz.0);
                    clocks.set_hz(ws - first, hz.1);
                }
            }
            0x44 | 0x49 | 0x48 | 0x59 => {}
            _ => return,
        }
        self.settle_signals();
    }
    /// The UARTs' source clocks: APB, or with TICK_REF_ALWAYS_ON (CONF0 bit 27) clear the 1 MHz REF_TICK.
    pub(crate) fn uart_clocks(&mut self) {
        // APB follows the CPU below 80 MHz (SOC_CLK_SEL: the crystal or RC_FAST)
        let apb = self.cpu_hz().min(80_000_000);
        for u in &mut self.uart { let hz = if u.u.reg(0x20) & 1 << 27 != 0 { apb } else { 1_000_000 }; u.u.set_source(hz, CPU_HZ, 15); }
    }
    /// The UARTs as the pads connect them.
    fn uart_pads(&mut self) -> UartPads<'_, 3> {
        let [uart0, uart1, uart2] = &mut self.uart;
        UartPads { uarts: [&mut uart0.u, &mut uart1.u, &mut uart2.u], gpio: &self.gpio.g, signals: [14, 17, 198] }
    }
    /// The pads held now: an RTC pad by its own register's HOLD or RTC_CNTL_HOLD_FORCE, a digital
    /// one by RTC_IO_DIG_PAD_HOLD, FORCE_HOLD or the automatic hold of a deep sleep
    /// (RTC_CNTL_DIG_ISO bits 15 and 9, unless FORCE_UNHOLD, 14, is set).
    pub(crate) fn apply_holds(&mut self) {
        /// RTC_IO_DIG_PAD_HOLD's bit of each pad (`GPIO_HOLD_MASK`, soc/esp32/gpio_periph.c)
        const DIGITAL: [(u8, u32); 16] = [(1, 1), (3, 0), (5, 8), (6, 2), (7, 3), (8, 4), (9, 5), (10, 6), (11, 7), (16, 9), (17, 10), (18, 11), (19, 12), (21, 14), (22, 15), (23, 16)];
        let ram = &self.rtc.ram;
        let mut pads = 0u64;
        for (n, p) in self.rtc.io.pads().iter().enumerate() {
            if ram.read(0x400 + p.reg as u32) & 1 << p.hold != 0 || ram.read(0x0c8) & 1 << HOLD_FORCE[n] != 0 { pads |= 1 << p.gpio; }
        }
        let iso = ram.read(0x088);
        let all = iso & 1 << 14 == 0 && (iso & 1 << 15 != 0 || (iso & 1 << 9 != 0 && iso & 1 << 11 != 0));
        for (pad, bit) in DIGITAL { if all || ram.read(0x474) & 1 << bit != 0 { pads |= 1 << pad; } }
        self.gpio.g.set_held_pads(pads);
    }
    /// Time passes with the chip asleep: only the RTC domain counts, and a wake-up source may end
    /// it. Returns whether an interrupt line may have changed.
    fn tick_asleep(&mut self, cycles: u64) -> bool {
        let rtc = &mut self.rtc;
        self.clock.advance(&Self::CLOCKS, cycles, |d, t| if d == ClockDomain::RtcSlow { Device::tick(rtc, t); });
        let pads = self.rtc.io.levels(&self.gpio.g);
        match self.rtc.sleep.check(&sleep::ESP32, &mut self.rtc.ram, self.rtc.slow_ticks, pads, &self.gpio.g) {
            Some(Woke::Light) => { let raw = self.rtc.ram.read(0x40); self.rtc.ram.write(0x40, raw | sleep::INT_WAKEUP); true }
            Some(Woke::Deep) => { self.rtc.sw_reset = true; self.rtc.reset_cause = RST_DEEPSLEEP; true }
            None => false,
        }
    }
    /// Let the signals follow what happened up to now (`esp_periph::fabric`).
    #[inline]
    fn settle_signals(&mut self) {
        if self.fabric.watched() { self.settle_fabric(); } else { self.gpio.g.input_changes.clear(); }
    }
    /// The pads as a read finds them: signals nobody follows are only brought up to date here.
    #[inline]
    fn show_signals(&mut self) { if self.fabric.active() && !self.fabric.watched() { self.settle_fabric(); } }
    #[inline(never)]
    fn settle_fabric(&mut self) {
        let Peripherals { fabric, gpio, ledc, i2s_clocks: [i2s, i2s1_rx], mcpwm, pcnt, rmt, uart: [uart0, uart1, uart2], clock, .. } = self;
        let [high, low] = &mut ledc.groups;
        let [pwm0, pwm1] = mcpwm;
        fabric.settle(&mut gpio.g, &mut [
            Part { outputs: (crate::ledc::SIG_LEDC_FIRST, 8), inputs: &[], device: high },
            Part { outputs: (crate::ledc::SIG_LEDC_FIRST + 8, 8), inputs: &[], device: low },
            Part { outputs: (SIG_RMT_OUT0, 8), inputs: &[(83, 8, 0)], device: rmt },
            Part { outputs: (SIG_PWM0_OUT0A, 6), inputs: &[(31, 6, 0), (109, 3, 6)], device: pwm0 },
            Part { outputs: (SIG_PWM1_OUT0A, 6), inputs: &[(103, 6, 0), (112, 3, 6)], device: pwm1 },
            Part { outputs: (23, 6), inputs: &[], device: i2s },
            Part { outputs: (164, 2), inputs: &[], device: i2s1_rx },
            Part { outputs: (0, 0), inputs: &[(39, 20, 0), (71, 12, 20)], device: pcnt },
            Part { outputs: (14, 1), inputs: &[(14, 1, 0)], device: &mut uart0.u },
            Part { outputs: (17, 1), inputs: &[(17, 1, 0)], device: &mut uart1.u },
            Part { outputs: (198, 1), inputs: &[(198, 1, 0)], device: &mut uart2.u },
        ], clock.cycles());
    }

    pub fn block_name(block: u32) -> &'static str {
        match block {
            0x00 => "DPORT", 0x01 => "AES", 0x02 => "RSA", 0x03 => "SHA", 0x04 => "SECURE_BOOT", 0x10..=0x13 => "CACHE_MMU", 0x1f => "PID_CTRL",
            0x40 => "UART0", 0x42 => "SPI1", 0x43 => "SPI0", 0x44 => "GPIO", 0x45 => "FE2", 0x46 => "FE", 0x47 => "FRC_TIMER", 0x48 => "RTC_CNTL", 0x49 => "IO_MUX",
            0x4b => "HINF", 0x4c => "UHCI1", 0x4e => "ANA", 0x4f => "I2S0", 0x50 => "UART1", 0x51 => "BT", 0x53 => "I2C0", 0x54 => "UHCI0", 0x55 => "SLCHOST",
            0x56 => "RMT", 0x57 => "PCNT", 0x58 => "SLC", 0x59 => "LEDC", 0x5a => "EFUSE", 0x5b => "SPI_ENCRYPT", 0x5c => "NRX", 0x5d => "BB", 0x5e => "PWM0",
            0x5f => "TIMG0", 0x60 => "TIMG1", 0x61..=0x63 => "RTCMEM", 0x64 => "SPI2", 0x65 => "SPI3", 0x66 => "APB_CTRL", 0x67 => "I2C1", 0x68 => "SDMMC",
            0x69 => "EMAC", 0x6b => "TWAI", 0x6c => "PWM1", 0x6d => "I2S1", 0x6e => "UART2", 0x6f => "PWM2", 0x70 => "PWM3", 0x71 => "RWBT", 0x73 => "WIFI_MAC",
            0x74 => "PHYA", 0x75 => "WDEV",
            _ => "?",
        }
    }
    fn modelled(block: u32) -> bool { Self::devices().iter().any(|&(b, _)| b == block) }

    pub fn read32(&mut self, addr: u32) -> u32 {
        let v = mmio::read32(self, addr);
        // a block nothing models answers as the other SoCs' do (`mmio::read32`: its reset value
        // until written, from the register description) — except the radio's receiver block (NRX),
        // where the WiFi library of ESP-IDF 3 polls for done bits after starting something: with
        // all bits set, as other emulators answer there, it goes on
        if (addr - PERIPH_BASE) >> 12 == 0x5c && !Self::modelled(0x5c) { 0xffff_ffff } else { v }
    }

    pub fn write32(&mut self, addr: u32, v: u32) -> WriteEffect {
        let (block, off) = ((addr - PERIPH_BASE) >> 12, addr & 0xfff);
        match block {
            // pad pulls live in IO_MUX, except for the RTC-capable pads
            0x49 => if let Some(pin) = io_mux_pin(off) {
                if !RTC_PULLS.iter().any(|p| p.0 == pin) { self.gpio.g.set_pad(pin, v); }
                self.gpio.g.set_input_enable(pin, v & (1 << 9) != 0);        // FUN_IE
            },
            // a transaction is starting: tell the controller which pins it is routed to
            0x53 | 0x67 if off == 0x04 && v & (1 << 5) != 0 => self.i2c_route(usize::from(block == 0x67)),
            _ => {}
        }
        let fx = mmio::write32(self, addr, v);
        if fx.contains(WriteEffect::INTMAP) { self.intmatrix_dirty = true; }
        self.signals_written(block, off, v);
        if block == 0x4e && off < 0x20 { let apll = self.ana.apll_hz(); for i2s in &mut self.i2s { i2s.set_apll(apll); } }
        if matches!(block, 0x53 | 0x67) && off == 0x04 { self.i2c_lines(usize::from(block == 0x67)); }
        if block == 0x44 && (0x530..=0x5cc).contains(&off) { self.i2c_route(0); self.i2c_route(1); }
        if block == 0x48 && (0x484..=0x4b0).contains(&off) {
            for &(pin, reg, up, down) in RTC_PULLS.iter().filter(|p| p.1 == off) {
                let r = self.rtc.ram.read(reg);
                self.gpio.g.set_pulls(pin, r & (1 << up) != 0, r & (1 << down) != 0);
            }
        }
        fx
    }

    /// Which pads controller `bus` drives, from the GPIO matrix. One that had pads and lost
    /// them to another signal is detached.
    fn i2c_route(&mut self, bus: usize) {
        if !self.i2c[bus].has_pinned_devices() { return; }
        let (scl, sda) = if bus == 0 { (SIG_I2CEXT0_SCL, SIG_I2CEXT0_SDA) } else { (SIG_I2CEXT1_SCL, SIG_I2CEXT1_SDA) };
        let pins = self.gpio.pin_for_signal(sda).zip(self.gpio.pin_for_signal(scl));
        if pins.is_some() { self.i2c_used[bus] = true; }
        self.i2c[bus].set_pins(pins);
        self.i2c[bus].detached = pins.is_none() && self.i2c_used[bus];
    }
    /// Put the bus lines of controller `bus` on its pins as software can read them back:
    /// paused in an END command the master holds SCL and SDA low (M5GFX's own I2C code checks
    /// the data line there before it continues); otherwise the bus idles high.
    fn i2c_lines(&mut self, bus: usize) {
        let signals = if bus == 0 { [SIG_I2CEXT0_SCL, SIG_I2CEXT0_SDA] } else { [SIG_I2CEXT1_SCL, SIG_I2CEXT1_SDA] };
        let held = self.i2c[bus].scl_held;
        for sig in signals {
            let Some(pin) = self.gpio.pin_for_signal(sig) else { continue };
            if held { self.gpio.g.set_input(pin, false); } else { self.gpio.g.release_input(pin); }
        }
    }
    pub fn tick(&mut self, cycles: u64) -> bool {
        if self.rtc.sleep.asleep { return self.tick_asleep(cycles); }
        let mut irq = Dispatch::tick(self, cycles);
        irq |= self.uart_pads().deliver();
        for clocks in &mut self.i2s_clocks { clocks.tick(cycles); }
        if self.fabric.watched() || !self.gpio.g.input_changes.is_empty() {
            let before = (self.pcnt.irq(), self.gpio.g.irq(), self.mcpwm[0].irq_sources() | self.mcpwm[1].irq_sources(), self.rmt.irq());
            self.settle_signals();
            irq |= before != (self.pcnt.irq(), self.gpio.g.irq(), self.mcpwm[0].irq_sources() | self.mcpwm[1].irq_sources(), self.rmt.irq());
        }
        // a timer group's watchdog that reset the chip: the reset the SoC takes next
        for g in 0..2 {
            if let Some(system) = self.timg[g].wdt_reset.take() {
                if !self.rtc.sw_reset { self.rtc.sw_reset = true; self.rtc.reset_cause = esp_periph::mwdt::reset_cause(g, system); }
            }
        }
        irq
    }
    pub fn cycles(&self) -> u64 { self.clock.cycles() }
    pub fn source_status(&self) -> [u32; 4] { Dispatch::source_status(self) }
    pub fn cycles_until_timer(&self) -> u32 {
        let slow = emu_core::clock::divider(&Self::CLOCKS, ClockDomain::RtcSlow);
        if self.rtc.sleep.asleep { return self.rtc.sleep.ticks_until(&sleep::ESP32, &self.rtc.ram, self.rtc.slow_ticks, self.rtc.io.levels(&self.gpio.g), &self.gpio.g).map_or(u32::MAX, |t| (t * slow).saturating_sub(self.clock.cycles() % slow).min(u32::MAX as u64) as u32); }
        let clocks = self.i2s_clocks.iter().filter_map(Clocks::until_ps).min().map_or(u32::MAX, |ps| (ps as u128 * CPU_HZ as u128 / 1_000_000_000_000).clamp(1, u32::MAX as u128) as u32);
        Dispatch::cycles_until_deadline(self).min(clocks)
    }
    pub fn lines_dirty(&mut self) -> bool { let st = self.source_status(); if st != self.last_status { self.last_status = st; true } else { false } }

    /// Interrupt lines of both cores (bit n = Xtensa interrupt n) after the matrix. Lines the
    /// core raises itself (its timers, its software interrupts) are not driven from outside.
    pub fn cpu_lines_both(&self) -> (u32, u32) {
        const INTERNAL: u32 = (1 << 6) | (1 << 7) | (1 << 11) | (1 << 15) | (1 << 16) | (1 << 29);
        let (mut l0, mut l1) = (0u32, 0u32);
        for (w, &word) in self.last_status.iter().enumerate() {
            let mut bits = word;
            while bits != 0 {
                let b = bits.trailing_zeros(); bits &= bits - 1;
                let src = w * 32 + b as usize;
                if src >= NUM_SOURCES { break; }
                l0 |= 1 << self.dport.map[0][src];
                l1 |= 1 << self.dport.map[1][src];
            }
        }
        // (a pin's interrupt goes only to the CPU it is enabled for)
        if self.last_status[0] & 1 << SRC_GPIO != 0 {
            for (core, lines) in [&mut l0, &mut l1].into_iter().enumerate() {
                let line = self.dport.map[core][SRC_GPIO];
                let shared = (0..NUM_SOURCES).any(|s| s != SRC_GPIO && self.last_status[s / 32] & 1 << (s % 32) != 0 && self.dport.map[core][s] == line);
                if !shared && !self.gpio.irq_for(core) { *lines &= !(1 << line); }
            }
        }
        (l0 & !INTERNAL, l1 & !INTERNAL)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_matrix_routes_a_software_interrupt_to_the_line_firmware_chose() {
        let mut p = Peripherals::new([0x24, 0x0a, 0xc4, 0x11, 0x22, 0x33]);
        p.write32(PERIPH_BASE + 0x104 + 4 * SRC_FROM_CPU0 as u32, 28);
        p.write32(PERIPH_BASE + 0x218 + 4 * (SRC_FROM_CPU0 as u32 + 1), 5);
        assert!(p.intmatrix_dirty);
        p.write32(PERIPH_BASE + 0xdc, 1);
        assert!(p.lines_dirty());
        assert_eq!(p.cpu_lines_both(), (1 << 28, 0), "source 24 on the PRO CPU only; on the APP CPU it still points at an internal line");
        assert_eq!(p.read32(PERIPH_BASE + 0xec), 1 << SRC_FROM_CPU0);
        p.write32(PERIPH_BASE + 0xe0, 1);
        p.lines_dirty();
        assert_eq!(p.cpu_lines_both().1, 1 << 5);
    }

    #[test]
    fn the_analog_bus_keeps_registers_and_the_apll_finishes_its_calibration() {
        // the ROM's rom_chip_i2c_writeReg / readReg on host 3 (0x6000_E00C = 0x3FF4_E00C)
        let mut p = Peripherals::new([0x24, 0x0a, 0xc4, 0x11, 0x22, 0x33]);
        let host3 = 0x3FF4_E00C;
        let read = |p: &mut Peripherals, block: u32, reg: u32| { p.write32(host3, block | reg << 8); assert_eq!(p.read32(host3) & (1 << 25), 0, "not busy"); (p.read32(host3) >> 16) as u8 };
        p.write32(host3, 0x6d | 4 << 8 | 0x5a << 16 | 1 << 24);
        assert_eq!(read(&mut p, 0x6d, 4), 0x5a, "a written register reads back");
        // clk_ll_apll_set_calibration writes IR_CAL_DELAY (register 0) three times, then polls
        // OR_CAL_END (register 3, bit 7)
        for d in [0x0f, 0x3f, 0x1f] { p.write32(host3, 0x6d | d << 16 | 1 << 24); }
        assert_eq!(read(&mut p, 0x6d, 3) & 0x80, 0x80, "the calibration is done");
        assert_eq!(read(&mut p, 0x6d, 0), 0x1f);
        // the APLL's coefficients: sdm2 = 8, o_div = 4: 40 MHz × 12 / 12; the I2S controllers learn it
        assert_eq!(p.ana.apll_hz(), None);
        for (reg, v) in [(7, 8), (8, 0), (9, 0), (4, 4)] { p.write32(host3, 0x6d | reg << 8 | v << 16 | 1 << 24); }
        assert_eq!(p.ana.apll_hz(), Some(40e6));
        assert_eq!(p.i2s[0].apll_hz, Some(40e6));
    }

    #[test]
    fn efuse_describes_a_revision_3_chip_with_a_checksummed_mac() {
        let mac = [0x24, 0x0a, 0xc4, 0x11, 0x22, 0x33];
        let mut p = Peripherals::new(mac);
        let (lo, hi) = (p.read32(0x3FF5_A004), p.read32(0x3FF5_A008));
        assert_eq!((lo, hi & 0xffff), (0xc411_2233, 0x240a));
        assert_eq!((hi >> 16) as u8, mac_crc8(&mac));
        assert_ne!(p.read32(0x3FF5_A00C) & (1 << 15), 0);
        assert_ne!(p.read32(0x3FF6_607C) >> 31, 0);
        assert_eq!(p.read32(0x3FF5_7000), 0x3c10, "an unmodelled block reads its reset values (PCNT_U0_CONF0)");
        assert_eq!(p.read32(0x3FF5_C018), 0xffff_ffff, "except the radio's receiver block, where done bits are polled");
    }

    #[test]
    fn gpio_registers_sit_at_the_classic_offsets() {
        let mut p = Peripherals::new([0; 6]);
        p.write32(0x3FF4_4020, 1 << 5);
        p.write32(0x3FF4_4008, 1 << 5);
        assert_eq!(p.gpio.g.changes, [(5, true)]);
        p.write32(0x3FF4_4088 + 4 * 39, (1 << 15) | (2 << 7));                // GPIO39: falling edge, PRO CPU
        assert_eq!(p.read32(0x3FF4_4088 + 4 * 39), (1 << 15) | (2 << 7));
        p.gpio.g.set_input(39, true); p.gpio.g.set_input(39, false);
        assert_ne!(p.read32(0x3FF4_407C) & (1 << 7), 0, "PCPU_INT1 shows pin 39");
        assert!(p.gpio.g.irq());
        p.write32(0x3FF4_4530 + 4 * 21, SIG_I2CEXT1_SDA);
        assert_eq!(p.gpio.pin_for_signal(SIG_I2CEXT1_SDA), Some(21));
        assert_eq!(io_mux_pin(0x44), Some(0));
    }

    #[test]
    fn a_level_interrupt_shows_in_the_status_words_while_the_level_lasts() {
        let mut p = Peripherals::new([0; 6]);
        p.gpio.g.set_input(39, true);
        p.write32(0x3FF4_4088 + 4 * 39, (1 << 15) | (4 << 7));                // GPIO39: low level, PRO CPU
        assert_eq!(p.read32(0x3FF4_407C) & (1 << 7), 0);
        p.gpio.g.set_input(39, false);
        assert!(p.gpio.g.irq());
        assert_ne!(p.read32(0x3FF4_407C) & (1 << 7), 0, "PCPU_INT1 names the pin that interrupts");
        assert_ne!(p.read32(0x3FF4_4050) & (1 << 7), 0, "and so does STATUS1");
        p.write32(0x3FF4_4058, 1 << 7);                                       // STATUS1_W1TC cannot clear a level that lasts
        assert_ne!(p.read32(0x3FF4_407C) & (1 << 7), 0);
        p.write32(0x3FF4_4088 + 4 * 39, 0);                                   // the handler disables the pin's interrupt
        assert!(!p.gpio.g.irq());
        assert_eq!(p.read32(0x3FF4_407C) & (1 << 7), 0);
    }

    #[test]
    fn the_rtc_clock_latches_and_a_cpu_reset_is_reported_with_its_cause() {
        let mut p = Peripherals::new([0; 6]);
        p.tick(1600 * 150);
        p.write32(0x3FF4_800C, 1 << 31);
        assert_ne!(p.read32(0x3FF4_800C) & (1 << 30), 0);
        assert_eq!(p.read32(0x3FF4_8010), 150);
        assert_eq!(p.read32(0x3FF4_8034) & 0x3f, RST_POWERON);
        p.write32(0x3FF4_8000, 1 << 5);
        assert!(p.rtc.sw_reset);
        assert_eq!(p.rtc.reset_cause, RST_SW_CPU);
    }

    #[test]
    fn uart_receive_pointers_track_what_the_host_typed() {
        let mut p = Peripherals::new([0; 6]);
        p.uart[0].host_input(b"hi\n");
        let st = p.read32(0x3FF4_0060);
        assert_eq!(((st >> 2) & 0x7ff, (st >> 13) & 0x7ff), (0, 3));
        assert_eq!(p.read32(0x3FF4_0000), b'h' as u32);
        assert_eq!((p.read32(0x3FF4_0060) >> 2) & 0x7ff, 1);
        p.write32(0x3FF4_0000, b'!' as u32);
        assert_eq!(p.uart[0].u.tx_out, b"!");
    }
}
