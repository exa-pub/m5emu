//! The strapping pins: which pads a chip reads when it comes out of a chip reset, what it makes of
//! one nobody drives, and what its hardware overwrites to force the download mode.
//!
//! The SoC crate says which pad is which bit of GPIO_STRAPPING ([`Straps`]); the levels are the
//! pads' at that moment: what the board and the page drive, the board's resistors, the chip's own.
use esp_periph::Gpio;

/// One bit of GPIO_STRAPPING.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StrapPin {
    pub bit: u8,
    pub pin: u8,
    /// what the bit reads when nothing outside drives the pad: the chip's own pull, or for a pad
    /// that floats the level its boards give it (a guess of the SoC crate's)
    pub open: bool,
}

/// A chip's strapping pins.
#[derive(Clone, Copy, Debug)]
pub struct Straps {
    pub pins: &'static [StrapPin],
    /// the bit that is set to boot from flash and clear for the download mode (the BOOT pin's)
    pub boot: u8,
    /// (mask, value) the hardware writes over the latched word when software (FORCE_DOWNLOAD_BOOT)
    /// or the host on USB-Serial-JTAG asks for the download mode; none on a chip that has neither
    pub forced: Option<(u32, u32)>,
}

impl Straps {
    pub const NONE: Straps = Straps { pins: &[], boot: 0, forced: None };
    /// The pad a BOOT button and an auto-reset circuit pull low.
    pub fn boot_pin(&self) -> Option<u8> { self.pins.iter().find(|p| p.bit == self.boot).map(|p| p.pin) }
    /// The word the chip latches from its pads as they are.
    pub fn sample(&self, pads: &Gpio) -> u32 {
        self.pins.iter().fold(0, |word, p| word | (pads.level_outside(p.pin).unwrap_or(p.open) as u32) << p.bit)
    }
    /// Whether the word starts the ROM's download mode instead of what is in flash.
    pub fn downloads(&self, word: u32) -> bool { !self.pins.is_empty() && word & 1 << self.boot == 0 }
}

/// Shorthand for the SoC crates' tables: bit, pad, level when open.
pub const fn strap(bit: u8, pin: u8, open: bool) -> StrapPin { StrapPin { bit, pin, open } }

#[cfg(test)]
mod tests {
    use super::*;

    const S: Straps = Straps { pins: &[strap(2, 46, false), strap(3, 0, true)], boot: 3, forced: Some((0xc, 0)) };

    #[test]
    fn a_strap_is_what_drives_the_pad_then_the_boards_resistor_then_the_chips() {
        let mut g = Gpio::new();
        assert_eq!(S.sample(&g), 8);
        g.set_board_pulls(1 << 46, 1 << 0);
        assert_eq!(S.sample(&g), 4);
        g.set_input(0, true);
        assert_eq!(S.sample(&g), 12);
        g.release_input(0);
        assert!(S.downloads(S.sample(&g)) && S.boot_pin() == Some(0));
    }

    #[test]
    fn forcing_overwrites_what_is_read_and_not_the_latches() {
        let mut g = Gpio::new();
        g.latch_straps(0x2c);
        g.reset_straps(S.forced);
        assert_eq!(g.read(0x38), 0x20);
        g.reset_straps(None);
        assert_eq!(g.read(0x38), 0x2c);
    }
}
