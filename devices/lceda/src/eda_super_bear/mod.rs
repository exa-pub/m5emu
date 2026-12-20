//! LCEDA course example EDA-Super-Bear: a walking bear robot around an ESP32-S3 (N16R8 module)
//! without a display, with an INMP441 microphone module and a MAX98357 amplifier module on
//! separate I2S ports, a BOOT key and six SG90 servos on LEDC outputs.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 38   | BOOT key                      | 39, 40, 41 | microphone SCK, WS, data      |
//! | 11, 14 | servos right leg, foot      | 48, 45, 47 | amplifier BCLK, LRCK, data    |
//! | 13, 12 | servos left leg, foot       | 21, 10 | servos left hand, right hand      |
//!
//! Pins and parts from xiaozhi-esp32 `main/boards/lceda-course-examples/eda-super-bear/config.h`
//! and `eda_super_bear.cc` (no display; the BOOT key on GPIO 38; the servos driven by
//! `oscillator.cc`); the module from the research README (the course's BOM). config.h also names
//! GPIO 14 as a touch key, the right foot's servo pin, which the board code does not use.
//!
//! Not modelled: the servos (their PWM is generated and goes nowhere) and the battery. Guesses (in
//! the README's discrepancies): the microphone and amplifier modules answer and play in the left
//! slot, as xiaozhi configures them.
use board_kit::{shared, AlwaysOn, Board, Device, Family};
use chips::audio::{inmp441, max98357a, Src};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 38;
pub const PIN_MIC_DATA: u8 = 41;
pub const PIN_SPK_DATA: u8 = 47;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

/// Nothing is switched: the modules are on while the board is.
pub fn board() -> Board {
    Board::new(family().device("eda-super-bear"), AlwaysOn)
        .with_key("boot", PIN_BOOT)
        .with_audio_chip_out(PIN_SPK_DATA, &shared(max98357a::new(Src::Left)))
        .with_audio_chip_in(PIN_MIC_DATA, &shared(inmp441::new(false)))
        .ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("eda-super-bear"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
