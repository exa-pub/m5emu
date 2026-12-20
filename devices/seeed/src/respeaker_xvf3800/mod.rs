//! Seeed reSpeaker XVF3800 4-Mic Array with a XIAO ESP32-S3 on it: the XIAO's ESP32-S3R8 (8 MB
//! flash, 8 MB octal PSRAM) talks to an XMOS XVF3800, which runs the four PDM microphones, the
//! ring of 12 WS2812 LEDs, the mute key and the TLV320AIC3104 codec with the speaker amplifier
//! behind it.
//!
//! | GPIO | wired to                           | GPIO | wired to                         |
//! | ---- | ---------------------------------- | ---- | -------------------------------- |
//! | 5, 6 | I2C SDA, SCL (XVF3800 0x2C)        | 0    | XIAO BOOT key (low = pressed)    |
//! | 8, 7 | I2S BCLK, LRCK (ESP32 the master)  | 44, 43 | I2S data to and from the XVF3800 |
//! | 21   | XIAO user LED (low = lit)          |      |                                  |
//!
//! Pins from xiaozhi-esp32 v2.6.0 `main/boards/seeed/xiao-esp32s3-respeaker-xvf3800/
//! xiao_esp32s3_respeaker_xvf3800.cc` L25-L40 (its default build: the ESP32 the I2S master at
//! 16 kHz, 32-bit stereo slots, the left slot captured) and Seeed's wiki (I2S and I2C between the
//! XIAO and the XVF3800).
//!
//! Not modelled (README, known discrepancies): the XVF3800's DSP (the microphones come through
//! unprocessed), its LED ring and mute key, the codec and amplifier behind it (they belong to the
//! XMOS and are taken as one passthrough), the XVF3800's own USB port.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Wiring};
use chips::dsp::xvf3800::{self, Xvf3800};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_I2C_SDA: u8 = 5;
pub const PIN_I2C_SCL: u8 = 6;
pub const PIN_LED: u8 = 21;
pub const PIN_I2S_IN: u8 = 43;
pub const PIN_I2S_OUT: u8 = 44;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Xvf3800Wiring;
impl Wiring for Xvf3800Wiring {
    fn rails(&self, lines: &Lines) -> Rails { Rails { outputs: vec![("led", 1.0 - lines.average(PIN_LED, 1.0))], ..Rails::default() } }
    fn watched_pins(&self) -> u64 { 1 << PIN_LED }
    fn load_ma(&self, _: &Rails) -> f64 { 250.0 }
}

pub fn board() -> Board {
    let xmos = shared(Xvf3800::new());
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(xvf3800::ADDRESS, &xmos);
    Board::new(family().device("respeaker-xvf3800"), Xvf3800Wiring)
        .with_key("boot", PIN_BOOT)
        .with_audio_chip_in(PIN_I2S_IN, &xmos).with_audio_chip_out(PIN_I2S_OUT, &xmos)
        .with_i2c(i2c).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("respeaker-xvf3800"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
