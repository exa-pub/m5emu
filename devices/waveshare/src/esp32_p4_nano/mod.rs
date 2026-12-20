//! Waveshare ESP32-P4-Nano with Waveshare's 10.1-DSI-TOUCH-A display, as xiaozhi builds for it
//! (`boards/waveshare/esp32-p4-nano`): the P4 (v3 silicon for xiaozhi's `p4x` build) with 16 MB of
//! flash and 32 MB of PSRAM, the display's 800 × 1280 JD9365 on the MIPI-DSI connector and its
//! GT911 and its backlight microcontroller (0x45) on the Nano's I2C (SDA 7, SCL 8), the ES8311 (I2S MCLK 13, BCLK 12, WS 10, DOUT 9, DIN 11;
//! the microphone on the codec's own ADC, no ES7210) and the ESP32-C6 co-processor on SDIO slot 1,
//! its enable on GPIO 54 (ESP-Hosted's default for the P4), the same core as the
//! ESP32-P4-WIFI6-Touch-LCD boards (`esp32_p4_wifi6_touch_lcd::assemble`). Not modelled: the
//! IP101 Ethernet PHY, the NS4150B's enable (GPIO 53).
use board_kit::{Board, Device, Family};
use chips::display::jd9365::JD9365_800X1280;
use std::sync::OnceLock;

pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

pub fn board() -> Board { crate::esp32_p4_wifi6_touch_lcd::assemble(family().device("esp32-p4-nano-10.1-a"), JD9365_800X1280, 800, 1280, false, true) }

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-p4-nano-10.1-a"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
