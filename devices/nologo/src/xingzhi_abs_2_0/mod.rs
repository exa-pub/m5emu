//! Nologo Xingzhi ABS 2.0: an ESP32-S3 box with a 240 × 240 ST7789 on SPI, an ES8311 codec
//! (speaker amplifier enabled by GPIO 21, one analog microphone), a microSD slot on SPI, a
//! vibration motor, an ML307R 4G module on UART, BOOT, volume and power keys.
//!
//! | GPIO | wired to                      | GPIO | wired to                              |
//! | ---- | ----------------------------- | ---- | ------------------------------------- |
//! | 9, 10 | LCD SCLK, MOSI               | 41, 42 | I2C SDA, SCL (ES8311 0x18)          |
//! | 14, 8 | LCD CS, D/C                  | 5, 6, 4 | I2S MCLK, BCLK, LRCK                 |
//! | 18   | LCD reset                     | 15, 17 | I2S data to and from the ES8311     |
//! | 13   | backlight (PWM, high = lit)   | 21   | amplifier enable (high = on)          |
//! | 38, 40, 39, 46 | microSD CLK, MOSI, MISO, CS | 3 | vibration motor (high = on)     |
//! | 0, 45, 2 | BOOT, volume up, volume down | 48 | power key sense (low = held)         |
//! | 47   | power latch (high = hold on)  | 1, 7 | USB-in sense, battery (ADC1_CH0, CH6) |
//! | 11, 12 | ML307 RX, TX (UART)         |      |                                       |
//!
//! Pins and parts from xiaozhi-esp32 `main/boards/nologo/xingzhi-abs-2.0/config.h` and the
//! board's `.cc` (ST7789 in SPI mode 3, RGB order, inverted; the card on SPI2 through sdspi;
//! a `DualNetworkBoard` that starts on the ML307 until a double click of BOOT switches it to
//! Wi-Fi). `power_manager.h` reads USB presence as 1500..4000 on the 12-bit ADC at 12 dB.
//!
//! Not modelled: the ML307R (no model; the 4G build waits for the module, a double click of BOOT
//! moves it to Wi-Fi) and the battery's ADC. Guesses (in the README's discrepancies): the board is
//! taken to be on USB, so the power latch does not switch it off and GPIO 1 reads 2.5 V; the
//! amplifier is not named.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::es8311::Es8311;
use chips::display::st7789::ST7789_240X240;
use chips::storage::sdcard::SdCard;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_USB_IN: u8 = 1;
pub const PIN_VOL_DOWN: u8 = 2;
pub const PIN_MOTOR: u8 = 3;
pub const PIN_LCD_DC: u8 = 8;
pub const PIN_LCD_SCLK: u8 = 9;
pub const PIN_LCD_MOSI: u8 = 10;
pub const PIN_BACKLIGHT: u8 = 13;
pub const PIN_LCD_CS: u8 = 14;
pub const PIN_I2S_OUT: u8 = 15;
pub const PIN_I2S_IN: u8 = 17;
pub const PIN_LCD_RST: u8 = 18;
pub const PIN_PA: u8 = 21;
pub const PIN_SD_CLK: u8 = 38;
pub const PIN_SD_MISO: u8 = 39;
pub const PIN_SD_MOSI: u8 = 40;
pub const PIN_I2C_SDA: u8 = 41;
pub const PIN_I2C_SCL: u8 = 42;
pub const PIN_VOL_UP: u8 = 45;
pub const PIN_SD_CS: u8 = 46;
pub const PIN_POWER_KEY: u8 = 48;
/// Guess: what the USB-in divider gives on GPIO 1 with USB plugged in.
pub const USB_IN_VOLTS: f32 = 2.5;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct AbsWiring;
impl Wiring for AbsWiring {
    /// GPIO 13 lights the panel, GPIO 21 enables the amplifier, GPIO 18 resets the panel, GPIO 3
    /// runs the motor.
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { panel_reset: lines.driven(PIN_LCD_RST) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0),
                audio_out_power: lines.driven(PIN_PA) == Some(true), outputs: vec![("vibration", lines.average(PIN_MOTOR, 0.0))], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RST | 1 << PIN_BACKLIGHT | 1 << PIN_PA | 1 << PIN_MOTOR }
    fn load_ma(&self, r: &Rails) -> f64 { 100.0 + 60.0 * r.backlight }
}

pub fn board() -> Board {
    let codec = shared(Es8311::new());
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec);
    let lcd = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7789_240X240, PIN_LCD_CS, PIN_LCD_DC);
    let card = SpiBus::new(PIN_SD_CLK, PIN_SD_MOSI, Some(PIN_SD_MISO)).card(PIN_SD_CS, Some(SdCard::formatted(64)));
    Board::new(family().device("xingzhi-abs-2.0"), AbsWiring)
        .with_key("boot", PIN_BOOT).with_key("vol+", PIN_VOL_UP).with_key("vol-", PIN_VOL_DOWN).with_key("power", PIN_POWER_KEY)
        .with_ladder(PIN_USB_IN, USB_IN_VOLTS)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(i2c).with_spi(lcd).with_spi(card).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("xingzhi-abs-2.0"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn the_motor_and_the_amplifier_follow_their_pins() {
        let mut lines = Lines::default();
        lines.out_enable = 1 << PIN_MOTOR | 1 << PIN_PA;
        lines.out_level = 1 << PIN_MOTOR;
        let r = AbsWiring.rails(&lines);
        assert_eq!(r.outputs, vec![("vibration", 1.0)]);
        assert!(!r.audio_out_power);
    }
}
