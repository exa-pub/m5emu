//! Guition JC3636K718C, a round knob display: an ESP32-S3R8 (16 MB flash), a 1.8" 360 × 360 IPS
//! panel on an ST77916 (QSPI) with a CST816 touch panel, a PCM5100A DAC into an NS4150B, a PDM
//! microphone, a ring of WS2812 under the knob, a knob that pulses one of two lines per detent, a
//! DRV2605L haptic driver, a microSD slot and a Li-ion cell.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 11, 13..16 | LCD QSPI clock, D0..D3  | 12, 17 | LCD CS, reset                     |
//! | 9, 10 | I2C SDA, SCL (CST816 0x15)   | 7, 8 | touch interrupt, reset              |
//! | 3, 45, 42 | DAC BCLK, LRCK, data     | 46   | DAC XSMT (high = playing)           |
//! | 5, 4 | PDM microphone clock, data    | 21   | backlight (PWM, high = lit)         |
//! | 0    | WS2812 ring (and BOOT)        | 1, 2 | knob detents (each low per detent)  |
//! | 6    | battery (10k/10k)             |      |                                     |
//!
//! Pins from MichalZaniewicz's ESPHome configuration (`base/core.yaml`: the QSPI `mipi_spi` panel
//! with its init sequence, 360 × 360, inverted colours; the CST816 with its interrupt and reset;
//! the PCM5100A on its own I2S bus with GPIO 46 "DAC unmute" high; the PDM microphone at 16 kHz;
//! 13 WS2812 on GPIO 0; the knob's two lines inverted with pull-ups) and M0LTE's hardware notes,
//! checked against Guition's schematics.
//!
//! Not modelled: the DRV2605L (no model), the microSD slot, the charger. Guesses (in the README's
//! discrepancies): the ring is taken to be the 13 LEDs the configuration drives (12 by M0LTE's
//! count); the NS4150B after the DAC is always on.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring, NO_PIN};
use chips::audio::i2s_amp::{I2sAmp, Variant as AmpVariant};
use chips::audio::msm261d4030h1cpm;
use chips::audio::Src;
use chips::display::st77916::ST77916;
use chips::touch::cst816::{self, Cst816, Variant as TouchVariant};
use std::sync::OnceLock;

pub const PIN_LEDS: u8 = 0;
pub const PIN_KNOB_A: u8 = 1;
pub const PIN_KNOB_B: u8 = 2;
pub const PIN_MIC_DATA: u8 = 4;
pub const PIN_BATTERY: u8 = 6;
pub const PIN_TOUCH_INT: u8 = 7;
pub const PIN_TOUCH_RESET: u8 = 8;
pub const PIN_I2C_SDA: u8 = 9;
pub const PIN_I2C_SCL: u8 = 10;
pub const PIN_LCD_SCLK: u8 = 11;
pub const PIN_LCD_CS: u8 = 12;
pub const PIN_LCD_D0: u8 = 13;
pub const PIN_LCD_RESET: u8 = 17;
pub const PIN_BACKLIGHT: u8 = 21;
pub const PIN_DAC_DATA: u8 = 42;
pub const PIN_XSMT: u8 = 46;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct KnobWiring { dac: Shared<I2sAmp> }
impl Wiring for KnobWiring {
    /// GPIO 46 is the DAC's XSMT (high plays); the panel's and the touch panel's resets and the
    /// backlight are SoC pins.
    fn rails(&self, lines: &Lines) -> Rails {
        let on = lines.driven(PIN_XSMT) == Some(true);
        self.dac.lock().unwrap().set_enable(on);
        Rails { panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), touch_reset: lines.driven(PIN_TOUCH_RESET) == Some(false),
                backlight: lines.average(PIN_BACKLIGHT, 0.0), outputs: vec![("speaker", on as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_XSMT | 1 << PIN_LCD_RESET | 1 << PIN_TOUCH_RESET | 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 120.0 + 120.0 * r.backlight }
}

pub fn board() -> Board {
    let (touch, dac) = (shared(Cst816::new(TouchVariant::Cst816s)), shared(I2sAmp::new(AmpVariant::Pcm5100a, Src::Left)));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(cst816::ADDRESS, &touch);
    let lcd = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_D0, None).panel(ST77916, PIN_LCD_CS, NO_PIN);
    Board::new(family().device("jc3636k718c"), KnobWiring { dac: dac.clone() })
        .with_touch(&touch, Some(PIN_TOUCH_INT), 360, 360)
        .with_key("knob-a", PIN_KNOB_A).with_key("knob-b", PIN_KNOB_B).with_strip("ring", PIN_LEDS, 13)
        .with_battery_divider(PIN_BATTERY, 0.5)
        .with_audio_chip_out(PIN_DAC_DATA, &dac).with_audio_chip_in(PIN_MIC_DATA, &shared(msm261d4030h1cpm::new(false)))
        .with_i2c(i2c).with_spi(lcd).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("jc3636k718c"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
