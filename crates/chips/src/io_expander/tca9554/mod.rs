//! The PCA953x family of I2C GPIO expanders, one model for the parts boards carry:
//! TI TCA9554 / TCA9554A and NXP PCA9557 (8 pins), TI TCA9555 and XINLUDA XL9555 / XL9535
//! (16 pins in two ports). From the Linux driver and esp-bsp (pinned in the READMEs):
//!
//! - 8 pins: input 0, output 1, polarity inversion 2, configuration 3 (1 = input)
//!   ([gpio-pca953x.c L34-L37]); 16 pins: the same four as register pairs, port 0 then 1:
//!   input 0/1, output 2/3, polarity 4/5, configuration 6/7 ([esp_io_expander_tca95xx_16bit.c
//!   L23-L29]). Linux drives both as one family ([gpio-pca953x.c L87-L130]).
//! - Power-on: every pin an input, the output latches high ([esp_io_expander_tca9554.c L23-L29]);
//!   polarity 00h on the TCA parts.
//! - The input register reads the pins' levels, inverted where the polarity bit is set;
//!   outputs read back as driven.
//! - INT (open drain, active low; not on the PCA9557, [gpio-pca953x.c L101]) is asserted while an
//!   input pin differs from what the input register last returned, and released by reading
//!   that port or by the pin returning ([gpio-pca953x.c L959-L1010] compares against the
//!   previous read).
//!
//! Guesses: on the 8-pin parts the register pointer stays where it was set, on the 16-pin
//! parts it alternates within the register pair; the PCA9557's polarity register resets to
//! F0h (the README marks this unverified) and it has no open-drain IO0; the pins have the
//! pull-ups that make an undriven input read high.
//!
//! [gpio-pca953x.c L34-L37]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/gpio/gpio-pca953x.c#L34-L37
//! [gpio-pca953x.c L87-L130]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/gpio/gpio-pca953x.c#L87-L130
//! [gpio-pca953x.c L101]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/gpio/gpio-pca953x.c#L101
//! [gpio-pca953x.c L959-L1010]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/gpio/gpio-pca953x.c#L959-L1010
//! [esp_io_expander_tca95xx_16bit.c L23-L29]: https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/io_expander/esp_io_expander_tca95xx_16bit/esp_io_expander_tca95xx_16bit.c#L23-L29
//! [esp_io_expander_tca9554.c L23-L29]: https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/io_expander/esp_io_expander_tca9554/esp_io_expander_tca9554.c#L23-L29
use super::IoExpander;
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Variant { Tca9554, Pca9557, Tca9555, Xl9555, Xl9535 }
impl Variant {
    pub fn ports(self) -> usize { match self { Variant::Tca9554 | Variant::Pca9557 => 1, _ => 2 } }
    pub fn has_int(self) -> bool { self != Variant::Pca9557 }
}

#[derive(emu_snap::Snap)]
pub struct Pca953x {
    pub variant: Variant,
    pub output: [u8; 2],
    pub polarity: [u8; 2],
    /// 1 = input
    pub config: [u8; 2],
    /// levels the board puts on the pins (inputs, or lines an output fights)
    pub external: [u8; 2],
    /// the input register as the firmware last read it (pin levels, before inversion)
    latched: [u8; 2],
    p: RegPtr,
    /// register writes, for reports
    pub writes: u64,
}

impl Pca953x {
    pub fn new(variant: Variant) -> Self {
        let polarity = if variant == Variant::Pca9557 { [0xf0, 0] } else { [0; 2] };
        Pca953x { variant, output: [0xff; 2], polarity, config: [0xff; 2], external: [0xff; 2], latched: [0xff; 2], p: RegPtr::default(), writes: 0 }
    }
    /// The pins' levels: outputs as driven, inputs as the board drives them.
    pub fn levels(&self) -> [u8; 2] {
        let mut v = [0; 2];
        for (port, level) in v.iter_mut().enumerate() { *level = (self.output[port] & !self.config[port]) | (self.external[port] & self.config[port]); }
        v
    }
    /// (kind, port) of register `r`: kind 0 input, 1 output, 2 polarity, 3 configuration.
    fn decode(&self, r: u8) -> Option<(u8, usize)> {
        if self.variant.ports() == 1 { (r < 4).then_some((r, 0)) } else { (r < 8).then_some((r / 2, (r & 1) as usize)) }
    }
    fn reg(&mut self, r: u8) -> u8 {
        match self.decode(r) {
            Some((0, port)) => { let v = self.levels()[port]; self.latched[port] = v; v ^ self.polarity[port] }
            Some((1, port)) => self.output[port],
            Some((2, port)) => self.polarity[port],
            Some((_, port)) => self.config[port],
            None => 0xff,
        }
    }
    fn set_reg(&mut self, r: u8, v: u8) {
        self.writes += 1;
        match self.decode(r) {
            Some((1, port)) => self.output[port] = v,
            Some((2, port)) => self.polarity[port] = v,
            Some((3, port)) => self.config[port] = v,
            _ => {}
        }
    }
    fn step(&mut self) { if self.variant.ports() == 2 { self.p.ptr ^= 1; } }
}

