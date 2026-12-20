//! M5StickC Plus2: an ESP32-PICO-V3-02 (8 MB flash, 2 MB PSRAM in the package), a 1.14" 135 × 240
//! ST7789V2 on SPI, an MPU6886 and a BM8563 on I2C, an SPM1423 PDM microphone, a buzzer, three
//! keys, a red LED sharing its pin with the IR emitter. There is no power chip: a latch the C key
//! sets and GPIO4 (HOLD) keeps set powers the board from its battery.
//!
//! Pins from the docs' pin table, the schematic (`Sch_M5StickC_Plus2_v0.5`), M5GFX's StickCPlus2
//! data (`generated/esp32_d0wdq6_board_data.hpp`) and M5Unified:
//!
//! | GPIO | wired to                     | GPIO | wired to                          |
//! | ---- | ---------------------------- | ---- | --------------------------------- |
//! | 0    | microphone clock             | 19   | red LED and IR emitter            |
//! | 2    | buzzer                       | 21   | I2C SDA (MPU6886 0x68, BM8563 0x51) |
//! | 4    | HOLD (high keeps power on)   | 22   | I2C SCL                           |
//! | 5    | LCD CS                       | 27   | backlight (PWM, high = on)        |
//! | 12   | LCD reset (low = reset)      | 34   | microphone data                   |
//! | 13   | LCD SCK                      | 35   | key C, power (low = pressed)      |
//! | 14   | LCD D/C                      | 37   | key A (low = pressed)             |
//! | 15   | LCD data                     | 38   | battery voltage / 2               |
//! |      |                              | 39   | key B (low = pressed)             |
//!
//! The board runs as with USB connected, which keeps it powered whatever HOLD says (docs, "Power
//! On/Off"): powering down from the battery is not modelled. Guess: the LED and the IR emitter
//! light while GPIO19 is high (the docs say only that they share the pin).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::display::ST7789V2_135X240;
use chips::motion::mpu6886::Mpu6886;
use chips::rtc::bm8563::Bm8563;
use std::sync::OnceLock;

pub const PIN_BUZZER: u8 = 2;
pub const PIN_HOLD: u8 = 4;
pub const PIN_LCD_CS: u8 = 5;
pub const PIN_LCD_RESET: u8 = 12;
pub const PIN_SCLK: u8 = 13;
pub const PIN_LCD_DC: u8 = 14;
pub const PIN_MOSI: u8 = 15;
pub const PIN_LED: u8 = 19;
pub const PIN_I2C_SDA: u8 = 21;
pub const PIN_I2C_SCL: u8 = 22;
pub const PIN_BACKLIGHT: u8 = 27;
pub const PIN_MIC_DATA: u8 = 34;
pub const PIN_KEY_C: u8 = 35;
pub const PIN_KEY_A: u8 = 37;
pub const PIN_BATTERY: u8 = 38;
pub const PIN_KEY_B: u8 = 39;
/// what GPIO38 reads: a charged cell (3.9 V) behind the 1:2 divider
const BATTERY_PAD_VOLTS: f32 = 1.95;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Plus2Wiring;
impl Wiring for Plus2Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0),
                outputs: vec![("led", lines.average(PIN_LED, 0.0))], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RESET | 1 << PIN_BACKLIGHT | 1 << PIN_LED }
    fn load_ma(&self, r: &Rails) -> f64 { 45.0 + 25.0 * r.backlight }
}

pub fn board() -> Board {
    let (imu, rtc) = (shared(Mpu6886::new()), shared(Bm8563::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x68, &imu).chip(0x51, &rtc);
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, None).panel(ST7789V2_135X240, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("stickc-plus2"), Plus2Wiring)
        .with_imu(&imu).with_rtc(&rtc)
        .with_key("A", PIN_KEY_A).with_key("B", PIN_KEY_B).with_key("C", PIN_KEY_C)
        .with_speaker(PIN_BUZZER).with_microphone(PIN_MIC_DATA)
        // the battery divider is a fixed analog level on its pad
        .with_ladder(PIN_BATTERY, BATTERY_PAD_VOLTS)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("stickc-plus2"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    #[test]
    fn the_backlight_and_the_led_follow_their_pins() {
        let mut b = board();
        b.gpio_output_at(0, &[], 1 << PIN_BACKLIGHT | 1 << PIN_LED, 1 << PIN_BACKLIGHT | 1 << PIN_LED);
        assert_eq!(b.rails.backlight, 1.0);
        assert!(b.host_state().contains("\"led\":1.000"));
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
