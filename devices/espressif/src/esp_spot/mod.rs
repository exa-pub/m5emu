//! Espressif ESP-Spot (the C5 build): a small voice gadget without a screen on an
//! ESP32-C5-WROOM-1-N8R8 (8 MB flash, 8 MB quad PSRAM) with an ES8311 codec, an NS4150B
//! amplifier, a microphone, a BMI270, one WS2812 LED, the BOOT key and a KEY that pulls its pin up,
//! a battery behind a power latch.
//!
//! | GPIO | wired to                          | GPIO | wired to                           |
//! | ---- | --------------------------------- | ---- | ---------------------------------- |
//! | 25, 26 | I2C SDA, SCL (ES8311 0x18, BMI270 0x68) | 23 | NS4150B CTRL (high = on)    |
//! | 8, 7 | I2S LRCK, BCLK                    | 9, 6 | I2S data to and from the ES8311    |
//! | 28   | BOOT key (low = pressed)          | 5    | KEY (high = pressed)               |
//! | 27   | WS2812                            | 3    | BMI270 INT1                        |
//! | 2    | MCU supply latch (high = on)      | 0    | peripheral supply (high = on)      |
//! | 4    | battery voltage (ADC1 channel 3)  |      |                                    |
//!
//! Pins from xiaozhi-esp32 `main/boards/espressif/esp-spot` (config.h, the
//! `CONFIG_IDF_TARGET_ESP32C5` block, and `esp_spot_board.cc`: the KEY a `Button` with
//! `active_high`, GPIO 2 and 0 driven high and held at start, the PA line low until playback).
//!
//! Guesses (README, known discrepancies): the codec and the IMU hang on the peripheral supply
//! (GPIO 0) — taken for the codec's audio paths only, the chips still answer on I2C; the battery's
//! divider is not documented and not modelled; the magnetometer the README mentions has no part
//! number and is left out.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, Wiring};
use chips::audio::es8311::{self, Es8311};
use chips::audio::ns4150b::Ns4150b;
use chips::motion::bmi270::Bmi270;
use std::sync::OnceLock;

pub const PIN_PERIPH_POWER: u8 = 0;
pub const PIN_MCU_LATCH: u8 = 2;
pub const PIN_KEY: u8 = 5;
pub const PIN_I2S_IN: u8 = 6;
pub const PIN_I2S_OUT: u8 = 9;
pub const PIN_PA: u8 = 23;
pub const PIN_I2C_SDA: u8 = 25;
pub const PIN_I2C_SCL: u8 = 26;
pub const PIN_LED: u8 = 27;
pub const PIN_BOOT: u8 = 28;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct SpotWiring { amp: Shared<Ns4150b>, key_down: bool }
impl Wiring for SpotWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let periph = lines.driven(PIN_PERIPH_POWER) == Some(true);
        let pa = periph && lines.driven(PIN_PA) == Some(true);
        self.amp.lock().unwrap().set_ctrl(pa);
        Rails { audio_in_power: periph, audio_out_power: periph,
                outputs: vec![("speaker", pa as u8 as f64), ("power latch", (lines.driven(PIN_MCU_LATCH) == Some(true)) as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PERIPH_POWER | 1 << PIN_PA | 1 << PIN_MCU_LATCH }
    /// The KEY pulls GPIO 5 up while held.
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> { vec![(PIN_KEY, self.key_down)] }
    fn key(&mut self, id: &str, down: bool) -> bool {
        if id != "key" { return false; }
        self.key_down = down;
        true
    }
}

pub fn board() -> Board {
    let (codec, amp, imu) = (shared(Es8311::new()), shared(Ns4150b::new()), shared(Bmi270::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(es8311::address(false), &codec).chip(0x68, &imu);
    Board::new(family().device("esp-spot"), SpotWiring { amp: amp.clone(), key_down: false })
        .with_imu(&imu).with_key("boot", PIN_BOOT).with_strip("led", PIN_LED, 1)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp)
        .with_i2c(i2c).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp-spot"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
