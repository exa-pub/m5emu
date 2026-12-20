//! LCKFB SZPI ESP32-C3 (立创·实战派 C3): an ESP32-C3 board (8 MB flash) with a 2.0" 240 × 320 IPS
//! ST7789 on SPI, an ES8311 codec with an NS4150B amplifier (enabled by GPIO 13) and a microphone,
//! and the BOOT key; an FT6336 touch panel, a QMI8658C and a QMC5883L the xiaozhi board code
//! leaves alone.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 3, 5 | LCD SCLK, MOSI                | 0, 1 | I2C SDA, SCL (ES8311 0x18)          |
//! | 4, 6 | LCD CS, D/C (no reset)        | 10, 8, 12 | I2S MCLK, BCLK, LRCK           |
//! | 2    | backlight (PWM, low = lit)    | 11, 7 | I2S data to and from the ES8311    |
//! | 9    | BOOT key                      | 13   | NS4150B CTRL (high = on)            |
//!
//! Pins from xiaozhi-esp32 `main/boards/lckfb/szpi-esp32c3/config.h` and its `.cc` (the ST7789 in
//! SPI mode 2, RGB order, inverted, drawn landscape with X and Y swapped and X mirrored, as on the
//! SZPI S3); the parts from the research README (LCKFB's wiki).
//!
//! Not modelled: the FT6336, QMI8658C and QMC5883L (not initialised by the board code, their
//! addresses not in it). Guesses (in the README's discrepancies): the glass's mounting is the SZPI
//! S3's, which the same swap and mirror need.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::st7789::ST7789;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_I2C_SDA: u8 = 0;
pub const PIN_I2C_SCL: u8 = 1;
pub const PIN_BACKLIGHT: u8 = 2;
pub const PIN_LCD_SCLK: u8 = 3;
pub const PIN_LCD_CS: u8 = 4;
pub const PIN_LCD_MOSI: u8 = 5;
pub const PIN_LCD_DC: u8 = 6;
pub const PIN_I2S_IN: u8 = 7;
pub const PIN_BOOT: u8 = 9;
pub const PIN_I2S_OUT: u8 = 11;
pub const PIN_PA: u8 = 13;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct SzpiC3Wiring { amp: Shared<Ns4150b> }
impl Wiring for SzpiC3Wiring {
    /// GPIO 2 low lights the panel; GPIO 13 is the amplifier's CTRL.
    fn rails(&self, lines: &Lines) -> Rails {
        self.amp.lock().unwrap().set_ctrl(lines.driven(PIN_PA) == Some(true));
        Rails { backlight: 1.0 - lines.average(PIN_BACKLIGHT, 1.0), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT | 1 << PIN_PA }
    fn load_ma(&self, r: &Rails) -> f64 { 90.0 + 80.0 * r.backlight }
}

/// The same 2.0" glass as the S3 board's: the ST7789's 240 × 320, mounted landscape.
const ST7789_SZPI: PanelSpec = PanelSpec { swap_xy: true, rows_reversed: true, ..ST7789.glass("ST7789-320x240-SZPI", 240, 320, 0, 0) };

pub fn board() -> Board {
    let (codec, amp) = (shared(Es8311::new()), shared(Ns4150b::new()));
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7789_SZPI, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("szpi-esp32c3"), SzpiC3Wiring { amp: amp.clone() })
        .with_key("boot", PIN_BOOT)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp)
        .with_i2c(I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec)).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("szpi-esp32c3"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
