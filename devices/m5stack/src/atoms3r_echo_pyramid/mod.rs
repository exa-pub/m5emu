//! M5Stack AtomS3R on the Echo Pyramid. The AtomS3R as on the Atomic Echo Base (see
//! `atoms3r_echo_base`): an ESP32-S3-PICO-1-N8R8, a 0.85" 128 × 128 panel on SPI whose glass is a
//! key (ST7735S on the current V1B, GC9107 on earlier units), a BMI270, an LP5562 for the
//! backlight and an RGB LED, an IR LED. The Echo Pyramid under it: an ES8311 codec into an
//! AW87559 amplifier, an ES7210 microphone ADC, an Si5351 making the codecs' MCLK, and an STM32
//! co-processor with four touch pads and two strings of 14 RGB LEDs.
//!
//! | GPIO | wired to                                 | GPIO | wired to                       |
//! | ---- | ---------------------------------------- | ---- | ------------------------------ |
//! | 38, 39 | Pyramid I2C SDA, SCL (ES8311 0x18, ES7210 0x40, Si5351 0x60, STM32 0x1A, AW87559 0x5B) | 45, 0 | AtomS3R I2C SDA, SCL (BMI270 0x68, LP5562 0x30) |
//! | 8, 6 | I2S LRCK, BCLK                           | 7, 5 | I2S data to the ES8311, from the ES7210 |
//! | 15, 21 | LCD SCLK, MOSI                         | 14, 42, 48 | LCD CS, D/C, reset (low)  |
//! | 41   | the screen key (low = pressed)           | 47   | IR LED                         |
//!
//! Pins and addresses from xiaozhi-esp32 `main/boards/m5stack/atoms3r-echo-pyramid` (config.h and
//! `atoms3r_echo_pyramid.cc`: it waits for all five Pyramid parts to answer, sets the Si5351's
//! CLK1 to 256 × the sample rate, lights both LED strings, enables the AW87559; the panel told
//! apart by its ID, the ST7735S with a gap of 2, 3) and the Echo Pyramid schematic
//! (`sche_ECHOPyramid.pdf`, as the README summarises it). The touch pads' registers are
//! ESPHome's (`components/pyramidtouch`).
//!
//! Not modelled: the Si5351's clock reaching the codecs (they need none here), the CH213K.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::aw87559::{self, Aw87559};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::{self, Es8311};
use chips::clock::si5351::{self, Si5351};
use chips::display::st7735s::ST7735S_128X128;
use chips::io_expander::stm32g030::{self, EchoPyramidCtrl};
use chips::led::lp5562::{self, Channel, Lp5562};
use chips::motion::bmi270::Bmi270;
use std::sync::OnceLock;

pub const PIN_SYS_SCL: u8 = 0;
pub const PIN_I2S_IN: u8 = 5;
pub const PIN_I2S_OUT: u8 = 7;
pub const PIN_LCD_CS: u8 = 14;
pub const PIN_SCLK: u8 = 15;
pub const PIN_MOSI: u8 = 21;
pub const PIN_I2C_SDA: u8 = 38;
pub const PIN_I2C_SCL: u8 = 39;
pub const PIN_KEY: u8 = 41;
pub const PIN_LCD_DC: u8 = 42;
pub const PIN_SYS_SDA: u8 = 45;
pub const PIN_IR: u8 = 47;
pub const PIN_LCD_RESET: u8 = 48;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct PyramidWiring { led: Shared<Lp5562>, amp: Shared<Aw87559> }
impl Wiring for PyramidWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let led = self.led.lock().unwrap();
        let pa = self.amp.lock().unwrap().enabled();
        Rails { panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), backlight: led.duty(Channel::W),
                outputs: vec![("speaker", pa as u8 as f64), ("red", led.duty(Channel::R)), ("green", led.duty(Channel::G)), ("blue", led.duty(Channel::B)), ("ir", lines.average(PIN_IR, 0.0))],
                ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RESET | 1 << PIN_IR }
}

pub fn board() -> Board {
    let (imu, led) = (shared(Bmi270::new()), shared(Lp5562::new()));
    let (codec, adc, amp) = (shared(Es8311::new()), shared(Es7210::new()), shared(Aw87559::new()));
    let (clock, ctrl) = (shared(Si5351::new()), shared(EchoPyramidCtrl::new()));
    let sys = I2cBus::new(PIN_SYS_SDA, PIN_SYS_SCL).chip(0x68, &imu).chip(lp5562::ADDRESS, &led);
    let pyramid = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(es8311::address(false), &codec).chip(0x40, &adc)
        .chip(si5351::ADDRESS, &clock).chip(stm32g030::ADDRESS, &ctrl).chip(aw87559::ADDRESS, &amp);
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, None).panel(ST7735S_128X128, PIN_LCD_CS, PIN_LCD_DC);
    let mut b = Board::new(family().device("atoms3r-echo-pyramid"), PyramidWiring { led, amp: amp.clone() })
        .with_imu(&imu).with_key("screen", PIN_KEY)
        // echo reference: the ES8311's DAC_P through the AEC divider (R6 2.2k, C41 0.47 µF, R8 10k
        // / R10 20k, C51 0.22 µF) into AEC_P, C25, MIC3P (sche_ECHOPyramid sheet 2, blocks "CODEC"
        // and "AEC")
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_led_chip("ring", &ctrl);
    for (n, id) in ["touch1", "touch2", "touch3", "touch4"].into_iter().enumerate() { b = b.with_expander_key(id, &ctrl, n as u8); }
    b.with_i2c(sys).with_i2c(pyramid).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("atoms3r-echo-pyramid"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
