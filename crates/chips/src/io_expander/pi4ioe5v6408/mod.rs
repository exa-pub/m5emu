//! Diodes PI4IOE5V6408 8-bit I2C GPIO expander (I2C 0x43 or 0x44), from esp-bsp and M5Unified
//! (pinned in the README):
//!
//! - Device ID and control 01h (written 1 in bit 0: software reset), I/O direction 03h
//!   (1 = output, the opposite of the PCA953x), output state 05h, output high-impedance 07h
//!   (1 = released), input default state 09h, pull enable 0Bh, pull select 0Dh (1 = up),
//!   input status 0Fh, interrupt mask 11h, interrupt status 13h
//!   ([esp_io_expander_pi4ioe5v6408.c L23-L39], [PI4IOE5V6408_Class.inl L26-L80]).
//! - M5Unified only checks that 01h reads non-zero ([PI4IOE5V6408_Class.inl L22]); esp-bsp
//!   writes FFh to it and reads it back ([esp_io_expander_pi4ioe5v6408.c L245-L269]).
//!
//! A pin drives its output state while it is an output and not high-impedance; an input, or a
//! released output, reads what the board drives on it, or its pull resistor when nothing does.
//!
//! Guesses, not read off the datasheet: 01h reads A2h after power-on (manufacturer 101b, bit 1
//! the reset-interrupt flag, cleared by reading); the power-on values are direction 00h,
//! output 00h, high-impedance FFh, pull enable FFh, pull select 00h (esp-bsp's defaults, except
//! that esp-bsp writes direction FFh), interrupt mask 00h with 0 = enabled; an interrupt-status
//! bit is set when an enabled input changes level, the status clears when 13h is read, and INT is low while any status bit is set. The input default state
//! is stored but not used.
//!
//! [esp_io_expander_pi4ioe5v6408.c L23-L39]: https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/io_expander/esp_io_expander_pi4ioe5v6408/esp_io_expander_pi4ioe5v6408.c#L23-L39
//! [esp_io_expander_pi4ioe5v6408.c L245-L269]: https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/io_expander/esp_io_expander_pi4ioe5v6408/esp_io_expander_pi4ioe5v6408.c#L245-L269
//! [PI4IOE5V6408_Class.inl L22]: https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/PI4IOE5V6408_Class.inl#L22
//! [PI4IOE5V6408_Class.inl L26-L80]: https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/PI4IOE5V6408_Class.inl#L26-L80
use super::IoExpander;
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

#[derive(emu_snap::Snap)]
pub struct Pi4ioe5v6408 {
    pub id: u8,
    /// 1 = output
    pub direction: u8,
    pub output: u8,
    /// 1 = high impedance
    pub high_z: u8,
    pub input_default: u8,
    pub pull_enable: u8,
    /// 1 = pull-up
    pub pull_up: u8,
    /// 1 = masked
    pub int_mask: u8,
    pub int_status: u8,
    /// what the board drives on each pin; `None` leaves it to the pull resistor
    pub external: [Option<bool>; 8],
    /// the levels when interrupt status was last updated
    seen: u8,
    p: RegPtr,
    pub writes: u64,
}
impl Default for Pi4ioe5v6408 { fn default() -> Self { Self::new() } }

impl Pi4ioe5v6408 {
    pub fn new() -> Self {
        let mut c = Pi4ioe5v6408 { id: 0xa2, direction: 0, output: 0, high_z: 0xff, input_default: 0, pull_enable: 0xff, pull_up: 0, int_mask: 0, int_status: 0,
                                    external: [None; 8], seen: 0, p: RegPtr::default(), writes: 0 };
        c.seen = c.levels();
        c
    }
    fn reset(&mut self) { let external = self.external; *self = Self::new(); self.external = external; self.seen = self.levels(); }
    fn driving(&self) -> u8 { self.direction & !self.high_z }
    /// The pins' levels.
    pub fn levels(&self) -> u8 {
        let mut v = 0;
        for n in 0..8 {
            let bit = 1u8 << n;
            let level = if self.driving() & bit != 0 { self.output & bit != 0 } else {
                match self.external[n] { Some(l) => l, None => self.pull_enable & bit != 0 && self.pull_up & bit != 0 }
            };
            if level { v |= bit; }
        }
        v
    }
    /// Latch interrupt status for enabled inputs that changed since last seen.
    fn update_int(&mut self) {
        let levels = self.levels();
        self.int_status |= (levels ^ self.seen) & !self.driving() & !self.int_mask;
        self.seen = levels;
    }
    fn reg(&mut self, r: u8) -> u8 {
        match r {
            0x01 => { let v = self.id; self.id &= !0x02; v }
            0x03 => self.direction,
            0x05 => self.output,
            0x07 => self.high_z,
            0x09 => self.input_default,
            0x0b => self.pull_enable,
            0x0d => self.pull_up,
            0x0f => { self.update_int(); self.levels() }
            0x11 => self.int_mask,
            0x13 => { self.update_int(); std::mem::take(&mut self.int_status) }
            _ => 0,
        }
    }
    fn set_reg(&mut self, r: u8, v: u8) {
        self.writes += 1;
        self.update_int();
        match r {
            0x01 => if v & 0x01 != 0 { self.reset(); },
            0x03 => self.direction = v,
            0x05 => self.output = v,
            0x07 => self.high_z = v,
            0x09 => self.input_default = v,
            0x0b => self.pull_enable = v,
            0x0d => self.pull_up = v,
            0x11 => self.int_mask = v,
            _ => {}
        }
    }
}

