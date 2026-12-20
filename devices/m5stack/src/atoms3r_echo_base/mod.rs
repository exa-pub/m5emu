//! M5Stack AtomS3R on the Atomic Echo Base. The AtomS3R: an ESP32-S3-PICO-1-N8R8 (8 MB flash,
//! 8 MB octal PSRAM), a 0.85" 128 × 128 panel on SPI whose whole glass is a key (an ST7735S on the
//! current V1B, a GC9107 on earlier units), a BMI270, an LP5562 driving the backlight (W) and an
//! RGB LED, an IR LED. The Echo Base under it: an ES8311 codec, an NS4150B amplifier and a
//! PI4IOE5V6408 expander, on the AtomS3R's grove I2C.
//!
//! Pins from xiaozhi `m5stack/atoms3r-echo-base` (config.h and the board, pinned in the README)
//! and M5GFX's AtomS3R data: LCD SCLK 15, MOSI 21, CS 14, D/C 42, reset 48 (active low); the
//! system I2C on SDA 45, SCL 0 with the BMI270 (0x68) and the LP5562 (0x30); the screen key on
//! GPIO41; IR 47. The Echo Base as on the AtomS3 (see `atoms3_echo_base`): I2C SDA 38, SCL 39
//! with the ES8311 (0x18) and the PI4IOE5V6408 (0x43, its P0 on the NS4150B's CTRL with a pull-up);
//! I2S LRCK 6, BCLK 8, data in 7, out 5.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es8311::{self, Es8311};
use chips::audio::ns4150b::Ns4150b;
use chips::display::st7735s::ST7735S_128X128;
use chips::io_expander::pi4ioe5v6408::Pi4ioe5v6408;
use chips::io_expander::IoExpander;
use chips::led::lp5562::{self, Channel, Lp5562};
use chips::motion::bmi270::Bmi270;
use std::sync::OnceLock;

pub const PIN_SYS_SCL: u8 = 0;
pub const PIN_I2S_OUT: u8 = 5;
pub const PIN_I2S_IN: u8 = 7;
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
struct S3rWiring { amp: Shared<Ns4150b>, io: Shared<Pi4ioe5v6408>, led: Shared<Lp5562> }
impl Wiring for S3rWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let pa = self.io.lock().unwrap().output(0) != Some(false);
        self.amp.lock().unwrap().set_ctrl(pa);
        let led = self.led.lock().unwrap();
        Rails { panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), backlight: led.duty(Channel::W),
                outputs: vec![("speaker", pa as u8 as f64), ("red", led.duty(Channel::R)), ("green", led.duty(Channel::G)), ("blue", led.duty(Channel::B)), ("ir", lines.average(PIN_IR, 0.0))],
                ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RESET | 1 << PIN_IR }
}

pub fn board() -> Board {
    let (imu, led) = (shared(Bmi270::new()), shared(Lp5562::new()));
    let (codec, amp, io) = (shared(Es8311::new()), shared(Ns4150b::new()), shared(Pi4ioe5v6408::new()));
    let sys = I2cBus::new(PIN_SYS_SDA, PIN_SYS_SCL).chip(0x68, &imu).chip(lp5562::ADDRESS, &led);
    let base = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(es8311::address(false), &codec).chip(0x43, &io);
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, None).panel(ST7735S_128X128, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("atoms3r-echo-base"), S3rWiring { amp: amp.clone(), io, led })
        .with_imu(&imu).with_key("screen", PIN_KEY)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp)
        .with_i2c(sys).with_i2c(base).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("atoms3r-echo-base"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    #[test]
    fn the_lp5562_w_channel_lights_the_backlight() {
        let mut b = board();
        let mut d = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == 0x30).unwrap().2;
        for (r, v) in [(0x00, 0x40), (0x70, 0x00), (0x0e, 0xff)] { d.start(false); d.write(r); d.write(v); d.stop(); }
        b.advance_to(0);
        assert_eq!(b.rails.backlight, 1.0);
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
