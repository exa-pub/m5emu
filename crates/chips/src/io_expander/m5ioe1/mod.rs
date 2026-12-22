//! M5Stack M5IOE1: a 14-pin I2C IO expander that is firmware on a Puya PY32L020 (I2C 0x4F or
//! 0x6F..0x76), from M5Stack's driver library `m5stack/M5IOE1` (`src/M5IOE1.h`, `src/M5IOE1.cpp`,
//! commit 8401119) and the drivers pinned in the README (esp-bsp, M5Unified):
//!
//! - 16-bit registers as little-endian byte pairs, the low byte for IO1..IO8 (bit 0 = IO1), the
//!   high byte's bits 0..5 for IO9..IO14: UID 00h/01h, firmware revision 02h, mode 03h (1 =
//!   output), output 05h, input 07h (read only), pull-up 09h, pull-down 0Bh, interrupt enable
//!   0Dh, interrupt polarity 0Fh (1 = rising), interrupt status 11h, drive 13h (1 = open drain)
//!   (`M5IOE1.h` L105-L126).
//! - The interrupt status is "write 0 to clear": a written 0 clears its bit, a 1 leaves it
//!   (`clearInterrupt`, `M5IOE1.cpp` L1585-L1611).
//! - ADC 15h..17h, temperature 18h..1Ah, PWM duty 1Bh..22h, I2C configuration 23h, LED count 24h,
//!   PWM frequency 25h/26h, reference voltage 27h/28h, factory reset 29h, LED RAM 30h..6Fh, RTC
//!   RAM 70h..8Fh, AW8737A pulse 90h: stored as written.
//! - `begin()` reads the UID and the revision and takes any answer as the chip being there
//!   (`_initDevice`, `M5IOE1.cpp` L4685); `pinMode` reads mode, pull-up, pull-down and drive,
//!   writes them back and reads them again to check (L875-L1030).
//!
//! - PWM duty 1Bh + 2 × channel: 12 bits, bit 15 enables, bit 14 inverts (`setPwmDuty12bit`,
//!   `M5IOE1.h` L136-L143); the board reads the duty of the channels it uses (`pwm`).
//! - NeoPixel output: LED_CFG 24h holds the LED count in bits 5..0; writing it with bit 6 set
//!   latches the colours in the LED RAM (RGB565, little-endian, an LED every 2 bytes from 30h)
//!   onto the string (xiaozhi's StackChan board, `stackchan.cc`, `Py32IoExpander`). A board with a
//!   string on it shows the latched colours (`LedArray`).
//!
//! An output pin drives its output bit (an open-drain one only low; released it reads its pull-up
//! or what the board drives); an input reads what the board drives on it, else its pull.
//!
//! Guesses, not documented: the power-on value of every register is 0 (all pins inputs without
//! pulls), the UID reads 0x1E5D and the revision 0x01; an interrupt-status bit is set when an
//! enabled input moves the way its polarity bit says; the ADC, the temperature sensor, the PWM
//! outputs, the NeoPixel output and the I2C sleep are not modelled.
use super::IoExpander;
use crate::led::LedArray;
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

/// The address M5Stack's devices with it as a slave use (StopWatch, Chain Captain).
pub const ADDRESS: u8 = 0x4f;
const PINS: usize = 14;
const MASK: u16 = (1 << PINS) - 1;

const UID: u16 = 0x1e5d;
const REVISION: u8 = 0x01;

#[derive(emu_snap::Snap)]
pub struct M5ioe1 {
    regs: [u8; 256],
    /// what the board drives on each pin; `None` leaves it to the pull resistors
    pub external: [Option<bool>; PINS],
    /// the levels when interrupt status was last updated
    seen: u16,
    p: RegPtr,
    pub writes: u64,
    /// the colours latched onto the LED string the board hangs on the NeoPixel pin
    shown: Vec<[u8; 3]>,
}
impl Default for M5ioe1 { fn default() -> Self { Self::new() } }

