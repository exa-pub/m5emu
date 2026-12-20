//! M5Stack StickS3: an ESP32-S3-PICO-1-N8R8 (8 MB flash, 8 MB octal PSRAM), a 1.14" 135 × 240
//! ST7789P3 on SPI, an ES8311 codec with an AW8737A amplifier and an analog MEMS microphone, a
//! BMI270, the M5PM1 power MCU, two keys and an IR LED and receiver.
//!
//! Pins from xiaozhi `m5stack/stick-s3/config.h` and `m5stack_stick_s3.cc` and the schematic
//! (`K150_Stick_S3_PRJ_V0.6`, as the README summarises it): I2C SDA 47, SCL 48 with the ES8311
//! (0x18), the BMI270 (0x68) and the M5PM1 (0x6E); I2S MCLK 18, BCLK 17, LRCK 15, data out 14 to
//! the ES8311, in 16 from it; LCD MOSI 39, SCLK 40, CS 41, D/C 45, reset 21 (active low),
//! backlight 38 (PWM, high = on); KEY1 on GPIO11, KEY2 on GPIO12; IR out 46, in 42.
//! The M5PM1's G2 switches the LCD and audio supply, its G3 enables the AW8737A ("PA controlled
//! by PM1_G3"), its G0 reads the charger (low = charging).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::aw8737a::{self, Aw8737a};
use chips::audio::es8311::{self, Es8311};
use chips::display::ST7789V2_135X240;
use chips::io_expander::IoExpander;
use chips::motion::bmi270::Bmi270;
use chips::power::m5pm1::{self, M5pm1};
use std::sync::OnceLock;

pub const PIN_KEY1: u8 = 11;
pub const PIN_KEY2: u8 = 12;
pub const PIN_I2S_OUT: u8 = 14;
pub const PIN_I2S_IN: u8 = 16;
pub const PIN_LCD_RESET: u8 = 21;
pub const PIN_BACKLIGHT: u8 = 38;
pub const PIN_MOSI: u8 = 39;
pub const PIN_SCLK: u8 = 40;
pub const PIN_LCD_CS: u8 = 41;
pub const PIN_LCD_DC: u8 = 45;
pub const PIN_IR: u8 = 46;
pub const PIN_I2C_SDA: u8 = 47;
pub const PIN_I2C_SCL: u8 = 48;
/// M5PM1 GPIOs
const PM_CHARGING: u8 = 0;
const PM_POWER: u8 = 2;
const PM_PA: u8 = 3;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct StickS3Wiring { pm: Shared<M5pm1>, amp: Shared<Aw8737a> }
impl Wiring for StickS3Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let pm = self.pm.lock().unwrap();
        // the LCD and audio supply, switched by G2 (a guess that it is on while G2 is not driven
        // low: the LCD comes up before firmware touches the PM1 in M5GFX's detection)
        let supply = pm.output(PM_POWER) != Some(false);
        let pa = supply && pm.output(PM_PA) == Some(true);
        self.amp.lock().unwrap().set_ctrl(pa);
        Rails { panel_power: supply, panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0),
                audio_in_power: supply, audio_out_power: supply,
                outputs: vec![("speaker", pa as u8 as f64), ("ir", lines.average(PIN_IR, 0.0))], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RESET | 1 << PIN_BACKLIGHT | 1 << PIN_IR }
    /// The charger reports "not charging" on the PM1's G0.
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> {
        self.pm.lock().unwrap().set_input(PM_CHARGING, true);
        Vec::new()
    }
}

pub fn board() -> Board {
    let (pm, codec, amp, imu) = (shared(M5pm1::new()), shared(Es8311::new()), shared(aw8737a::new()), shared(Bmi270::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(es8311::address(false), &codec).chip(0x68, &imu).chip(m5pm1::ADDRESS, &pm);
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, None).panel(ST7789V2_135X240, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("sticks3"), StickS3Wiring { pm, amp: amp.clone() })
        .with_imu(&imu).with_key("key1", PIN_KEY1).with_key("key2", PIN_KEY2)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("sticks3"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    fn endpoint(b: &mut Board, addr: u8) -> Box<dyn esp_periph::i2c::I2cDevice> { b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == addr).unwrap().2 }
    fn wr(b: &mut Board, reg: u8, v: u8) { let mut d = endpoint(b, 0x6e); d.start(false); d.write(reg); d.write(v); d.stop(); b.advance_to(0); }

    #[test]
    fn the_pm1_switches_the_amplifier() {
        let mut b = board();
        assert_eq!(b.rails.outputs[0], ("speaker", 0.0));
        wr(&mut b, 0x10, 0b1100);                             // G2, G3 outputs
        wr(&mut b, 0x11, 0b1100);                             // driven high
        assert_eq!(b.rails.outputs[0], ("speaker", 1.0));
        wr(&mut b, 0x11, 0b0000);
        assert!(!b.rails.panel_power, "G2 low cuts the LCD supply");
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
