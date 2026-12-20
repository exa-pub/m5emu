//! RYMCU BigSmart: an open AI desk box on the LCKFB SZPI layout. An ESP32-S3-WROOM-1-N16R8 with a
//! 2.8" 320 × 240 ST7789 on SPI and a GT911 touch panel, an ES8311 codec with an NS4150B amplifier
//! and an ES7210 ADC with two microphones, a GC0308 camera on the DVP port, a QMI8658 IMU, and a
//! PCA9557 IO expander that selects the LCD, enables the amplifier and powers the camera; BOOT and
//! a user key.
//!
//! | GPIO | wired to                      | GPIO | wired to                              |
//! | ---- | ----------------------------- | ---- | ------------------------------------- |
//! | 41, 40 | LCD SCLK, MOSI              | 1, 2 | I2C SDA, SCL (PCA9557 0x19, ES8311 0x18, ES7210 0x41, GT911 0x5D, QMI8658 0x6A, GC0308 0x21) |
//! | 39   | LCD D/C (CS: PCA9557 P0)      | 38, 14, 13 | I2S MCLK, BCLK, LRCK            |
//! | 42   | backlight (PWM, low = lit)    | 45, 12 | I2S data to the ES8311, from the ES7210 |
//! | 5, 7 | camera XCLK, PCLK             | 44, 46 | camera VSYNC, HREF                 |
//! | 16, 18, 8, 17, 15, 6, 4, 9 | camera D0..D7 | 0, 10 | BOOT, user key              |
//! | 3    | charger status                | 11   | battery (ADC)                         |
//! | 47, 48 | microSD CLK, CMD            | 21   | microSD DAT0 (one data line)          |
//!
//! The PCA9557: P0 the LCD's select, P1 the NS4150B's CTRL, P2 the camera's PWDN. Pins and parts
//! from xiaozhi-esp32 `main/boards/rymcu/bigsmart/config.h`, its README (the parts) and
//! `rymcu_bigsmart_board.cc` (as the SZPI board: the expander's outputs, the ST7789 in SPI mode 2,
//! RGB order, inverted, drawn landscape with X and Y swapped and X mirrored; the GT911 read with X
//! and Y swapped and X mirrored), and the research README (RYMCU's open hardware documents). The
//! microSD socket from the schematic (`hardware/mainboard/rymcu-bigsmart-mainboard-v4.0.pdf`,
//! page 2, "SD CARD"): CLK, CMD and DAT0 reach the SoC, DAT1 is open and DAT2 and CD/DAT3 are
//! only pulled up, so the card is used in SD mode with one data line.
//!
//! Not modelled: the WS2812B on GPIO 43 (it shares U0TXD, and the board code leaves it alone),
//! the charger status and battery ADC (the board code does not read them), the power key's
//! STC8G1K08A. Guesses (in the README's discrepancies): the QMI8658's address
//! (0x6A, as on the SZPI board); the glass's mounting is what xiaozhi's swap and mirror imply.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SdPins, Shared, SpiBus, TouchMount, Wiring, EXT_PIN, NC};
use chips::storage::sdcard::SdCard;
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::camera::gc0308::Gc0308;
use chips::display::st7789::ST7789;
use chips::display::PanelSpec;
use chips::io_expander::pca9557::{self, Pca953x};
use chips::io_expander::IoExpander;
use chips::motion::qmi8658::Qmi8658;
use chips::touch::gt911::{Gt911, Gt911At, Variant as TouchVariant};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_I2C_SDA: u8 = 1;
pub const PIN_I2C_SCL: u8 = 2;
/// microSD CLK, CMD, DAT0; DAT1..3 do not reach the SoC
pub const SD_PINS: SdPins = SdPins { clk: 47, cmd: 48, data: [21, NC, NC, NC] };
pub const PIN_USER: u8 = 10;
pub const PIN_I2S_IN: u8 = 12;
pub const PIN_LCD_DC: u8 = 39;
pub const PIN_LCD_MOSI: u8 = 40;
pub const PIN_LCD_SCLK: u8 = 41;
pub const PIN_BACKLIGHT: u8 = 42;
pub const PIN_I2S_OUT: u8 = 45;
const IO_LCD_CS: u8 = 0;
const IO_PA: u8 = 1;
const IO_CAMERA_PWDN: u8 = 2;
/// The LCD's select as the SPI bus sees it: the expander's P0.
const LCD_CS: u8 = EXT_PIN + IO_LCD_CS;

/// The 2.8" glass: the ST7789's 240 × 320 mounted landscape (xiaozhi swaps X and Y and mirrors X).
pub const ST7789_BIGSMART: PanelSpec = PanelSpec { swap_xy: true, rows_reversed: true, ..ST7789.glass("ST7789-320x240-BigSmart", 240, 320, 0, 0) };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct BigSmartWiring { io: Shared<Pca953x>, amp: Shared<Ns4150b> }
impl Wiring for BigSmartWiring {
    /// GPIO 42 low lights the panel; the expander's P1 is the amplifier's CTRL.
    fn rails(&self, lines: &Lines) -> Rails {
        let pa = self.io.lock().unwrap().output(IO_PA) == Some(true);
        self.amp.lock().unwrap().set_ctrl(pa);
        Rails { backlight: 1.0 - lines.average(PIN_BACKLIGHT, 1.0), outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 140.0 + 90.0 * r.backlight }
    /// The camera's PWDN is the expander's P2 (high while it is an input: its pull-up).
    fn camera_lines(&self, _: &Rails) -> Option<(bool, bool)> { Some((self.io.lock().unwrap().output(IO_CAMERA_PWDN) != Some(false), false)) }
    /// The LCD's select is the expander's P0.
    fn ext_lines(&self) -> Vec<(u8, bool)> { vec![(LCD_CS, self.io.lock().unwrap().output(IO_LCD_CS) != Some(false))] }
}

pub fn board() -> Board {
    let (io, codec, adc, amp) = (shared(pca9557::new()), shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()));
    let (touch, imu, camera) = (shared(Gt911::new(TouchVariant::Gt911, 240, 320)), shared(Qmi8658::new()), shared(Gc0308::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x19, &io).chip(0x18, &codec).chip(0x41, &adc)
        .chip(0x5d, &shared(Gt911At::new(&touch, 0x5d))).chip(0x6a, &imu).chip(0x21, &camera);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7789_BIGSMART, LCD_CS, PIN_LCD_DC);
    Board::new(family().device("rymcu-bigsmart"), BigSmartWiring { io, amp: amp.clone() })
        .with_touch(&touch, None, 240, 320).touch_mounted(TouchMount { swap_xy: true, mirror_x: true, mirror_y: false })
        .with_imu(&imu).with_camera(&camera, None, None).with_key("boot", PIN_BOOT).with_key("user", PIN_USER)
        // echo reference: the ES8311's OUTP through R34 (0 Ω) into ADC_MIC3P (rymcu-bigsmart-
        // mainboard v4.0 schematic, sheets 4 and 5)
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_i2c(i2c).with_spi(spi).with_sd_card(SD_PINS, Some(SdCard::formatted(64))).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("rymcu-bigsmart"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
