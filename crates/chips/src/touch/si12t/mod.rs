//! Si12T capacitive touch-key controller: twelve channels, I2C 0x68 (its address pin low). Not a
//! panel: the host presses channels (`set_channel`), and the chip reports two bits of strength for
//! each. No datasheet is at hand; the registers are those of M5Stack's driver in the StackChan
//! firmware ([Si12T.h], [Si12T.cpp]):
//!
//! - 02h..07h sensitivity, two channels a byte; 08h and 09h control; 0Ah/0Bh reference reset,
//!   0Ch/0Dh channel hold, 0Eh/0Fh calibration hold, a bit per channel, 0 = the channel runs;
//! - 10h..12h outputs, four channels a byte from bit 0: 0 none, 1 low, 2 middle, 3 high.
//! - 09h: the driver writes 0Fh, then 07h ("S/W Reset Enable, Sleep Mode Enable" by its comment)
//!   and goes on to read touches, so no bit of it stops the outputs here.
//!
//! Guesses: a pressed channel reads 3; every register resets to 0 but for the holds of channels
//! 5..12, which are taken as off too; bit 3 of 09h resets nothing; the address moves on in a burst.
//!
//! [Si12T.h]: https://github.com/m5stack/StackChan/blob/1f49cfe8a7e77130f996eaeeeef251fe644f9d7e/firmware/main/hal/drivers/Si12T/Si12T.h
//! [Si12T.cpp]: https://github.com/m5stack/StackChan/blob/1f49cfe8a7e77130f996eaeeeef251fe644f9d7e/firmware/main/hal/drivers/Si12T/Si12T.cpp
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x68;
const CHANNELS: usize = 12;

#[derive(emu_snap::Snap)]
pub struct Si12t {
    pub regs: [u8; 0x13],
    p: RegPtr,
    pub pressed: [bool; CHANNELS],
}
impl Default for Si12t { fn default() -> Self { Self::new() } }
impl Si12t {
    pub fn new() -> Self { Si12t { regs: [0; 0x13], p: RegPtr::default(), pressed: [false; CHANNELS] } }
    /// The host touches or releases channel `i` (0..11).
    pub fn set_channel(&mut self, i: usize, touched: bool) { if let Some(p) = self.pressed.get_mut(i) { *p = touched; } }
    fn held(&self, i: usize) -> bool { self.regs[0x0c + i / 8] >> (i % 8) & 1 != 0 }
    fn reg(&self, r: u8) -> u8 {
        match r {
            0x10..=0x12 => (0..4).map(|k| (k, (r - 0x10) as usize * 4 + k)).filter(|&(_, i)| self.pressed[i] && !self.held(i)).fold(0, |v, (k, _)| v | 3 << (2 * k)),
            _ => self.regs.get(r as usize).copied().unwrap_or(0),
        }
    }
}

impl I2cDevice for Si12t {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) {
            if (0x02..=0x0f).contains(&r) { self.regs[r as usize] = b; }
            self.p.ptr = r.wrapping_add(1);
        }
        true
    }
    fn read(&mut self) -> u8 { let r = self.p.ptr; self.p.ptr = r.wrapping_add(1); self.reg(r) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::touch::test_bus::{read, write};

    /// `si12t_setup` and `si12t_read_touch_result` with `si12t_parse_touch_result_to`: two bits for
    /// each of the three zones of StackChan's head.
    #[test]
    fn stackchan_sets_it_up_and_reads_a_stroke() {
        let mut c = Si12t::new();
        for (r, v) in [(0x0au8, 0u8), (0x0b, 0), (0x0c, 0), (0x0d, 0), (0x0e, 0), (0x0f, 0), (0x09, 0x0f), (0x09, 0x07), (0x08, 0x22), (0x02, 0x33), (0x06, 0x33)] { write(&mut c, &[r, v]); }
        assert_eq!(read(&mut c, &[0x08], 1).unwrap(), [0x22]);
        let zones = |c: &mut Si12t| { let v = read(c, &[0x10], 1).unwrap()[0]; [v & 3, v >> 2 & 3, v >> 4 & 3] };
        assert_eq!(zones(&mut c), [0, 0, 0]);
        c.set_channel(0, true);
        assert_eq!(zones(&mut c), [3, 0, 0]);
        c.set_channel(0, false); c.set_channel(2, true);
        assert_eq!(zones(&mut c), [0, 0, 3]);
        write(&mut c, &[0x0c, 0x04]);
        assert_eq!(zones(&mut c), [0, 0, 0], "a held channel does not report");
    }
}
