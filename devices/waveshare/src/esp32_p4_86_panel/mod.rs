//! Waveshare ESP32-P4 86 Panel (ESP32-P4-86-Panel-ETH-2RO): the 4B's main board (its schematic and
//! demos are shared, `README.md`) in an 86-type wall box: the P4 (v1.x silicon for the 4B's factory
//! image, whose bootloader accepts chip revisions 1.00-1.99), the 4" 720 × 720 ST7703 on MIPI-DSI,
//! the GT911, the ES8311 and ES7210, and the ESP32-C6 co-processor on SDIO slot 1 with its enable on
//! GPIO 54; the bottom board adds two relays (GPIO 32 and 46), RS485 and Ethernet, which are not
//! modelled. The parts on pins are the 4B's (`esp32_p4_wifi6_touch_lcd::assemble`).
use board_kit::{Board, Device, Family};
use chips::display::st7703::ST7703_720X720;
use std::sync::OnceLock;

pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

pub fn board() -> Board { crate::esp32_p4_wifi6_touch_lcd::assemble(family().device("esp32-p4-86-panel"), ST7703_720X720, 720, 720, true, false) }

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-p4-86-panel"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
