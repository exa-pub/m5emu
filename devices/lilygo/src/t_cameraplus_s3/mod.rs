//! LILYGO T-CameraPlus-S3: an ESP32-S3 with 16 MB flash and 8 MB PSRAM, a 1.3" 240 × 240
//! ST7789V panel on SPI shared with a microSD slot, a CST816 touch controller and an SY6970
//! charger on I2C, an OV2640 camera on the DVP port, a MAX98357A amplifier and a microphone on
//! I2S, a BOOT key and KEY1.
//!
//! Two board revisions, with different pins (LilyGO's pin tables in the T-CameraPlus-S3 README
//! and xiaozhi-esp32 `main/boards/lilygo/t-cameraplus-s3/pin_config.h`):
//!
//! | signal              | V1.0-V1.1          | V1.2                      |
//! | ------------------- | ------------------ | ------------------------- |
//! | SPI SCLK, MOSI, MISO | 36, 35, 37        | 35, 34, 48                |
//! | LCD CS, RST         | 34, 33             | 36, none                  |
//! | I2C SDA, SCL (touch, SY6970) | 1, 2 (shared with the camera's SCCB) | 33, 37 |
//! | touch RST           | 48                 | none                      |
//! | camera RESET / PWDN | RESET 3            | PWDN 4                    |
//! | camera VSYNC        | 4                  | 3                         |
//! | microphone          | MSM261S4030H0R, I2S: BCLK 18, WS 39, DATA 40 | MP34DT05-A, PDM: CLK 40, DATA 38 |
//! | amplifier data      | 38                 | 39 (and GPIO 18 low enables mic and amplifier) |
//!
//! Common: LCD D/C 45, backlight 46 (PWM, high = lit), touch interrupt 47 (also SY6970's
//! interrupt on V1.0-V1.1), microSD CS 21, MAX98357A BCLK 41 and LRCLK 42, KEY1 17, BOOT 0,
//! the AP1511B IR-cut driver on GPIO 16, camera XCLK 7, SCCB 1 / 2, HREF 5, PCLK 10,
//! D0..D7 = 12, 14, 15, 13, 11, 9, 8, 6.
//!
//! Guesses (in the README's discrepancies): the MAX98357A's SD_MODE strap (taken as playing
//! the mix of both slots); the V1.2 enable on GPIO 18 switches both the microphone and the
//! amplifier off unless driven low (xiaozhi drives it low and leaves it there); the
//! MSM261S4030H0R answers in the left slot (xiaozhi reads a mono left slot).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::{max98357a, mp34dt05_a, msm261s4030h0r, Src};
use chips::camera::ov2640::Ov2640;
use chips::display::st7789::ST7789;
use chips::display::PanelSpec;
use chips::power::sy6970::{Sy6970, Variant as ChargerVariant};
use chips::storage::sdcard::SdCard;
use chips::touch::cst816::{Cst816, Variant as TouchVariant};
use std::sync::OnceLock;

/// The FP-133H01D module's ST7789V: 240 × 240 at the start of its RAM, IPS (xiaozhi inverts
/// the colours and sends RGB).
pub const ST7789V_240X240: PanelSpec = ST7789.glass("ST7789V", 240, 240, 0, 0);

pub const PIN_BOOT: u8 = 0;
pub const PIN_KEY1: u8 = 17;
pub const PIN_SD_CS: u8 = 21;
pub const PIN_LCD_DC: u8 = 45;
pub const PIN_BACKLIGHT: u8 = 46;
pub const PIN_TOUCH_INT: u8 = 47;
pub const PIN_I2S_BCLK: u8 = 41;
pub const PIN_I2S_LRCLK: u8 = 42;
pub const PIN_SCCB_SDA: u8 = 1;
pub const PIN_SCCB_SCL: u8 = 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Revision { V1_1, V1_2 }

/// The pins that differ between the revisions.
#[derive(emu_snap::Snap)]
pub struct Pins { pub sclk: u8, pub mosi: u8, pub miso: u8, pub lcd_cs: u8, pub lcd_rst: Option<u8>, pub sda: u8, pub scl: u8,
                  pub touch_rst: Option<u8>, pub cam_reset: Option<u8>, pub cam_pwdn: Option<u8>, pub mic_data: u8, pub amp_data: u8,
                  pub audio_en: Option<u8> }

impl Revision {
    pub fn pins(self) -> Pins {
        match self {
            Revision::V1_1 => Pins { sclk: 36, mosi: 35, miso: 37, lcd_cs: 34, lcd_rst: Some(33), sda: 1, scl: 2, touch_rst: Some(48),
                                     cam_reset: Some(3), cam_pwdn: None, mic_data: 40, amp_data: 38, audio_en: None },
            Revision::V1_2 => Pins { sclk: 35, mosi: 34, miso: 48, lcd_cs: 36, lcd_rst: None, sda: 33, scl: 37, touch_rst: None,
                                     cam_reset: None, cam_pwdn: Some(4), mic_data: 38, amp_data: 39, audio_en: Some(18) },
        }
    }
    fn id(self) -> &'static str { match self { Revision::V1_1 => "t-cameraplus-s3", Revision::V1_2 => "t-cameraplus-s3-v1.2" } }
}

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

fn bit(p: Option<u8>) -> u64 { p.map_or(0, |p| 1u64 << p) }

