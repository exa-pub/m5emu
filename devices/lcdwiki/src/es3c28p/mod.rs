//! LCDWIKI ES3C28P (also sold as Freenove's FNK0104 2.8" ESP32-S3 Display): a bare ESP32-S3R8 with
//! 16 MB of flash behind a 2.8" 240 × 320 IPS ILI9341V on SPI with an FT6336G touch panel, an
//! ES8311 codec with an SC8002B amplifier (enabled by GPIO 1) and an analog microphone, a WS2812B,
//! the BOOT key and a microSD slot.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 12, 11, 13 | LCD SCLK, MOSI, MISO    | 16, 15 | I2C SDA, SCL (ES8311 0x18, FT6336G 0x38) |
//! | 10, 46 | LCD CS, D/C (no reset)      | 4, 5, 7 | I2S MCLK, BCLK, LRCK             |
//! | 45   | backlight (PWM, high = lit)   | 8, 6 | I2S data to and from the ES8311     |
//! | 0    | BOOT key                      | 1    | SC8002B SHUTDOWN (low = on)         |
//! | 42   | WS2812B                       | 9    | battery (ADC1_CH8)                  |
//!
//! Pins from xiaozhi-esp32 `main/boards/freenove-esp32s3-display-2.8-lcd/config.h` and its `.cc`
//! (the ILI9341 in SPI mode 0, BGR order, inverted, X and Y swapped; the touch panel read at 0x38
//! by the board's own task: a tap toggles the chat, a double tap listens, a 3 s press enters the
//! Wi-Fi configuration; the ES8311 driver told the PA pin is inverted), which the vendor's
//! schematic matches (see the README).
//!
//! The battery reaches GPIO 9 through a 200 kΩ / 200 kΩ divider (the values xiaozhi's
//! `AdcBatteryMonitor` is given): a charged cell at 4.1 V reads 2.05 V there.
//!
//! Not modelled: the microSD slot (SDIO) and the battery's charge (the cell stays at 4.1 V). Guesses (in the README's
//! discrepancies): the glass's mounting and the touch panel's axes against it are what xiaozhi's
//! swap implies (the board code does not map touch coordinates); the SC8002B's shutdown line is
//! taken as the speaker's supply.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, TouchMount, Wiring};
use chips::audio::es8311::Es8311;
use chips::display::ili9341::ILI9341_IPS;
use chips::display::PanelSpec;
use chips::touch::ft6336u::{self, Ft6336u};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_PA: u8 = 1;
pub const PIN_I2S_IN: u8 = 6;
pub const PIN_I2S_OUT: u8 = 8;
pub const PIN_BATTERY: u8 = 9;
/// A charged cell (4.1 V) through the 200 kΩ / 200 kΩ divider.
pub const BATTERY_VOLTS: f32 = 2.05;
pub const PIN_LCD_CS: u8 = 10;
pub const PIN_LCD_MOSI: u8 = 11;
pub const PIN_LCD_SCLK: u8 = 12;
pub const PIN_LCD_MISO: u8 = 13;
pub const PIN_I2C_SCL: u8 = 15;
pub const PIN_I2C_SDA: u8 = 16;
pub const PIN_LED: u8 = 42;
pub const PIN_BACKLIGHT: u8 = 45;
pub const PIN_LCD_DC: u8 = 46;

/// The 2.8" IPS glass, the ILI9341V's 240 × 320 mounted landscape (xiaozhi swaps X and Y).
pub const ILI9341_ES3C28P: PanelSpec = PanelSpec { name: "ILI9341V-ES3C28P", swap_xy: true, ..ILI9341_IPS };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Es3c28pWiring;
impl Wiring for Es3c28pWiring {
    /// GPIO 45 lights the panel; GPIO 1 low takes the SC8002B out of shutdown.
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { backlight: lines.average(PIN_BACKLIGHT, 0.0), audio_out_power: lines.driven(PIN_PA) == Some(false), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT | 1 << PIN_PA }
    fn load_ma(&self, r: &Rails) -> f64 { 120.0 + 90.0 * r.backlight }
}

pub fn board() -> Board {
    let (codec, touch) = (shared(Es8311::new()), shared(Ft6336u::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec).chip(ft6336u::ADDRESS, &touch);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, Some(PIN_LCD_MISO)).panel(ILI9341_ES3C28P, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("es3c28p"), Es3c28pWiring)
        .with_touch(&touch, None, 240, 320).touch_mounted(TouchMount { swap_xy: true, ..TouchMount::default() })
        .with_key("boot", PIN_BOOT).with_strip("led", PIN_LED, 1).with_ladder(PIN_BATTERY, BATTERY_VOLTS)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("es3c28p"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
