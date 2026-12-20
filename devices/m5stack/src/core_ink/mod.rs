//! M5Stack Core Ink: an ESP32-PICO-D4 (4 MB flash inside, no PSRAM) with a 1.54" 200 × 200
//! e-paper (Good Display GDEW0154M09, a JD79653A behind it) on SPI, a BM8563, a three-way switch,
//! an EXT key on top, a power key, a buzzer and a green LED, and a battery the power key
//! switches on and GPIO12 holds on.
//!
//! | GPIO | wired to                          | GPIO | wired to                         |
//! | ---- | --------------------------------- | ---- | -------------------------------- |
//! | 0    | e-paper reset (low = reset)       | 18   | e-paper SCK                      |
//! | 2    | buzzer                            | 19   | BM8563 INT                       |
//! | 4    | e-paper BUSY_N (low = busy)       | 21, 22 | I2C SDA, SCL (BM8563 0x51)     |
//! | 5    | EXT key (low = pressed)           | 23   | e-paper data (3-wire, read back) |
//! | 9    | e-paper CS                        | 27   | power key (low = pressed)        |
//! | 10   | green LED (low = lit)             | 35   | battery / (25.1 / 5.1)           |
//! | 12   | power hold (high keeps it on)     | 37, 38, 39 | switch up, press, down (low = pressed) |
//! | 15   | e-paper D/C                       |      |                                  |
//!
//! Pins from M5Core-Ink `src/utility/config.h`, M5GFX's Core Ink autodetect (M5GFX.cpp 0.2.10
//! L780-822: the bus in 3-wire mode on 18 / 23 / 34, D/C 15, CS 9, reset 0, BUSY 4, the hold on
//! GPIO12) and M5Unified (`Power_Class.inl`: the battery on GPIO35 with the ratio 25.1 / 5.1, the
//! RTC interrupt on GPIO19; the LED inverted).
//!
//! The board runs as with USB connected, which keeps it powered whatever GPIO12 says (M5Unified
//! `Power_Class.hpp`: "CoreInk ... can't be turned off while connected to USB"): powering down
//! from the battery is not modelled. Guess: the cell reads 3.9 V.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::display::jd79653a::GDEW0154M09;
use chips::rtc::bm8563::Bm8563;
use std::sync::OnceLock;

pub const PIN_EPD_RESET: u8 = 0;
pub const PIN_BUZZER: u8 = 2;
pub const PIN_EPD_BUSY: u8 = 4;
pub const PIN_KEY_EXT: u8 = 5;
pub const PIN_EPD_CS: u8 = 9;
pub const PIN_LED: u8 = 10;
pub const PIN_HOLD: u8 = 12;
pub const PIN_EPD_DC: u8 = 15;
pub const PIN_SCLK: u8 = 18;
pub const PIN_I2C_SDA: u8 = 21;
pub const PIN_I2C_SCL: u8 = 22;
pub const PIN_MOSI: u8 = 23;
pub const PIN_KEY_PWR: u8 = 27;
pub const PIN_BATTERY: u8 = 35;
pub const PIN_UP: u8 = 37;
pub const PIN_MID: u8 = 38;
pub const PIN_DOWN: u8 = 39;
/// what GPIO35 reads: a 3.9 V cell behind the 25.1 k / 5.1 k divider
const BATTERY_PAD_VOLTS: f32 = 3.9 * 5.1 / 25.1;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct InkWiring;
impl Wiring for InkWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { panel_reset: lines.driven(PIN_EPD_RESET) == Some(false), outputs: vec![("led", 1.0 - lines.average(PIN_LED, 1.0))], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_EPD_RESET | 1 << PIN_LED }
    fn load_ma(&self, _: &Rails) -> f64 { 40.0 }
}

pub fn board() -> Board {
    let rtc = shared(Bm8563::new());
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x51, &rtc);
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, None).panel_with_busy(GDEW0154M09, PIN_EPD_CS, PIN_EPD_DC, PIN_EPD_BUSY);
    Board::new(family().device("core-ink"), InkWiring)
        .with_rtc(&rtc)
        .with_key("ext", PIN_KEY_EXT).with_key("pwr", PIN_KEY_PWR)
        .with_key("up", PIN_UP).with_key("mid", PIN_MID).with_key("down", PIN_DOWN)
        .with_speaker(PIN_BUZZER)
        .with_ladder(PIN_BATTERY, BATTERY_PAD_VOLTS)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("core-ink"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn the_led_is_lit_by_a_low_pin() {
        let mut b = board();
        b.gpio_output_at(0, &[], 1 << PIN_LED, 0);
        assert!(b.host_state().contains("\"led\":1.000"));
        b.gpio_output_at(1, &[], 1 << PIN_LED, 1 << PIN_LED);
        assert!(b.host_state().contains("\"led\":0.000"));
    }
}
