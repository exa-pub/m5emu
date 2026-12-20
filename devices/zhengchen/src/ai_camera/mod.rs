//! Zhengchen (征辰科技) AI Camera: the LCKFB SZPI ESP32-S3 design (`lckfb/szpi_esp32_s3`) without
//! its touch panel and IMU, with the camera moved to free GPIO 3 and 46 for volume keys. A 2.0"
//! 240 × 320 ST7789 on SPI mounted landscape, a PCA9557 expander whose P0 selects the LCD, P1
//! enables the amplifier and P2 powers the camera down, an ES8311 codec and an ES7210 microphone
//! ADC (xiaozhi's `BoxAudioCodec`), a DVP camera on the shared I2C bus, a WS2812, BOOT and volume
//! keys, a charger whose status reaches GPIO 47.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 41, 40 | LCD SCLK, MOSI (CS on P0)   | 1, 2 | I2C SDA, SCL (PCA9557 0x19, ES8311 0x18, ES7210 0x41, camera) |
//! | 39   | LCD D/C (no reset line)       | 38, 14, 13 | I2S MCLK, BCLK, LRCK          |
//! | 42   | backlight (PWM, low = lit)    | 45, 12 | I2S data to the ES8311, from the ES7210 |
//! | 0, 3, 46 | BOOT, volume up, down     | 48   | WS2812                              |
//! | 17, 16 | camera XCLK, PCLK           | 21, 18 | camera VSYNC, HREF                |
//! | 7, 4, 5, 6, 8, 9, 11, 15 | camera D0..D7 | 47 | charger status (high = charging)    |
//! | 10   | battery voltage (ADC1 channel 9) |   |                                     |
//!
//! Pins and parts from xiaozhi-esp32 (commit 2aadcea) `main/boards/zhengchen/cam/config.h` and
//! `zhengchen_cam_board.cc` (the PCA9557 at 0x19 set up with outputs P0..P2; the ST7789 in SPI
//! mode 0, RGB order, inverted, X and Y swapped and X mirrored in the default landscape mode; P1
//! follows the codec's output enable; P2 driven low to power the camera; the camera's SCCB on the
//! codec's I2C port), `power_manager.h` (charging while GPIO 47 is high).
//!
//! Not modelled: the battery's ADC, the ML307 of the 4G build. Guesses (in the README's
//! discrepancies): the camera sensor is not named; it is taken to be the GC0308 of the SZPI board
//! whose design this one repeats; the amplifier is taken to be the SZPI's NS4150B; the board is
//! taken to be on USB and charging.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring, EXT_PIN};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::camera::gc0308::Gc0308;
use chips::display::st7789::ST7789;
use chips::display::PanelSpec;
use chips::io_expander::pca9557::{self, Pca953x};
use chips::io_expander::IoExpander;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_I2C_SDA: u8 = 1;
pub const PIN_I2C_SCL: u8 = 2;
pub const PIN_VOL_UP: u8 = 3;
pub const PIN_I2S_IN: u8 = 12;
pub const PIN_LCD_DC: u8 = 39;
pub const PIN_LCD_MOSI: u8 = 40;
pub const PIN_LCD_SCLK: u8 = 41;
pub const PIN_BACKLIGHT: u8 = 42;
pub const PIN_I2S_OUT: u8 = 45;
pub const PIN_VOL_DOWN: u8 = 46;
pub const PIN_CHARGING: u8 = 47;
pub const PIN_LED: u8 = 48;
const IO_LCD_CS: u8 = 0;
const IO_PA: u8 = 1;
const IO_CAMERA_PWDN: u8 = 2;
/// The LCD's select as the SPI bus sees it: the expander's P0.
const LCD_CS: u8 = EXT_PIN + IO_LCD_CS;

/// The 2.0" glass: the ST7789's 240 × 320, mounted landscape (xiaozhi swaps X and Y and mirrors X,
/// as on the SZPI board).
pub const ST7789_ZHENGCHEN_CAM: PanelSpec = PanelSpec { swap_xy: true, rows_reversed: true, ..ST7789.glass("ST7789-320x240-ZC", 240, 320, 0, 0) };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct CamWiring { io: Shared<Pca953x>, amp: Shared<Ns4150b> }
impl Wiring for CamWiring {
    /// GPIO 42 low lights the panel; the expander's P1 is the amplifier's CTRL.
    fn rails(&self, lines: &Lines) -> Rails {
        let pa = self.io.lock().unwrap().output(IO_PA) == Some(true);
        self.amp.lock().unwrap().set_ctrl(pa);
        Rails { backlight: 1.0 - lines.average(PIN_BACKLIGHT, 1.0), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 130.0 + 80.0 * r.backlight }
    /// The camera's PWDN is the expander's P2 (high while it is an input: its pull-up).
    fn camera_lines(&self, _: &Rails) -> Option<(bool, bool)> { Some((self.io.lock().unwrap().output(IO_CAMERA_PWDN) != Some(false), false)) }
    /// The LCD's select is the expander's P0.
    fn ext_lines(&self) -> Vec<(u8, bool)> { vec![(LCD_CS, self.io.lock().unwrap().output(IO_LCD_CS) != Some(false))] }
    /// Guess: on USB the charger's status output says charging.
    fn inputs(&self, _: &Rails, _: Option<&PanelSpec>) -> Vec<(u8, bool)> { vec![(PIN_CHARGING, true)] }
}

pub fn board() -> Board {
    let (io, codec, adc, amp, camera) = (shared(pca9557::new()), shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()), shared(Gc0308::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x19, &io).chip(0x18, &codec).chip(0x41, &adc).chip(0x21, &camera);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7789_ZHENGCHEN_CAM, LCD_CS, PIN_LCD_DC);
    Board::new(family().device("zhengchen-cam"), CamWiring { io, amp: amp.clone() })
        .with_camera(&camera, None, None).with_key("boot", PIN_BOOT).with_key("vol+", PIN_VOL_UP).with_key("vol-", PIN_VOL_DOWN).with_strip("led", PIN_LED, 1)
        // echo reference: xiaozhi's zhengchen/cam-ml307/config.h sets AUDIO_INPUT_REFERENCE
        // (BoxAudioCodec takes the reference from TDM slot 1, the ES7210's MIC3); no schematic is
        // published: unverified
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("zhengchen-cam"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
