//! M5Stack AtomS3 on the Atomic Echo Base. The AtomS3: an ESP32-S3FN8 (8 MB flash, no PSRAM), a
//! 0.85" 128 × 128 GC9107 on SPI whose whole glass is a key, an MPU6886. The Echo Base under it:
//! an ES8311 codec, an NS4150B amplifier and a PI4IOE5V6408 expander, on the AtomS3's I2C.
//!
//! The AtomS3's pins from M5GFX (`board_detect/m5/generated/esp32s3_board_data.hpp`, atoms3) and
//! its schematic: LCD SCLK 17, MOSI 21, CS 15, D/C 33, reset 34 (active low), backlight 16 (PWM,
//! high = on); the screen key on GPIO41; I2C SDA 38, SCL 39 with the MPU6886 at 0x68. The Echo
//! Base from its schematic (`Sch_ECHO_Base_v1.0`) and xiaozhi `atoms3-echo-base/config.h`: I2S
//! LRCK 6, SCLK 8, ASDOUT (to the SoC) 7, DSDIN (from it) 5, no MCLK (the ES8311 takes BCLK);
//! ES8311 at 0x18 (CE low); the PI4IOE5V6408 at 0x43; the NS4150B's CTRL is the expander's P0,
//! pulled up to 3.3 V by R10 (so on while P0 is an input), the microphone an analog
//! MSM381A3729H9BPC on the ES8311's MIC1.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es8311::{self, Es8311};
use chips::audio::ns4150b::Ns4150b;
use chips::display::gc9107::GC9107_128X128;
use chips::io_expander::pi4ioe5v6408::Pi4ioe5v6408;
use chips::io_expander::IoExpander;
use chips::motion::mpu6886::Mpu6886;
use std::sync::OnceLock;

pub const PIN_I2S_OUT: u8 = 5;
pub const PIN_I2S_IN: u8 = 7;
pub const PIN_LCD_CS: u8 = 15;
pub const PIN_BACKLIGHT: u8 = 16;
pub const PIN_SCLK: u8 = 17;
pub const PIN_MOSI: u8 = 21;
pub const PIN_LCD_DC: u8 = 33;
pub const PIN_LCD_RESET: u8 = 34;
pub const PIN_I2C_SDA: u8 = 38;
pub const PIN_I2C_SCL: u8 = 39;
pub const PIN_KEY: u8 = 41;
/// the expander's pin on the amplifier's CTRL
const IO_PA: u8 = 0;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct EchoWiring { amp: Shared<Ns4150b>, io: Shared<Pi4ioe5v6408> }
impl Wiring for EchoWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        // R10 pulls CTRL up while P0 is not driven
        let pa = self.io.lock().unwrap().output(IO_PA) != Some(false);
        self.amp.lock().unwrap().set_ctrl(pa);
        Rails { panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0),
                outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RESET | 1 << PIN_BACKLIGHT }
}

pub fn board() -> Board {
    let (imu, codec, amp, io) = (shared(Mpu6886::new()), shared(Es8311::new()), shared(Ns4150b::new()), shared(Pi4ioe5v6408::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x68, &imu).chip(es8311::address(false), &codec).chip(0x43, &io);
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, None).panel(GC9107_128X128, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("atoms3-echo-base"), EchoWiring { amp: amp.clone(), io })
        .with_imu(&imu).with_key("screen", PIN_KEY)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("atoms3-echo-base"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_amplifier_is_on_while_p0_floats() {
        let b = board();
        assert_eq!(b.rails.outputs, vec![("speaker", 1.0)], "R10 pulls CTRL up");
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
