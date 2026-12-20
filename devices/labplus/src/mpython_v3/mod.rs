//! Labplus mPython V3 (掌控板 3.0): an ESP32-S3 with 16 MB of GD25Q128 flash and an
//! ESP-PSRAM64H (8 MB, quad), a 1.47" 320 × 172 IPS LCD (a JD9853 the firmware drives with the
//! ST7789 driver) on SPI, an ES8388 codec into an NS4152 amplifier (always on) with two electret
//! microphones, a QMI8658 IMU, an MMC5603NJ magnetometer and an LTR-308ALS light sensor on the
//! codec's I2C bus, three WS2812B, keys A and B.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 44, 43 | I2C SDA, SCL (ES8388 0x10, QMI8658 0x6B) | 39, 41, 42 | I2S MCLK, BCLK, LRCK |
//! | 36, 37 | LCD SCK, SDA                | 38, 40 | I2S data to and from the ES8388   |
//! | 34, 35 | LCD CS, D/C (RS)            | 33   | LCD backlight (an S8050: high = lit)|
//! | 0, 46 | keys A, B (low = pressed)    | 8    | WS2812B × 3                         |
//! | 45   | QMI8658 INT1                  | 21   | buzzer (into the amplifier)         |
//!
//! Pins and parts from Labplus's schematic (掌控板V3原理图.pdf, V1.0 2025-03-01, sheets 2-6:
//! the ESP-PSRAM64H, the QMI8658A with AD0 grounded, the ES8388 with CE grounded through 100k,
//! LOUT1 and LOUT2 into the NS4152's inputs, the LCD's RST held by an RC, the backlight's S8050)
//! and its IO table (1_3_IO), which agree with xiaozhi's `labplus/mpython-v3/config.h`; the glass's
//! mounting is what xiaozhi's swap and mirrors imply (`DISPLAY_SWAP_XY`, `MIRROR_X`, `MIRROR_Y`,
//! `OFFSET_Y 34`).
//!
//! Not modelled: the MMC5603NJ and the LTR-308ALS (no model; no firmware here reads them), the
//! touch pads P Y T H O N (GPIO 9..14), the sound trigger (GPIO 6), the buzzer. Guesses (in the
//! README's discrepancies): QMI8658's address from SensorLib's naming of AD0 low as 0x6B.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::es8388::{Es8388, Output};
use chips::display::jd9853::JD9853;
use chips::display::PanelSpec;
use chips::motion::qmi8658::Qmi8658;
use std::sync::OnceLock;

pub const PIN_KEY_A: u8 = 0;
pub const PIN_LEDS: u8 = 8;
pub const PIN_BACKLIGHT: u8 = 33;
pub const PIN_LCD_CS: u8 = 34;
pub const PIN_LCD_DC: u8 = 35;
pub const PIN_LCD_SCLK: u8 = 36;
pub const PIN_LCD_MOSI: u8 = 37;
pub const PIN_I2S_OUT: u8 = 38;
pub const PIN_I2S_IN: u8 = 40;
pub const PIN_I2C_SCL: u8 = 43;
pub const PIN_I2C_SDA: u8 = 44;
pub const PIN_KEY_B: u8 = 46;

/// The 1.47" glass: 172 columns of the JD9853's 240 × 320 RAM from column 34, mounted landscape and
/// half a turn (xiaozhi mirrors both axes as well as swapping them); true colours without INVON,
/// which xiaozhi leaves off (`esp_lcd_panel_invert_color(panel, false)`), as on the JD9853 glass of
/// the Chain Captain.
pub const JD9853_MPYTHON: PanelSpec = PanelSpec { swap_xy: true, upside_down: true, ..JD9853.glass("JD9853-320x172", 172, 320, 34, 0) };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

/// The backlight is an SoC pin through a transistor (high = lit); the amplifier has no enable.
#[derive(emu_snap::Snap)]
pub(crate) struct LabplusWiring { pub backlight: u8 }
impl Wiring for LabplusWiring {
    fn rails(&self, lines: &Lines) -> Rails { Rails { backlight: lines.average(self.backlight, 0.0), ..Rails::default() } }
    fn watched_pins(&self) -> u64 { 1 << self.backlight }
    fn load_ma(&self, r: &Rails) -> f64 { 120.0 + 40.0 * r.backlight }
}

pub fn board() -> Board {
    let (codec, imu) = (shared(Es8388::new(Output::Out1)), shared(Qmi8658::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x10, &codec).chip(0x6b, &imu);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(JD9853_MPYTHON, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("mpython-v3"), LabplusWiring { backlight: PIN_BACKLIGHT })
        .with_key("a", PIN_KEY_A).with_key("b", PIN_KEY_B).with_strip("rgb", PIN_LEDS, 3).with_imu(&imu)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("mpython-v3"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
