//! Awinic AW9523B: 16 GPIOs in two ports of eight (P0, P1) behind I2C at 0x58..0x5B, each an
//! input, a push-pull or open-drain output, or a constant-current LED driver. Registers: input
//! ports 00h/01h, output ports 02h/03h, direction 04h/05h (1 = input), interrupt enable 06h/07h
//! (0 = enabled), ID 10h (23h), control 11h (bit 4: P0 push-pull), LED mode 12h/13h (1 = GPIO),
//! LED current 20h..2Fh, software reset 7Fh. The register address advances after every byte.
//!
//! The interrupt output goes low when an enabled input changes from the level last read and is
//! released when its port's input register is read.
//!
//! Guesses, not read off a chip: the outputs leave reset low and every pin an output (the
//! datasheet's defaults for 02h..05h were not confirmed); in LED mode a pin reads as an input.
use super::IoExpander;
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

#[derive(emu_snap::Snap)]
pub struct Aw9523b {
    pub output: [u8; 2],
    /// 1 = input
    pub direction: [u8; 2],
    /// 0 = interrupt enabled
    pub int_mask: [u8; 2],
    pub control: u8,
    /// 1 = GPIO, 0 = LED driver
    pub gpio_mode: [u8; 2],
    pub led_current: [u8; 16],
    /// levels the board puts on the pins
    pub external: [u8; 2],
    /// input levels as the firmware last read them
    latched: [u8; 2],
    p: RegPtr,
    /// register writes, for reports
    pub writes: u64,
}
impl Default for Aw9523b { fn default() -> Self { Self::new() } }

impl Aw9523b {
    pub fn new() -> Self {
        Aw9523b { output: [0; 2], direction: [0; 2], int_mask: [0; 2], control: 0, gpio_mode: [0xff; 2], led_current: [0; 16], external: [0xff; 2], latched: [0xff; 2],
                  p: RegPtr::default(), writes: 0 }
    }
    fn reset(&mut self) { let external = self.external; *self = Self::new(); self.external = external; self.latched = self.levels(); }
    fn push_pull_p0(&self) -> bool { self.control & 0x10 != 0 }
    /// The pins' levels: outputs as driven, inputs as the board drives them.
    pub fn levels(&self) -> [u8; 2] {
        let mut v = [0; 2];
        for port in 0..2 {
            let mut out = self.output[port];
            if port == 0 && !self.push_pull_p0() { out &= self.external[0]; }      // open drain: a released pin follows the line
            v[port] = (out & !self.direction[port] & self.gpio_mode[port]) | (self.external[port] & (self.direction[port] | !self.gpio_mode[port]));
        }
        v
    }
    fn reg(&mut self, r: u8) -> u8 {
        match r {
            0x00 | 0x01 => { let port = r as usize; let v = self.levels()[port]; self.latched[port] = v; v }
            0x02 | 0x03 => self.output[r as usize - 2],
            0x04 | 0x05 => self.direction[r as usize - 4],
            0x06 | 0x07 => self.int_mask[r as usize - 6],
            0x10 => 0x23,
            0x11 => self.control,
            0x12 | 0x13 => self.gpio_mode[r as usize - 0x12],
            _ => 0,
        }
    }
    fn set_reg(&mut self, r: u8, v: u8) {
        self.writes += 1;
        match r {
            0x02 | 0x03 => self.output[r as usize - 2] = v,
            0x04 | 0x05 => self.direction[r as usize - 4] = v,
            0x06 | 0x07 => self.int_mask[r as usize - 6] = v,
            0x11 => self.control = v & 0x13,
            0x12 | 0x13 => self.gpio_mode[r as usize - 0x12] = v,
            0x20..=0x2f => self.led_current[r as usize - 0x20] = v,
            0x7f if v == 0 => self.reset(),
            _ => {}
        }
    }
}

impl IoExpander for Aw9523b {
    fn pins(&self) -> u8 { 16 }
    fn output(&self, n: u8) -> Option<bool> {
        let (port, bit) = ((n / 8) as usize, 1u8 << (n % 8));
        if self.direction[port] & bit != 0 || self.gpio_mode[port] & bit == 0 { return None; }
        Some(self.levels()[port] & bit != 0)
    }
    fn set_input(&mut self, n: u8, level: bool) {
        let (port, bit) = ((n / 8) as usize, 1u8 << (n % 8));
        if level { self.external[port] |= bit } else { self.external[port] &= !bit }
    }
    fn int_low(&self) -> bool {
        let levels = self.levels();
        (0..2).any(|p| (levels[p] ^ self.latched[p]) & self.direction[p] & !self.int_mask[p] != 0)
    }
}

impl I2cDevice for Aw9523b {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) { self.set_reg(r, b); self.p.ptr = r.wrapping_add(1); }
        true
    }
    fn read(&mut self) -> u8 { let r = self.p.ptr; self.p.ptr = r.wrapping_add(1); self.reg(r) }
    fn stop(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    fn write(c: &mut Aw9523b, reg: u8, v: u8) { c.start(false); c.write(reg); c.write(v); c.stop(); }
    fn read(c: &mut Aw9523b, reg: u8) -> u8 { c.start(false); c.write(reg); c.start(true); let v = c.read(); c.stop(); v }

    #[test]
    fn id_outputs_and_an_input_interrupt_cleared_by_reading() {
        let mut c = Aw9523b::new();
        assert_eq!(read(&mut c, 0x10), 0x23);
        write(&mut c, 0x11, 0x10);                     // P0 push-pull
        write(&mut c, 0x05, 0x0c);                     // P1_2, P1_3 inputs
        write(&mut c, 0x03, 0x02);                     // P1_1 high
        assert_eq!(c.output(9), Some(true));
        assert_eq!(c.output(8), Some(false));
        assert_eq!(c.output(10), None);
        read(&mut c, 0x01);
        assert!(!c.int_low());
        c.set_input(10, false);
        assert!(c.int_low());
        assert_eq!(read(&mut c, 0x01) & 0x04, 0);
        assert!(!c.int_low());
    }

    #[test]
    fn open_drain_p0_follows_the_line_when_released() {
        let mut c = Aw9523b::new();
        write(&mut c, 0x02, 0x01);
        assert_eq!(c.output(0), Some(true));
        c.set_input(0, false);
        assert_eq!(c.output(0), Some(false), "something else holds the line low");
        write(&mut c, 0x02, 0x00);
        assert_eq!(c.output(0), Some(false));
    }
}
