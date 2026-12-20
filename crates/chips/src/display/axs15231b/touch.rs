//! The touch part of the AXS15231B display controller (I2C 0x3B), as `touch::axs15231b`. The
//! display part is the display model's business; this is the I2C side only.
//!
//! From the reference drivers (pinned in the README): the host writes the 11-byte read command
//! `B5 AB A5 5A 00 00 <length, big-endian> 00 00 00` and reads the report: gesture, point
//! count, event << 6 | X high nibble, X low, Y high nibble, Y low (esp-iot-solution
//! `esp_lcd_axs15231b.c` L476-L503, one point; xiaozhi's Waveshare 3.49" board asks for 14
//! bytes, reads 32 and takes 1..4 as "pressed", `waveshare-s3-touch-lcd-3.49.cc` L189-L207).
//!
//! Guesses (listed in the display README): one point; the event bits read 0 at the first
//! report of a press and 2 while it is held; gesture 0; bytes after the point, and a lifted
//! report, read 0 except the count; the report is the same whether or not the command came
//! first; INT is held low while a finger is down.
use crate::touch::Fingers;
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x3b;
const COMMAND: [u8; 4] = [0xb5, 0xab, 0xa5, 0x5a];

#[derive(Default, emu_snap::Snap)]
pub struct Axs15231bTouch {
    fingers: Fingers<1>,
    reported: bool,
    pos: usize,
    written: Vec<u8>,
    pub in_reset: bool,
    pub commands: u64,
}

impl Axs15231bTouch {
    pub fn new() -> Self { Self::default() }
    fn report(&self) -> [u8; 6] {
        let f = self.fingers.f[0];
        if !f.down { return [0; 6]; }
        let event = if self.reported { 2 } else { 0 };
        [0, 1, event << 6 | ((f.x >> 8) as u8 & 0x0f), f.x as u8, (f.y >> 8) as u8 & 0x0f, f.y as u8]
    }
    pub fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) {
        let was = self.fingers.f[0].down;
        if !self.fingers.set(id, x, y, down) { return; }
        self.fingers.changed = false;
        if !was || !down { self.reported = false; }
    }
    pub fn set_reset(&mut self, asserted: bool) {
        if self.in_reset && !asserted { *self = Axs15231bTouch::default(); }
        self.in_reset = asserted;
    }
    pub fn int_low(&self) -> bool { !self.in_reset && self.fingers.any() }
}

impl I2cDevice for Axs15231bTouch {
    fn start(&mut self, read: bool) -> bool { if !read { self.written.clear(); } self.pos = 0; !self.in_reset }
    fn write(&mut self, b: u8) -> bool { self.written.push(b); true }
    fn read(&mut self) -> u8 { let v = self.report().get(self.pos).copied().unwrap_or(0); self.pos += 1; v }
    fn stop(&mut self) {
        if self.written.starts_with(&COMMAND) { self.commands += 1; self.written.clear(); }
        if self.pos >= 6 && self.fingers.any() { self.reported = true; }
        self.pos = 0;
    }
}

impl crate::TouchPanel for Axs15231bTouch {
    fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) { Axs15231bTouch::touch(self, id, x, y, down); }
    fn int_low(&self) -> bool { Axs15231bTouch::int_low(self) }
    fn set_reset(&mut self, asserted: bool) { Axs15231bTouch::set_reset(self, asserted); }
    fn touches(&self) -> Vec<(usize, u16, u16)> { self.fingers.touches() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::touch::test_bus::read;

    #[test]
    fn esp_iot_solution_and_xiaozhi_reads() {
        let mut t = Axs15231bTouch::new();
        t.set_reset(true); t.set_reset(false);
        // esp_lcd_axs15231b.c L489-L503: command for 8 bytes, read 8
        let cmd = [0xb5, 0xab, 0xa5, 0x5a, 0x00, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00];
        let d = read(&mut t, &cmd, 8).unwrap();
        assert_eq!(d[1], 0, "no touch");
        t.touch(0, 171, 639, true);
        let d = read(&mut t, &cmd, 8).unwrap();
        assert_eq!((d[1], ((d[2] as u16 & 0x0f) << 8) | d[3] as u16, ((d[4] as u16 & 0x0f) << 8) | d[5] as u16), (1, 171, 639));
        assert!(t.int_low());
        // xiaozhi L191-L198: 14 asked for, 32 read, 1..4 points means pressed
        let cmd14 = [0xb5, 0xab, 0xa5, 0x5a, 0x0, 0x0, 0x0, 0x0e, 0x0, 0x0, 0x0];
        let b = read(&mut t, &cmd14, 32).unwrap();
        assert!(b[1] > 0 && b[1] < 5 && b[2] >> 6 == 2, "held: contact");
        t.touch(0, 0, 0, false);
        assert_eq!(read(&mut t, &cmd14, 32).unwrap()[1], 0);
        assert!(!t.int_low());
    }
}
