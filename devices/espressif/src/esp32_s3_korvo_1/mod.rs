//! ESP32-S3-Korvo-1: Espressif's ESP32-S3 microphone-array board for ESP-Skainet — an
//! ESP32-S3-WROOM-1 (ESP32-S3R8, 16 MB flash) on a main board with an ES8311 codec, an NS4150
//! amplifier, a microSD slot and a headphone jack, and the ESP32-Korvo-Mic sub-board (the
//! ESP32-Korvo's) with an ES7210 and three microphones, 12 WS2812C LEDs and function keys.
//!
//! | GPIO | wired to                           | GPIO | wired to                          |
//! | ---- | ---------------------------------- | ---- | --------------------------------- |
//! | 1, 2 | I2C SDA, SCL (ES8311 0x18, ES7210 0x40) | 38 | NS4150 CTRL (high = on)        |
//! | 41, 40, 42 | I2S0 LRCK, BCLK, MCLK      | 39, 4 | I2S0 data to and from the ES8311 |
//! | 9, 10, 20 | I2S1 LRCK, BCLK, MCLK       | 11   | I2S1 data from the ES7210         |
//! | 19   | the 12 WS2812C                     | 18, 17, 16, 15 | microSD CLK, CMD, D0, D3 |
//!
//! Pins from ESP-Skainet's board support (`components/hardware_driver/boards/include/
//! esp32_s3_korvo_1_v4_board.h` and `esp32s3-korvo-1/bsp_board.c`, commit 97885d4: two I2S ports,
//! the ES8311's PA pin GPIO 38, the card in SDMMC mode) and the user guide
//! (`docs/en/hw-reference/esp32s3/user-guide-korvo-1.md`). The LED string's pin is the one the
//! default firmware routes RMT channel 0 to.
//!
//! Not modelled (README, known discrepancies): the function keys' two ADC ladders (pins and
//! voltages not in the sources at hand), the microSD card (SDMMC), the headphone jack's detection,
//! the battery and its charger.
use crate::esp32_s3_box_3::audio;
use board_kit::{Board, Device, Family, I2cBus, Lines, Rails, Shared, Wiring};
use chips::audio::ns4150b::Ns4150b;
use std::sync::OnceLock;

pub const PIN_I2C_SDA: u8 = 1;
pub const PIN_I2C_SCL: u8 = 2;
pub const PIN_I2S_IN: u8 = 11;
pub const PIN_LED: u8 = 19;
pub const PIN_PA: u8 = 38;
pub const PIN_I2S_OUT: u8 = 39;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct KorvoWiring { amp: Shared<Ns4150b> }
impl Wiring for KorvoWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let pa = lines.driven(PIN_PA) == Some(true);
        self.amp.lock().unwrap().set_ctrl(pa);
        Rails { outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA }
    fn load_ma(&self, _: &Rails) -> f64 { 180.0 }
}

pub fn board() -> Board {
    let (i2c, codec, adc, amp) = audio(I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL));
    // the echo reference: AEC_ADC_MIC3P/N into the ES7210's MIC3 (SCH_ESP32-S3-Korvo-1_V6), as on the
    // ESP32-Korvo v1.1
    Board::new(family().device("esp32-s3-korvo-1"), KorvoWiring { amp: amp.clone() })
        .with_strip("ring", PIN_LED, 12)
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_i2c(i2c).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-s3-korvo-1"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
