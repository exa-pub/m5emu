//! M5Stack StampS3: an ESP32-S3FN8 (8 MB flash in the package, no PSRAM) module with a key on G0
//! and a WS2812B-2020 RGB LED on G21 (schematic `Sch_M5StampS3_v0.2`, M5Unified
//! `_pin_table_other0`), its free pins brought out to 2.54 mm and 1.27 mm pads and a 0.5 mm FPC
//! for a display. A board around it is another device (the Dial, the Cardputer).
use board_kit::{AlwaysOn, Board, Device, Family};
use std::sync::OnceLock;

pub const PIN_KEY: u8 = 0;
pub const PIN_LED: u8 = 21;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

pub fn board() -> Board {
    Board::new(family().device("stamps3"), AlwaysOn).with_key("G0", PIN_KEY).with_strip("led", PIN_LED, 1).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("stamps3"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
