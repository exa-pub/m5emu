//! Xiaozhi AI-IoT Vietnam NVT: the DTD's wiring (see `dtd`) with a 240 × 280 ST7789 on other
//! pins: SCLK 9, MOSI 10, CS 12, D/C 46, reset 11, backlight 3 (PWM, high = lit).
//!
//! Pins from the fork's `main/boards/xiaozhi-ai-iot-vietnam-nvt/config.h` and `config.json`
//! (`CONFIG_LCD_ST7789_240X280`: SPI mode 0, RGB order, inverted, no swap or mirror, gap 20 rows;
//! the build is named `xiaozhi-ai-iot-vietnam-vnt`).
//!
//! Guesses (in the README's discrepancies): those of the DTD; the 240 × 280 glass is taken to be
//! rows 20..300 of the ST7789's RAM, the gap xiaozhi gives it.
use crate::dtd::{assemble, Lcd};
use board_kit::{Board, Device, Family};
use chips::display::st7789::ST7789;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const LCD: Lcd = Lcd { sclk: 9, mosi: 10, cs: 12, dc: 46, rst: 11, bl: 3 };

/// The 1.69" glass: 280 rows of the ST7789's 240 × 320 RAM from row 20.
pub const ST7789_NVT: PanelSpec = ST7789.glass("ST7789-240x280", 240, 280, 0, 20);

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

pub fn board() -> Board { assemble(family().device("xiaozhi-vietnam-nvt"), ST7789_NVT, LCD) }

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("xiaozhi-vietnam-nvt"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