impl IoExpander for Pca953x {
    fn pins(&self) -> u8 { 8 * self.variant.ports() as u8 }
    fn output(&self, n: u8) -> Option<bool> {
        let (port, bit) = ((n / 8) as usize, 1u8 << (n % 8));
        if port >= self.variant.ports() || self.config[port] & bit != 0 { return None; }
        Some(self.output[port] & bit != 0)
    }
    fn set_input(&mut self, n: u8, level: bool) {
        let (port, bit) = ((n / 8) as usize, 1u8 << (n % 8));
        if port >= self.variant.ports() { return; }
        if level { self.external[port] |= bit } else { self.external[port] &= !bit }
    }
    fn int_low(&self) -> bool {
        if !self.variant.has_int() { return false; }
        let levels = self.levels();
        (0..self.variant.ports()).any(|p| (levels[p] ^ self.latched[p]) & self.config[p] != 0)
    }
}

impl I2cDevice for Pca953x {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) { self.set_reg(r, b); self.step(); }
        true
    }
    fn read(&mut self) -> u8 { let v = self.reg(self.p.ptr); self.step(); v }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wr(c: &mut Pca953x, r: u8, data: &[u8]) { c.start(false); c.write(r); for &b in data { c.write(b); } c.stop(); }
    fn rd(c: &mut Pca953x, r: u8, n: usize) -> Vec<u8> { c.start(false); c.write(r); c.start(true); let v = (0..n).map(|_| c.read()).collect(); c.stop(); v }

    #[test]
    fn esp_bsp_tca9554_init_and_pins() {
        let mut c = Pca953x::new(Variant::Tca9554);
        // esp_io_expander_new_i2c_tca9554 → reset(): direction FFh, output FFh
        wr(&mut c, 0x03, &[0xff]);
        wr(&mut c, 0x01, &[0xff]);
        assert_eq!(c.output(0), None, "all inputs");
        assert_eq!(rd(&mut c, 0x00, 1), [0xff], "pull-ups");
        // a board's init: P0 and P1 outputs, P1 low (as xiaozhi does on szpi's PCA9557 too)
        wr(&mut c, 0x03, &[0xfc]);
        wr(&mut c, 0x01, &[0xfd]);
        assert_eq!((c.output(0), c.output(1), c.output(2)), (Some(true), Some(false), None));
        assert_eq!(rd(&mut c, 0x00, 1)[0] & 0x03, 0x01, "outputs read back as driven");
    }

    #[test]
    fn an_input_change_asserts_int_until_the_port_is_read() {
        let mut c = Pca953x::new(Variant::Tca9554);
        rd(&mut c, 0x00, 1);
        assert!(!c.int_low());
        c.set_input(5, false);
        assert!(c.int_low());
        assert_eq!(rd(&mut c, 0x00, 1)[0] & 0x20, 0);
        assert!(!c.int_low());
        c.set_input(5, true);
        assert!(c.int_low());
        c.set_input(5, false);
        assert!(!c.int_low(), "back to the level last read");
        wr(&mut c, 0x02, &[0x20]);
        assert_eq!(rd(&mut c, 0x00, 1)[0] & 0x20, 0x20, "polarity inversion");
    }

    #[test]
    fn the_pca9557_has_no_int_and_inverts_its_upper_nibble() {
        let mut c = Pca953x::new(Variant::Pca9557);
        assert_eq!(rd(&mut c, 0x00, 1), [0x0f]);
        c.set_input(0, false);
        assert!(!c.int_low());
        // xiaozhi lichuang_dev_board.cc: output 01h = 03h, configuration 03h = F8h
        wr(&mut c, 0x01, &[0x03]);
        wr(&mut c, 0x03, &[0xf8]);
        assert_eq!((c.output(0), c.output(1), c.output(2), c.output(3)), (Some(true), Some(true), Some(false), None));
    }

    #[test]
    fn esp_bsp_16_bit_pairs_and_xiaozhi_xl9555() {
        let mut c = Pca953x::new(Variant::Xl9555);
        // esp_io_expander_tca95xx_16bit reset(): direction FFFFh, output FFFFh, low byte first
        wr(&mut c, 0x06, &[0xff, 0xff]);
        wr(&mut c, 0x02, &[0xff, 0xff]);
        // xiaozhi atk_dnesp32s3: configuration 06h = 03h, 07h = F0h
        wr(&mut c, 0x06, &[0x03]);
        wr(&mut c, 0x07, &[0xf0]);
        assert_eq!((c.output(1), c.output(2), c.output(8), c.output(12)), (None, Some(true), Some(true), None));
        // read-modify-write of output port 0
        let o = rd(&mut c, 0x02, 1)[0];
        wr(&mut c, 0x02, &[o & !0x04]);
        assert_eq!(c.output(2), Some(false));
        c.set_input(13, false);
        assert!(c.int_low());
        let both = rd(&mut c, 0x00, 2);
        assert_eq!((both[0] & 0x04, both[1] & 0x20), (0, 0));
        assert!(!c.int_low());
        assert_eq!(rd(&mut c, 0x01, 3)[2], both[1], "the pointer alternates within the pair");
    }
}
