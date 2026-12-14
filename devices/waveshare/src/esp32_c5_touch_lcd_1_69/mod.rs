//! Waveshare ESP32-C5-Touch-LCD-1.69: an ESP32-C5HR8 (8 MB PSRAM in the package) with 16 MB of
//! flash, a 240 × 280 ST7789V2 IPS panel on SPI2, a BOOT key, and on one I2C bus a CST816T touch
//! controller, an ES8311 codec, a TCA9554 IO expander (amplifier enable, touch reset), a
//! BQ27220 fuel gauge, a PCF85063A clock and a QMI8658 IMU.
//!
//! | GPIO | wired to          | GPIO | wired to                      |
//! | ---- | ----------------- | ---- | ----------------------------- |
//! | 0, 1, 3, 2, 10 | I2S MCLK, BCLK, WS, in, out (ES8311) | 23 | LCD SCK |
//! | 5    | touch interrupt   | 24   | LCD D/C                       |
//! | 7    | LCD MOSI          | 26   | backlight (high = lit)        |
//! | 8, 9 | I2C SDA, SCL      | 27   | LCD CS                        |
//! | 28   | BOOT key (low = pressed) |  |                             |
//!
//! Pins from xiaozhi-esp32's board configuration (`main/boards/waveshare/esp32-c5-touch-lcd-1.69/config.h`).
//! The panel has no reset line of its own. Only the panel and the key are modelled: the I2C
//! chips are not in the chips crate yet, so nothing answers on the bus (a known discrepancy).
use board_kit::{Board, Device, Family, Lines, Rails, SpiBus, Wiring};
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_MOSI: u8 = 7;
pub const PIN_SCLK: u8 = 23;
pub const PIN_LCD_DC: u8 = 24;
pub const PIN_BACKLIGHT: u8 = 26;
pub const PIN_LCD_CS: u8 = 27;
pub const PIN_BOOT: u8 = 28;

/// The ST7789V2 behind a 240 × 280 glass: rows 20..300 of its 240 × 320 RAM (xiaozhi's
/// `DISPLAY_OFFSET_Y` 0x14). IPS, driven with inversion on and RGB order.
pub const ST7789V2_240X280: PanelSpec = PanelSpec { name: "ST7789V2", mem_width: 240, mem_height: 320, x_offset: 0, y_offset: 20, width: 240, height: 280,
                                                    id: [0x85, 0x85, 0x52], bgr_glass: false, ips: true, ext_readback: false, upside_down: false };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

struct C5Lcd169Wiring;
impl Wiring for C5Lcd169Wiring {
    /// USB powers the board; the backlight follows GPIO 26 (PWM from LEDC in the firmware).
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { powered: true, panel_power: true, backlight: lines.average(PIN_BACKLIGHT, 0.0), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 90.0 + 40.0 * r.backlight }
}

pub fn board() -> Board {
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, None).panel(ST7789V2_240X280, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("esp32-c5-touch-lcd-1.69"), C5Lcd169Wiring).with_spi(spi).with_key("boot", PIN_BOOT).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-c5-touch-lcd-1.69"), build: board }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn the_backlight_follows_gpio26() {
        let mut lines = Lines::default();
        assert_eq!(C5Lcd169Wiring.rails(&lines).backlight, 0.0);
        lines.out_enable = 1 << PIN_BACKLIGHT; lines.out_level = 1 << PIN_BACKLIGHT;
        assert_eq!(C5Lcd169Wiring.rails(&lines).backlight, 1.0);
    }
}
