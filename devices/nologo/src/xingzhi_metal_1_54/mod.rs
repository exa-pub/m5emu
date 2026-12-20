//! Nologo Xingzhi Metal 1.54" (Wi-Fi): the Xingzhi 1.54 box in an aluminium case, its physical
//! volume keys replaced by three touch keys under the glass. An ESP32-S3 with a 240 × 240 ST7789
//! on SPI, an ES8311 codec (speaker amplifier enabled by GPIO 21, one analog microphone), a
//! CST816D whose sensor reaches below the glass for the keys, the BOOT key and a power key.
//!
//! | GPIO | wired to                      | GPIO | wired to                              |
//! | ---- | ----------------------------- | ---- | ------------------------------------- |
//! | 9, 10 | LCD SCLK, MOSI               | 41, 42 | I2C SDA, SCL (ES8311 0x18, CST816D 0x15) |
//! | 14, 8 | LCD CS, D/C                  | 5, 6, 4 | I2S MCLK, BCLK, LRCK                 |
//! | 18   | LCD reset                     | 15, 17 | I2S data to and from the ES8311     |
//! | 13   | backlight (PWM, high = lit)   | 21   | amplifier enable (high = on)          |
//! | 0    | BOOT key                      | 47   | power key sense (low = held)          |
//! | 48   | power latch (high = hold on)  | 1, 7 | USB-in sense, battery (ADC1_CH0, CH6) |
//!
//! Pins and parts from xiaozhi-esp32 `main/boards/nologo/xingzhi-metal-1.54-wifi/config.h`,
//! the board's `.cc` (ST7789 in SPI mode 3, RGB order, inverted; the CST816D at 0x15 found by
//! probing the codec's bus) and `cst816x.cc`, which takes the touch points (20, 600), (40, 600)
//! and (60, 600) as the keys: volume up, talk, volume down (the README: right, centre and left).
//! `power_manager.h` reads USB presence as 1500..4000 on the 12-bit ADC at 12 dB.
//!
//! Guesses (in the README's discrepancies): the board is taken to be on USB, so the power latch
//! does not switch it off and GPIO 1 reads 2.5 V (the divider is not published; any value in the
//! window says "USB in"); the battery's ADC is not modelled; the amplifier is not named.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::es8311::Es8311;
use chips::display::st7789::ST7789_240X240;
use chips::touch::cst816::{Cst816, Variant as TouchVariant};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_USB_IN: u8 = 1;
pub const PIN_LCD_DC: u8 = 8;
pub const PIN_LCD_SCLK: u8 = 9;
pub const PIN_LCD_MOSI: u8 = 10;
pub const PIN_BACKLIGHT: u8 = 13;
pub const PIN_LCD_CS: u8 = 14;
pub const PIN_I2S_OUT: u8 = 15;
pub const PIN_I2S_IN: u8 = 17;
pub const PIN_LCD_RST: u8 = 18;
pub const PIN_PA: u8 = 21;
pub const PIN_I2C_SDA: u8 = 41;
pub const PIN_I2C_SCL: u8 = 42;
pub const PIN_POWER_KEY: u8 = 47;
/// Guess: what the USB-in divider gives on GPIO 1 with USB plugged in.
pub const USB_IN_VOLTS: f32 = 2.5;
/// Where the CST816D reports the three keys below the glass, in the order of the look's keys.
pub const KEY_POINTS: [(u16, u16); 3] = [(60, 600), (40, 600), (20, 600)];

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct MetalWiring;
impl Wiring for MetalWiring {
    /// GPIO 13 lights the panel, GPIO 21 enables the amplifier, GPIO 18 resets the panel.
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { panel_reset: lines.driven(PIN_LCD_RST) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0),
                audio_out_power: lines.driven(PIN_PA) == Some(true), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RST | 1 << PIN_BACKLIGHT | 1 << PIN_PA }
    fn load_ma(&self, r: &Rails) -> f64 { 100.0 + 60.0 * r.backlight }
}

pub fn board() -> Board {
    let codec = shared(Es8311::new());
    let touch = shared(Cst816::new(TouchVariant::Cst816d).with_key_points(&KEY_POINTS));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec).chip(0x15, &touch);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7789_240X240, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("xingzhi-metal-1.54"), MetalWiring)
        .with_touch(&touch, None, 240, 240)
        .with_touch_key("vol-", 0).with_touch_key("talk", 1).with_touch_key("vol+", 2)
        .with_key("boot", PIN_BOOT).with_key("power", PIN_POWER_KEY)
        .with_ladder(PIN_USB_IN, USB_IN_VOLTS)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("xingzhi-metal-1.54"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;
    use esp_soc::json::parse_json;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn the_touch_keys_are_points_below_the_glass() {
        let mut b = board();
        b.host_command(&parse_json(r#"{"t":"key","name":"talk","down":true}"#).unwrap()).unwrap();
        assert_eq!(b.touch.as_ref().unwrap().chip.lock().unwrap().touches(), vec![(0, 40, 600)]);
        b.host_command(&parse_json(r#"{"t":"key","name":"talk","down":false}"#).unwrap()).unwrap();
        assert!(b.touch.as_ref().unwrap().chip.lock().unwrap().touches().is_empty());
    }

    #[test]
    fn usb_is_in() { assert_eq!(board().analog_levels(), vec![(PIN_USB_IN, USB_IN_VOLTS)]); }
}
