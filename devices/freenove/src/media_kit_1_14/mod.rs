//! Freenove Media Kit for ESP32-S3 with the 1.14" media board (FNK0102A): Freenove's ESP32-S3
//! board (CB8201, ESP32-S3-WROOM-1 N16R8) under a media board with a 135 × 240 ST7789 panel on
//! SPI (its select tied low), an I2S microphone, an I2S amplifier, a five-way switch on a resistor
//! ladder, a WS2812 and the BOOT key; a DVP camera on the ESP32-S3 board.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 47, 21 | LCD SCLK, MOSI              | 3, 14, 46 | microphone SCK, WS, data        |
//! | 45   | LCD D/C (no CS, no reset)     | 42, 41, 1 | amplifier BCLK, LRCK, data      |
//! | 2    | backlight (PWM, high = lit)   | 19   | five-way switch (ADC1_CH8 ladder)   |
//! | 48   | WS2812                        | 0    | BOOT key                            |
//! | 4, 5 | camera SCCB SDA, SCL          | 15, 6, 7, 13 | camera XCLK, VSYNC, HREF, PCLK |
//! | 11, 9, 8, 10, 12, 18, 17, 16 | camera D0..D7 |  |                                  |
//!
//! Sources: Freenove's xiaozhi fork `main/boards/freenove-media-kit-1.14-lcd/config.h` and its
//! board `.cc` (ADC keys at 0, 660, 1320, 1980 and 2640 mV ± 100), the Arduino sketches of
//! `Freenove_Media_Kit_for_ESP32-S3` (`driver_button.h`: the ladder rests at 3.3 V; key 1 at 0 V
//! is Enter, keys 2 and 3 previous and next in the portrait direction, left and right in the
//! landscape one the demos use; keys 4 and 5 are taken to be down and up there).
//!
//! Guesses (in the README's discrepancies): the camera is taken to be an OV2640 (Freenove does
//! not name the sensor); the amplifier and the microphone are unnamed parts taken to play and
//! answer in the left slot; which direction of the five-way switch each ladder step is; the
//! microSD (SDMMC, 1-bit) meets the SoC's empty SD host.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring, NO_PIN};
use chips::audio::i2s_amp::{I2sAmp, Variant as AmpVariant};
use chips::audio::i2s_mic::{I2sMic, Variant as MicVariant};
use chips::audio::Src;
use chips::camera::ov2640::Ov2640;
use chips::display::st7789::ST7789;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_I2S_OUT: u8 = 1;
pub const PIN_BACKLIGHT: u8 = 2;
pub const PIN_SCCB_SDA: u8 = 4;
pub const PIN_SCCB_SCL: u8 = 5;
pub const PIN_KEYS: u8 = 19;
pub const PIN_LCD_MOSI: u8 = 21;
pub const PIN_LCD_DC: u8 = 45;
pub const PIN_I2S_IN: u8 = 46;
pub const PIN_LCD_SCLK: u8 = 47;
pub const PIN_LED: u8 = 48;

/// The 1.14" glass: 135 × 240 at (52, 40) of the ST7789's RAM (xiaozhi's offsets 40 / 53 with
/// X and Y swapped), RGB order, colours inverted as for IPS; drawn landscape as both the LVGL
/// demo (MADCTL 68h) and xiaozhi (swap XY, mirror X) draw on it, which shows RAM column 134 at
/// the top.
pub const ST7789_135X240: PanelSpec = PanelSpec { swap_xy: true, rows_reversed: true, ..ST7789.glass("ST7789-135x240", 135, 240, 52, 40) };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct MediaKitWiring;
impl Wiring for MediaKitWiring {
    /// USB or the battery supplies the board; GPIO 2 lights the panel.
    fn rails(&self, lines: &Lines) -> Rails { Rails { backlight: lines.average(PIN_BACKLIGHT, 0.0), ..Rails::default() } }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 110.0 + 40.0 * r.backlight }
}

pub fn board() -> Board {
    let camera = shared(Ov2640::new());
    let sccb = I2cBus::new(PIN_SCCB_SDA, PIN_SCCB_SCL).chip(0x30, &camera);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7789_135X240, NO_PIN, PIN_LCD_DC);
    Board::new(family().device("freenove-media-kit-1.14"), MediaKitWiring)
        .with_key("boot", PIN_BOOT)
        .with_ladder(PIN_KEYS, 3.3)
        .with_ladder_key("enter", PIN_KEYS, 0.0).with_ladder_key("left", PIN_KEYS, 0.66).with_ladder_key("right", PIN_KEYS, 1.32)
        .with_ladder_key("down", PIN_KEYS, 1.98).with_ladder_key("up", PIN_KEYS, 2.64)
        .with_strip("led", PIN_LED, 1)
        .with_audio_chip_out(PIN_I2S_OUT, &shared(I2sAmp::new(AmpVariant::Generic, Src::Left)))
        .with_audio_chip_in(PIN_I2S_IN, &shared(I2sMic::new(MicVariant::Generic, false)))
        .with_camera(&camera, None, None)
        .with_i2c(sccb).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("freenove-media-kit-1.14"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;
    use esp_soc::json::parse_json;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn the_five_way_switch_is_a_ladder_on_gpio19() {
        let mut b = board();
        assert_eq!(b.analog_levels(), vec![(PIN_KEYS, 3.3)]);
        b.host_command(&parse_json(r#"{"t":"key","name":"right","down":true}"#).unwrap()).unwrap();
        assert_eq!(b.analog_levels(), vec![(PIN_KEYS, 1.32)]);
    }
}
