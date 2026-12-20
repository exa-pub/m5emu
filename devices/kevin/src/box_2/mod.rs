//! Kevin Box 2 (also sold as Tudouzi): an ESP32-S3 box with a 128 × 64 SSD1306 OLED on its own
//! I2C bus, an AXP2101 power manager, an ES8311 codec with an amplifier enable and an ES7210
//! microphone ADC (xiaozhi's `BoxAudioCodec`), a WS2812, BOOT and volume keys, and an ML307R 4G
//! module with its enable on GPIO 4.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 7, 8 | OLED I2C SDA, SCL (SSD1306 0x3C) | 42, 41 | I2C SDA, SCL (AXP2101 0x34, ES8311 0x18, ES7210 0x40) |
//! | 0, 1, 2 | BOOT, volume up, down      | 40, 38, 47 | I2S MCLK, BCLK, LRCK          |
//! | 3    | WS2812                        | 48, 39 | I2S data to the ES8311, from the ES7210 |
//! | 9    | amplifier enable (high = on)  | 4    | ML307 enable (high = on)            |
//! | 5, 6 | ML307 RX, TX (UART)           |      |                                     |
//!
//! Pins and parts from xiaozhi-esp32 `main/boards/kevin/box-2/config.h` and `kevin_box_board.cc`
//! (the SSD1306 at 0x3C, not mirrored; the AXP2101 set up for 4 s power-off, ALDO2 at 3.3 V and a
//! 400 mA charge; a `DualNetworkBoard` that starts on the ML307 until a double click of BOOT).
//!
//! Not modelled: the ML307R. Guesses (in the README's discrepancies): which AXP2101 outputs
//! supply which part is not published: the codec, the ADC and the OLED are taken to be on the
//! system rail; the amplifier is not named. The OLED is taken to be mounted half a turn from its
//! controller's scan: xiaozhi drives it unmirrored (`DISPLAY_MIRROR_X`/`_Y` false), where the boards
//! with the usual 0.96" module mirror both axes to show an upright picture.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, Wiring};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::display::ssd1306::{Oled, SSD1306};
use chips::power::axp2101::Axp2101;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_VOL_UP: u8 = 1;
pub const PIN_VOL_DOWN: u8 = 2;
pub const PIN_LED: u8 = 3;
pub const PIN_OLED_SDA: u8 = 7;
pub const PIN_OLED_SCL: u8 = 8;
pub const PIN_PA: u8 = 9;
pub const PIN_I2S_IN: u8 = 39;
pub const PIN_I2C_SCL: u8 = 41;
pub const PIN_I2C_SDA: u8 = 42;
pub const PIN_I2S_OUT: u8 = 48;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct BoxWiring { pmic: Shared<Axp2101> }
impl Wiring for BoxWiring {
    /// The AXP2101's system rail supplies the board; GPIO 9 enables the amplifier.
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { powered: self.pmic.lock().unwrap().powered, audio_out_power: lines.driven(PIN_PA) == Some(true), backlight: 1.0, ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA }
    fn load_ma(&self, _: &Rails) -> f64 { 90.0 }
}

pub fn board() -> Board {
    let (pmic, codec, adc, oled) = (shared(Axp2101::new()), shared(Es8311::new()), shared(Es7210::new()), shared(Oled::new(SSD1306)));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x34, &pmic).chip(0x18, &codec).chip(0x40, &adc);
    let oled_bus = I2cBus::new(PIN_OLED_SDA, PIN_OLED_SCL).chip(0x3c, &oled);
    Board::new(family().device("kevin-box-2"), BoxWiring { pmic: pmic.clone() })
        .with_pmic(&pmic).with_display(&oled).with_display_turns(2)
        .with_key("boot", PIN_BOOT).with_key("vol+", PIN_VOL_UP).with_key("vol-", PIN_VOL_DOWN).with_strip("led", PIN_LED, 1)
        // echo reference: xiaozhi's kevin/box-2/config.h sets AUDIO_INPUT_REFERENCE (BoxAudioCodec
        // takes the reference from TDM slot 1, the ES7210's MIC3); no schematic is published:
        // unverified
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_in(PIN_I2S_IN, &adc).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_i2c(i2c).with_i2c(oled_bus).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("kevin-box-2"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
