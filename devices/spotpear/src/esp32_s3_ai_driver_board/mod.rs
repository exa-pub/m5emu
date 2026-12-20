//! Spotpear's ESP32-S3 AI driver board (N16R8), sold as the 1.28" round "Box" (GC9A01) and the
//! 1.54" "MUMA" (ST7789, 240 × 240) — one board, the same pins, two panels: an ES8311 codec on
//! I2S driving the speaker amplifier (enable on GPIO 46) and taking the microphone, a CST816D
//! touch panel on an I2C bus of its own (the touch SKUs), a WS2812 status LED, the BOOT key.
//!
//! | GPIO | wired to                  | GPIO | wired to                               |
//! | ---- | ------------------------- | ---- | -------------------------------------- |
//! | 4, 2 | LCD SCLK, MOSI            | 15, 14 | codec I2C SDA, SCL (ES8311 at 0x18)  |
//! | 5, 47 | LCD CS, D/C              | 16, 45, 9 | I2S MCLK, LRCK, BCLK              |
//! | 38   | LCD reset                 | 8, 10 | I2S data to and from the ES8311       |
//! | 42   | backlight (low = lit)     | 46   | amplifier enable (high = on)           |
//! | 11, 7 | touch I2C SDA, SCL (CST816D at 0x15) | 6, 12 | touch reset, interrupt      |
//! | 48   | WS2812                    | 0    | BOOT key                               |
//! | 1    | battery voltage (ADC1_CH0) | 41  | charging (high = charging)             |
//!
//! Pins from xiaozhi-esp32 `main/boards/spotpear/sp-esp32-s3-1.28-box/config.h` and
//! `sp-esp32-s3-1.54-muma/config.h` (identical but for the panel's mirroring and the MUMA's
//! charge LED on GPIO 3); the panels' set-up (GC9A01 with BGR order and inversion, ST7789 with
//! RGB order and inversion) from the two boards' `.cc` files.
//!
//! The microSD slot's pins are not published (the wiki only shows the socket); Spotpear's own
//! SD video demo (`ESP32-S3-1.28-BOX-Touch-SDvideo-250813.bin`) routes the SD host's CLK, CMD and
//! DAT0 to GPIO 17, 18 and 21 and uses one data line, and the socket is modelled so — a guess
//! from the vendor's firmware (README, known discrepancies).
//!
//! Not modelled: the battery and the charger's status line; the amplifier is not named, its
//! enable is taken as the speaker's supply.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SdPins, SpiBus, Wiring, NC};
use chips::storage::sdcard::SdCard;
use chips::audio::es8311::Es8311;
use chips::display::gc9a01::GC9A01;
use chips::display::st7789::ST7789_240X240;
use chips::display::PanelSpec;
use chips::touch::cst816::{Cst816, Variant as TouchVariant};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_LCD_MOSI: u8 = 2;
pub const PIN_LCD_SCLK: u8 = 4;
pub const PIN_LCD_CS: u8 = 5;
pub const PIN_TOUCH_RST: u8 = 6;
pub const PIN_TOUCH_SCL: u8 = 7;
pub const PIN_I2S_OUT: u8 = 8;
pub const PIN_I2S_IN: u8 = 10;
pub const PIN_TOUCH_SDA: u8 = 11;
pub const PIN_TOUCH_INT: u8 = 12;
pub const PIN_I2C_SCL: u8 = 14;
pub const PIN_I2C_SDA: u8 = 15;
pub const PIN_LCD_RST: u8 = 38;
pub const PIN_BACKLIGHT: u8 = 42;
pub const PIN_PA: u8 = 46;
pub const PIN_LCD_DC: u8 = 47;
pub const PIN_LED: u8 = 48;
/// microSD CLK, CMD, DAT0, as Spotpear's SD video demo routes the SD host (a guess: see above)
pub const SD_PINS: SdPins = SdPins { clk: 17, cmd: 18, data: [21, NC, NC, NC] };

#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Model { Box128, Muma154 }
impl Model {
    fn id(self) -> &'static str { match self { Model::Box128 => "sp-esp32-s3-1.28-box", Model::Muma154 => "sp-esp32-s3-1.54-muma" } }
    /// The Box's GC9A01 glass has its source lines reversed: xiaozhi mirrors X for it
    /// (`DISPLAY_MIRROR_X` true, MADCTL 48h with BGR) and not for the MUMA's ST7789.
    fn panel(self) -> PanelSpec { match self { Model::Box128 => PanelSpec { cols_reversed: true, ..GC9A01 }, Model::Muma154 => ST7789_240X240 } }
}

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct DriverBoardWiring;
impl Wiring for DriverBoardWiring {
    /// USB or the battery supplies the board; GPIO 42 low lights the panel (xiaozhi's
    /// DISPLAY_BACKLIGHT_OUTPUT_INVERT), GPIO 46 enables the amplifier, GPIO 38 and 6 reset
    /// the panel and the touch controller.
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { panel_reset: lines.driven(PIN_LCD_RST) == Some(false), touch_reset: lines.driven(PIN_TOUCH_RST) == Some(false),
                backlight: 1.0 - lines.average(PIN_BACKLIGHT, 1.0), audio_out_power: lines.driven(PIN_PA) == Some(true), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RST | 1 << PIN_TOUCH_RST | 1 << PIN_BACKLIGHT | 1 << PIN_PA }
    fn load_ma(&self, r: &Rails) -> f64 { 100.0 + 60.0 * r.backlight }
}

fn build(model: Model) -> Board {
    let codec = shared(Es8311::new());
    let touch = shared(Cst816::new(TouchVariant::Cst816d));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec);
    let tp = I2cBus::new(PIN_TOUCH_SDA, PIN_TOUCH_SCL).chip(0x15, &touch);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(model.panel(), PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device(model.id()), DriverBoardWiring)
        .with_touch(&touch, Some(PIN_TOUCH_INT), 240, 240)
        .with_key("boot", PIN_BOOT).with_strip("led", PIN_LED, 1)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(i2c).with_i2c(tp).with_spi(spi).with_sd_card(SD_PINS, Some(SdCard::formatted(64))).ready()
}

pub fn board_box() -> Board { build(Model::Box128) }
pub fn board_muma() -> Board { build(Model::Muma154) }

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device(Model::Box128.id()), build: Box::new(board_box) }, Device { info: family().device(Model::Muma154.id()), build: Box::new(board_muma) }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn the_backlight_is_lit_low_and_the_amplifier_enabled_high() {
        let mut lines = Lines::default();
        lines.out_enable = 1 << PIN_BACKLIGHT | 1 << PIN_PA;
        let r = DriverBoardWiring.rails(&lines);
        assert_eq!(r.backlight, 1.0);
        assert!(!r.audio_out_power);
        lines.out_level = 1 << PIN_BACKLIGHT | 1 << PIN_PA;
        let r = DriverBoardWiring.rails(&lines);
        assert_eq!(r.backlight, 0.0);
        assert!(r.audio_out_power);
    }

    #[test]
    fn the_two_models_differ_in_their_panel() {
        assert_eq!(board_box().panel().unwrap().spec().name, "GC9A01");
        assert_eq!(board_muma().panel().unwrap().spec().name, "ST7789-240x240");
    }
}
