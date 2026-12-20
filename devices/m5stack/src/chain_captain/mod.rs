//! M5Stack Chain Captain: an ESP32-S3R8 (8 MB octal PSRAM) with 16 MB of flash (W25Q128JVPIQ), a
//! 1.54" 240 × 240 panel with a JD9853A on SPI, an ES8311 codec with an AW8737A amplifier and an
//! analog microphone, a BMI270, an RX8130CE clock, the M5PM1 power MCU, the M5IOE1 IO expander
//! (panel power, reset and backlight, the RGB LED, the codec's supply), three keys, an IR LED and
//! receiver, and two Chain ports (UART) for M5Stack's Chain modules.
//!
//! | GPIO | wired to                         | GPIO | wired to                            |
//! | ---- | -------------------------------- | ---- | ----------------------------------- |
//! | 3, 2 | I2C SDA, SCL (M5IOE1 0x4F, M5PM1 0x6E, BMI270 0x68, RX8130CE 0x32, ES8311 0x18) | 15, 16 | LCD SCLK, MOSI |
//! | 45, 46 | LCD CS, D/C                    | 40, 38, 41 | I2S MCLK, BCLK, LRCK         |
//! | 42, 39 | I2S data to and from the ES8311 | 21  | AW8737A enable (pulses)             |
//! | 1, 4, 5 | keys OK, PREV, NEXT (low = pressed) | 48, 47 | IR LED, IR receiver         |
//! | 6, 7 | Chain port A RX, TX (UART1)      | 17, 18 | Chain port B RX, TX (UART2)       |
//!
//! M5IOE1 (0x4F): IO1 LCD reset (low = asserted), IO2 IR power, IO3 charger status, IO4 boost,
//! IO5 codec power, IO12 LCD power; PWM CH3 (IO11) the backlight, CH4/CH2/CH1 (IO10/IO8/IO9) the
//! RGB LED's red, green and blue. M5PM1 (0x6E): G0 Grove power, G3 Chain power.
//!
//! From M5Stack's Chain Captain User Demo (`main/hal/hal_display.cpp`, `hal_audio.cpp`,
//! `hal_button.cpp`, `hal_power.cpp`, `hal_rgb.cpp`, `hal_ir.cpp`, `hal_chain.cpp`, `hal_imu.cpp`,
//! `hal_rtc.cpp`; commit 50260e6) and the README's parts list from the schematic. The panel is
//! driven with LovyanGFX's JD9853 list, `offset_rotation` 2 and `memory_height` 320.
//!
//! Not modelled: the Chain bus and its modules, the IR parts, the battery and its charger
//! status, the M5PM1's power key; the RGB LED is shown through the PWM duty of its channels.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::aw8737a::{self, Aw8737a};
use chips::audio::es8311::{self, Es8311};
use chips::display::jd9853::JD9853_240X240;
use chips::io_expander::m5ioe1::{self, M5ioe1};
use chips::io_expander::IoExpander;
use chips::motion::bmi270::Bmi270;
use chips::power::m5pm1::{self, M5pm1};
use chips::rtc::rx8130ce::Rx8130ce;
use std::sync::OnceLock;

pub const PIN_KEY_OK: u8 = 1;
pub const PIN_I2C_SCL: u8 = 2;
pub const PIN_I2C_SDA: u8 = 3;
pub const PIN_KEY_PREV: u8 = 4;
pub const PIN_KEY_NEXT: u8 = 5;
pub const PIN_LCD_SCLK: u8 = 15;
pub const PIN_LCD_MOSI: u8 = 16;
pub const PIN_PA: u8 = 21;
pub const PIN_I2S_IN: u8 = 39;
pub const PIN_I2S_OUT: u8 = 42;
pub const PIN_LCD_CS: u8 = 45;
pub const PIN_LCD_DC: u8 = 46;
pub const PIN_IR: u8 = 48;

/// M5IOE1 pins (0-based: IO1 is 0) and PWM channels (0-based: CH1 is 0)
const IOE_LCD_RESET: u8 = 0;
const IOE_CODEC_POWER: u8 = 4;
const IOE_LCD_POWER: u8 = 11;
const PWM_BACKLIGHT: usize = 2;
const PWM_RED: usize = 3;
const PWM_GREEN: usize = 1;
const PWM_BLUE: usize = 0;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct CaptainWiring { ioe: Shared<M5ioe1>, amp: Shared<Aw8737a> }
impl Wiring for CaptainWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let io = self.ioe.lock().unwrap();
        let codec = io.output(IOE_CODEC_POWER) == Some(true);
        let pa = codec && lines.driven(PIN_PA) == Some(true);
        self.amp.lock().unwrap().set_ctrl(pa);
        let duty = |ch| io.pwm(ch).unwrap_or(0.0);
        Rails { panel_power: io.output(IOE_LCD_POWER) == Some(true), panel_reset: io.output(IOE_LCD_RESET) == Some(false),
                backlight: duty(PWM_BACKLIGHT), audio_in_power: codec, audio_out_power: codec,
                outputs: vec![("speaker", pa as u8 as f64), ("red", duty(PWM_RED)), ("green", duty(PWM_GREEN)), ("blue", duty(PWM_BLUE)), ("ir", lines.average(PIN_IR, 0.0))],
                ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA | 1 << PIN_IR }
    fn load_ma(&self, r: &Rails) -> f64 { 80.0 + 60.0 * r.backlight }
}

pub fn board() -> Board {
    let (ioe, pm, imu, rtc) = (shared(M5ioe1::new()), shared(M5pm1::new()), shared(Bmi270::new()), shared(Rx8130ce::new()));
    let (codec, amp) = (shared(Es8311::new()), shared(aw8737a::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(m5ioe1::ADDRESS, &ioe).chip(m5pm1::ADDRESS, &pm).chip(0x68, &imu).chip(0x32, &rtc)
        .chip(es8311::address(false), &codec);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(JD9853_240X240, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("chain-captain"), CaptainWiring { ioe, amp: amp.clone() })
        .with_imu(&imu).with_rtc(&rtc)
        .with_key("ok", PIN_KEY_OK).with_key("prev", PIN_KEY_PREV).with_key("next", PIN_KEY_NEXT)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("chain-captain"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    #[test]
    fn the_expander_lights_the_backlight() {
        let mut b = board();
        let mut d = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == m5ioe1::ADDRESS).unwrap().2;
        // setPwmDuty(CH3, 100 %): duty 0x0FFF with EN
        d.start(false); d.write(0x1f); d.write(0xff); d.write(0x8f); d.stop();
        b.advance_to(0);
        assert_eq!(b.rails.backlight, 1.0);
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
