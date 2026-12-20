//! Bread Compact (xiaozhi's breadboard kit) on an ESP32-S3 dev board (N16R8): an INMP441 I2S
//! microphone and a MAX98357A I2S amplifier on separate ports, the dev board's WS2812, BOOT, and one
//! of three displays: a 0.91" 128 × 32 or 0.96" 128 × 64 SSD1306 OLED on I2C (with a touch key and
//! volume keys), a 2.0" 240 × 320 ST7789 on SPI, or the ST7789 with an OV2640 camera on the DVP
//! port (the "S3 CAM" build, on other pins).
//!
//! OLED and LCD builds:
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 41, 42 | OLED SDA, SCL (0x3C)        | 5, 4, 6 | microphone SCK, WS, data         |
//! | 47, 40, 39 | OLED: touch, volume up, down | 15, 16, 7 | amplifier BCLK, LRCK, data |
//! | 21, 47 | LCD SCLK, MOSI              | 41, 40 | LCD CS, D/C                       |
//! | 45   | LCD reset                     | 42   | LCD backlight (PWM, high = lit)     |
//! | 0    | BOOT key                      | 48   | WS2812                              |
//!
//! S3 CAM build:
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 19, 20 | LCD SCLK, MOSI              | 2, 1, 42 | microphone SCK, WS, data        |
//! | 45, 47 | LCD CS, D/C                 | 40, 41, 39 | amplifier BCLK, LRCK, data    |
//! | 21, 38 | LCD reset, backlight        | 4, 5 | camera SCCB SDA, SCL                |
//! | 15, 13 | camera XCLK, PCLK           | 6, 7 | camera VSYNC, HREF                  |
//! | 11, 9, 8, 10, 12, 18, 17, 16 | camera D0..D7 | 0, 48 | BOOT, WS2812              |
//!
//! Pins from xiaozhi-esp32 `main/boards/bread-compact-wifi/config.h` (and its `config.json`: the
//! release builds the 128 × 32 and the 128 × 64 SSD1306), `bread-compact-wifi-lcd/config.h` and
//! `bread-compact-wifi-s3cam/config.h` (`CONFIG_LCD_ST7789_240X320`: SPI mode 0, RGB order,
//! inverted, no mirror); the parts from the research README (the kit's wiring guide). The ML307
//! and NT26 builds use the OLED board's pins with a 4G module on GPIO 11 and 12: the OLED boards
//! carry an ML307R there, the SoC's TX on GPIO 12 and RX on 11 (`bread-compact-ml307/config.h`
//! L52-53, passed as `DualNetworkBoard(ML307_TX_PIN, ML307_RX_PIN)`). `bread-compact-s3-nt26` is
//! the 0.91" board with an NT26K in its place, which adds its handshake lines: MRDY on GPIO 9 (the
//! SoC's output) and SRDY on GPIO 10 (`bread-compact-nt26/config.h` L55-58, passed as
//! `Nt26Board(NT26_TX_PIN, NT26_RX_PIN, NT26_DTR_PIN, NT26_RI_PIN)`).
//!
//! Not modelled: the lamp output (GPIO 18 on the OLED build). Guesses (in the
//! README's discrepancies): the S3 CAM's camera is taken to be an OV2640 (the board README's;
//! the kit is sold with others); the touch key's chip pulls its output low while touched.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::{inmp441, max98357a, Src};
use chips::camera::ov2640::Ov2640;
use chips::display::ssd1306::{Oled, SSD1306, SSD1306_128X32};
use chips::display::st7789::ST7789;
use chips::radio::ml307::Ml307;
use chips::radio::nt26::Nt26;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_LED: u8 = 48;
/// The 4G module's UART on the OLED boards: the SoC's TX and RX.
pub const PIN_MODEM_TX: u8 = 12;
pub const PIN_MODEM_RX: u8 = 11;
/// The NT26's handshake lines: MRDY (the SoC's DTR output) and SRDY (its RI input).
pub const PIN_NT26_MRDY: u8 = 9;
pub const PIN_NT26_SRDY: u8 = 10;