#[derive(emu_snap::Snap)]
struct TCameraPlusWiring { pins: Pins }
impl Wiring for TCameraPlusWiring {
    /// The SY6970's system output supplies the board (the board kit asks it); the panel and
    /// touch resets are SoC pins (V1.0-V1.1), the backlight follows GPIO 46.
    fn rails(&self, lines: &Lines) -> Rails {
        let low = |p: Option<u8>| p.is_some_and(|p| lines.driven(p) == Some(false));
        let audio = self.pins.audio_en.is_none_or(|p| lines.driven(p) == Some(false));
        Rails { powered: true, panel_power: true, panel_reset: low(self.pins.lcd_rst),
                touch_reset: low(self.pins.touch_rst), backlight: lines.average(PIN_BACKLIGHT, 0.0),
                audio_in_power: audio, audio_out_power: audio, ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT | bit(self.pins.lcd_rst) | bit(self.pins.touch_rst) | bit(self.pins.audio_en) }
    fn load_ma(&self, r: &Rails) -> f64 { 100.0 + 60.0 * r.backlight }
}

fn build(rev: Revision) -> Board {
    let pins = rev.pins();
    let (pmic, touch, camera) = (shared(Sy6970::new(ChargerVariant::Sy6970)), shared(Cst816::new(TouchVariant::Cst816s)), shared(Ov2640::new()));
    let amp = shared(max98357a::new(Src::Mix));
    let mut i2c = I2cBus::new(pins.sda, pins.scl).chip(0x6a, &pmic).chip(0x15, &touch);
    let mut sccb = None;
    // the OV2640's SCCB side shares the touch bus on V1.0-V1.1 and has pins of its own on V1.2
    if pins.sda == PIN_SCCB_SDA { i2c = i2c.chip(0x30, &camera); } else { sccb = Some(I2cBus::new(PIN_SCCB_SDA, PIN_SCCB_SCL).chip(0x30, &camera)); }
    let spi = SpiBus::new(pins.sclk, pins.mosi, Some(pins.miso)).panel(ST7789V_240X240, pins.lcd_cs, PIN_LCD_DC).card(PIN_SD_CS, Some(SdCard::formatted(64)));
    let (mic_data, amp_data, cam_pwdn, cam_reset) = (pins.mic_data, pins.amp_data, pins.cam_pwdn, pins.cam_reset);
    let mut b = Board::new(family().device(rev.id()), TCameraPlusWiring { pins })
        .with_pmic(&pmic).with_touch(&touch, Some(PIN_TOUCH_INT), 240, 240)
        .with_key("boot", PIN_BOOT).with_key("key1", PIN_KEY1)
        .with_audio_chip_out(amp_data, &amp)
        .with_camera(&camera, cam_pwdn, cam_reset)
        .with_i2c(i2c).with_spi(spi);
    b = match rev {
        Revision::V1_1 => b.with_audio_chip_in(mic_data, &shared(msm261s4030h0r::new(false))),
        Revision::V1_2 => b.with_audio_chip_in(mic_data, &shared(mp34dt05_a::new(false))),
    };
    if let Some(bus) = sccb { b = b.with_i2c(bus); }
    b.ready()
}

pub fn board_v1_1() -> Board { build(Revision::V1_1) }
pub fn board_v1_2() -> Board { build(Revision::V1_2) }

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device(Revision::V1_1.id()), build: Box::new(board_v1_1) },
         Device { info: family().device(Revision::V1_2.id()), build: Box::new(board_v1_2) }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use esp_periph::i2c::I2cDevice;
    use esp_soc::board::BoardModel;

    fn endpoint(b: &mut Board, addr: u8) -> Option<Box<dyn I2cDevice>> { b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == addr).map(|e| e.2) }
    fn i2c_read(b: &mut Board, addr: u8, reg: u8) -> u8 { let mut d = endpoint(b, addr).unwrap(); d.start(false); d.write(reg); d.start(true); let v = d.read(); d.stop(); v }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    /// xiaozhi reads the CST816's chip ID and the SY6970's part number at start.
    #[test]
    fn the_touch_controller_and_the_charger_answer() {
        for rev in [Revision::V1_1, Revision::V1_2] {
            let mut b = build(rev);
            assert_eq!(i2c_read(&mut b, 0x15, 0xa7), 0xb4, "CST816S chip ID");
            assert_eq!(i2c_read(&mut b, 0x6a, 0x14) & 0x38, 0x08, "SY6970 PN 001b");
        }
    }

    #[test]
    fn the_camera_shares_the_touch_bus_only_on_v1_1() {
        let b = board_v1_1();
        assert!(b.i2c.iter().any(|bus| bus.sda == PIN_SCCB_SDA && bus.addresses().contains(&0x30)) && b.i2c.len() == 1);
        let b = board_v1_2();
        assert_eq!(b.i2c.len(), 2);
        assert!(endpoint(&mut board_v1_1(), 0x30).is_some());
    }

    #[test]
    fn the_backlight_and_the_panel_reset_follow_their_pins() {
        let w = TCameraPlusWiring { pins: Revision::V1_1.pins() };
        let mut lines = Lines::default();
        lines.out_enable = 1 << 33 | 1 << PIN_BACKLIGHT;
        let r = w.rails(&lines);
        assert!(r.panel_reset);
        assert_eq!(r.backlight, 0.0);
        lines.out_level = 1 << 33 | 1 << PIN_BACKLIGHT;
        let r = w.rails(&lines);
        assert!(!r.panel_reset);
        assert_eq!(r.backlight, 1.0);
    }

    /// On V1.2 GPIO 18 low enables the microphone and the amplifier.
    #[test]
    fn gpio18_low_enables_the_v1_2_audio() {
        let w = TCameraPlusWiring { pins: Revision::V1_2.pins() };
        let mut lines = Lines::default();
        assert!(!w.rails(&lines).audio_out_power);
        lines.out_enable = 1 << 18;
        assert!(w.rails(&lines).audio_out_power && w.rails(&lines).audio_in_power);
    }
}
