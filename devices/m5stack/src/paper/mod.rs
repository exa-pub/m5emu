//! M5Stack Paper (M5Paper): an ESP32-D0WDQ6-V3 with 16 MB flash and 8 MB PSRAM, a 4.7" 960 × 540
//! ED047TC1 e-paper behind an IT8951 on SPI (with the microSD slot on the same bus), a GT911,
//! an SHT30 and a BM8563 on I2C, a three-way switch and a battery GPIO2 holds on.
//!
//! | GPIO | wired to                           | GPIO | wired to                        |
//! | ---- | ---------------------------------- | ---- | ------------------------------- |
//! | 2    | main power hold (high = on)        | 21, 22 | I2C SDA, SCL (GT911, SHT30 0x44, BM8563 0x51) |
//! | 4    | microSD CS                         | 23   | e-paper supply (high = on)      |
//! | 5    | 5 V out to the ports (high = on)   | 27   | IT8951 HRDY (high = ready)      |
//! | 12, 13, 14 | SPI MOSI, MISO, SCK          | 35   | battery / 2                     |
//! | 15   | IT8951 CS                          | 36   | GT911 INT                       |
//! |      |                                    | 37, 38, 39 | switch up, push, down (low = pressed) |
//!
//! Pins from M5EPD `M5EPD.h` and M5GFX's board data (`generated/esp32_d0wdq6_board_data.hpp`,
//! `paper`: the e-paper supply on GPIO23 driven as its reset); the battery's 1:2 divider from
//! M5EPD `M5EPD.cpp` (`SCALE_INV`).
//!
//! The board runs as with USB connected, which keeps it powered whatever GPIO2 says (M5Unified
//! `Power_Class.hpp`: M5Paper "can't be turned off while connected to USB"). The GT911 has no
//! reset line from the SoC: it keeps the address it starts with. Guess: the cell reads 3.9 V.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring, NO_PIN};
use chips::display::it8951::IT8951_960X540;
use chips::rtc::bm8563::Bm8563;
use chips::sensor::sht30::Sht3x;
use chips::storage::sdcard::SdCard;
use chips::touch::gt911::{self, Gt911, Gt911At, Variant};
use std::sync::OnceLock;

pub const PIN_SD_CS: u8 = 4;
pub const PIN_MOSI: u8 = 12;
pub const PIN_MISO: u8 = 13;
pub const PIN_SCLK: u8 = 14;
pub const PIN_EPD_CS: u8 = 15;
pub const PIN_I2C_SDA: u8 = 21;
pub const PIN_I2C_SCL: u8 = 22;
pub const PIN_EPD_POWER: u8 = 23;
pub const PIN_HRDY: u8 = 27;
pub const PIN_BATTERY: u8 = 35;
pub const PIN_TOUCH_INT: u8 = 36;
pub const PIN_UP: u8 = 37;
pub const PIN_PUSH: u8 = 38;
pub const PIN_DOWN: u8 = 39;
/// what GPIO35 reads: a 3.9 V cell behind the 1:2 divider
const BATTERY_PAD_VOLTS: f32 = 3.9 / 2.0;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct PaperWiring;
impl Wiring for PaperWiring {
    /// GPIO23 supplies the IT8951 and the glass's power circuit.
    fn rails(&self, lines: &Lines) -> Rails { Rails { panel_power: lines.driven(PIN_EPD_POWER) == Some(true), ..Rails::default() } }
    fn watched_pins(&self) -> u64 { 1 << PIN_EPD_POWER }
    fn load_ma(&self, r: &Rails) -> f64 { if r.panel_power { 90.0 } else { 60.0 } }
}

pub fn board() -> Board {
    let (rtc, env) = (shared(Bm8563::new()), shared(Sht3x::new()));
    let touch = shared(Gt911::new(Variant::Gt911, 540, 960));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x51, &rtc).chip(0x44, &env)
        .chip(gt911::ADDRESS, &shared(Gt911At::new(&touch, gt911::ADDRESS))).chip(gt911::ADDRESS_BACKUP, &shared(Gt911At::new(&touch, gt911::ADDRESS_BACKUP)));
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, Some(PIN_MISO)).panel_with_busy(IT8951_960X540, PIN_EPD_CS, NO_PIN, PIN_HRDY).card(PIN_SD_CS, Some(SdCard::formatted(64)));
    Board::new(family().device("paper"), PaperWiring)
        .with_rtc(&rtc).with_env(&env).with_touch(&touch, Some(PIN_TOUCH_INT), 540, 960)
        .with_key("up", PIN_UP).with_key("push", PIN_PUSH).with_key("down", PIN_DOWN)
        .with_ladder(PIN_BATTERY, BATTERY_PAD_VOLTS)
        // the factory UI is portrait: the IT8951's picture turned a quarter clockwise
        .with_display_turns(1)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("paper"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn hrdy_is_low_until_the_epaper_is_supplied() {
        let mut b = board();
        assert!(b.input_levels().contains(&(PIN_HRDY, false)));
        b.gpio_output_at(0, &[], 1 << PIN_EPD_POWER, 1 << PIN_EPD_POWER);
        b.advance_to(240_000_000);
        assert!(b.input_levels().contains(&(PIN_HRDY, true)));
        let (w, h, _, _) = b.display().unwrap();
        assert_eq!((w, h), (540, 960));
    }
}
