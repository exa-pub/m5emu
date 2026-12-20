//! Xiaozhi AI-IoT Vietnam DTD: the Vietnamese xiaozhi fork's breadboard wiring of an ESP32-S3 with
//! an I2S microphone and an I2S amplifier on separate ports (parts not named), a 240 × 320
//! ILI9341 on SPI, a WS2812, BOOT and two volume keys, a lamp output and a microSD slot on the
//! SDMMC host.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 11, 12, 18 | LCD SCLK, MOSI, MISO    | 5, 4, 6 | microphone SCK, WS, data         |
//! | 21, 13 | LCD CS, D/C                 | 15, 16, 7 | amplifier BCLK, LRCK, data      |
//! | 14, 10 | LCD reset, backlight (PWM, high = lit) | 0 | BOOT key                    |
//! | 2, 1 | volume up, down keys          | 48   | WS2812                              |
//! | 40, 39, 41, 42, 45, 38 | microSD CLK, CMD, D0..D3 | 8 | lamp (MCP test)        |
//!
//! Pins from the fork's `main/boards/xiaozhi-ai-iot-vietnam-dtd/config.h` (simplex I2S; the
//! 4-bit SDMMC slot) and `config.json` (`CONFIG_LCD_ILI9341_240X320_NO_IPS`: the ILI9341 in SPI
//! mode 0, BGR order, not inverted, X mirrored, no swap, no gap; the XPT2046 touch left off).
//!
//! Not modelled: the microSD slot (m5emu's SDMMC host has an empty slot), the lamp, the optional
//! XPT2046. Guesses (in the README's discrepancies): the microphone and amplifier are taken to
//! be the kit's usual INMP441-like and MAX98357A-like parts (left slot); the WS2812 on GPIO 48 is
//! the dev board's.
use board_kit::{shared, Board, Device, Family, Lines, Rails, SpiBus, Wiring};
use chips::audio::i2s_amp::{I2sAmp, Variant as AmpVariant};
use chips::audio::i2s_mic::{I2sMic, Variant as MicVariant};
use chips::audio::Src;
use chips::display::ili9341::ILI9341;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_VOL_DOWN: u8 = 1;
pub const PIN_VOL_UP: u8 = 2;
pub const PIN_MIC_DATA: u8 = 6;
pub const PIN_SPK_DATA: u8 = 7;
pub const PIN_LED: u8 = 48;

/// The LCD's pins: SCLK, MOSI, CS, D/C, reset, backlight.
#[derive(Clone, Copy, emu_snap::Snap)]
pub struct Lcd { pub sclk: u8, pub mosi: u8, pub cs: u8, pub dc: u8, pub rst: u8, pub bl: u8 }
pub const LCD: Lcd = Lcd { sclk: 11, mosi: 12, cs: 21, dc: 13, rst: 14, bl: 10 };

/// The 240 × 320 ILI9341, portrait; its glass's sources run the other way (xiaozhi mirrors X).
pub const ILI9341_DTD: PanelSpec = PanelSpec { cols_reversed: true, ..ILI9341.glass("ILI9341-DTD", 240, 320, 0, 0) };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

/// The LCD's backlight and reset are SoC pins.
#[derive(emu_snap::Snap)]
pub(crate) struct LcdWiring(pub Lcd);
impl Wiring for LcdWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { backlight: lines.average(self.0.bl, 0.0), panel_reset: lines.driven(self.0.rst) == Some(false), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << self.0.bl | 1 << self.0.rst }
    fn load_ma(&self, r: &Rails) -> f64 { 110.0 + 60.0 * r.backlight }
}

/// The parts the DTD and the NVT share, with the panel and its pins.
pub(crate) fn assemble(info: &'static board_kit::DeviceInfo, panel: PanelSpec, lcd: Lcd) -> Board {
    Board::new(info, LcdWiring(lcd))
        .with_key("boot", PIN_BOOT).with_key("vol+", PIN_VOL_UP).with_key("vol-", PIN_VOL_DOWN).with_strip("led", PIN_LED, 1)
        .with_audio_chip_out(PIN_SPK_DATA, &shared(I2sAmp::new(AmpVariant::Generic, Src::Left)))
        .with_audio_chip_in(PIN_MIC_DATA, &shared(I2sMic::new(MicVariant::Generic, false)))
        .with_spi(SpiBus::new(lcd.sclk, lcd.mosi, None).panel(panel, lcd.cs, lcd.dc))
        .ready()
}

pub fn board() -> Board { assemble(family().device("xiaozhi-vietnam-dtd"), ILI9341_DTD, LCD) }

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("xiaozhi-vietnam-dtd"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
