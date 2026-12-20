//! Alientek ATK-DNESP32S3 (正点原子) development board: an ATK-MWS3S module (ESP32-S3R8, 16 MB
//! flash) with an ES8388 codec driving an MD8002A amplifier and taking an electret microphone, an
//! XL9555 IO expander (keys, the LCD's backlight and the camera's power-down and reset), a user LED
//! and the BOOT key, and two plug-in modules: the ATK-MD0240 2.4" 320 × 240 ST7789V on SPI and an
//! OV2640 camera on the DVP port.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 12, 11 | LCD SCLK, MOSI              | 41, 42 | I2C SDA, SCL (ES8388 0x10, XL9555 0x20) |
//! | 21, 40 | LCD CS, D/C                 | 3, 46, 9 | I2S MCLK, BCLK, LRCK            |
//! | 39, 38 | camera SCCB SDA, SCL        | 10, 14 | I2S data to and from the ES8388   |
//! | 45, 47, 48 | camera PCLK, VSYNC, HREF | 4, 5, 6, 7, 15, 16, 17, 18 | camera D0..D7 |
//! | 0    | BOOT key                      | 1    | user LED (high = lit)               |
//!
//! XL9555: P0.2 the amplifier's enable (low = on), P0.4 and P0.5 the camera's PWDN and RESET,
//! P1.0 the LCD's backlight, P1.4..P1.7 KEY3..KEY0 (low = pressed). Pins from xiaozhi-esp32
//! `main/boards/alientek/atk-dnesp32s3/config.h` and `atk_dnesp32s3.cc` (the expander's port 0
//! bits 0..1 and port 1 bits 4..7 inputs; P1.0 driven high and P0.2 low with the panel; the camera
//! powered by P0.4 low and taken out of reset by P0.5; the ST7789 in SPI mode 0, RGB order,
//! inverted, drawn landscape with X and Y swapped and X mirrored; the camera through esp_video
//! with its own SCCB bus); the parts from the research README (Alientek's guide and schematic).
//!
//! Guesses (in the README's discrepancies): what P0.2 and the keys on port 1 are is taken from
//! Alientek's BSP, not the xiaozhi code; the camera's XCLK has no pin (the module has its own
//! oscillator); the glass's mounting is what xiaozhi's swap and mirror imply.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es8388::{Es8388, Output};
use chips::camera::ov2640::Ov2640;
use chips::display::st7789::ST7789;
use chips::display::PanelSpec;
use chips::io_expander::xl9555::{self, Pca953x};
use chips::io_expander::IoExpander;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_LED: u8 = 1;
pub const PIN_I2S_OUT: u8 = 10;
pub const PIN_LCD_MOSI: u8 = 11;
pub const PIN_LCD_SCLK: u8 = 12;
pub const PIN_I2S_IN: u8 = 14;
pub const PIN_LCD_CS: u8 = 21;
pub const PIN_SCCB_SCL: u8 = 38;
pub const PIN_SCCB_SDA: u8 = 39;
pub const PIN_LCD_DC: u8 = 40;
pub const PIN_I2C_SDA: u8 = 41;
pub const PIN_I2C_SCL: u8 = 42;
const IO_SPK_EN: u8 = 2;
const IO_OV_PWDN: u8 = 4;
const IO_OV_RESET: u8 = 5;
const IO_LCD_BL: u8 = 8;
const IO_KEYS: [(&str, u8); 4] = [("key3", 12), ("key2", 13), ("key1", 14), ("key0", 15)];

/// The ATK-MD0240 glass: the ST7789V's 240 × 320 mounted landscape (xiaozhi swaps X and Y, mirrors X).
pub const ST7789_MD0240: PanelSpec = PanelSpec { swap_xy: true, rows_reversed: true, ..ST7789.glass("ST7789V-320x240-MD0240", 240, 320, 0, 0) };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct DevWiring { io: Shared<Pca953x> }
impl Wiring for DevWiring {
    /// The expander's P1.0 lights the panel, its P0.2 low enables the amplifier; GPIO 1 is the LED.
    fn rails(&self, lines: &Lines) -> Rails {
        let io = self.io.lock().unwrap();
        Rails { backlight: (io.output(IO_LCD_BL) == Some(true)) as u8 as f64, audio_out_power: io.output(IO_SPK_EN) == Some(false),
                outputs: vec![("led", (lines.driven(PIN_LED) == Some(true)) as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LED }
    fn load_ma(&self, r: &Rails) -> f64 { 150.0 + 80.0 * r.backlight }
    /// The camera's PWDN and RESET are the expander's P0.4 and P0.5 (inputs at power-on: pulled up).
    fn camera_lines(&self, _: &Rails) -> Option<(bool, bool)> {
        let io = self.io.lock().unwrap();
        Some((io.output(IO_OV_PWDN) != Some(false), io.output(IO_OV_RESET) == Some(false)))
    }
}

pub fn board() -> Board {
    let (io, codec, camera) = (shared(xl9555::new()), shared(Es8388::new(Output::Out1)), shared(Ov2640::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x10, &codec).chip(0x20, &io);
    let sccb = I2cBus::new(PIN_SCCB_SDA, PIN_SCCB_SCL).chip(0x30, &camera);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7789_MD0240, PIN_LCD_CS, PIN_LCD_DC);
    let mut b = Board::new(family().device("atk-dnesp32s3"), DevWiring { io: io.clone() }).with_key("boot", PIN_BOOT);
    for (id, n) in IO_KEYS { b = b.with_expander_key(id, &io, n); }
    b.with_camera(&camera, None, None)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(i2c).with_i2c(sccb).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("atk-dnesp32s3"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
