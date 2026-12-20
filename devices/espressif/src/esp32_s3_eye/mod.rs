//! ESP32-S3-EYE: an ESP32-S3-WROOM-1 (ESP32-S3R8, 8 MB flash), an OV2640 camera on the DVP port,
//! a 1.3" 240 × 240 ST7789 on SPI (the sub board), an I2S MEMS microphone, a QMA7981
//! accelerometer, four function keys on a resistor ladder and Boot.
//!
//! Pins from esp-bsp `bsp/esp32_s3_eye/include/bsp/esp32_s3_eye.h` L74-L144 and its `src/`
//! (pinned in the README); the board from the getting-started guide and the main board's
//! dimension drawing:
//!
//! | GPIO | wired to                                | GPIO | wired to                           |
//! | ---- | --------------------------------------- | ---- | ---------------------------------- |
//! | 21, 47 | LCD SCLK, MOSI                        | 4, 5 | I2C SDA, SCL (OV2640 SCCB, QMA7981) |
//! | 44, 43 | LCD CS, D/C (the UART0 pads)          | 41, 42, 2 | I2S BCLK, WS, data in (microphone) |
//! | 48   | backlight, PWM, active low              | 15   | camera XCLK                        |
//! | 1    | ADC1 channel 0: MENU / PLAY / UP+ / DN- | 13, 6, 7 | camera PCLK, VSYNC, HREF        |
//! | 0    | Boot key                                | 11, 9, 8, 10, 12, 18, 17, 16 | camera D0-D7 |
//! | 3    | module power LED: lit unless pulled low | 38, 39, 40 | microSD CMD, CLK, D0 (SDMMC)  |
//!
//! The backlight is lit by a low level (esp-bsp `bsp_display.c` writes a duty of 100 % -
//! brightness); the LCD has no reset pin. The keys pull GPIO1 to 2.41, 1.98, 0.82 and 0.38 V,
//! the middles of esp-bsp's windows (`bsp_button.c`), in the order MENU, PLAY, UP+, DN- as
//! ESP-WHO names them (guess from the order of the silkscreen). The camera has no PWDN or reset
//! pin (`bsp_camera.c`). The guide says the module power LED lights with USB power, goes out once the default
//! firmware has loaded, and that GPIO3 must be open drain because pulling it up may burn the
//! LED: the LED is fed from the 3.3 V rail and GPIO3 shorts it when low.
//!
//! Not modelled: the QMA7981 (no model yet: it does not answer), the microSD slot (SDMMC).
//! Guesses (in the README): the ladder rests at 3.3 V.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::msm261s4030h0r;
use chips::camera::ov2640::{self, Ov2640};
use chips::display::st7789::ST7789_240X240;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_LADDER: u8 = 1;
pub const PIN_MIC: u8 = 2;
pub const PIN_LED: u8 = 3;
pub const PIN_I2C_SDA: u8 = 4;
pub const PIN_I2C_SCL: u8 = 5;
pub const PIN_SCLK: u8 = 21;
pub const PIN_LCD_DC: u8 = 43;
pub const PIN_LCD_CS: u8 = 44;
pub const PIN_MOSI: u8 = 47;
pub const PIN_BACKLIGHT: u8 = 48;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct EyeWiring;
impl Wiring for EyeWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { backlight: 1.0 - lines.average(PIN_BACKLIGHT, 1.0), outputs: vec![("led", (lines.driven(PIN_LED) != Some(false)) as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT | 1 << PIN_LED }
}

pub fn board() -> Board {
    let camera = shared(Ov2640::new());
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(ov2640::ADDRESS, &camera);
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, None).panel(ST7789_240X240, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("esp32-s3-eye"), EyeWiring)
        .with_key("boot", PIN_BOOT)
        .with_ladder(PIN_LADDER, 3.3).with_ladder_key("menu", PIN_LADDER, 2.41).with_ladder_key("play", PIN_LADDER, 1.98)
        .with_ladder_key("up", PIN_LADDER, 0.82).with_ladder_key("down", PIN_LADDER, 0.38)
        .with_audio_chip_in(PIN_MIC, &shared(msm261s4030h0r::new(false)))
        .with_camera(&camera, None, None)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-s3-eye"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    #[test]
    fn a_low_gpio3_puts_the_led_out() {
        let mut b = board();
        assert_eq!(b.rails.outputs, vec![("led", 1.0)]);
        b.gpio_output_at(0, &[(PIN_LED, false)], 1 << PIN_LED, 0);
        assert_eq!(b.rails.outputs, vec![("led", 0.0)]);
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