impl IoExpander for Pi4ioe5v6408 {
    fn pins(&self) -> u8 { 8 }
    fn output(&self, n: u8) -> Option<bool> {
        let bit = 1u8 << (n & 7);
        (n < 8 && self.driving() & bit != 0).then_some(self.output & bit != 0)
    }
    fn set_input(&mut self, n: u8, level: bool) {
        if n < 8 { self.update_int(); self.external[n as usize] = Some(level); self.update_int(); }
    }
    fn int_low(&self) -> bool { self.int_status != 0 }
}

impl I2cDevice for Pi4ioe5v6408 {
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
    fn wr(c: &mut Pi4ioe5v6408, r: u8, v: u8) { c.start(false); c.write(r); c.write(v); c.stop(); }
    fn rd(c: &mut Pi4ioe5v6408, r: u8) -> u8 { c.start(false); c.write(r); c.start(true); let v = c.read(); c.stop(); v }
    fn bit_on(c: &mut Pi4ioe5v6408, r: u8, m: u8) { let v = rd(c, r); wr(c, r, v | m); }
    fn bit_off(c: &mut Pi4ioe5v6408, r: u8, m: u8) { let v = rd(c, r); wr(c, r, v & !m); }

    #[test]
    fn m5unified_begin_and_pin_calls() {
        let mut c = Pi4ioe5v6408::new();
        assert_ne!(rd(&mut c, 0x01), 0, "begin(): the id register reads non-zero");
        // setDirection(1, output), setHighImpedance(1, false), digitalWrite(1, true)
        bit_on(&mut c, 0x03, 0x02);
        bit_off(&mut c, 0x07, 0x02);
        bit_on(&mut c, 0x05, 0x02);
        assert_eq!(c.output(1), Some(true));
        assert_eq!(rd(&mut c, 0x0f) & 0x02, 0x02, "digitalRead of an output");
        // setPullMode(4, pull_up): select up, then enable; an undriven input reads high
        bit_on(&mut c, 0x0d, 0x10);
        bit_on(&mut c, 0x0b, 0x10);
        assert_eq!(rd(&mut c, 0x0f) & 0x10, 0x10);
        assert_eq!(rd(&mut c, 0x0f) & 0x20, 0, "the default pull-down");
        c.set_input(5, true);
        assert_eq!(rd(&mut c, 0x0f) & 0x20, 0x20);
        assert_eq!(c.output(5), None);
    }

    #[test]
    fn esp_bsp_reset_and_input_interrupts() {
        let mut c = Pi4ioe5v6408::new();
        c.set_input(3, true);
        wr(&mut c, 0x01, 0xff);
        assert_ne!(rd(&mut c, 0x01), 0);
        wr(&mut c, 0x03, 0xf0);                    // upper nibble outputs
        wr(&mut c, 0x07, 0x00);
        wr(&mut c, 0x05, 0x00);
        rd(&mut c, 0x0f);
        rd(&mut c, 0x13);
        assert!(!c.int_low());
        c.set_input(3, false);
        assert!(c.int_low());
        assert_eq!(rd(&mut c, 0x13), 0x08);
        assert!(!c.int_low());
        wr(&mut c, 0x11, 0x08);                    // masked
        c.set_input(3, true);
        assert!(!c.int_low());
    }
}
