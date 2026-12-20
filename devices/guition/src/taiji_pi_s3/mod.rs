//! Taiji Pi ESP32-S3 (太极小派, Guition's JC3636W518 module): an ESP32-S3R8 (8 MB octal PSRAM) with
//! 16 MB of flash, a round 1.8" 360 × 360 ST77916 on quad SPI with a CST816S touch panel over it,
//! an I2S amplifier with a mute line and a digital microphone — I2S on the first batches, PDM on
//! later ones (xiaozhi builds one image for each).
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 9, 10 | LCD SCLK, CS                    | 11..14 | LCD QSPI data 0..3               |
//! | 47   | LCD reset (low)                  | 15   | backlight (PWM, high = lit)        |
//! | 7, 8 | touch I2C SDA, SCL (CST816S 0x15) | 40, 41 | touch reset (low), INT          |
//! | 21, 18, 16 | amplifier MCLK, BCLK, LRCK | 17   | I2S data to the amplifier         |
//! | 48   | amplifier mute (low = muted)     | 42, 45, 46 | microphone SCK, WS, data     |
//! | 0    | BOOT key (low = pressed)         |      |                                    |
//!
//! Pins from xiaozhi-esp32 v2.6.0 `main/boards/taiji-pi-s3` (config.h; `taiji_pi_s3.cc`: the
//! ST77916 mirrored in both axes, the mute line driven high at start, the CST816S polled by a
//! timer, a short tap toggling the chat; config.json: the `-pdm` build for the PDM microphone).
//!
//! Guesses (README, known discrepancies): no schematic is published — the amplifier and
//! microphone parts are unnamed (a generic I2S amplifier and microphone stand in), and the glass
//! is taken as mounted half a turn because xiaozhi mirrors both axes; the microSD slot is not
//! modelled.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring, NO_PIN};
use chips::audio::i2s_amp::{I2sAmp, Variant as AmpVariant};
use chips::audio::i2s_mic::{I2sMic, Variant as MicVariant};
use chips::audio::pdm_mic::{PdmMic, Variant as PdmVariant};
use chips::audio::Src;
use chips::display::st77916::ST77916;
use chips::display::PanelSpec;
use chips::touch::cst816::{self, Cst816, Variant as TouchVariant};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_TOUCH_SDA: u8 = 7;
pub const PIN_TOUCH_SCL: u8 = 8;
pub const PIN_LCD_SCLK: u8 = 9;
pub const PIN_LCD_CS: u8 = 10;
pub const PIN_LCD_D0: u8 = 11;
pub const PIN_BACKLIGHT: u8 = 15;
pub const PIN_I2S_OUT: u8 = 17;
pub const PIN_TOUCH_RESET: u8 = 40;
pub const PIN_TOUCH_INT: u8 = 41;
pub const PIN_MIC_DATA: u8 = 46;
pub const PIN_LCD_RESET: u8 = 47;
pub const PIN_MUTE: u8 = 48;

/// The round glass, mounted half a turn (xiaozhi mirrors both axes).
pub const ST77916_TAIJI: PanelSpec = PanelSpec { name: "ST77916-taiji", upside_down: true, ..ST77916 };

#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Mic { I2s, Pdm }
impl Mic {
    fn id(self) -> &'static str { match self { Mic::I2s => "taiji-pi-s3", Mic::Pdm => "taiji-pi-s3-pdm" } }
}

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct TaijiWiring { amp: Shared<I2sAmp> }
impl Wiring for TaijiWiring {
    /// GPIO 48 high unmutes the amplifier (low or floating mutes it: a guess for a floating line).
    fn rails(&self, lines: &Lines) -> Rails {
        let on = lines.driven(PIN_MUTE) == Some(true);
        self.amp.lock().unwrap().set_enable(on);
        Rails { panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), touch_reset: lines.driven(PIN_TOUCH_RESET) == Some(false),
                backlight: lines.average(PIN_BACKLIGHT, 0.0), outputs: vec![("speaker", on as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_MUTE | 1 << PIN_LCD_RESET | 1 << PIN_TOUCH_RESET | 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 110.0 + 120.0 * r.backlight }
}

fn build(mic: Mic) -> Board {
    let (touch, amp) = (shared(Cst816::new(TouchVariant::Cst816s)), shared(I2sAmp::new(AmpVariant::Generic, Src::Left)));
    let i2c = I2cBus::new(PIN_TOUCH_SDA, PIN_TOUCH_SCL).chip(cst816::ADDRESS, &touch);
    let lcd = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_D0, None).panel(ST77916_TAIJI, PIN_LCD_CS, NO_PIN);
    let b = Board::new(family().device(mic.id()), TaijiWiring { amp: amp.clone() })
        .with_touch(&touch, Some(PIN_TOUCH_INT), 360, 360).with_key("boot", PIN_BOOT)
        .with_audio_chip_out(PIN_I2S_OUT, &amp).with_i2c(i2c).with_spi(lcd);
    match mic {
        Mic::I2s => b.with_audio_chip_in(PIN_MIC_DATA, &shared(I2sMic::new(MicVariant::Generic, false))),
        Mic::Pdm => b.with_audio_chip_in(PIN_MIC_DATA, &shared(PdmMic::new(PdmVariant::Generic, false))),
    }.ready()
}

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device(Mic::I2s.id()), build: Box::new(|| build(Mic::I2s)) }, Device { info: family().device(Mic::Pdm.id()), build: Box::new(|| build(Mic::Pdm)) }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
