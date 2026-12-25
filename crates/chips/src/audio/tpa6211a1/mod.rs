//! TPA6211A1 (Texas Instruments): a 3.1 W mono fully differential class-AB audio amplifier after a
//! codec's line output. Nothing for firmware to talk to but its SHUTDOWN pin (active low,
//! datasheet SLOS367, "SHUTDOWN: ... held low places the device in shutdown"), which boards drive
//! from a GPIO as the amplifier enable.
//!
//! The model is that pin on the speaker path: [`AudioChip::playback`] is on while SHUTDOWN is
//! high and passes the analog input (the `Left` input) to the speaker. Guess: the gain, which
//! external resistors set, is taken as 0 dB.
use super::{AudioChip, Path, Port, Src};

#[derive(emu_snap::Snap)]
pub struct Tpa6211a1 { enabled: bool }

impl Default for Tpa6211a1 { fn default() -> Self { Self::new() } }

impl Tpa6211a1 {
    /// SHUTDOWN low: off until the board drives it high.
    pub fn new() -> Self { Tpa6211a1 { enabled: false } }
    /// The level on SHUTDOWN: high runs the amplifier.
    pub fn set_shutdown_pin(&mut self, high: bool) { self.enabled = high; }
    pub fn enabled(&self) -> bool { self.enabled }
}

impl AudioChip for Tpa6211a1 {
    fn playback(&self) -> Path {
        Path { on: self.enabled, muted: false, gain_db: [0.0; 2], route: [Src::Left, Src::Zero], port: Port::I2S16 }
    }
    fn set_reset(&mut self, asserted: bool) { if asserted { self.enabled = false; } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shutdown_high_plays() {
        let mut a = Tpa6211a1::new();
        assert!(!a.playback().live());
        a.set_shutdown_pin(true);
        assert_eq!(a.playback().frame((1200.0, 7.0), (0, 0)), (1200, 0));
    }
}
