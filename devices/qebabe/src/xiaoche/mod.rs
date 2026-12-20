//! qebabe Xiaoche (小车), a DIY robot car: xiaozhi's breadboard wiring (an ESP32-S3 with an I2S
//! microphone and an I2S amplifier on separate ports, a 128 × 64 SSD1306 OLED on I2C, BOOT, a
//! touch key and two volume keys, the dev board's WS2812) plus a TC1508 dual motor driver for two
//! N20 gear motors and a lamp output.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 41, 42 | OLED SDA, SCL (0x3C)        | 5, 4, 6 | microphone SCK, WS, data         |
//! | 47, 40, 39 | touch, volume up, down keys | 15, 16, 7 | amplifier BCLK, LRCK, data  |
//! | 12, 13 | left motor forward, backward (PWM) | 14, 21 | right motor forward, backward (PWM) |
//! | 18   | lamp                          | 0, 48 | BOOT, WS2812                       |
//!
//! Pins from qebabe's fork, `main/boards/qebabe-xiaoche/config.h` (simplex I2S;
//! `CONFIG_OLED_SSD1306_128X64` for the `qebabe-xiaoche-128x64` build: an SSD1306, X and Y
//! mirrored) and `motor_controller.h` (the four motor inputs driven by LEDC PWM, or as levels).
//!
//! Not modelled: the motors (their four inputs are shown as outputs). Guesses (in the README's
//! discrepancies): the microphone and amplifier are the kit's usual parts (generic I2S, left
//! slot); the touch key's chip pulls its output low while touched, as on the breadboard kit.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Wiring};
use chips::audio::i2s_amp::{I2sAmp, Variant as AmpVariant};
use chips::audio::i2s_mic::{I2sMic, Variant as MicVariant};
use chips::audio::Src;
use chips::display::ssd1306::{Oled, SSD1306};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_MIC_DATA: u8 = 6;
pub const PIN_SPK_DATA: u8 = 7;
pub const PIN_LAMP: u8 = 18;
pub const PIN_VOL_DOWN: u8 = 39;
pub const PIN_VOL_UP: u8 = 40;
pub const PIN_OLED_SDA: u8 = 41;
pub const PIN_OLED_SCL: u8 = 42;
pub const PIN_TOUCH: u8 = 47;
pub const PIN_LED: u8 = 48;
/// The TC1508's inputs: left forward, left backward, right forward, right backward.
pub const PIN_MOTORS: [(&str, u8); 4] = [("left-fwd", 12), ("left-back", 13), ("right-fwd", 14), ("right-back", 21)];

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct CarWiring;
impl Wiring for CarWiring {
    /// The OLED needs no backlight; the lamp and the motor driver's inputs are SoC pins.
    fn rails(&self, lines: &Lines) -> Rails {
        let mut outputs = vec![("lamp", (lines.driven(PIN_LAMP) == Some(true)) as u8 as f64)];
        outputs.extend(PIN_MOTORS.iter().map(|&(id, pin)| (id, lines.average(pin, 0.0))));
        Rails { backlight: 1.0, outputs, ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { PIN_MOTORS.iter().fold(1 << PIN_LAMP, |m, &(_, p)| m | 1 << p) }
    fn load_ma(&self, r: &Rails) -> f64 { 100.0 + 150.0 * r.outputs.iter().skip(1).map(|o| o.1).sum::<f64>() }
}

pub fn board() -> Board {
    let oled = shared(Oled::new(SSD1306));
    Board::new(family().device("qebabe-xiaoche"), CarWiring)
        .with_key("boot", PIN_BOOT).with_key("touch", PIN_TOUCH).with_key("vol+", PIN_VOL_UP).with_key("vol-", PIN_VOL_DOWN)
        .with_strip("led", PIN_LED, 1).with_display(&oled)
        .with_audio_chip_out(PIN_SPK_DATA, &shared(I2sAmp::new(AmpVariant::Generic, Src::Left)))
        .with_audio_chip_in(PIN_MIC_DATA, &shared(I2sMic::new(MicVariant::Generic, false)))
        .with_i2c(I2cBus::new(PIN_OLED_SDA, PIN_OLED_SCL).chip(0x3c, &oled)).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("qebabe-xiaoche"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
