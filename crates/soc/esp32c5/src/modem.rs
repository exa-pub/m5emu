//! The modem's baseband and RF control registers (MODEM0, 0x600A0000..0x600AC000), as far as the
//! closed PHY library (`libphy.a`) waits on them during calibration. There is no register
//! documentation for this block: each handshake below was read off the PHY code's polling loop
//! in the xiaozhi v2.6.0 C5 image (ESP-IDF v6.1, PHY 109,edb400d6), and the model answers
//! "done" so that calibration runs to its end with no signal. Results read as written (zero).
//! These are guesses about undocumented hardware (see the crate README).
use esp_periph::{Device, RegRam, WriteEffect};

/// (control register, start bits, status register, status field, value when done): the PHY
/// sets a start bit, then spins until the status field holds the value; it does once the start
/// bit has been set.
const HANDSHAKES: &[(u32, u32, u32, u32, u32)] = &[
    // MODEM0 + 0x418: bit 0 starts a measurement, bit 22 reports done (PHY loop at 0x42119b5e)
    (0x418, 1 << 0, 0x418, 1 << 22, 1 << 22),
    // MODEM0 + 0x808 bit 0 starts a sequence whose state, 0x80C bits 16:14, ends at 7 (loop at 0x4211569e)
    (0x808, 1 << 0, 0x80c, 7 << 14, 7 << 14),
    // MODEM0 + 0x450 bit 1 starts an IQ estimate, 0x47C bit 16 reports done (loop at 0x421175fc;
    // the C6's `ram_iq_est_enable` handshake, 0x474/0x4A0 there)
    (0x450, 1 << 1, 0x47c, 1 << 16, 1 << 16),
];

pub struct Modem { ram: RegRam }
impl Default for Modem { fn default() -> Self { Self::new() } }
impl Modem { pub fn new() -> Self { Modem { ram: RegRam::new() } } }
impl Device for Modem {
    fn read(&mut self, off: u32) -> u32 {
        let mut v = self.ram.read(off);
        for &(ctrl, start, status, field, done) in HANDSHAKES {
            if status == off { v = (v & !field) | if self.ram.read(ctrl) & start != 0 { done } else { 0 }; }
        }
        v
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { self.ram.write(off, v); WriteEffect::NONE }
}