impl M5ioe1 {
    pub fn new() -> Self {
        let mut c = M5ioe1 { regs: [0; 256], external: [None; PINS], seen: 0, p: RegPtr::default(), writes: 0, shown: Vec::new() };
        c.regs[0x00] = UID as u8;
        c.regs[0x01] = (UID >> 8) as u8;
        c.regs[0x02] = REVISION;
        c.seen = c.levels();
        c
    }
    /// An M5IOE1 with a string of `n` LEDs on its NeoPixel output.
    pub fn with_leds(n: usize) -> Self { let mut c = Self::new(); c.shown = vec![[0; 3]; n]; c }
    fn latch_leds(&mut self) {
        let count = (self.regs[0x24] & 0x3f) as usize;
        for (i, led) in self.shown.iter_mut().enumerate().take(count.min(32)) {
            let v = u16::from_le_bytes([self.regs[0x30 + 2 * i], self.regs[0x31 + 2 * i]]);
            let (r, g, b) = ((v >> 11) & 0x1f, (v >> 5) & 0x3f, v & 0x1f);
            *led = [(r << 3 | r >> 2) as u8, (g << 2 | g >> 4) as u8, (b << 3 | b >> 2) as u8];
        }
    }
    /// PWM channel `ch` (0..=3, CH1..CH4): its duty, 0..1, while it is enabled (EN, bit 15 of
    /// its duty register; POL, bit 14, inverts it), else `None`.
    pub fn pwm(&self, ch: usize) -> Option<f64> {
        if ch > 3 { return None; }
        let r = 0x1b + 2 * ch;
        let v = u16::from_le_bytes([self.regs[r], self.regs[r + 1]]);
        let duty = (v & 0x0fff) as f64 / 4095.0;
        (v & 0x8000 != 0).then_some(if v & 0x4000 != 0 { 1.0 - duty } else { duty })
    }
    fn reg16(&self, r: u8) -> u16 { u16::from_le_bytes([self.regs[r as usize], self.regs[r as usize + 1]]) & MASK }
    fn mode(&self) -> u16 { self.reg16(0x03) }
    fn out(&self) -> u16 { self.reg16(0x05) }
    fn open_drain(&self) -> u16 { self.reg16(0x13) }
    /// Pins pulled low: outputs driving 0, push-pull outputs driving 1 pull high.
    fn driving(&self, n: usize) -> Option<bool> {
        let bit = 1u16 << n;
        if self.mode() & bit == 0 { return None; }
        let high = self.out() & bit != 0;
        if high && self.open_drain() & bit != 0 { None } else { Some(high) }
    }
    /// The pins' levels.
    pub fn levels(&self) -> u16 {
        let (pu, pd) = (self.reg16(0x09), self.reg16(0x0b));
        let mut v = 0;
        for n in 0..PINS {
            let bit = 1u16 << n;
            let level = match self.driving(n) {
                Some(l) => l,
                None => match self.external[n] { Some(l) => l, None => pu & bit != 0 || (self.mode() & bit != 0 && pd & bit == 0) },
            };
            if level { v |= bit; }
        }
        v
    }
    /// Latch interrupt status for enabled inputs that moved the way their polarity says.
    fn update_int(&mut self) {
        let levels = self.levels();
        let rising = self.reg16(0x0f);
        let moved = (levels ^ self.seen) & !self.mode() & self.reg16(0x0d);
        let hit = moved & ((levels & rising) | (!levels & !rising));
        let is = self.reg16(0x11) | hit;
        self.regs[0x11] = is as u8;
        self.regs[0x12] = (is >> 8) as u8;
        self.seen = levels;
    }
    fn reg(&mut self, r: u8) -> u8 {
        match r {
            0x07 | 0x08 => { self.update_int(); let l = self.levels(); if r == 0x07 { l as u8 } else { (l >> 8) as u8 } }
            0x11 | 0x12 => { self.update_int(); self.regs[r as usize] }
            _ => self.regs[r as usize],
        }
    }
    fn set_reg(&mut self, r: u8, v: u8) {
        self.writes += 1;
        self.update_int();
        match r {
            0x00..=0x02 | 0x07 | 0x08 | 0x27 | 0x28 => {}
            0x11 | 0x12 => self.regs[r as usize] &= v,
            0x24 => { self.regs[0x24] = v & 0x3f; if v & 0x40 != 0 { self.latch_leds(); } }
            0x29 => if v == 0x3a { let (external, n) = (self.external, self.shown.len()); *self = Self::with_leds(n); self.external = external; },
            _ => self.regs[r as usize] = v,
        }
        self.update_int();
    }
}

impl IoExpander for M5ioe1 {
    fn pins(&self) -> u8 { PINS as u8 }
    fn output(&self, n: u8) -> Option<bool> {
        let n = n as usize;
        if n >= PINS || self.mode() & 1 << n == 0 { return None; }
        Some(self.driving(n).unwrap_or(true))
    }
    fn set_input(&mut self, n: u8, level: bool) {
        if (n as usize) < PINS { self.update_int(); self.external[n as usize] = Some(level); self.update_int(); }
    }
    fn int_low(&self) -> bool { self.reg16(0x11) != 0 }
}

impl LedArray for M5ioe1 {
    fn colors(&self) -> Vec<[u8; 3]> { self.shown.clone() }
}

