//! RaspiAudio Muse Radio: an ESP32-S3 (8 MB flash, 8 MB octal PSRAM) radio with a 2.4" 320 × 240
//! ST7789V on SPI, an ES8388 codec (speaker on its second output, a headphone jack), two
//! clickable rotary encoders, three keys on an ADC ladder, an IR receiver and two 18650 cells.
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 18, 11 | I2C SDA, SCL (ES8388 0x10)     | 46   | DAC mute (low = muted)             |
//! | 0, 5, 16 | I2S MCLK, BCLK, LRCK         | 17, 4 | I2S data to and from the ES8388   |
//! | 12, 8 | LCD SCLK, MOSI                  | 40, 39, 9 | LCD CS, D/C, reset (low)      |
//! | 41   | backlight (PWM, high = lit)      | 1    | key ladder (ADC)                   |
//! | 42, 3 | volume encoder A, B             | 48   | volume encoder's push (low)        |
//! | 7, 6 | second encoder A, B              | 45   | Assist key (low = pressed)         |
//! | 21   | USB power (high)                 | 10   | headphone jack detect (high = none) |
//! | 13   | battery voltage (ADC, × 2)       | 47   | IR receiver                        |
//!
//! Pins from RaspiAudio's ESPHome configuration (github.com/RASPIAUDIO/esphomeRadio `radio.yaml`
//! at 886c2104, the image's commit: L213-226 the bus and the ES8388, L543-557 the inverted
//! `dac_mute`, L858-869 the ST7789V, L940-1027 the encoders and the key ladder — 0.43 V key 3,
//! 0.82 V confirm, 1.55 V key 1, 2.0 V key 2, above 3.0 V none —, L1112-1170 the USB, jack, mute
//! and Assist inputs, L2423-2438 the speaker routed to LOUT2/ROUT2 while the jack is out).
//!
//! Guesses (README, known discrepancies): the IR receiver is not modelled; the battery is not
//! modelled; the ladder idles at 3.3 V.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::es8388::{Es8388, Output};
use chips::display::st7789::ST7789;
use std::sync::OnceLock;

pub const PIN_LADDER: u8 = 1;
pub const PIN_ENC2_B: u8 = 6;
pub const PIN_ENC2_A: u8 = 7;
pub const PIN_ENC1_B: u8 = 3;
pub const PIN_I2S_IN: u8 = 4;
pub const PIN_LCD_MOSI: u8 = 8;
pub const PIN_LCD_RESET: u8 = 9;
pub const PIN_JACK: u8 = 10;
pub const PIN_I2C_SCL: u8 = 11;
pub const PIN_LCD_SCLK: u8 = 12;
pub const PIN_I2S_OUT: u8 = 17;
pub const PIN_I2C_SDA: u8 = 18;
pub const PIN_USB_POWER: u8 = 21;
pub const PIN_LCD_DC: u8 = 39;
pub const PIN_LCD_CS: u8 = 40;
pub const PIN_BACKLIGHT: u8 = 41;
pub const PIN_ENC1_A: u8 = 42;
pub const PIN_ASSIST: u8 = 45;
pub const PIN_DAC_MUTE: u8 = 46;
pub const PIN_ENC1_PUSH: u8 = 48;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct RadioWiring;
impl Wiring for RadioWiring {
    /// GPIO 46 high unmutes the DAC's amplifier; the backlight follows GPIO 41.
    fn rails(&self, lines: &Lines) -> Rails {
        let amp = lines.driven(PIN_DAC_MUTE) == Some(true);
        Rails { panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0),
                audio_out_power: amp, outputs: vec![("speaker", amp as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_DAC_MUTE | 1 << PIN_LCD_RESET | 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 140.0 + 60.0 * r.backlight + if r.audio_out_power { 120.0 } else { 0.0 } }
    /// On USB, with nothing in the headphone jack.
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> { vec![(PIN_USB_POWER, true), (PIN_JACK, true)] }
}

pub fn board() -> Board {
    let codec = shared(Es8388::new(Output::Out2));
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7789, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("muse-radio"), RadioWiring)
        .with_encoder("volume", PIN_ENC1_A, PIN_ENC1_B).with_encoder("tune", PIN_ENC2_A, PIN_ENC2_B)
        .with_key("mute", PIN_ENC1_PUSH).with_key("assist", PIN_ASSIST)
        .with_ladder(PIN_LADDER, 3.3).with_ladder_key("key3", PIN_LADDER, 0.43).with_ladder_key("confirm", PIN_LADDER, 0.82)
        .with_ladder_key("key1", PIN_LADDER, 1.55).with_ladder_key("key2", PIN_LADDER, 2.0)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x10, &codec)).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("muse-radio"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
