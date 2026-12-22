//! The Echo Pyramid's co-processor: an STM32 (an STM32G030 by the README's research, unverified)
//! whose firmware reads the four touch pads and drives the two strings of RGB LEDs, behind I2C
//! address 0x1A. Modelled is that firmware's register protocol, as its two drivers use it
//! (pinned in the README): xiaozhi-esp32's Echo Pyramid board (`atoms3r_echo_pyramid.cc`
//! L34-L39, L158-L193) and M5Stack's ESPHome components (`components/pyramidrgb/pyramidrgb.h`
//! L18-L27, `pyramidrgb.cpp` L75-L97, `components/pyramidtouch/pyramidtouch.h` L13-L16,
//! `pyramidtouch.cpp` L15-L29; esphome-yaml commit 5aee91f):
//!
//! - 00h..03h: touch pads 1..4, bit 0 set while touched;
//! - 10h, 11h: the brightness of string 1 and 2, in percent (0..100);
//! - 20h..5Bh string 1, 60h..9Bh string 2: 14 LEDs each, 4 bytes an LED (blue, green, red, 0),
//!   written in blocks of up to 16 bytes (ESPHome writes a group of 7 from 20h and from 3Ch);
//! - A0h: writing 1 restarts the speaker amplifier.
//!
//! Through `IoExpander` the board presses the pads: input `n` (0..3) held low is pad `n + 1`
//! touched. Through `LedArray` it shows the 28 LEDs, string 1 first, scaled by their brightness.
//!
//! Guesses (README): the power-on brightness (100 %) and colours (off); the order of the LEDs on
//! the pyramid's sides (register order is shown); the speaker restart does nothing here; reads of
//! other registers return what was written.
use super::IoExpander;
use crate::led::LedArray;
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x1a;
const LEDS_PER_STRING: usize = 14;
const STRINGS: [(u8, u8); 2] = [(0x20, 0x10), (0x60, 0x11)];

#[derive(emu_snap::Snap)]
pub struct EchoPyramidCtrl { regs: [u8; 256], p: RegPtr, pub speaker_restarts: u32 }
impl Default for EchoPyramidCtrl { fn default() -> Self { Self::new() } }

impl EchoPyramidCtrl {
    pub fn new() -> Self {
        let mut regs = [0u8; 256];
        regs[0x10] = 100;
        regs[0x11] = 100;
        EchoPyramidCtrl { regs, p: RegPtr::default(), speaker_restarts: 0 }
    }
    pub fn touched(&self, pad: usize) -> bool { pad < 4 && self.regs[pad] & 1 != 0 }
}

impl LedArray for EchoPyramidCtrl {
    fn colors(&self) -> Vec<[u8; 3]> {
        let mut v = Vec::with_capacity(2 * LEDS_PER_STRING);
        for &(base, bright) in &STRINGS {
            let k = self.regs[bright as usize].min(100) as u32;
            for i in 0..LEDS_PER_STRING {
                let a = base as usize + 4 * i;
                let s = |c: u8| (c as u32 * k / 100) as u8;
                v.push([s(self.regs[a + 2]), s(self.regs[a + 1]), s(self.regs[a])]);
            }
        }
        v
    }
}

impl IoExpander for EchoPyramidCtrl {
    fn pins(&self) -> u8 { 4 }
    fn output(&self, _: u8) -> Option<bool> { None }
    fn set_input(&mut self, n: u8, level: bool) { if n < 4 { self.regs[n as usize] = !level as u8; } }
    fn int_low(&self) -> bool { false }
}

impl I2cDevice for EchoPyramidCtrl {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) {
            match r {
                0x00..=0x03 => {}
                0xa0 => if b == 1 { self.speaker_restarts += 1; },
                _ => self.regs[r as usize] = b,
            }
            self.p.ptr = r.wrapping_add(1);
        }
        true
    }
    fn read(&mut self) -> u8 { let r = self.p.ptr; self.p.ptr = r.wrapping_add(1); self.regs[r as usize] }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wr(c: &mut EchoPyramidCtrl, r: u8, data: &[u8]) { c.start(false); c.write(r); for &b in data { c.write(b); } c.stop(); }
    fn rd(c: &mut EchoPyramidCtrl, r: u8) -> u8 { c.start(false); c.write(r); c.start(true); let v = c.read(); c.stop(); v }

    /// xiaozhi's `Stm32PyramidCtrl`: restart the speaker, both strings at 100 %, every LED blue 64
    /// (four 16-byte pages a string from 20h and 60h).
    #[test]
    fn xiaozhi_lights_both_strings() {
        let mut c = EchoPyramidCtrl::new();
        wr(&mut c, 0xa0, &[1]);
        assert_eq!(c.speaker_restarts, 1);
        wr(&mut c, 0x10, &[100]);
        wr(&mut c, 0x11, &[50]);
        for base in [0x20u8, 0x60] {
            for page in 0..4u8 { wr(&mut c, base + page * 0x10, &[64, 0, 0, 0].repeat(4)); }
        }
        let leds = c.colors();
        assert_eq!(leds.len(), 28);
        assert_eq!(leds[0], [0, 0, 64]);
        assert_eq!(leds[13], [0, 0, 64]);
        assert_eq!(leds[14], [0, 0, 32], "string 2 at half brightness");
    }

    /// ESPHome's `PyramidTouchComponent`: a byte from 00h..03h, bit 0 = touched.
    #[test]
    fn esphome_reads_the_pads() {
        let mut c = EchoPyramidCtrl::new();
        c.set_input(2, true);
        assert_eq!(rd(&mut c, 0x02) & 1, 0);
        c.set_input(2, false);
        assert_eq!(rd(&mut c, 0x02) & 1, 1);
        assert!(c.touched(2));
    }
}
