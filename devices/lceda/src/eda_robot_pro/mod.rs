//! LCEDA course example EDA-Robot-Pro: a four-legged robot dog around an ESP32-S3-WROOM-1-N16R8
//! with a 0.96" 128 × 64 SSD1306 OLED on I2C, an INMP441 microphone module and a MAX98357
//! amplifier module on separate I2S ports, a BOOT key, a touch key held to talk, and four SG90
//! servos on LEDC outputs.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 12, 13 | OLED I2C SDA, SCL (0x3C)    | 16, 17, 18 | microphone SCK, WS, data      |
//! | 0    | BOOT key                      | 39, 38, 40 | amplifier BCLK, LRCK, data    |
//! | 14   | touch key (low = touched)     | 47, 21, 9, 10 | servos LF, LR, RF, RR      |
//!
//! Pins and parts from xiaozhi-esp32 `main/boards/lceda-course-examples/eda-robot-pro/config.h`
//! and `eda_robot_pro.cc` (the SSD1306 at 0x3C, not mirrored; the touch key starts listening while
//! pressed and stops on release; the servos driven by `oscillator.cc`), the module from the
//! research README (the course's part list).
//!
//! Not modelled: the servos (their PWM is generated and goes nowhere) and the battery. Guesses (in
//! the README's discrepancies): the microphone and amplifier modules answer and play in the left
//! slot, as xiaozhi configures them; the touch key's chip pulls its output low while touched.
use board_kit::{shared, AlwaysOn, Board, Device, Family, I2cBus};
use chips::audio::{inmp441, max98357a, Src};
use chips::display::ssd1306::{Oled, SSD1306};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_OLED_SDA: u8 = 12;
pub const PIN_OLED_SCL: u8 = 13;
pub const PIN_TOUCH_KEY: u8 = 14;
pub const PIN_MIC_DATA: u8 = 18;
pub const PIN_SPK_DATA: u8 = 40;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

/// Nothing is switched: the modules are on while the board is.
pub fn board() -> Board {
    let oled = shared(Oled::new(SSD1306));
    Board::new(family().device("eda-robot-pro"), AlwaysOn)
        .with_key("boot", PIN_BOOT).with_key("touch", PIN_TOUCH_KEY).with_display(&oled)
        .with_audio_chip_out(PIN_SPK_DATA, &shared(max98357a::new(Src::Left)))
        .with_audio_chip_in(PIN_MIC_DATA, &shared(inmp441::new(false)))
        .with_i2c(I2cBus::new(PIN_OLED_SDA, PIN_OLED_SCL).chip(0x3c, &oled)).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("eda-robot-pro"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
