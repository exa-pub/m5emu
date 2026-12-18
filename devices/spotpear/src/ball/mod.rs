//! Spotpear "Ball": a 1.28" round 240 × 240 GC9A01 IPS panel on an ESP32-S3 (N16R8) in a half
//! sphere. v1 is a breadboard-style xiaozhi build (an I2S microphone and an I2S amplifier on ports
//! of their own); v2 has an ES8311 codec with an amplifier, a CST816D touch panel on an I2C bus of
//! its own, a WS2812, a battery and a power hold line. (v3 adds a camera; not modelled.)
//!
//! v2:
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 15, 14 | I2C SDA, SCL (ES8311 0x18)     | 11, 7 | touch I2C SDA, SCL (CST816D 0x15) |
//! | 6, 12 | touch reset (low), INT          | 46   | amplifier enable (high = on)       |
//! | 16, 9, 45 | I2S MCLK, BCLK, LRCK        | 8, 10 | I2S data to and from the ES8311   |
//! | 4, 2 | LCD SCLK, MOSI                   | 5, 47, 38 | LCD CS, D/C, reset (low)      |
//! | 42   | backlight (PWM, low = lit)       | 48   | WS2812                             |
//! | 1    | battery voltage (ADC1 CH0)       | 41   | charging (high)                    |
//! | 3    | power hold (high = keep running) | 0    | BOOT key (low = pressed)           |
//!
//! v1: the GC9A01 on SCLK 14, MOSI 17, CS 13, D/C 10, reset 18, backlight 3 (high = lit); the
//! microphone on WS 4, SCK 5, data 6; the amplifier on LRCK 16, BCLK 15, data 7; BOOT 0.
//!
//! v2's pins from xiaozhi-esp32 v2.6.0 `main/boards/spotpear/sp-esp32-s3-1.28-box` (config.h
//! L11-54; the `.cc`: the GC9A01 BGR and inverted, mirrored in X with MADCTL 48h, the backlight
//! inverted, the CST816D read at 0xA3 and skipped when absent, the hold line set high); v1's from
//! RealDeco's `ball_v1_hw.yaml` (github.com/RealDeco/xiaozhi-esphome), the vendor image being
//! xiaozhi's `bread-compact-wifi` build with a GC9A01 (mirrored in X, BGR, inverted, the backlight
//! not inverted).
//!
//! Guesses (README, known discrepancies): the v1 microphone's and amplifier's parts and v2's
//! amplifier (generic parts); the battery is not modelled; the hold line does not cut the supply.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es8311::Es8311;
use chips::audio::i2s_amp::{I2sAmp, Variant as AmpVariant};
use chips::audio::i2s_mic::{I2sMic, Variant as MicVariant};
use chips::audio::ns4150b::Ns4150b;
use chips::audio::Src;
use chips::display::gc9a01::GC9A01;
use chips::display::PanelSpec;
use chips::touch::cst816::{self, Cst816, Variant as TouchVariant};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Model { V1, V2 }
impl Model {
    fn id(self) -> &'static str { match self { Model::V1 => "spotpear-ball-v1", Model::V2 => "spotpear-ball-v2" } }
    /// (SCLK, MOSI, CS, D/C, reset, backlight, backlight lit when high)
    fn lcd(self) -> (u8, u8, u8, u8, u8, u8, bool) { match self { Model::V1 => (14, 17, 13, 10, 18, 3, true), Model::V2 => (4, 2, 5, 47, 38, 42, false) } }
}
mod v2 {
    pub const PIN_HOLD: u8 = 3;
    pub const PIN_TOUCH_RESET: u8 = 6;
    pub const PIN_TOUCH_SCL: u8 = 7;
    pub const PIN_I2S_OUT: u8 = 8;
    pub const PIN_I2S_IN: u8 = 10;
    pub const PIN_TOUCH_SDA: u8 = 11;
    pub const PIN_TOUCH_INT: u8 = 12;
    pub const PIN_I2C_SCL: u8 = 14;
    pub const PIN_I2C_SDA: u8 = 15;
    pub const PIN_CHARGING: u8 = 41;
    pub const PIN_PA: u8 = 46;
    pub const PIN_LED: u8 = 48;
}

