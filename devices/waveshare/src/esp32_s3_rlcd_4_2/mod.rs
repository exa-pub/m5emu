//! Waveshare ESP32-S3-RLCD-4.2: an ESP32-S3-WROOM-1-N16R8 behind a 4.2" 400 × 300 reflective
//! LCD with an ST7305 on SPI, an ES8311 codec with an NS4150B amplifier, an ES7210 microphone ADC,
//! a PCF85063A clock and an SHTC3 temperature and humidity sensor on one I2C bus, a microSD slot,
//! BOOT and KEY keys, and a PWR key on an ECJ23001 push-button power controller that switches
//! the 18650 cell onto the system rail.
//!
//! | GPIO | wired to                       | GPIO | wired to                            |
//! | ---- | ------------------------------ | ---- | ----------------------------------- |
//! | 0    | BOOT key (low = pressed)       | 13, 14 | I2C SDA, SCL                      |
//! | 4    | cell voltage / 3               | 15   | PCF85063A INT                       |
//! | 5, 6 | LCD D/C (RS), TE             | 16, 9, 45 | I2S MCLK, BCLK, LRCK          |
//! | 8    | I2S data out to the ES8311     | 18   | KEY key (low = pressed)             |
//! | 10   | I2S data in from the ES7210    | 21, 38, 39 | microSD CMD, CLK, D0 (SDMMC)  |
//! | 11, 12 | LCD SCL, SDA                 | 40, 41 | LCD CS, reset                     |
//! | 46   | NS4150B CTRL (high = on)       |      |                                     |
//!
//! From the schematic (`ESP32-S3-RLCD-4.2-schematic.pdf`: the GPIO table, KEYS, RTC BAT, SD-CARD)
//! and xiaozhi-esp32's board (`main/boards/waveshare/esp32-s3-rlcd-4.2/config.h`). The codecs
//! and the panel hang on the 3.3 V rail. The microSD slot's CS (D3) reaches GPIO17 only through
//! R7, which is not fitted: the card is for the SDMMC host in one-bit mode, which the SoC model
//! lacks, so the slot is left out. Not modelled: the PWR key (it switches the board's supply,
//! and USB keeps the board on) and the cell voltage on GPIO4.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::st7305::ST7305;
use chips::rtc::pcf85063a::Pcf85063a;
use chips::sensor::shtc3::{Shtc3, Variant as Shtc3Variant};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_LCD_DC: u8 = 5;
pub const PIN_LCD_TE: u8 = 6;
pub const PIN_I2S_OUT: u8 = 8;
pub const PIN_I2S_IN: u8 = 10;
pub const PIN_LCD_SCLK: u8 = 11;
pub const PIN_LCD_MOSI: u8 = 12;
pub const PIN_I2C_SDA: u8 = 13;
pub const PIN_I2C_SCL: u8 = 14;
pub const PIN_RTC_INT: u8 = 15;
pub const PIN_KEY: u8 = 18;
pub const PIN_LCD_CS: u8 = 40;
pub const PIN_LCD_RESET: u8 = 41;
pub const PIN_PA: u8 = 46;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct RlcdWiring { pa: Shared<Ns4150b>, rtc: Shared<Pcf85063a> }
impl Wiring for RlcdWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        // the NS4150B's CTRL follows GPIO46 (held off while the pin floats: a guess)
        let pa = lines.driven(PIN_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        // a reflective glass: no backlight, the room lights it
        Rails { powered: true, panel_power: true, card_power: true, panel_reset: lines.driven(PIN_LCD_RESET) == Some(false),
                touch_reset: false, backlight: 1.0, audio_in_power: true, audio_out_power: true,
                outputs: vec![("speaker", pa as u8 as f64)] }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA | 1 << PIN_LCD_RESET }
    fn load_ma(&self, _: &Rails) -> f64 { 90.0 }
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> { vec![(PIN_RTC_INT, !self.rtc.lock().unwrap().int_low())] }
}

pub fn board() -> Board {
    let (codec, adc, pa) = (shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()));
    let (rtc, env) = (shared(Pcf85063a::new()), shared(Shtc3::new(Shtc3Variant::Shtc3)));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(chips::audio::es8311::address(false), &codec).chip(0x40, &adc)
        .chip(0x51, &rtc).chip(0x70, &env);
    let lcd = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7305, PIN_LCD_CS, PIN_LCD_DC).te(PIN_LCD_TE);
    Board::new(family().device("esp32-s3-rlcd-4.2"), RlcdWiring { pa: pa.clone(), rtc: rtc.clone() })
        .with_rtc(&rtc).with_env(&env).with_key("boot", PIN_BOOT).with_key("key", PIN_KEY)
        // echo reference: the ES8311's OUTP into ADC_MIC3_P through the AEC divider (2.2k, 470 nF,
        // 10k/20k, 220 nF), ESP32-S3-RLCD-4.2 schematic, block "AEC"
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_i2c(i2c).with_spi(lcd).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-s3-rlcd-4.2"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