#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Model { Oled32, Oled64, Lcd, Cam, Oled32Nt26 }
impl Model {
    fn id(self) -> &'static str {
        match self { Model::Oled32 => "bread-compact-s3", Model::Oled64 => "bread-compact-s3-128x64", Model::Lcd => "bread-compact-s3-lcd", Model::Cam => "bread-compact-s3cam",
                     Model::Oled32Nt26 => "bread-compact-s3-nt26" }
    }
    /// (microphone data, amplifier data)
    fn audio(self) -> (u8, u8) { if self == Model::Cam { (42, 39) } else { (6, 7) } }
    /// (SCLK, MOSI, CS, D/C, reset, backlight) of the LCD builds
    fn lcd(self) -> Option<(u8, u8, u8, u8, u8, u8)> {
        match self { Model::Lcd => Some((21, 47, 41, 40, 45, 42)), Model::Cam => Some((19, 20, 45, 47, 21, 38)), _ => None }
    }
}

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct BreadWiring(Model);
impl Wiring for BreadWiring {
    /// An LCD's backlight and reset are SoC pins; an OLED has neither.
    fn rails(&self, lines: &Lines) -> Rails {
        match self.0.lcd() {
            Some((_, _, _, _, rst, bl)) => Rails { panel_reset: lines.driven(rst) == Some(false), backlight: lines.average(bl, 0.0), ..Rails::default() },
            None => Rails { backlight: 1.0, ..Rails::default() },
        }
    }
    fn watched_pins(&self) -> u64 { self.0.lcd().map_or(0, |(_, _, _, _, rst, bl)| 1 << rst | 1 << bl) }
    fn load_ma(&self, r: &Rails) -> f64 { 100.0 + 60.0 * r.backlight }
}

fn build(model: Model) -> Board {
    let (mic, spk) = model.audio();
    let b = Board::new(family().device(model.id()), BreadWiring(model))
        .with_key("boot", PIN_BOOT).with_strip("led", PIN_LED, 1)
        .with_audio_chip_out(spk, &shared(max98357a::new(Src::Left)))
        .with_audio_chip_in(mic, &shared(inmp441::new(false)));
    let panel = ST7789.glass("ST7789-240x320", 240, 320, 0, 0);
    match model {
        Model::Oled32 | Model::Oled64 | Model::Oled32Nt26 => {
            let oled = shared(Oled::new(if model == Model::Oled64 { SSD1306 } else { SSD1306_128X32 }));
            let b = b.with_key("touch", 47).with_key("vol+", 40).with_key("vol-", 39).with_display(&oled)
                .with_i2c(I2cBus::new(41, 42).chip(0x3c, &oled));
            if model == Model::Oled32Nt26 {
                b.with_uart(PIN_MODEM_TX, PIN_MODEM_RX, &shared(Nt26::new())).with_uart_line(PIN_NT26_MRDY, "mrdy", false).with_uart_line(PIN_NT26_SRDY, "srdy", true).ready()
            } else {
                b.with_uart(PIN_MODEM_TX, PIN_MODEM_RX, &shared(Ml307::new())).ready()
            }
        }
        Model::Lcd => b.with_spi(SpiBus::new(21, 47, None).panel(panel, 41, 40)).ready(),
        Model::Cam => {
            let camera = shared(Ov2640::new());
            b.with_spi(SpiBus::new(19, 20, None).panel(panel, 45, 47)).with_camera(&camera, None, None)
                .with_i2c(I2cBus::new(4, 5).chip(0x30, &camera)).ready()
        }
    }
}

pub fn board_oled32() -> Board { build(Model::Oled32) }
pub fn board_oled64() -> Board { build(Model::Oled64) }
pub fn board_lcd() -> Board { build(Model::Lcd) }
pub fn board_cam() -> Board { build(Model::Cam) }
pub fn board_nt26() -> Board { build(Model::Oled32Nt26) }

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device(Model::Oled32.id()), build: Box::new(board_oled32) }, Device { info: family().device(Model::Oled64.id()), build: Box::new(board_oled64) },
         Device { info: family().device(Model::Lcd.id()), build: Box::new(board_lcd) }, Device { info: family().device(Model::Cam.id()), build: Box::new(board_cam) },
         Device { info: family().device(Model::Oled32Nt26.id()), build: Box::new(board_nt26) }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
