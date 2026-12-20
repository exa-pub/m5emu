//! Freenove Media Kit 3.5" (FNK0102B): the Freenove CB8201 core board (an ESP32-S3-WROOM-1, 16 MB
//! flash, 8 MB octal PSRAM) on a media board with a 3.5" 320 × 480 ST7796 on SPI, a PCM510x DAC
//! with a stereo amplifier, two I2S MEMS microphones, a camera on the DVP port, five WS2812s, a
//! five-way switch on an ADC ladder, BOOT and a microSD slot (SDMMC).
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 47, 21 | LCD SCLK, MOSI (no CS)         | 45, 20 | LCD D/C, reset (low; also the battery's ADC) |
//! | 2    | backlight (high = lit)           | 48   | WS2812 (1 on the core board, 4 on the media board) |
//! | 42, 41, 1 | DAC BCK, LRCK, data         | 3, 14, 46 | microphones SCK, WS, data (left and right) |
//! | 19   | five-way switch (ADC ladder)     | 0    | BOOT key (low = pressed)           |
//! | 15, 4, 5 | camera XCLK, SIOD, SIOC      | 11, 9, 8, 10, 12, 18, 17, 16 | camera D0..D7 |
//! | 6, 7, 13 | camera VSYNC, HREF, PCLK     | 39, 38, 40 | microSD CLK, CMD, D0 (SDMMC)  |
//!
//! Pins from Freenove's media-board schematic (`Schematic_diagram/SCH_for_Media_Board_3.5inch.pdf`:
//! the ST7796, its reset on GPIO20 shared with the battery divider, the backlight's MOSFET, the
//! PCM510x with XSMT pulled high, the ladder 0 / 0.66 / 1.32 / 1.98 / 2.64 V under a 1 MΩ
//! pull-up), its TFT_eSPI set-up `FNK0102B_3.5_320x480_ST7796.h` (L59, L116, L132-133, L212-216:
//! no CS, inversion on) and its sketches (`Sketch_19`: the microphones; `camera_pins.h` L251-269:
//! the ESP32-S3-EYE camera map, which the 1.14" kit shares).
//!
//! Guesses (README, known discrepancies): the camera's sensor (the LVGL image detects an OV2640,
//! OV3660, OV5640 or GC2145; an OV2640 is modelled, as on the 1.14" kit); the DAC as a generic I2S
//! part; the battery is not modelled. The microSD socket is wired for SD mode with one data line
//! (CLK 39, CMD 38, D0 40 in the schematic).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SdPins, SpiBus, Wiring, NC, NO_PIN};
use chips::storage::sdcard::SdCard;
use chips::audio::i2s_mic::{I2sMic, Variant as MicVariant};
use chips::camera::ov2640::Ov2640;
use chips::display::st7796::ST7796;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
/// microSD CLK, CMD, D0
pub const SD_PINS: SdPins = SdPins { clk: 39, cmd: 38, data: [40, NC, NC, NC] };
pub const PIN_I2S_OUT: u8 = 1;
pub const PIN_BACKLIGHT: u8 = 2;
pub const PIN_SCCB_SDA: u8 = 4;
pub const PIN_SCCB_SCL: u8 = 5;
pub const PIN_KEYS: u8 = 19;
pub const PIN_LCD_RESET: u8 = 20;
pub const PIN_LCD_MOSI: u8 = 21;
pub const PIN_LCD_DC: u8 = 45;
pub const PIN_I2S_IN: u8 = 46;
pub const PIN_LCD_SCLK: u8 = 47;
pub const PIN_LED: u8 = 48;

/// The 3.5" IPS glass in front of the ST7796 (TFT_eSPI inverts it).
pub const ST7796_FNK0102B: PanelSpec = PanelSpec { name: "ST7796-FNK0102B", ips: true, ..ST7796 };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct MediaKit35Wiring;
impl Wiring for MediaKit35Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT | 1 << PIN_LCD_RESET }
    fn load_ma(&self, r: &Rails) -> f64 { 140.0 + 100.0 * r.backlight }
}

pub fn board() -> Board {
    let camera = shared(Ov2640::new());
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7796_FNK0102B, NO_PIN, PIN_LCD_DC);
    Board::new(family().device("freenove-media-kit-3.5"), MediaKit35Wiring)
        .with_key("boot", PIN_BOOT)
        .with_ladder(PIN_KEYS, 3.3)
        .with_ladder_key("enter", PIN_KEYS, 0.0).with_ladder_key("left", PIN_KEYS, 0.66).with_ladder_key("right", PIN_KEYS, 1.32)
        .with_ladder_key("down", PIN_KEYS, 1.98).with_ladder_key("up", PIN_KEYS, 2.64)
        .with_strip("led", PIN_LED, 5)
        .with_audio_chip_out(PIN_I2S_OUT, &shared(chips::audio::pcm5102a::new()))
        .with_audio_chip_in(PIN_I2S_IN, &shared(I2sMic::new(MicVariant::Generic, false)))
        .with_camera(&camera, None, None)
        .with_i2c(I2cBus::new(PIN_SCCB_SDA, PIN_SCCB_SCL).chip(0x30, &camera)).with_spi(spi).with_sd_card(SD_PINS, Some(SdCard::formatted(64))).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("freenove-media-kit-3.5"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
