//! Nologo Xingzhi Cube (星智 AI): one base board (ESP32-S3R8, 16 MB flash) with an INMP441 I2S
//! microphone, a MAX98357A I2S amplifier, a WS2812, BOOT and volume keys, a power key on a latch
//! and an optional ML307R 4G module, under one of three displays: a 1.54" 240 × 240 ST7789 or a
//! 0.85" 128 × 128 NV3023 on SPI, or a 0.96" 128 × 64 SSD1306 OLED on I2C.
//!
//! | GPIO | wired to                      | GPIO | wired to                              |
//! | ---- | ----------------------------- | ---- | ------------------------------------- |
//! | 9, 10 | LCD SCLK, MOSI (TFT)         | 41, 42 | OLED I2C SDA, SCL (SSD1306 0x3C)    |
//! | 14, 8 | LCD CS, D/C (TFT)            | 5, 4, 6 | microphone SCK, WS, data            |
//! | 18   | LCD reset (TFT)               | 15, 16, 7 | amplifier BCLK, LRCK, data        |
//! | 13   | backlight (PWM, high = lit)   | 0, 40, 39 | BOOT, volume up, volume down      |
//! | 21   | power latch (high = hold on)  | 38   | charger status (high = charging)      |
//! | 48   | WS2812                        | 11, 12 | ML307R: the SoC's RX, TX (UART)     |
//! | 17   | battery (ADC2_CH6)            |      |                                       |
//!
//! Pins from xiaozhi-esp32 `main/boards/nologo/xingzhi-cube-{1.54tft,0.85tft,0.96oled}-wifi/
//! config.h`, which the vendor's schematic of the base board (2025-02-08) and pinout table match
//! (see the README); the panels' set-up from the boards' `.cc`: the ST7789 in RGB order and
//! inverted; the NV3023 in BGR order, not inverted, mirrored in Y; the SSD1306 at 0x3C mirrored in
//! both axes. Every build reads the charger on GPIO 38 (`power_manager.h`) and holds GPIO 21 high.
//!
//! The ML307R sits on GPIO 12 (the SoC's TX) and 11 (its RX): `xingzhi-cube-*-ml307/config.h`
//! (`ML307_TX_PIN`, `ML307_RX_PIN`, passed as `Ml307Board(ML307_TX_PIN, ML307_RX_PIN)`). The
//! Wi-Fi builds leave those pins alone.
//!
//! Not modelled: the battery's ADC. Guesses (in the README's discrepancies): the board is taken to be on USB
//! with the charger charging, so GPIO 38 reads high and the latch does not switch it off; the
//! 0.85" glass's gate lines and colour filter run as xiaozhi's MY and BGR settings imply.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::{inmp441, max98357a, Src};
use chips::display::nv3023::NV3023;
use chips::display::ssd1306::{Oled, SSD1306};
use chips::display::st7789::ST7789_240X240;
use chips::display::PanelSpec;
use chips::radio::ml307::Ml307;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_MIC_WS: u8 = 4;
pub const PIN_MIC_SCK: u8 = 5;
pub const PIN_MIC_DATA: u8 = 6;
pub const PIN_SPK_DATA: u8 = 7;
pub const PIN_LCD_DC: u8 = 8;
pub const PIN_LCD_SCLK: u8 = 9;
pub const PIN_LCD_MOSI: u8 = 10;
pub const PIN_BACKLIGHT: u8 = 13;
pub const PIN_LCD_CS: u8 = 14;
pub const PIN_LCD_RST: u8 = 18;
pub const PIN_CHARGING: u8 = 38;
pub const PIN_VOL_DOWN: u8 = 39;
pub const PIN_VOL_UP: u8 = 40;
pub const PIN_OLED_SDA: u8 = 41;
pub const PIN_OLED_SCL: u8 = 42;
pub const PIN_LED: u8 = 48;
pub const PIN_MODEM_RX: u8 = 11;
pub const PIN_MODEM_TX: u8 = 12;

/// The 0.85" glass: its gate lines run bottom to top and its colour filter is BGR, which is why
/// xiaozhi sets MADCTL.MY and the BGR order for it with zero offsets.
pub const NV3023_085: PanelSpec = PanelSpec { name: "NV3023-0.85", rows_reversed: true, bgr_glass: true, ..NV3023 };

#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Model { Tft154, Tft085, Oled096 }
impl Model {
    fn id(self) -> &'static str { match self { Model::Tft154 => "xingzhi-cube-1.54tft", Model::Tft085 => "xingzhi-cube-0.85tft", Model::Oled096 => "xingzhi-cube-0.96oled" } }
}

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct CubeWiring;
impl Wiring for CubeWiring {
    /// GPIO 13 lights a TFT, GPIO 18 resets it.
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { panel_reset: lines.driven(PIN_LCD_RST) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RST | 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 90.0 + 50.0 * r.backlight }
    /// Guess: on USB the charger's status output says charging.
    fn inputs(&self, _: &Rails, _: Option<&PanelSpec>) -> Vec<(u8, bool)> { vec![(PIN_CHARGING, true)] }
}

fn build(model: Model) -> Board {
    let mut b = Board::new(family().device(model.id()), CubeWiring)
        .with_key("boot", PIN_BOOT).with_strip("led", PIN_LED, 1)
        .with_audio_chip_out(PIN_SPK_DATA, &shared(max98357a::new(Src::Left)))
        .with_audio_chip_in(PIN_MIC_DATA, &shared(inmp441::new(false)))
        .with_uart(PIN_MODEM_TX, PIN_MODEM_RX, &shared(Ml307::new()));
    if model != Model::Tft085 { b = b.with_key("vol+", PIN_VOL_UP).with_key("vol-", PIN_VOL_DOWN); }
    match model {
        Model::Tft154 => b.with_spi(SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7789_240X240, PIN_LCD_CS, PIN_LCD_DC)),
        Model::Tft085 => b.with_spi(SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(NV3023_085, PIN_LCD_CS, PIN_LCD_DC)),
        Model::Oled096 => {
            let oled = shared(Oled::new(SSD1306));
            b.with_display(&oled).with_i2c(I2cBus::new(PIN_OLED_SDA, PIN_OLED_SCL).chip(0x3c, &oled))
        }
    }.ready()
}

pub fn board_1_54() -> Board { build(Model::Tft154) }
pub fn board_0_85() -> Board { build(Model::Tft085) }
pub fn board_0_96() -> Board { build(Model::Oled096) }

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device(Model::Tft154.id()), build: Box::new(board_1_54) },
         Device { info: family().device(Model::Tft085.id()), build: Box::new(board_0_85) },
         Device { info: family().device(Model::Oled096.id()), build: Box::new(board_0_96) }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn three_displays_on_one_board() {
        assert_eq!(board_1_54().panel().unwrap().spec().name, "ST7789-240x240");
        assert_eq!(board_0_85().panel().unwrap().spec().name, "NV3023-0.85");
        assert!(board_0_96().panel().is_none());
    }
}