impl I2cDevice for M5ioe1 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) { self.set_reg(r, b); self.p.ptr = r.wrapping_add(1); }
        true
    }
    fn read(&mut self) -> u8 { let r = self.p.ptr; self.p.ptr = r.wrapping_add(1); self.reg(r) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wr16(c: &mut M5ioe1, r: u8, v: u16) { c.start(false); c.write(r); c.write(v as u8); c.write((v >> 8) as u8); c.stop(); }
    fn rd16(c: &mut M5ioe1, r: u8) -> u16 { c.start(false); c.write(r); c.start(true); let lo = c.read(); let hi = c.read(); c.stop(); u16::from_le_bytes([lo, hi]) }

    /// `M5IOE1::pinMode(pin, OUTPUT)`: read mode, PU, PD, DRV; write PU, PD, DRV, mode; read back.
    fn pin_mode_output(c: &mut M5ioe1, pin: u8) {
        let (mode, pu, pd, drv) = (rd16(c, 0x03), rd16(c, 0x09), rd16(c, 0x0b), rd16(c, 0x13));
        let bit = 1u16 << pin;
        wr16(c, 0x09, pu & !bit);
        wr16(c, 0x0b, pd & !bit);
        wr16(c, 0x13, drv & !bit);
        wr16(c, 0x03, mode | bit);
        assert_eq!(rd16(c, 0x03), mode | bit, "the read-back check");
        assert_eq!(rd16(c, 0x09), pu & !bit);
    }
    fn digital_write(c: &mut M5ioe1, pin: u8, high: bool) {
        let out = rd16(c, 0x05);
        let v = if high { out | 1 << pin } else { out & !(1 << pin) };
        wr16(c, 0x05, v);
        assert_eq!(rd16(c, 0x05), v);
    }

    #[test]
    fn stopwatch_begin_and_outputs() {
        let mut c = M5ioe1::new();
        // _initDevice: UID and revision, then setI2cConfig
        assert_ne!(rd16(&mut c, 0x00), 0);
        c.start(false); c.write(0x02); c.start(true); assert_eq!(c.read(), REVISION); c.stop();
        c.start(false); c.write(0x23); c.write(0x40); c.stop();
        // xiaozhi's StopWatch: LCD power (IO8, index 7) and reset (IO5, index 4) high, motor (IO9) low
        for (pin, level) in [(7, true), (4, true), (2, true), (9, true), (8, false)] {
            pin_mode_output(&mut c, pin);
            digital_write(&mut c, pin, level);
        }
        assert_eq!(c.output(7), Some(true));
        assert_eq!(c.output(4), Some(true));
        assert_eq!(c.output(8), Some(false));
        assert_eq!(c.output(13), None);
        assert_eq!(rd16(&mut c, 0x07) & 0x0294, 0x0294, "outputs read back on the input register");
        digital_write(&mut c, 4, false);
        assert_eq!(c.output(4), Some(false));
    }

    /// xiaozhi's StackChan: RGB565 into the LED RAM, then the count with the latch bit.
    #[test]
    fn the_neopixel_string_latches() {
        let mut c = M5ioe1::with_leds(12);
        c.start(false); c.write(0x30); for v in [0xf800u16, 0x07e0] { for b in v.to_le_bytes() { c.write(b); } } c.stop();
        assert_eq!(c.colors()[0], [0, 0, 0], "not latched yet");
        c.start(false); c.write(0x24); c.write(0x40 | 12); c.stop();
        assert_eq!(c.colors()[0], [255, 0, 0]);
        assert_eq!(c.colors()[1], [0, 255, 0]);
        assert_eq!(c.colors().len(), 12);
    }

    #[test]
    fn inputs_pulls_and_interrupts() {
        let mut c = M5ioe1::new();
        assert_eq!(rd16(&mut c, 0x07) & 1, 0, "an input without pull reads low");
        wr16(&mut c, 0x09, 0x0001);
        assert_eq!(rd16(&mut c, 0x07) & 1, 1, "pull-up");
        // a falling-edge interrupt on IO1
        wr16(&mut c, 0x0d, 0x0001);
        wr16(&mut c, 0x0f, 0x0000);
        c.set_input(0, false);
        assert!(c.int_low());
        assert_eq!(rd16(&mut c, 0x11), 0x0001);
        wr16(&mut c, 0x11, !0x0001);                 // write 0 to clear
        assert!(!c.int_low());
        c.set_input(0, true);                        // a rising edge is not enabled
        assert!(!c.int_low());
        // an open-drain output driven high is released
        wr16(&mut c, 0x13, 0x0002);
        wr16(&mut c, 0x03, 0x0002);
        wr16(&mut c, 0x05, 0x0002);
        assert_eq!(c.output(1), Some(true));
        c.set_input(1, false);
        assert_eq!(rd16(&mut c, 0x07) & 2, 0, "something on the board holds it low");
    }
}
