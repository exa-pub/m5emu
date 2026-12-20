//! LILYGO T-Display-S3 AMOLED: an ESP32-S3R8 (8 MB octal PSRAM) with 16 MB of flash and a 1.91"
//! 240 × 536 AMOLED on an RM67162, driven over quad SPI; two keys, a green LED, the battery's
//! divider on IO4. The touch version adds a CST816T.
//!
//! Pins from LilyGO's factory example (`examples/factory/pins_config.h`), its pinout picture and
//! the LilyGo-AMOLED-Series board table (`LilyGo_AMOLED.h`, `RM67162_AMOLED`,
//! `AMOLED_191_TOUCH_PINS`): QSPI CS 6 (driven as a GPIO by the factory example), SCK 47, D0 18,
//! D1 7, D2 48, D3 5, reset 17, TE 9; keys IO0 and IO21 (low = pressed); the LED on IO38, which
//! the library calls the PMIC enable; the CST816T at 0x15 on SDA 3, SCL 2 with its interrupt on
//! IO21. The firmware draws in landscape (MADCTL MX|MV): the look shows the portrait RAM a quarter turn
//! counter-clockwise (`screen_rotation`), as the board is held.
//!
//! Guesses: the LED lights while IO38 is high, and the AMOLED's supply does not follow IO38
//! (the factory example drives it as an LED); the battery reads a charged cell through a 1:2
//! divider.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring, NO_PIN};
use chips::display::rm67162::RM67162;
use chips::touch::cst816::{Cst816, Variant as TouchVariant};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_TOUCH_SCL: u8 = 2;
pub const PIN_TOUCH_SDA: u8 = 3;
pub const PIN_BATTERY: u8 = 4;
pub const PIN_LCD_CS: u8 = 6;
pub const PIN_LCD_TE: u8 = 9;
pub const PIN_LCD_RESET: u8 = 17;
pub const PIN_LCD_D0: u8 = 18;
pub const PIN_KEY: u8 = 21;
pub const PIN_LED: u8 = 38;
pub const PIN_LCD_SCK: u8 = 47;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct AmoledWiring;
impl Wiring for AmoledWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), backlight: 1.0, outputs: vec![("led", lines.average(PIN_LED, 0.0))], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RESET | 1 << PIN_LED }
}

fn build(touch: bool) -> Board {
    let lcd = SpiBus::new(PIN_LCD_SCK, PIN_LCD_D0, None).panel(RM67162, PIN_LCD_CS, NO_PIN).te(PIN_LCD_TE);
    let id = if touch { "t-display-s3-amoled-touch" } else { "t-display-s3-amoled" };
    let b = Board::new(family().device(id), AmoledWiring).with_key("boot", PIN_BOOT).with_ladder(PIN_BATTERY, 1.95).with_spi(lcd);
    if touch {
        let tp = shared(Cst816::new(TouchVariant::Cst816t));
        b.with_touch(&tp, Some(PIN_KEY), 240, 536).with_i2c(I2cBus::new(PIN_TOUCH_SDA, PIN_TOUCH_SCL).chip(0x15, &tp)).ready()
    } else {
        b.with_key("key", PIN_KEY).ready()
    }
}

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device("t-display-s3-amoled"), build: Box::new(|| build(false)) },
         Device { info: family().device("t-display-s3-amoled-touch"), build: Box::new(|| build(true)) }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    #[test]
    fn the_touch_version_has_its_cst816t_and_no_io21_key() {
        let mut b = build(true);
        assert!(b.i2c_devices().iter().any(|(_, a, _)| *a == 0x15));
        assert!(b.keys.iter().all(|k| k.pin != PIN_KEY));
        assert!(build(false).keys.iter().any(|k| k.pin == PIN_KEY));
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
