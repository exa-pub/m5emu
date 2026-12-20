//! Alientek ATK-DNESP32S3-BOX3 (正点原子): an ESP32-S3R8 (8 MB octal PSRAM) with 16 MB of flash in a
//! box, a 2.4" 320 × 240 ST7789 on SPI, a GC0308 camera on the DVP port, and on one I2C bus an
//! ES8311 codec with an NS4150B amplifier, an ES7210, an AW9523B expander (keys, the amplifier's
//! enable, the backlight, LEDs, power rails) and the camera's SCCB; K0 (BOOT), K1, K2.
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 3, 2 | I2C SDA, SCL (ES8311 0x18, ES7210 0x40, AW9523B 0x59, GC0308 0x21) | 42 | AW9523B INT |
//! | 21, 38, 39 | I2S MCLK, BCLK, LRCK       | 40, 41 | I2S data to the ES8311, from the ES7210 |
//! | 15, 16, 17 | LCD SCLK, MOSI, MISO       | 47, 48 | LCD CS, D/C                      |
//! | 7, 8, 9, 10, 11, 12, 4, 5 | camera D0..D7 | 6, 46, 45 | camera VSYNC, HREF, PCLK     |
//! | 0    | K0 / BOOT (low = pressed)        |      |                                    |
//!
//! AW9523B (0x59): P0.0 K1 (low = pressed), P0.1 K2, P0.5 the amplifier's enable (high = on), P1.0
//! the backlight (low = lit), P1.1/P1.2 red and blue LEDs, P1.3 VDD3V3, P1.4 VBAT, P1.5 VDDA,
//! P1.6 the 2.8 V rail, P1.7 the touch panel's and camera's reset.
//!
//! Pins from xiaozhi-esp32 v2.6.0 `main/boards/alientek/atk-dnesp32s3-box3` (config.h L16-91; the
//! `.cc` L172-437: the expander driven through the TCA9555 driver — whose direction writes land
//! in the AW9523B's interrupt masks, so every pin stays an output —, the panel inverted in RGB order
//! with X and Y exchanged and X mirrored, the camera without XCLK, the backlight written 0 only).
//!
//! Guesses (README, known discrepancies): the backlight lights while P1.0 is low (the image only
//! ever writes 0 there); the camera's XCLK is not connected (the module's own oscillator); the
//! CHSC5432 touch panel and the SC7A20 the image does not use are not modelled.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::camera::gc0308::Gc0308;
use chips::display::st7789::ST7789;
use chips::display::PanelSpec;
use chips::io_expander::aw9523b::Aw9523b;
use chips::io_expander::IoExpander;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_I2C_SCL: u8 = 2;
pub const PIN_I2C_SDA: u8 = 3;
pub const PIN_LCD_SCLK: u8 = 15;
pub const PIN_LCD_MOSI: u8 = 16;
pub const PIN_LCD_MISO: u8 = 17;
pub const PIN_I2S_OUT: u8 = 40;
pub const PIN_I2S_IN: u8 = 41;
pub const PIN_LCD_CS: u8 = 47;
pub const PIN_LCD_DC: u8 = 48;
/// AW9523B pins (P1.n = 8 + n)
const IO_K1: u8 = 0;
const IO_K2: u8 = 1;
const IO_PA: u8 = 5;
const IO_LCD_BL: u8 = 8;
const IO_LED_RED: u8 = 9;
const IO_LED_BLUE: u8 = 10;

/// The ST7789's 240 × 320 mounted landscape (xiaozhi exchanges X and Y and mirrors X), as on
/// Alientek's first box.
pub const ST7789_ATK_BOX3: PanelSpec = PanelSpec { swap_xy: true, rows_reversed: true, ..ST7789.glass("ST7789-320x240-ATK-BOX3", 240, 320, 0, 0) };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Box3Wiring { io: Shared<Aw9523b>, pa: Shared<Ns4150b> }
impl Wiring for Box3Wiring {
    fn rails(&self, _: &Lines) -> Rails {
        let io = self.io.lock().unwrap();
        let pa = io.output(IO_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        let lit = |n| (io.output(n) == Some(false)) as u8 as f64;
        Rails { backlight: lit(IO_LCD_BL), outputs: vec![("speaker", pa as u8 as f64), ("red", lit(IO_LED_RED)), ("blue", lit(IO_LED_BLUE))], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 0 }
    fn load_ma(&self, r: &Rails) -> f64 { 150.0 + 80.0 * r.backlight }
}

pub fn board() -> Board {
    let (io, codec, adc, pa, camera) = (shared(Aw9523b::new()), shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()), shared(Gc0308::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec).chip(0x40, &adc).chip(0x59, &io).chip(0x21, &camera);
    let lcd = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, Some(PIN_LCD_MISO)).panel(ST7789_ATK_BOX3, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("atk-dnesp32s3-box3"), Box3Wiring { io: io.clone(), pa: pa.clone() })
        .with_key("k0", PIN_BOOT).with_expander_key("k1", &io, IO_K1).with_expander_key("k2", &io, IO_K2)
        .with_camera(&camera, None, None)
        // echo reference: xiaozhi's alientek/atk-dnesp32s3-box3/config.h sets AUDIO_INPUT_REFERENCE
        // (BoxAudioCodec takes the reference from TDM slot 1, the ES7210's MIC3); no schematic is
        // published: unverified
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_i2c(i2c).with_spi(lcd).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("atk-dnesp32s3-box3"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
