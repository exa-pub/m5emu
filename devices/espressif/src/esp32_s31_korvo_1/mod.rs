//! Espressif ESP32-S31-Korvo-1: an ESP32-S31-WROOM-3 with the ESP32-S3-LCD-EV-Board-SUB3 on top
//! (a 4.3" 800 × 480 RGB panel, ST7262, with a GT1151 touch controller), an ES8389 codec driving
//! two NS4150B amplifiers, two microphones on the codec, four keys on an ADC ladder.
//!
//! | GPIO | wired to                     | GPIO | wired to                               |
//! | ---- | ---------------------------- | ---- | -------------------------------------- |
//! | 0, 1 | I2C SDA, SCL (ES8389 0x10, GT1151 0x14) | 2, 3, 4 | I2S MCLK, BCLK, WS          |
//! | 5, 6 | I2S data to and from the ES8389 | 7 | NS4150B enable (both)                  |
//! | 40, 43, 44, 45 | RGB PCLK, DE, HSYNC, VSYNC | 8-19, 33-36 | RGB data 0-15           |
//! | 38   | the panel's DISP             | 42   | the ADC keys (SET, MODE, VOL-, VOL+)   |
//! | 61   | BOOT key                     | 37   | WS2812 LED                             |
//!
//! Pins from xiaozhi-esp32's `main/boards/espressif/esp32-s31-korvo-1/config.h`; the panel takes
//! the RGB stream as LCD_CAM sends it (the SoC hands frames to the board, not pins). The GT1151 has
//! no reset or interrupt line here, and the backlight is always on (the board code says so).
//!
//! Not modelled: the ADC keys (the S31's ADC converts but no pad voltage is modelled), the camera.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, Wiring};
use chips::audio::es8389::Es8389;
use chips::audio::ns4150b::Ns4150b;
use chips::display::dcs::Panel;
use chips::display::st7262::ST7262;
use chips::touch::gt911::{self, Gt911, Gt911At, Variant as TouchVariant};
use std::sync::OnceLock;

pub const PIN_I2C_SDA: u8 = 0;
pub const PIN_I2C_SCL: u8 = 1;
pub const PIN_I2S_OUT: u8 = 5;
pub const PIN_I2S_IN: u8 = 6;
pub const PIN_PA: u8 = 7;
pub const PIN_LED: u8 = 37;
pub const PIN_BOOT: u8 = 61;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct KorvoWiring { pa: Shared<Ns4150b> }
impl Wiring for KorvoWiring {
    /// GPIO 7 enables both amplifiers; the backlight is always on.
    fn rails(&self, lines: &Lines) -> Rails {
        let pa = lines.driven(PIN_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        Rails { backlight: 1.0, outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA }
    fn load_ma(&self, r: &Rails) -> f64 { 250.0 + 200.0 * r.backlight }
}

pub fn board() -> Board {
    let (codec, pa) = (shared(Es8389::new()), shared(Ns4150b::new()));
    // with no reset or interrupt line from the SoC, the GT1151 takes its address from how the
    // subboard straps INT at power-on: 0x14, the address the board's firmware uses (a **guess**
    // that the strap, not a reset sequence, picks it)
    let mut gt = Gt911::new(TouchVariant::Gt1151, 800, 480);
    gt.addr = gt911::ADDRESS_BACKUP;
    let (panel, touch) = (shared(Panel::new(ST7262)), shared(gt));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x10, &codec).chip(gt911::ADDRESS_BACKUP, &shared(Gt911At::new(&touch, gt911::ADDRESS_BACKUP)));
    Board::new(family().device("esp32-s31-korvo-1"), KorvoWiring { pa: pa.clone() })
        .with_display(&panel).with_touch(&touch, None, 800, 480)
        .with_key("boot", PIN_BOOT).with_strip("led", PIN_LED, 1)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa)
        .with_i2c(i2c).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-s31-korvo-1"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