/// The round glass, its sources the other way than the GC9A01's columns: both images mirror X
/// (MADCTL 48h) for an upright picture.
pub const GC9A01_BALL: PanelSpec = PanelSpec { name: "GC9A01-ball", cols_reversed: true, ..GC9A01 };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

struct BallWiring { model: Model, pa: Option<Shared<Ns4150b>> }
impl Wiring for BallWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let (_, _, _, _, rst, bl, high) = self.model.lcd();
        let backlight = if high { lines.average(bl, 0.0) } else { 1.0 - lines.average(bl, 1.0) };
        let mut r = Rails { panel_reset: lines.driven(rst) == Some(false), backlight, ..Rails::default() };
        if let Some(pa) = &self.pa {
            let on = lines.driven(v2::PIN_PA) == Some(true);
            pa.lock().unwrap().set_ctrl(on);
            r.touch_reset = lines.driven(v2::PIN_TOUCH_RESET) == Some(false);
            r.outputs = vec![("speaker", on as u8 as f64), ("power hold", (lines.driven(v2::PIN_HOLD) == Some(true)) as u8 as f64)];
        }
        r
    }
    fn watched_pins(&self) -> u64 {
        let (_, _, _, _, rst, bl, _) = self.model.lcd();
        let v2 = if self.model == Model::V2 { 1 << v2::PIN_PA | 1 << v2::PIN_TOUCH_RESET | 1 << v2::PIN_HOLD } else { 0 };
        1 << rst | 1 << bl | v2
    }
    fn load_ma(&self, r: &Rails) -> f64 { 100.0 + 40.0 * r.backlight }
    /// Guess: on USB the charger says charging.
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> {
        if self.model == Model::V2 { vec![(v2::PIN_CHARGING, true)] } else { Vec::new() }
    }
}

fn build(model: Model) -> Board {
    let (sclk, mosi, cs, dc, _, _, _) = model.lcd();
    let spi = SpiBus::new(sclk, mosi, None).panel(GC9A01_BALL, cs, dc);
    match model {
        Model::V1 => Board::new(family().device(model.id()), BallWiring { model, pa: None })
            .with_key("boot", PIN_BOOT)
            .with_audio_chip_in(6, &shared(I2sMic::new(MicVariant::Generic, false)))
            .with_audio_chip_out(7, &shared(I2sAmp::new(AmpVariant::Generic, Src::Left)))
            .with_spi(spi).ready(),
        Model::V2 => {
            let (codec, pa, touch) = (shared(Es8311::new()), shared(Ns4150b::new()), shared(Cst816::new(TouchVariant::Cst816d)));
            Board::new(family().device(model.id()), BallWiring { model, pa: Some(pa.clone()) })
                .with_key("boot", PIN_BOOT).with_strip("led", v2::PIN_LED, 1).with_touch(&touch, Some(v2::PIN_TOUCH_INT), 240, 240)
                .with_audio_chip_in(v2::PIN_I2S_IN, &codec).with_audio_chip_out_then(v2::PIN_I2S_OUT, &codec, &pa)
                .with_i2c(I2cBus::new(v2::PIN_I2C_SDA, v2::PIN_I2C_SCL).chip(chips::audio::es8311::address(false), &codec))
                .with_i2c(I2cBus::new(v2::PIN_TOUCH_SDA, v2::PIN_TOUCH_SCL).chip(cst816::ADDRESS, &touch))
                .with_spi(spi).ready()
        }
    }
}

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device(Model::V2.id()), build: || build(Model::V2) }, Device { info: family().device(Model::V1.id()), build: || build(Model::V1) }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
