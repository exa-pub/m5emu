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

/// The channel switch: `phy_freq_chan_en_sw` (libphy `phy_hw_freq.o`, esp-wifi-sys) writes the
/// channel index into MODEM0 + 0x1C bits 6:0 and pulses bit 17; `phy_set_freq_sw_start` then
/// spins until MODEM0 + 0x28 bit 8 reads 1, after the pulse is over, so the done bit is a latch.
/// MicroPython v1.29's PHY (ESP-IDF v5.5) starts it with bit 29 of the same register instead
/// (its IRAM routine before the same poll). **Guess**: done at once, and it stays set.
const FREQ_CTRL: u32 = 0x01c;
const FREQ_START: u32 = 1 << 17 | 1 << 29;
const FREQ_STATUS: u32 = 0x028;
const FREQ_DONE: u32 = 1 << 8;

#[derive(emu_snap::Snap)]
pub struct Modem { ram: RegRam, freq_done: bool }
impl Default for Modem { fn default() -> Self { Self::new() } }
impl Modem {
    pub fn new() -> Self { Modem { ram: RegRam::new(), freq_done: false } }
    /// A register one of the handshakes uses.
    fn modelled(off: u32) -> bool { off == FREQ_CTRL || off == FREQ_STATUS || HANDSHAKES.iter().any(|&(ctrl, _, status, _, _)| off == ctrl || off == status) }
}
impl Device for Modem {
    fn read(&mut self, off: u32) -> u32 {
        if !Self::modelled(off) { return self.ram.fallback_read(off); }
        let mut v = self.ram.read(off);
        for &(ctrl, start, status, field, done) in HANDSHAKES {
            if status == off { v = (v & !field) | if self.ram.read(ctrl) & start != 0 { done } else { 0 }; }
        }
        if off == FREQ_STATUS && self.freq_done { v |= FREQ_DONE; }
        v
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        if off == FREQ_CTRL && v & FREQ_START != 0 { self.freq_done = true; }
        if Self::modelled(off) { self.ram.write(off, v) } else { self.ram.fallback_write(off, v) }
        WriteEffect::NONE
    }
}
