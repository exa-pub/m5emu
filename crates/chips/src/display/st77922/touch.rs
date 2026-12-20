//! The touch part of the ST77922 display controller (I2C 0x55), as `touch::st77922`, from the
//! only driver found, xiaozhi-esp32's LCDWIKI ES3C35P board (`lcdwiki-es3c35p.cc` L21-70,
//! L295-320): 16-bit register addresses, high byte first; 0009h the most points it reports,
//! 0010h an information byte whose bit 3 says a finger is down, 0014h the point records, seven
//! bytes each: bit 7 of byte 0 "valid", X in the low six bits of byte 0 and byte 1, Y likewise in
//! bytes 2 and 3.
//!
//! Guesses (listed in the display README): five points; bytes 4..6 of a record (pressure, an
//! ID) read 0; other registers read 0; the register address steps with each byte read; INT is
//! held low while a finger is down; a chip in reset does not acknowledge.
use crate::touch::Fingers;
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x55;
const MAX_POINTS: usize = 5;

#[derive(Default, emu_snap::Snap)]
pub struct St77922Touch {
    fingers: Fingers<MAX_POINTS>,
    reg: u16,
    addr_bytes: u8,
    pub in_reset: bool,
}

impl St77922Touch {
    pub fn new() -> Self { Self::default() }
    fn byte(&self, r: u16) -> u8 {
        match r {
            0x0009 => MAX_POINTS as u8,
            0x0010 => if self.fingers.any() { 0x08 } else { 0 },
            0x0014..=0x0036 => {
                let (i, k) = ((r - 0x0014) as usize / 7, (r - 0x0014) as usize % 7);
                let f = self.fingers.f[i];
                if !f.down { return 0; }
                match k { 0 => 0x80 | ((f.x >> 8) as u8 & 0x3f), 1 => f.x as u8, 2 => (f.y >> 8) as u8 & 0x3f, 3 => f.y as u8, _ => 0 }
            }
            _ => 0,
        }
    }
}

impl I2cDevice for St77922Touch {
    fn start(&mut self, read: bool) -> bool { if !read { self.addr_bytes = 0; } !self.in_reset }
    fn write(&mut self, b: u8) -> bool {
        if self.addr_bytes < 2 { self.reg = if self.addr_bytes == 0 { (b as u16) << 8 } else { self.reg | b as u16 }; self.addr_bytes += 1; }
        true
    }
    fn read(&mut self) -> u8 { let v = self.byte(self.reg); self.reg = self.reg.wrapping_add(1); v }
}

impl crate::TouchPanel for St77922Touch {
    fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) { if self.fingers.set(id, x, y, down) { self.fingers.changed = false; } }
    fn int_low(&self) -> bool { !self.in_reset && self.fingers.any() }
    fn set_reset(&mut self, asserted: bool) {
        if self.in_reset && !asserted { *self = St77922Touch::default(); }
        self.in_reset = asserted;
    }
    fn touches(&self) -> Vec<(usize, u16, u16)> { self.fingers.touches() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::touch::test_bus::read;
    use crate::TouchPanel;

    #[test]
    fn xiaozhi_lcdwiki_es3c35p_reads() {
        let mut t = St77922Touch::new();
        // InitializeTouch: the most points, then touchpad_read: info, then the records
        assert_eq!(read(&mut t, &[0x00, 0x09], 1).unwrap(), vec![5]);
        assert_eq!(read(&mut t, &[0x00, 0x10], 1).unwrap()[0] & 0x08, 0);
        t.touch(0, 300, 470, true);
        assert_eq!(read(&mut t, &[0x00, 0x10], 1).unwrap()[0] & 0x08, 0x08);
        let b = read(&mut t, &[0x00, 0x14], 35).unwrap();
        assert!(b[0] & 0x80 != 0);
        assert_eq!(((((b[0] & 0x3f) as u16) << 8) | b[1] as u16, (((b[2] & 0x3f) as u16) << 8) | b[3] as u16), (300, 470));
        assert_eq!(b[7] & 0x80, 0, "one finger");
        assert!(t.int_low());
    }
}
