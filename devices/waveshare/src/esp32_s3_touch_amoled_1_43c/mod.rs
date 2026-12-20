//! Waveshare ESP32-S3-Touch-AMOLED-1.43C: an ESP32-S3-PICO-1-N8R8 (8 MB flash, 8 MB octal PSRAM)
//! in a black round case, a 1.43" 466 × 466 AMOLED with a CO5300 on quad SPI and a CST820 touch
//! panel over it, an ES8311 codec with an NS4150B amplifier and an ES7210 with two microphones on
//! one I2C bus, an LED, BOOT and a PWR key on a power-key IC.
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 47, 48 | I2C SDA, SCL (ES8311 0x18, ES7210 0x40, CST820 0x15) | 46 | NS4150B CTRL (high = on) |
//! | 14, 15 | AMOLED SCLK, CS                | 9..12 | AMOLED QSPI data 0..3             |
//! | 13, 8 | AMOLED reset (low), TE          | 16, 17 | touch reset (low), INT           |
//! | 38, 39, 40 | I2S MCLK, BCLK, LRCK       | 41, 42 | I2S data to the ES8311, from the ES7210 |
//! | 18   | the codecs' LDO enable (high = on, pulled up) | 0 | BOOT key (low = pressed) |
//! | 5    | LED                              | 4, 7 | battery voltage (ADC), charger STAT |
//!
//! Pins from Waveshare's factory BSP (`waveshareteam/ESP32-S3-Touch-AMOLED-1.43C`
//! `examples/factory/components/esp32_s3_touch_amoled_1_43c/include/bsp/esp32_s3_touch_amoled_1_43c.h`
//! L27-60; its `.cpp`: the CST820 at 0x15, `mirror(true, true)` with a column gap of 8, the touch
//! coordinates turned in software, the audio LDO on GPIO18) and xiaozhi-esp32 v2.6.0
//! `main/boards/waveshare/esp32-s3-touch-amoled-1.43c` (config.h; the `.cc`: MADCTL C0h and a gap
//! of 8). Both turn their picture half a turn: 480 - 466 - 8 puts the glass at column 6.
//!
//! Guesses (README, known discrepancies): the CO5300 scans 466 gates on this glass, so that MY
//! turns the picture within it (as on the AMOLED-1.32); the touch panel is mounted half a turn as
//! well (the factory image turns its coordinates); the LED lights while GPIO5 is high; the PWR key's
//! IC switches the supply, which is not modelled.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, TouchMount, Wiring, NO_PIN};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::co5300::CO5300_466X466;
use chips::display::PanelSpec;
use chips::touch::cst816;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_LED: u8 = 5;
pub const PIN_LCD_TE: u8 = 8;
pub const PIN_LCD_D0: u8 = 9;
pub const PIN_LCD_RESET: u8 = 13;
pub const PIN_LCD_SCLK: u8 = 14;
pub const PIN_LCD_CS: u8 = 15;
pub const PIN_TOUCH_RESET: u8 = 16;
pub const PIN_TOUCH_INT: u8 = 17;
pub const PIN_CODEC_EN: u8 = 18;
pub const PIN_I2S_OUT: u8 = 41;
pub const PIN_I2S_IN: u8 = 42;
pub const PIN_PA: u8 = 46;
pub const PIN_I2C_SDA: u8 = 47;
pub const PIN_I2C_SCL: u8 = 48;

/// The round glass, half a turn from the CO5300's scan; 466 gates (a guess, see above).
pub const CO5300_143C: PanelSpec = PanelSpec { name: "CO5300-466x466-1.43C", upside_down: true, mem_height: 466, ..CO5300_466X466 };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Amoled143cWiring { pa: Shared<Ns4150b> }
impl Wiring for Amoled143cWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let codec = lines.driven(PIN_CODEC_EN) != Some(false);
        let pa = codec && lines.driven(PIN_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        Rails { panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), touch_reset: lines.driven(PIN_TOUCH_RESET) == Some(false), backlight: 1.0,
                audio_in_power: codec, audio_out_power: codec,
                outputs: vec![("speaker", pa as u8 as f64), ("led", lines.average(PIN_LED, 0.0))], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA | 1 << PIN_LCD_RESET | 1 << PIN_TOUCH_RESET | 1 << PIN_CODEC_EN | 1 << PIN_LED }
    fn load_ma(&self, _: &Rails) -> f64 { 130.0 }
}

pub fn board() -> Board {
    let (codec, adc, pa, touch) = (shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()), shared(chips::touch::cst820::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(chips::audio::es8311::address(false), &codec).chip(0x40, &adc).chip(cst816::ADDRESS, &touch);
    let lcd = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_D0, None).panel(CO5300_143C, PIN_LCD_CS, NO_PIN).te(PIN_LCD_TE);
    Board::new(family().device("esp32-s3-touch-amoled-1.43c"), Amoled143cWiring { pa: pa.clone() })
        .with_touch(&touch, Some(PIN_TOUCH_INT), 466, 466).touch_mounted(TouchMount { swap_xy: false, mirror_x: true, mirror_y: true })
        .with_key("boot", PIN_BOOT)
        // echo reference: the ES8311's OUTP into ADC_MIC3_P through the AEC divider (2.2k, 470 nF,
        // 10k/20k, 220 nF), ESP32-S3-Touch-AMOLED-1.43C schematic, block "AEC"
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_i2c(i2c).with_spi(lcd).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-s3-touch-amoled-1.43c"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
