//! Waveshare ESP32-S3-CAM-OVxxxx: an ESP32-S3R8 (8 MB octal PSRAM) with 16 MB of flash on a 37 mm
//! square board, a camera (an OV5640 in the -OV5640 kit) on the DVP port with its SCCB on the main
//! I2C bus, an ES8311 codec with an NS4150B amplifier, an ES7210 with a microphone, a CH32V003
//! running Waveshare's expander firmware (resets, the camera's PWDN, the amplifier, the battery
//! latch, an LED, the backlight's PWM), BOOT and PWR, a microSD slot (SDMMC); an LCD module of
//! 1.83", 2", 2.8" or 3.5" plugs onto its SPI header.
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 8, 7 | I2C SDA, SCL (CH32V003 0x24, ES8311 0x18, ES7210 0x40, OV5640 0x3C; the LCD's touch panel) | 9 | touch INT |
//! | 5, 1 | LCD SCLK, MOSI                   | 6, 3 | LCD CS, D/C                        |
//! | 10, 11, 12 | I2S MCLK, BCLK, LRCK       | 14, 13 | I2S data to the ES8311, from the ES7210 |
//! | 45, 47, 48, 46, 42, 40, 39, 21 | camera D0..D7 | 17, 18, 41, 38 | camera VSYNC, HREF, PCLK, XCLK |
//! | 16, 43, 44 | microSD CLK, CMD, D0 (SDMMC) | 0, 15 | BOOT, PWR keys (low = pressed) |
//!
//! CH32V003 (0x24): P0 the touch panel's reset, P1 the LCD's (low = reset), P2 the card detect, P3
//! the camera's PWDN, P4 the NS4150B's CTRL, P5 the battery latch, P6 an LED; its PWM is the
//! backlight.
//!
//! The LCD modules: 1.83" ST7789 240 × 284 with a CST816S (0x15); 2" ST7789 240 × 320 with a
//! CST816S; 2.8" ST7789 240 × 320 with a CST328 (0x1A); 3.5" ST7796 320 × 480 (mirrored in X)
//! with an FT6336 (0x38). Firmware chooses the module when it is built; only the camera is probed.
//!
//! Pins from xiaozhi-esp32 v2.6.0 `main/boards/waveshare/esp32-s3-cam` (config.h L12-113; the `.cc`
//! L58-100: the expander's P0 and P1 pulsed, P4 and P6 set high, the panels) and Waveshare's BSP
//! (`ESP32-S3-CAM-OVxxxx` `.h` L81-157, `.c` L365-535: the touch panels, the backlight's PWM not
//! inverted).
//!
//! The backlight's PWM is its brightness, as Waveshare's BSP writes it: the board takes LCD_BL
//! straight from the CH32V003's EXIO_PWM1 (schematic Rev1.1), and the LCD module switches its LED
//! cathode with an NPN (the 2" module's schematic: LCD_BL through R16 1 kΩ to an SS8050 on LEDK),
//! so a high level lights it. xiaozhi v2.6.0 writes the complement (`esp32-s3-cam-xxxx.cc`
//! L58-63, `100 - brightness`, the pattern of the S3-Touch-LCD-4.3C's BSP, whose backlight is
//! inverted), so its screens are dim here as they would be on the board: xiaozhi's bug.
//!
//! Guesses (README, known discrepancies): the
//! PWR key, the latch and the microSD card (SDMMC) are not modelled beyond the key's pin.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::st7789::{ST7789, ST7789_240X284};
use chips::display::st7796::ST7796;
use chips::display::PanelSpec;
use chips::io_expander::ch32v003::{self, Ch32v003};
use chips::io_expander::IoExpander;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_LCD_MOSI: u8 = 1;
pub const PIN_LCD_DC: u8 = 3;
pub const PIN_LCD_SCLK: u8 = 5;
pub const PIN_LCD_CS: u8 = 6;
pub const PIN_I2C_SCL: u8 = 7;
pub const PIN_I2C_SDA: u8 = 8;
pub const PIN_TOUCH_INT: u8 = 9;
pub const PIN_I2S_IN: u8 = 13;
pub const PIN_I2S_OUT: u8 = 14;
pub const PIN_PWR_KEY: u8 = 15;
/// CH32V003 pins
const IO_TOUCH_RESET: u8 = 0;
const IO_LCD_RESET: u8 = 1;
const IO_CAMERA_PWDN: u8 = 3;
const IO_PA: u8 = 4;
const IO_LED: u8 = 6;

/// The 3.5" module's IPS glass in front of the ST7796: inverted, BGR, mirrored in X, as on
/// Waveshare's other 3.5" boards.
pub const ST7796_CAM_3_5: PanelSpec = PanelSpec { name: "ST7796-CAM-3.5", ips: true, bgr_glass: true, cols_reversed: true, ..ST7796 };

#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Model { Bare, Lcd183, Lcd2, Lcd28, Lcd35 }
impl Model {
    fn id(self) -> &'static str {
        match self { Model::Bare => "esp32-s3-cam", Model::Lcd183 => "esp32-s3-cam-lcd-1.83", Model::Lcd2 => "esp32-s3-cam-lcd-2", Model::Lcd28 => "esp32-s3-cam-lcd-2.8", Model::Lcd35 => "esp32-s3-cam-lcd-3.5" }
    }
}

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct CamWiring { io: Shared<Ch32v003>, pa: Shared<Ns4150b> }
impl Wiring for CamWiring {
    fn rails(&self, _: &Lines) -> Rails {
        let io = self.io.lock().unwrap();
        let pa = io.output(IO_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        Rails { panel_reset: io.output(IO_LCD_RESET) == Some(false), touch_reset: io.output(IO_TOUCH_RESET) == Some(false),
                backlight: io.duty(), outputs: vec![("speaker", pa as u8 as f64), ("led", (io.output(IO_LED) == Some(true)) as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 0 }
    fn load_ma(&self, r: &Rails) -> f64 { 160.0 + 80.0 * r.backlight }
    /// The camera's PWDN is the expander's P3 (high while it is an input: a guess).
    fn camera_lines(&self, _: &Rails) -> Option<(bool, bool)> { Some((self.io.lock().unwrap().output(IO_CAMERA_PWDN) == Some(true), false)) }
}

fn build(model: Model) -> Board {
    let (io, codec, adc, pa) = (shared(Ch32v003::new()), shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()));
    let camera = shared(chips::camera::ov5640::Ov5640::new(chips::camera::ov5640::Variant::Ov5640));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(ch32v003::ADDRESS, &io).chip(chips::audio::es8311::address(false), &codec)
        .chip(0x40, &adc).chip(0x3c, &camera);
    let b = Board::new(family().device(model.id()), CamWiring { io: io.clone(), pa: pa.clone() })
        .with_key("boot", PIN_BOOT).with_key("power", PIN_PWR_KEY).with_camera(&camera, None, None)
        // echo reference: the ES8311's OUTP into ADC_MIC3_P through the AEC divider (2.2k, 470 nF,
        // 10k/20k, 220 nF), ESP32-S3-CAM-OVxxxx Rev1.1 schematic, block "AEC"
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3);
    let lcd = |spec: PanelSpec| SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(spec, PIN_LCD_CS, PIN_LCD_DC);
    match model {
        Model::Bare => b.with_i2c(i2c),
        Model::Lcd183 | Model::Lcd2 => {
            let touch = shared(chips::touch::cst816::Cst816::new(chips::touch::cst816::Variant::Cst816s));
            let (spec, h) = if model == Model::Lcd183 { (ST7789_240X284, 284) } else { (ST7789, 320) };
            b.with_touch(&touch, Some(PIN_TOUCH_INT), 240, h).with_i2c(i2c.chip(chips::touch::cst816::ADDRESS, &touch)).with_spi(lcd(spec))
        }
        Model::Lcd28 => {
            let touch = shared(chips::touch::cst9220::Hynitron::new(chips::touch::cst9220::Variant::Cst328, 240, 320));
            b.with_touch(&touch, Some(PIN_TOUCH_INT), 240, 320).with_i2c(i2c.chip(0x1a, &touch)).with_spi(lcd(ST7789))
        }
        Model::Lcd35 => {
            let touch = shared(chips::touch::ft6336u::Ft6336u::new());
            b.with_touch(&touch, Some(PIN_TOUCH_INT), 320, 480).with_i2c(i2c.chip(chips::touch::ft6336u::ADDRESS, &touch)).with_spi(lcd(ST7796_CAM_3_5))
        }
    }.ready()
}

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device(Model::Bare.id()), build: Box::new(|| build(Model::Bare)) },
         Device { info: family().device(Model::Lcd183.id()), build: Box::new(|| build(Model::Lcd183)) },
         Device { info: family().device(Model::Lcd2.id()), build: Box::new(|| build(Model::Lcd2)) },
         Device { info: family().device(Model::Lcd28.id()), build: Box::new(|| build(Model::Lcd28)) },
         Device { info: family().device(Model::Lcd35.id()), build: Box::new(|| build(Model::Lcd35)) }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
