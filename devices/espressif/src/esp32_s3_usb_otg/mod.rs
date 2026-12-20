//! Espressif ESP32-S3-USB-OTG: an ESP32-S3-MINI-1-N8 on a USB stick with a USB-A device plug, a
//! USB-A host socket behind a switch, a 1.3" 240 × 240 ST7789 on SPI, a microSD slot (SD or SPI
//! mode), four keys, two LEDs, a USB-UART bridge and a Li-ion charger.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 6, 7 | LCD SCLK, MOSI                | 36, 35, 37, 38, 33, 34 | SD CLK, CMD, D0..D3 |
//! | 5, 4 | LCD CS, D/C                   | 0, 10, 11, 14 | OK (BOOT), UP+, DW-, MENU  |
//! | 8    | LCD reset                     | 15, 16 | green, yellow LED (high = lit)     |
//! | 9    | backlight (high = lit)        | 18   | USB switch (high = host port)       |
//! | 2    | battery (ADC1_CH1, half the cell) | 1 | host VBUS (ADC1_CH0, VBUS / 3.7)    |
//! | 17, 12, 13 | host power limit, device VBUS, battery boost enables (high = on) | 21 | host over-current |
//!
//! Pins from esp-bsp `bsp/esp32_s3_usb_otg/include/bsp/esp32_s3_usb_otg.h` and `display.h` (the
//! ST7789 240 × 240, RGB order, inverted: `esp32_s3_usb_otg.c`).
//!
//! Not modelled: the USB-A host port (nothing is plugged into it), the switch, the host-side VBUS
//! reading, the charger; the board sits on USB with the battery at its pad.
use board_kit::{Board, Device, Family, Lines, Rails, SdPins, SpiBus, Wiring};
use chips::display::st7789::ST7789_240X240;
use chips::storage::sdcard::SdCard;
use std::sync::OnceLock;

pub const PIN_OK: u8 = 0;
pub const PIN_BATTERY: u8 = 2;
pub const PIN_LCD_DC: u8 = 4;
pub const PIN_LCD_CS: u8 = 5;
pub const PIN_LCD_SCLK: u8 = 6;
pub const PIN_LCD_MOSI: u8 = 7;
pub const PIN_LCD_RST: u8 = 8;
pub const PIN_BACKLIGHT: u8 = 9;
pub const PIN_UP: u8 = 10;
pub const PIN_DOWN: u8 = 11;
pub const PIN_MENU: u8 = 14;
pub const PIN_LED_GREEN: u8 = 15;
pub const PIN_LED_YELLOW: u8 = 16;
/// the slot in SD mode (BSP_SD_*)
pub const SD_PINS: SdPins = SdPins { clk: 36, cmd: 35, data: [37, 38, 33, 34] };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct OtgWiring;
impl Wiring for OtgWiring {
    /// GPIO 9 lights the panel, GPIO 8 resets it; the LEDs light with their pins high.
    fn rails(&self, lines: &Lines) -> Rails {
        let on = |p: u8| (lines.driven(p) == Some(true)) as u8 as f64;
        Rails { panel_reset: lines.driven(PIN_LCD_RST) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0),
                outputs: vec![("green", on(PIN_LED_GREEN)), ("yellow", on(PIN_LED_YELLOW))], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { [PIN_LCD_RST, PIN_BACKLIGHT, PIN_LED_GREEN, PIN_LED_YELLOW].iter().fold(0, |m, &p| m | 1 << p) }
    fn load_ma(&self, r: &Rails) -> f64 { 80.0 + 40.0 * r.backlight }
}

pub fn board() -> Board {
    Board::new(family().device("esp32-s3-usb-otg"), OtgWiring)
        .with_key("ok", PIN_OK).with_key("up", PIN_UP).with_key("down", PIN_DOWN).with_key("menu", PIN_MENU)
        .with_battery_divider(PIN_BATTERY, 0.5)
        .with_spi(SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7789_240X240, PIN_LCD_CS, PIN_LCD_DC))
        .with_sd_card(SD_PINS, Some(SdCard::formatted(64)))
        .ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-s3-usb-otg"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
