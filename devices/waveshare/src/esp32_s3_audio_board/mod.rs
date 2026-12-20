//! Waveshare ESP32-S3-AUDIO-Board: an ESP32-S3R8 (8 MB octal PSRAM) with 16 MB of flash on a round
//! board over a speaker box, an ES8311 codec with an NS4150B amplifier and an ES7210 with a
//! microphone array, a TCA9555 expander (the amplifier's enable, three keys), a PCF85063A clock, a
//! ring of seven WS2812s, BOOT and a microSD slot (SDMMC); an LCD and a camera are add-ons.
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 11, 10 | I2C SDA, SCL (TCA9555 0x20, ES8311 0x18, ES7210 0x40, PCF85063A 0x51) | 38 | WS2812 ring (7) |
//! | 12, 13, 14 | I2S MCLK, BCLK, LRCK       | 16, 15 | I2S data to the ES8311, from the ES7210 |
//! | 0    | BOOT key (low = pressed)         | 40, 42, 41 | microSD CLK, CMD, D0 (SDMMC) |
//!
//! TCA9555 (0x20): EXIO0/EXIO1 the add-on LCD's and touch panel's resets, EXIO2 its touch INT,
//! EXIO5/EXIO6 the add-on camera's PWDN and reset, EXIO7 the USB/UART switch, EXIO8 the NS4150B's
//! CTRL (high = on), EXIO9..11 KEY1..KEY3 (low = pressed).
//!
//! Pins from xiaozhi-esp32 v2.6.0 `main/boards/waveshare/esp32-s3-audio-board` (config.h L13-58; the
//! `.cc`: the expander's EXIO0 and EXIO1 pulsed, EXIO8 set high, EXIO5 low, EXIO6 high; six of the
//! LEDs driven) and Waveshare's wiki (the keys on EXIO9..11, the seven LEDs).
//!
//! Guesses (README, known discrepancies): the add-on LCD and camera are not fitted; the microSD
//! card (SDMMC) is not modelled.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, Wiring};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::io_expander::tca9555::{self, Pca953x};
use chips::io_expander::IoExpander;
use chips::rtc::pcf85063a::Pcf85063a;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_I2C_SCL: u8 = 10;
pub const PIN_I2C_SDA: u8 = 11;
pub const PIN_I2S_IN: u8 = 15;
pub const PIN_I2S_OUT: u8 = 16;
pub const PIN_RING: u8 = 38;
/// TCA9555 pins
const EXIO_PA: u8 = 8;
const EXIO_KEY1: u8 = 9;
const EXIO_KEY2: u8 = 10;
const EXIO_KEY3: u8 = 11;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct AudioBoardWiring { io: Shared<Pca953x>, pa: Shared<Ns4150b> }
impl Wiring for AudioBoardWiring {
    fn rails(&self, _lines: &Lines) -> Rails {
        let pa = self.io.lock().unwrap().output(EXIO_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        Rails { outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 0 }
    fn load_ma(&self, _: &Rails) -> f64 { 90.0 }
}

pub fn board() -> Board {
    let (io, rtc) = (shared(tca9555::new()), shared(Pcf85063a::new()));
    let (codec, adc, pa) = (shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x20, &io).chip(chips::audio::es8311::address(false), &codec).chip(0x40, &adc).chip(0x51, &rtc);
    Board::new(family().device("esp32-s3-audio-board"), AudioBoardWiring { io: io.clone(), pa: pa.clone() })
        .with_rtc(&rtc).with_key("boot", PIN_BOOT)
        .with_expander_key("key1", &io, EXIO_KEY1).with_expander_key("key2", &io, EXIO_KEY2).with_expander_key("key3", &io, EXIO_KEY3)
        .with_strip("ring", PIN_RING, 7)
        // echo reference: the ES8311's OUTP into ADC_MIC3_P through the AEC divider (2.2k, 470 nF,
        // 10k/20k, 220 nF), ESP32-S3-AUDIO-Board 1.1 schematic, block "AEC"
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_i2c(i2c).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-s3-audio-board"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
