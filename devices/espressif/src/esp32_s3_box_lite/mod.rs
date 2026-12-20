//! Espressif ESP32-S3-BOX-Lite (discontinued): an ESP32-S3-WROOM-1-N16R8, a 2.4" 240 × 320 ST7789V
//! on SPI mounted landscape, an ES8156 DAC with an NS4150 amplifier, an ES7243E ADC with two
//! analog microphones, and three keys under the screen on a resistor ladder.
//!
//! Pins from esp-bsp `bsp/esp-box-lite/include/bsp/esp-box-lite.h` L67-L107 and esp-box-lite.c
//! (pinned in the README):
//!
//! | GPIO | wired to                                | GPIO | wired to                           |
//! | ---- | --------------------------------------- | ---- | ---------------------------------- |
//! | 7, 6 | LCD SCLK, MOSI                          | 8, 18 | I2C SDA, SCL                      |
//! | 5, 4 | LCD CS, D/C                             | 2, 17, 47 | I2S MCLK, BCLK, LRCK          |
//! | 48   | LCD reset, active low                   | 15   | I2S data out to the ES8156         |
//! | 45   | backlight, PWM, active low              | 16   | I2S data in from the ES7243E       |
//! | 0    | Boot key                                | 46   | NS4150 enable (PA)                 |
//! | 1    | ADC1 channel 0: the Prev / Enter / Next ladder |  |                                 |
//!
//! The backlight is lit by a low level: esp-bsp writes a duty of 100 % - brightness (L262) and
//! xiaozhi inverts its PWM. The keys pull GPIO1 to 2.41 V (Prev), 1.98 V (Enter) and 0.82 V
//! (Next), the middles of esp-bsp's windows (L48-L78). I2C: ES8156 0x08, ES7243E 0x10. The
//! ST7789V's RAM is portrait; the firmware swaps its axes and mirrors y (esp-bsp L321-L322), so
//! the glass shows it a quarter turn round.
//!
//! Guesses (in the README): the ladder rests at 3.3 V with no key held; the quarter turn's
//! direction is what shows the factory demo upright. The ICM-42607-P footprint of the main board
//! is not fitted (BOM), and the board has no mute key.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es7243e::Es7243e;
use chips::audio::es8156::{self, Es8156};
use chips::audio::ns4150b::Ns4150b;
use chips::display::st7789::ST7789;
use std::sync::OnceLock;

pub const PIN_LADDER: u8 = 1;
pub const PIN_LCD_DC: u8 = 4;
pub const PIN_LCD_CS: u8 = 5;
pub const PIN_MOSI: u8 = 6;
pub const PIN_SCLK: u8 = 7;
pub const PIN_I2C_SDA: u8 = 8;
pub const PIN_I2C_SCL: u8 = 18;
pub const PIN_I2S_OUT: u8 = 15;
pub const PIN_I2S_IN: u8 = 16;
pub const PIN_BACKLIGHT: u8 = 45;
pub const PIN_PA: u8 = 46;
pub const PIN_LCD_RESET: u8 = 48;
pub const PIN_BOOT: u8 = 0;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct LiteWiring { amp: Shared<Ns4150b> }
impl Wiring for LiteWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let pa = lines.driven(PIN_PA) == Some(true);
        self.amp.lock().unwrap().set_ctrl(pa);
        Rails { panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), backlight: 1.0 - lines.average(PIN_BACKLIGHT, 1.0),
                outputs: vec![("speaker", pa as u8 as f64), ("power", 1.0)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA | 1 << PIN_LCD_RESET | 1 << PIN_BACKLIGHT }
}

pub fn board() -> Board {
    let (dac, adc, amp) = (shared(Es8156::new()), shared(Es7243e::new()), shared(Ns4150b::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(es8156::address(false), &dac).chip(0x10, &adc);
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, None).panel(ST7789, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("esp32-s3-box-lite"), LiteWiring { amp: amp.clone() })
        .with_display_turns(1)
        .with_key("boot", PIN_BOOT)
        .with_ladder(PIN_LADDER, 3.3).with_ladder_key("prev", PIN_LADDER, 2.41).with_ladder_key("enter", PIN_LADDER, 1.98).with_ladder_key("next", PIN_LADDER, 0.82)
        .with_audio_chip_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &dac, &amp)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-s3-box-lite"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;
    use esp_soc::json::parse_json;

    #[test]
    fn the_keys_pull_the_ladder_down() {
        let mut b = board();
        assert_eq!(b.analog_levels(), vec![(PIN_LADDER, 3.3)]);
        b.host_command(&parse_json(r#"{"t":"key","name":"enter","down":true}"#).unwrap()).unwrap();
        assert_eq!(b.analog_levels(), vec![(PIN_LADDER, 1.98)]);
        b.host_command(&parse_json(r#"{"t":"key","name":"enter","down":false}"#).unwrap()).unwrap();
        assert_eq!(b.analog_levels(), vec![(PIN_LADDER, 3.3)]);
    }

    #[test]
    fn the_backlight_is_lit_by_a_low_level() {
        let mut b = board();
        b.gpio_output_at(0, &[(PIN_BACKLIGHT, false)], 1 << PIN_BACKLIGHT, 0);
        assert_eq!(b.rails.backlight, 1.0);
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
