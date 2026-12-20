//! LILYGO T-Circle-S3: an ESP32-S3R8 (8 MB octal PSRAM) with 16 MB of flash, a 0.75" 160 × 160
//! round GC9D01N on SPI under a CST816D, a MAX98357A amplifier, a microphone (an I2S
//! MSM261S4030H0R on V1.0, a PDM MP34DT05-A on V1.1) and an APA102 RGB LED.
//!
//! Pins from LilyGO's `pin_config.h` as xiaozhi carries it (`lilygo/t-circle-s3/pin_config.h`,
//! `t-circle-s3-v11/pin_config.h`): LCD MOSI 17, SCLK 15, D/C 16, CS 13, no reset line,
//! backlight 18 (high = on); I2C SDA 11, SCL 14 with the CST816D at 0x15 (interrupt 12, no reset
//! line); MAX98357A BCLK 5, LRCLK 4, data 6, SD_MODE 45 (high = on, xiaozhi
//! `tcircles3_audio_codec.cc` L119-124); the V1.0 microphone's BCLK 7, WS 9, data 8, the V1.1
//! one's clock 9 and data 8; the APA102's data 38 and clock 39; BOOT on GPIO0.
//!
//! The APA102 has no model (it takes a clock and data, not one wire): what is sent to it is lost.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::{max98357a, mp34dt05_a, msm261s4030h0r, Src};
use chips::display::gc9d01n::GC9D01N;
use chips::touch::cst816::{Cst816, Variant as TouchVariant};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_AMP_DATA: u8 = 6;
pub const PIN_MIC_DATA: u8 = 8;
pub const PIN_I2C_SDA: u8 = 11;
pub const PIN_TOUCH_INT: u8 = 12;
pub const PIN_LCD_CS: u8 = 13;
pub const PIN_I2C_SCL: u8 = 14;
pub const PIN_SCLK: u8 = 15;
pub const PIN_LCD_DC: u8 = 16;
pub const PIN_MOSI: u8 = 17;
pub const PIN_BACKLIGHT: u8 = 18;
pub const PIN_AMP_SD: u8 = 45;

#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Revision { V1_0, V1_1 }
impl Revision {
    fn id(self) -> &'static str { match self { Revision::V1_0 => "t-circle-s3", Revision::V1_1 => "t-circle-s3-v1.1" } }
}

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct CircleWiring;
impl Wiring for CircleWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let amp = lines.driven(PIN_AMP_SD) == Some(true);
        Rails { backlight: lines.average(PIN_BACKLIGHT, 0.0), audio_out_power: amp, outputs: vec![("speaker", amp as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT | 1 << PIN_AMP_SD }
}

fn build(rev: Revision) -> Board {
    let touch = shared(Cst816::new(TouchVariant::Cst816d));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x15, &touch);
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, None).panel(GC9D01N, PIN_LCD_CS, PIN_LCD_DC);
    let b = Board::new(family().device(rev.id()), CircleWiring)
        .with_touch(&touch, Some(PIN_TOUCH_INT), 160, 160).with_key("boot", PIN_BOOT)
        .with_audio_chip_out(PIN_AMP_DATA, &shared(max98357a::new(Src::Mix)))
        .with_i2c(i2c).with_spi(spi);
    match rev {
        Revision::V1_0 => b.with_audio_chip_in(PIN_MIC_DATA, &shared(msm261s4030h0r::new(false))),
        Revision::V1_1 => b.with_audio_chip_in(PIN_MIC_DATA, &shared(mp34dt05_a::new(false))),
    }.ready()
}

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device(Revision::V1_0.id()), build: Box::new(|| build(Revision::V1_0)) },
         Device { info: family().device(Revision::V1_1.id()), build: Box::new(|| build(Revision::V1_1)) }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    #[test]
    fn sd_mode_high_switches_the_amplifier_on() {
        let mut b = build(Revision::V1_0);
        assert!(!b.rails.audio_out_power);
        b.gpio_output_at(0, &[], 1 << PIN_AMP_SD, 1 << PIN_AMP_SD);
        assert!(b.rails.audio_out_power);
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
