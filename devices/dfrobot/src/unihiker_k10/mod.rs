//! DFRobot UNIHIKER K10: an ESP32-S3 (N16R8) with a 2.8" 240 × 320 ILI9341 panel on SPI shared
//! with a microSD slot, a GC2145 camera on the DVP port, an ES7243E microphone ADC and an NS4168
//! amplifier on I2S, three WS2812 LEDs, and on one I2C bus an XL9535 IO expander (backlight,
//! camera reset, keys A and B), an SC7A20H accelerometer, an LTR-303ALS light sensor and an
//! AHT20 temperature and humidity sensor.
//!
//! | GPIO | wired to                     | GPIO | wired to                           |
//! | ---- | ---------------------------- | ---- | ---------------------------------- |
//! | 12   | SPI SCLK (LCD, microSD)      | 47, 48 | I2C SDA, SCL                     |
//! | 21   | SPI MOSI                     | 3    | I2S MCLK                           |
//! | 41   | SPI MISO (microSD)           | 39   | I2S data in, from the ES7243E      |
//! | 14, 13 | LCD CS, D/C                | 45   | I2S data out, to the NS4168        |
//! | 40   | microSD CS                   | 46   | WS2812 × 3                         |
//! | 0    | BOOT key                     | 7, 4, 5, 17 | camera XCLK, VSYNC, HREF, PCLK |
//!
//! XL9535 (0x20): P0.0 = backlight (high = lit), P0.1 = camera reset (low = reset), P0.2 = key B,
//! P1.4 = key A (low = pressed). Other I2C chips: ES7243E 0x11, SC7A20H 0x19, LTR-303ALS 0x29,
//! AHT20 0x38, GC2145 0x3C.
//!
//! Sources: xiaozhi-esp32 `main/boards/dfrobot/df-k10/config.h` and `df_k10_board.cc` (LCD, I2C,
//! I2S data pins, the ES7243E's address 0x23 >> 1, the expander as a TCA9555-compatible part at
//! 0x20 driving pins 0 and 1, keys polled on expander pins 2 and 12); DFRobot's Arduino core
//! `variants/unihiker_k10/pins_arduino.h` (P5 = expander 12 is key A, P11 = expander 2 is key B,
//! SPI MISO 41 and SS 40) and `libraries/unihiker_k10` (backlight on the expander); MicroPythonOS
//! `board/unihiker_k10.py` (P0.0 backlight active high, P0.1 camera reset active low, sensor
//! addresses).
//!
//! Guesses (in the README's discrepancies): the I2S clock pins differ between xiaozhi (BCLK 0,
//! WS 38) and MicroPythonOS (40, 41) and do not matter to the model; the NS4168 is taken to play
//! the left slot; the library's amplifier gain switch (`eAmp_Gain`, on the expander) is not
//! modelled; the expander's interrupt is taken as not reaching the SoC (the firmware polls).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es7243e::Es7243e;
use chips::audio::{ns4168, Src};
use chips::camera::gc2145::Gc2145;
use chips::display::ili9341::ILI9341;
use chips::display::PanelSpec;
use chips::io_expander::tca9554::Pca953x;
use chips::io_expander::{xl9535, IoExpander};
use chips::motion::sc7a20;
use chips::sensor::aht20::{Aht20, Variant as AhtVariant};
use chips::sensor::ltr_303als;
use chips::storage::sdcard::SdCard;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_SCLK: u8 = 12;
pub const PIN_LCD_DC: u8 = 13;
pub const PIN_LCD_CS: u8 = 14;
pub const PIN_MOSI: u8 = 21;
pub const PIN_SD_CS: u8 = 40;
pub const PIN_MISO: u8 = 41;
pub const PIN_I2S_IN: u8 = 39;
pub const PIN_I2S_OUT: u8 = 45;
pub const PIN_LEDS: u8 = 46;
pub const PIN_I2C_SDA: u8 = 47;
pub const PIN_I2C_SCL: u8 = 48;
/// The 2.8" module's ILI9341 with its gate lines reversed: both xiaozhi (`DISPLAY_MIRROR_Y`) and
/// DFRobot's Arduino library (TFT_eSPI rotation 2) set MADCTL.MY alone (0x88 with BGR) for an
/// upright portrait picture.
pub const ILI9341_K10: PanelSpec = PanelSpec { rows_reversed: true, ..ILI9341 };
/// XL9535 pins (P0_n = n, P1_n = 8 + n)
const IO_BACKLIGHT: u8 = 0;
const IO_CAMERA_RESET: u8 = 1;
const IO_KEY_B: u8 = 2;
const IO_KEY_A: u8 = 12;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct K10Wiring { io: Shared<Pca953x> }
impl Wiring for K10Wiring {
    /// USB or the battery connector supplies the board; the expander's P0.0 lights the panel.
    fn rails(&self, _: &Lines) -> Rails {
        let io = self.io.lock().unwrap();
        Rails { backlight: (io.output(IO_BACKLIGHT) == Some(true)) as u8 as f64, ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 0 }
    fn load_ma(&self, r: &Rails) -> f64 { 120.0 + 80.0 * r.backlight }
    /// The GC2145's RESETB is the expander's P0.1.
    fn camera_lines(&self, _: &Rails) -> Option<(bool, bool)> {
        Some((false, self.io.lock().unwrap().output(IO_CAMERA_RESET) == Some(false)))
    }
}

pub fn board() -> Board {
    let io = shared(xl9535::new());
    let (adc, amp, camera) = (shared(Es7243e::new()), shared(ns4168::new(Src::Left)), shared(Gc2145::new()));
    let (imu, light, env) = (shared(sc7a20::new()), shared(ltr_303als::new()), shared(Aht20::new(AhtVariant::Aht20)));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x20, &io).chip(0x11, &adc).chip(0x19, &imu).chip(0x29, &light)
        .chip(0x38, &env).chip(0x3c, &camera);
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, Some(PIN_MISO)).panel(ILI9341_K10, PIN_LCD_CS, PIN_LCD_DC).card(PIN_SD_CS, Some(SdCard::formatted(64)));
    Board::new(family().device("unihiker-k10"), K10Wiring { io: io.clone() })
        .with_imu(&imu).with_light(&light).with_env(&env)
        .with_key("boot", PIN_BOOT).with_expander_key("a", &io, IO_KEY_A).with_expander_key("b", &io, IO_KEY_B)
        .with_strip("rgb", PIN_LEDS, 3)
        .with_audio_chip_in(PIN_I2S_IN, &adc).with_audio_chip_out(PIN_I2S_OUT, &amp)
        .with_camera(&camera, None, None)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("unihiker-k10"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_periph::i2c::I2cDevice;
    use esp_soc::board::BoardModel;
    use esp_soc::json::parse_json;

    fn endpoint(b: &mut Board, addr: u8) -> Box<dyn I2cDevice> { b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == addr).unwrap().2 }
    fn i2c_write(b: &mut Board, addr: u8, reg: u8, v: u8) { let mut d = endpoint(b, addr); d.start(false); d.write(reg); d.write(v); d.stop(); b.advance_to(0); }
    fn i2c_read(b: &mut Board, addr: u8, reg: u8) -> u8 { let mut d = endpoint(b, addr); d.start(false); d.write(reg); d.start(true); let v = d.read(); d.stop(); v }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    /// xiaozhi's sequence: pins 0 and 1 outputs, low, then high — the backlight comes on.
    #[test]
    fn the_expander_lights_the_backlight() {
        let mut b = board();
        assert_eq!(b.rails.backlight, 0.0);
        i2c_write(&mut b, 0x20, 0x06, 0xfc);                  // P0.0, P0.1 outputs
        i2c_write(&mut b, 0x20, 0x02, 0x00);
        assert_eq!(b.rails.backlight, 0.0);
        i2c_write(&mut b, 0x20, 0x02, 0x03);
        assert_eq!(b.rails.backlight, 1.0);
    }

    /// Keys A and B pull expander inputs low; xiaozhi polls the input registers.
    #[test]
    fn keys_a_and_b_are_expander_inputs() {
        let mut b = board();
        assert_eq!(i2c_read(&mut b, 0x20, 0x01) & 0x10, 0x10, "P1.4 high while A is up");
        b.host_command(&parse_json(r#"{"t":"key","name":"a","down":true}"#).unwrap()).unwrap();
        assert_eq!(i2c_read(&mut b, 0x20, 0x01) & 0x10, 0);
        b.host_command(&parse_json(r#"{"t":"key","name":"b","down":true}"#).unwrap()).unwrap();
        assert_eq!(i2c_read(&mut b, 0x20, 0x00) & 0x04, 0);
        assert!(!b.input_levels().iter().any(|&(p, _)| p == board_kit::NO_PIN), "expander keys are not SoC pins");
    }

    #[test]
    fn the_sensors_answer() {
        let mut b = board();
        assert_eq!(i2c_read(&mut b, 0x19, 0x0f), 0x11, "SC7A20 WHO_AM_I");
        assert_eq!(i2c_read(&mut b, 0x3c, 0xf0), 0x21, "GC2145 chip ID high byte");
    }
}
