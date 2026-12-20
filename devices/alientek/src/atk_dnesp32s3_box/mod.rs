//! Alientek ATK-DNESP32S3-BOX (正点原子) V1.1: an ATK-MWS3S module (ESP32-S3R8, 16 MB flash) with a
//! 2.4" 320 × 240 ST7789V on an 8-bit Intel 8080 bus (the S3's LCD_CAM in i80 mode), an ES8311
//! codec with its microphone and speaker amplifier, an XL9555 IO expander (the backlight, the
//! amplifier's enable and two keys), a user LED and the BOOT key.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 40, 39, 38, 12, 11, 10, 9, 46 | LCD D0..D7 | 48, 45 | I2C SDA, SCL (ES8311 0x18, XL9555 0x20) |
//! | 42, 41 | LCD WR, RD                  | 21, 13 | I2S BCLK, WS (no MCLK)            |
//! | 1, 2 | LCD CS, D/C (no reset)        | 14, 47 | I2S data to and from the ES8311   |
//! | 0    | BOOT key (K0)                 | 4    | user LED                            |
//!
//! XL9555: P0.3 K2 and P0.4 K1 (low = pressed), P0.5 the amplifier's enable (an input at reset
//! that reads high on the ES8311 version, then driven high), P0.7 the backlight (high = lit).
//! Pins from xiaozhi-esp32 v2.6.0 `main/boards/alientek/atk-dnesp32s3-box/config.h` and
//! `atk_dnesp32s3_box.cc` (port 0 configured 0x1B, P0.5 read to tell the ES8311 version from the
//! NS4168 one, P0.5 and P0.7 then set; the ST7789 in i80 mode, RGB order, inverted, MADCTL 00h,
//! then X and Y swapped and X mirrored); the expander's keys and backlight from muse-gadget-sdk
//! `esp32/devices/atk-dnesp32s3-box.md` (at 71aef5a, found on a V1.1 unit).
//!
//! Guesses (in the README's discrepancies): P0.5 reads high at reset because the ES8311 version
//! pulls it up; the amplifier plays while P0.5 is high; the glass's mounting is what xiaozhi's
//! swap and mirror imply.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es8311::Es8311;
use chips::display::st7789::ST7789;
use chips::display::PanelSpec;
use chips::io_expander::xl9555::{self, Pca953x};
use chips::io_expander::IoExpander;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_LCD_CS: u8 = 1;
pub const PIN_LCD_DC: u8 = 2;
pub const PIN_LED: u8 = 4;
pub const PIN_I2S_OUT: u8 = 14;
pub const PIN_LCD_WR: u8 = 42;
pub const PIN_I2C_SCL: u8 = 45;
pub const PIN_I2S_IN: u8 = 47;
pub const PIN_I2C_SDA: u8 = 48;
pub const PIN_LCD_DATA: [u8; 8] = [40, 39, 38, 12, 11, 10, 9, 46];
const IO_SPK_EN: u8 = 5;
const IO_LCD_BL: u8 = 7;
const IO_KEYS: [(&str, u8); 2] = [("k2", 3), ("k1", 4)];

/// The ST7789V's 240 × 320 mounted landscape (xiaozhi swaps X and Y and mirrors X).
pub const ST7789_ATK_BOX: PanelSpec = PanelSpec { swap_xy: true, rows_reversed: true, ..ST7789.glass("ST7789V-320x240-ATK-BOX", 240, 320, 0, 0) };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct BoxWiring { io: Shared<Pca953x> }
impl Wiring for BoxWiring {
    /// The expander's P0.7 lights the panel, its P0.5 high enables the amplifier; GPIO 4 is the LED.
    fn rails(&self, lines: &Lines) -> Rails {
        let io = self.io.lock().unwrap();
        Rails { backlight: (io.output(IO_LCD_BL) == Some(true)) as u8 as f64, audio_out_power: io.output(IO_SPK_EN) == Some(true),
                outputs: vec![("led", (lines.driven(PIN_LED) == Some(false)) as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LED }
    fn load_ma(&self, r: &Rails) -> f64 { 120.0 + 80.0 * r.backlight }
}

pub fn board() -> Board {
    let (io, codec) = (shared(xl9555::new()), shared(Es8311::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec).chip(0x20, &io);
    let lcd = SpiBus::i80(PIN_LCD_WR, PIN_LCD_DATA).panel(ST7789_ATK_BOX, PIN_LCD_CS, PIN_LCD_DC);
    let mut b = Board::new(family().device("atk-dnesp32s3-box"), BoxWiring { io: io.clone() }).with_key("k0", PIN_BOOT);
    for (id, n) in IO_KEYS { b = b.with_expander_key(id, &io, n); }
    b.with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(i2c).with_spi(lcd).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("atk-dnesp32s3-box"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn p0_5_reads_high_so_xiaozhi_takes_the_es8311_version() {
        assert_ne!(xl9555::new().levels()[0] & (1 << IO_SPK_EN), 0);
    }
}
