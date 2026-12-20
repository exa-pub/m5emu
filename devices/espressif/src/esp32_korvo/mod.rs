//! ESP32-Korvo v1.1: an ESP32-WROVER-E (ESP32-D0WD-V3, 16 MB flash, 8 MB PSRAM) with an ES8311
//! codec into an NS4150 amplifier on I2S0, an ES7210 four-channel ADC on I2S1 taking the
//! ESP32-Korvo-Mic sub-board's three analog microphones and the amplifier's output as the echo
//! reference, the sub-board's ring of 12 WS2812C and its six keys on one ADC ladder, and a microSD
//! slot.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 19, 32 | I2C SDA, SCL (ES8311 0x18, ES7210 0x40) | 0 | I2S MCLK (both codecs)       |
//! | 25, 22, 13 | I2S0 BCLK, LRCK, data to the ES8311 | 27, 26, 36 | I2S1 BCLK, LRCK, data from the ES7210 |
//! | 12   | PA_CTRL (high = amplifier on) | 33   | WS2812C × 12                        |
//! | 39   | key ladder (BT_ARRAY_ADC)     | 34   | ES7210 INT                          |
//!
//! The ES7210's MIC3 input is the echo reference: AEC_ADC_MIC3P/N, taken from the speaker's
//! signal (ESP32-KORVO_V1.1 sheet 3 "ADC", MIC3P/MIC3N to the AEC net; the MIC sub-board's three
//! microphones arrive on MIC1, MIC2 and MIC4 through the J9 connector).
//! | 5, 18, 21, 23 | microSD CLK, CMD, D0, D3 | 35 | microSD detect                   |
//!
//! Pins from Espressif's schematics (ESP32-KORVO_V1.1, sheet 2 "ESP0 Pin Configuration": the
//! nets through R7..R217 to the module's GPIOs; sheet 3: the ES7210 with AD1 = AD0 = 0, 0x40;
//! ESP32-KORVO-MIC_V1.1, sheet 3 "KEY Array": REC 2.41 V, MODE 1.98 V, PLAY 1.65 V, SET 1.11 V,
//! VOL- 0.82 V, VOL+ 0.38 V on BT_ARRAY_ADC) and ESP-Skainet's `esp32_korvo_v1_1_board.h` (I2C
//! SDA 19 / SCL 32, I2S1 26/27/36, I2S0 22/25/13, MCLK 0, PA on GPIO 12 high).
//!
//! Not modelled: the microSD slot's detect and card (the firmware here does not mount one), the
//! earphone jack's switch. Guesses (in the README's discrepancies): the ladder rests at 3.3 V
//! (its pull-up is on the main board and not legible in the PDF); the ES8311 at 0x18 (the
//! address ESP-Skainet's driver uses).
use crate::esp32_s3_box_3::audio;
use board_kit::{Board, Device, Family, I2cBus, Lines, Rails, Shared, Wiring};
use chips::audio::ns4150b::Ns4150b;
use std::sync::OnceLock;

pub const PIN_PA: u8 = 12;
pub const PIN_I2S_OUT: u8 = 13;
pub const PIN_I2C_SDA: u8 = 19;
pub const PIN_I2C_SCL: u8 = 32;
pub const PIN_LEDS: u8 = 33;
pub const PIN_I2S_IN: u8 = 36;
pub const PIN_KEYS: u8 = 39;
/// The sub-board's keys and the ladder's voltage with each held (ESP32-KORVO-MIC_V1.1 sheet 3).
pub const KEYS: [(&str, f32); 6] = [("rec", 2.41), ("mode", 1.98), ("play", 1.65), ("set", 1.11), ("vol-", 0.82), ("vol+", 0.38)];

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
    let mut b = Board::new(family().device("esp32-korvo"), KorvoWiring { amp: amp.clone() })
        .with_strip("ring", PIN_LEDS, 12).with_ladder(PIN_KEYS, 3.3);
    for (id, volts) in KEYS { b = b.with_ladder_key(id, PIN_KEYS, volts); }
    b.with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_i2c(i2c).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-korvo"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
