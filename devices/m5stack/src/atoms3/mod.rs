//! M5Stack AtomS3, AtomS3 Lite and AtomS3R on their own, without a base.
//!
//! - AtomS3: an ESP32-S3FN8 (8 MB flash, no PSRAM), a 0.85" 128 × 128 GC9107 on SPI whose whole
//!   glass is a key, an MPU6886, an IR LED. Pins from M5GFX (`board_detect/m5/esp32s3.inl`,
//!   AtomS3) and the schematic `Sch_M5_AtomS3_v1.0`: LCD SCLK 17, MOSI 21, CS 15, D/C 33, reset
//!   34 (active low), backlight 16 (PWM, high = on); the key on GPIO41; I2C SDA 38, SCL 39 with
//!   the MPU6886 at 0x68 (M5Unified `_pin_table_i2c_ex_in`, the row for the AtomS3 family); IR 4.
//! - AtomS3 Lite: the same SoC with no glass and no IMU: a key on GPIO41 with a WS2812C under its
//!   cap on GPIO35 (M5Unified `_pin_table_other0`), IR 4.
//! - AtomS3R: an ESP32-S3-PICO-1-N8R8 (8 MB flash, 8 MB octal PSRAM), the panel on LCD SCLK 15,
//!   MOSI 21, CS 14, D/C 42, reset 48; the system I2C on SDA 45, SCL 0 (M5Unified's AtomS3R row)
//!   with a BMI270 (0x68) whose auxiliary interface reaches a BMM150 (0x10), and an LP5562
//!   (0x30) whose W channel drives the backlight and R, G, B an RGB LED; the key on GPIO41; IR
//!   47 (schematic `Sch_M5_AtomS3R_v0.4.1`, M5GFX's AtomS3R data).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::display::gc9107::GC9107_128X128;
use chips::display::st7735s::ST7735S_128X128;
use chips::led::lp5562::{self, Channel, Lp5562};
use chips::motion::bmi270::Bmi270;
use chips::motion::bmm150::Bmm150;
use chips::motion::mpu6886::Mpu6886;
use std::sync::OnceLock;

/// The AtomS3's and Lite's pins.
pub mod s3 {
    pub const PIN_IR: u8 = 4;
    pub const PIN_LCD_CS: u8 = 15;
    pub const PIN_BACKLIGHT: u8 = 16;
    pub const PIN_SCLK: u8 = 17;
    pub const PIN_MOSI: u8 = 21;
    pub const PIN_LCD_DC: u8 = 33;
    pub const PIN_LCD_RESET: u8 = 34;
    pub const PIN_LED: u8 = 35;
    pub const PIN_I2C_SDA: u8 = 38;
    pub const PIN_I2C_SCL: u8 = 39;
    pub const PIN_KEY: u8 = 41;
}
/// The AtomS3R's pins.
pub mod s3r {
    pub const PIN_SYS_SCL: u8 = 0;
    pub const PIN_LCD_CS: u8 = 14;
    pub const PIN_SCLK: u8 = 15;
    pub const PIN_MOSI: u8 = 21;
    pub const PIN_KEY: u8 = 41;
    pub const PIN_LCD_DC: u8 = 42;
    pub const PIN_SYS_SDA: u8 = 45;
    pub const PIN_IR: u8 = 47;
    pub const PIN_LCD_RESET: u8 = 48;
}

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

/// AtomS3 and Lite: the backlight and reset straight from the SoC's pins.
#[derive(emu_snap::Snap)]
struct S3Wiring;
impl Wiring for S3Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { panel_reset: lines.driven(s3::PIN_LCD_RESET) == Some(false), backlight: lines.average(s3::PIN_BACKLIGHT, 0.0),
                outputs: vec![("ir", lines.average(s3::PIN_IR, 0.0))], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << s3::PIN_LCD_RESET | 1 << s3::PIN_BACKLIGHT | 1 << s3::PIN_IR }
}

/// AtomS3R: the LP5562's W channel is the backlight.
#[derive(emu_snap::Snap)]
struct S3rWiring { led: Shared<Lp5562> }
impl Wiring for S3rWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let led = self.led.lock().unwrap();
        Rails { panel_reset: lines.driven(s3r::PIN_LCD_RESET) == Some(false), backlight: led.duty(Channel::W),
                outputs: vec![("red", led.duty(Channel::R)), ("green", led.duty(Channel::G)), ("blue", led.duty(Channel::B)), ("ir", lines.average(s3r::PIN_IR, 0.0))],
                ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << s3r::PIN_LCD_RESET | 1 << s3r::PIN_IR }
}

pub fn atoms3() -> Board {
    let imu = shared(Mpu6886::new());
    let i2c = I2cBus::new(s3::PIN_I2C_SDA, s3::PIN_I2C_SCL).chip(0x68, &imu);
    let spi = SpiBus::new(s3::PIN_SCLK, s3::PIN_MOSI, None).panel(GC9107_128X128, s3::PIN_LCD_CS, s3::PIN_LCD_DC);
    Board::new(family().device("atoms3"), S3Wiring).with_imu(&imu).with_key("screen", s3::PIN_KEY).with_i2c(i2c).with_spi(spi).ready()
}

pub fn atoms3_lite() -> Board {
    Board::new(family().device("atoms3-lite"), S3Wiring).with_key("screen", s3::PIN_KEY).with_strip("led", s3::PIN_LED, 1).ready()
}

pub fn atoms3r() -> Board {
    let (imu, mag, led) = (shared(Bmi270::new()), shared(Bmm150::new()), shared(Lp5562::new()));
    // the BMM150 hangs on the BMI270's auxiliary interface, not on the SoC's bus
    imu.lock().unwrap().attach_aux(0x10, Box::new(chips::OnBus { chip: mag.clone(), pins: None }));
    let sys = I2cBus::new(s3r::PIN_SYS_SDA, s3r::PIN_SYS_SCL).chip(0x68, &imu).chip(lp5562::ADDRESS, &led);
    let spi = SpiBus::new(s3r::PIN_SCLK, s3r::PIN_MOSI, None).panel(ST7735S_128X128, s3r::PIN_LCD_CS, s3r::PIN_LCD_DC);
    Board::new(family().device("atoms3r"), S3rWiring { led })
        .with_imu(&imu).with_mag(&mag).with_key("screen", s3r::PIN_KEY).with_i2c(sys).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> {
    vec![
        Device { info: family().device("atoms3"), build: Box::new(atoms3) },
        Device { info: family().device("atoms3-lite"), build: Box::new(atoms3_lite) },
        Device { info: family().device("atoms3r"), build: Box::new(atoms3r) },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    #[test]
    fn the_atoms3_backlight_follows_its_pin() {
        let mut b = atoms3();
        b.gpio_output_at(0, &[], 1 << s3::PIN_BACKLIGHT, 1 << s3::PIN_BACKLIGHT);
        assert_eq!(b.rails.backlight, 1.0);
    }

    #[test]
    fn the_atoms3r_finds_the_bmm150_behind_the_bmi270() {
        let mut b = atoms3r();
        let addrs: Vec<u8> = b.i2c_devices().into_iter().filter(|(bus, _, _)| *bus == 0).map(|(_, a, _)| a).collect();
        assert_eq!(addrs, vec![0x68, lp5562::ADDRESS], "the BMM150 is not on the SoC's bus");
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
