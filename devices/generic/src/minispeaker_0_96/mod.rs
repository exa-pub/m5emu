//! "MiniSpeaker 0.96" (a purple mini speaker sold as a xiaozhi kit): xiaozhi's breadboard wiring on
//! an ESP32-S3 (N16R8), an I2S microphone and an I2S amplifier on separate ports (parts not
//! named), a 0.96" 128 × 64 SH1106 OLED on I2C, two volume keys, a WS2812 and a battery on a
//! divider.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 41, 42 | OLED SDA, SCL (0x3C)        | 5, 4, 6 | microphone SCK, WS, data         |
//! | 40, 39 | volume up, down keys        | 15, 16, 7 | amplifier BCLK, LRCK, data      |
//! | 48   | WS2812                        | 1    | battery (ADC)                       |
//! | 0    | BOOT key                      |      |                                     |
//!
//! Pins from RealDeco's ESPHome configuration (`devices/Under_Development/Modular/MiniSpeaker096.yaml`
//! and `HW/minispeaker096_hw.yaml`: `ssd1306_i2c` model "SH1106 128x64" at 0x3C on 41/42, rotated
//! 180°; the microphone and the speaker on their own I2S buses, left channel; the keys active low
//! with pull-ups; one WS2812; the battery on GPIO 1 at 12 dB).
//!
//! Guesses (in the README's discrepancies): the microphone and amplifier are taken to be the
//! breadboard kit's usual parts (left slot); the battery's divider is taken as 1:2; the module
//! as an N16R8 (the configuration's 16 MB flash and octal PSRAM).
use board_kit::{shared, AlwaysOn, Board, Device, Family, I2cBus};
use chips::audio::i2s_amp::{I2sAmp, Variant as AmpVariant};
use chips::audio::i2s_mic::{I2sMic, Variant as MicVariant};
use chips::audio::Src;
use chips::display::ssd1306::{Oled, SH1106};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_BATTERY: u8 = 1;
pub const PIN_MIC_DATA: u8 = 6;
pub const PIN_SPK_DATA: u8 = 7;
pub const PIN_VOL_DOWN: u8 = 39;
pub const PIN_VOL_UP: u8 = 40;
pub const PIN_OLED_SDA: u8 = 41;
pub const PIN_OLED_SCL: u8 = 42;
pub const PIN_LED: u8 = 48;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

pub fn board() -> Board {
    let oled = shared(Oled::new(SH1106));
    Board::new(family().device("minispeaker-0.96"), AlwaysOn)
        .with_key("boot", PIN_BOOT).with_key("vol+", PIN_VOL_UP).with_key("vol-", PIN_VOL_DOWN)
        .with_strip("led", PIN_LED, 1).with_display(&oled).with_battery_divider(PIN_BATTERY, 0.5)
        .with_audio_chip_out(PIN_SPK_DATA, &shared(I2sAmp::new(AmpVariant::Generic, Src::Left)))
        .with_audio_chip_in(PIN_MIC_DATA, &shared(I2sMic::new(MicVariant::Generic, false)))
        .with_i2c(I2cBus::new(PIN_OLED_SDA, PIN_OLED_SCL).chip(0x3c, &oled)).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("minispeaker-0.96"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
