//! M5Stack CoreS3: an ESP32-S3 with 16 MB flash and 8 MB PSRAM, a 320 × 240 ILI9342C on SPI
//! shared with the microSD slot, an FT6336U touch panel, an AXP2101 that supplies the board and
//! lights the display, an AW9523B IO expander that holds the resets and passes the touch
//! interrupt on, a BM8563 clock, a BMI270 (with a BMM150 behind it), an AW88298 amplifier and
//! an ES7210 microphone ADC on I2S, an LTR-553 light and proximity sensor and a GC0308 camera.
//!
//! | GPIO | wired to                         | GPIO | wired to                      |
//! | ---- | -------------------------------- | ---- | ----------------------------- |
//! | 3    | LCD CS                           | 12   | internal I2C SDA              |
//! | 4    | microSD CS                       | 11   | internal I2C SCL              |
//! | 35   | LCD D/C while LCD CS is low, else SPI MISO (SD DO) | 21 | AW9523B interrupt (active low) |
//! | 36   | SPI SCK                          | 37   | SPI MOSI (3-wire: the LCD answers on it) |
//! | 0, 33, 34, 13, 14 | I2S MCLK, LRCK, BCLK, out to the AW88298, in from the ES7210 | 2, 1 | Port A SDA, SCL |
//!
//! AXP2101: DLDO1 = backlight (its voltage is the brightness), ALDO1 = AW88298, ALDO2 = ES7210,
//! ALDO3 = camera, ALDO4 = microSD. AW9523B: P0_0 = touch reset, P0_1 = 5 V out (BUS_OUT_EN),
//! P0_2 = amplifier reset, P1_1 = LCD reset, P1_2 = touch interrupt in, P1_7 = boost enable;
//! all low = asserted. The ES7210 drives I2S data in (GPIO14) from both microphones, the AW88298
//! plays I2S data out (GPIO13); the GC0308 camera answers on SCCB at 0x21 and delivers frames
//! through the LCD_CAM DVP port. The LTR-553 light and proximity sensor answers at 0x23; the
//! BMM150 is reached through the BMI270's auxiliary interface only.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::aw88298::Aw88298;
use chips::audio::es7210::Es7210;
use chips::camera::gc0308::Gc0308;
use chips::display::ILI9342C;
use chips::io_expander::aw9523b::Aw9523b;
use chips::io_expander::IoExpander;
use chips::motion::bmi270::Bmi270;
use chips::motion::bmm150::Bmm150;
use chips::sensor::ltr553::{Ltr553, Variant as LightVariant};
use chips::power::axp2101::{Axp2101, Ldo};
use chips::rtc::bm8563::Bm8563;
use chips::storage::sdcard::SdCard;
use chips::touch::ft6336u::Ft6336u;
use std::sync::OnceLock;

pub const PIN_LCD_CS: u8 = 3;
pub const PIN_SD_CS: u8 = 4;
pub const PIN_I2C_SCL: u8 = 11;
pub const PIN_I2C_SDA: u8 = 12;
pub const PIN_IO_INT: u8 = 21;
/// D/C of the display and MISO of the bus: firmware switches the pin between the two
pub const PIN_LCD_DC: u8 = 35;
pub const PIN_MISO: u8 = 35;
pub const PIN_SCLK: u8 = 36;
pub const PIN_MOSI: u8 = 37;
/// I2S data: out to the AW88298, in from the ES7210
pub const PIN_I2S_OUT: u8 = 13;
pub const PIN_I2S_IN: u8 = 14;
/// AW9523B pins (P0_n = n, P1_n = 8 + n)
const IO_TOUCH_RESET: u8 = 0;
const IO_AMP_RESET: u8 = 2;
const IO_LCD_RESET: u8 = 9;
const IO_TOUCH_INT: u8 = 10;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

/// Backlight luminance from DLDO1, which feeds the LED driver: as on the Core2, it starts
/// conducting a little under 2.5 V and is full on at 3.3 V (a guess for this board).
fn backlight(mv: u32) -> f64 { if mv < 2400 { 0.0 } else { (0.08 + 0.92 * (mv as f64 - 2400.0) / 900.0).clamp(0.0, 1.0) } }

/// The CoreS3's own wiring; a device built on a CoreS3 (`stackchan`) wraps it.
#[derive(emu_snap::Snap)]
pub(crate) struct CoreS3Wiring { pmic: Shared<Axp2101>, io: Shared<Aw9523b>, touch: Shared<Ft6336u> }
impl Wiring for CoreS3Wiring {
    fn rails(&self, _: &Lines) -> Rails {
        let p = self.pmic.lock().unwrap();
        let io = self.io.lock().unwrap();
        // the amplifier is supplied by ALDO1 and held in reset by the expander's P0_2
        let amp = p.ldo_on(Ldo::Aldo1) && io.output(IO_AMP_RESET) == Some(true);
        // the display hangs on the 3.3 V system rail (DCDC1), which is up while the board is
        Rails { powered: p.powered, panel_power: true, card_power: p.ldo_mv(Ldo::Aldo4) >= 2500,
                panel_reset: io.output(IO_LCD_RESET) == Some(false), touch_reset: io.output(IO_TOUCH_RESET) == Some(false),
                backlight: backlight(p.ldo_mv(Ldo::Dldo1)),
                audio_in_power: p.ldo_on(Ldo::Aldo2), audio_out_power: amp,
                outputs: vec![("speaker", amp as u8 as f64)] }
    }
    fn watched_pins(&self) -> u64 { 0 }
    fn load_ma(&self, r: &Rails) -> f64 { 110.0 + if r.backlight > 0.0 { 15.0 + 70.0 * r.backlight } else { 0.0 } }
    /// The touch controller's interrupt reaches the SoC through the expander.
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> {
        let touch_low = self.touch.lock().unwrap().int_low();
        let mut io = self.io.lock().unwrap();
        io.set_input(IO_TOUCH_INT, !touch_low);
        vec![(PIN_IO_INT, !io.int_low())]
    }
}

fn build(se: bool) -> Board { assemble(family().device(if se { "cores3-se" } else { "cores3" }), se, |w| w, |i2c| i2c).ready() }

/// A CoreS3 (an SE without the camera, IMU and light sensor) described by `info`, its wiring
/// wrapped by `wiring` and its internal I2C bus extended by `i2c`, for a device built on one.
pub(crate) fn assemble<W: Wiring + 'static>(info: &'static board_kit::DeviceInfo, se: bool, wiring: impl FnOnce(CoreS3Wiring) -> W, i2c: impl FnOnce(I2cBus) -> I2cBus) -> Board {
    let (pmic, io, touch, rtc) = (shared(Axp2101::new()), shared(Aw9523b::new()), shared(Ft6336u::new()), shared(Bm8563::new()));
    let (adc, amp) = (shared(Es7210::new()), shared(Aw88298::new()));
    let bus = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x34, &pmic).chip(0x58, &io).chip(0x38, &touch).chip(0x51, &rtc)
        .chip(0x40, &adc).chip(0x36, &amp);
    let bus = i2c(bus);
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, Some(PIN_MISO)).panel(ILI9342C, PIN_LCD_CS, PIN_LCD_DC).card(PIN_SD_CS, Some(SdCard::formatted(64)));
    let b = Board::new(info, wiring(CoreS3Wiring { pmic: pmic.clone(), io, touch: touch.clone() }))
        .with_pmic(&pmic).with_rtc(&rtc).with_touch(&touch, None, 320, 240)
        // echo reference: the AW88298's SPK_VOP through C102 (1 µF) and R40 (150k) into AEC_P, the ES7210's
        // MIC3P (Sch_M5_CoreS3_v1.0 sheet 5)
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_out(PIN_I2S_OUT, &amp).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_spi(spi);
    // the SE leaves out the camera, the IMU with its magnetometer and the light sensor
    if se { return b.with_i2c(bus); }
    let (imu, camera, mag, light) = (shared(Bmi270::new()), shared(Gc0308::new()), shared(Bmm150::new()), shared(Ltr553::new(LightVariant::Ltr553)));
    // the BMM150 hangs on the BMI270's auxiliary interface, not on the SoC's bus
    imu.lock().unwrap().attach_aux(0x10, Box::new(chips::OnBus { chip: mag.clone(), pins: None }));
    // the GC0308's SCCB side answers at 0x21 on the internal bus (M5GFX takes a board without it
    // for a CoreS3 SE); its PWDN and RESET are not on SoC pins
    let bus = bus.chip(0x69, &imu).chip(0x21, &camera).chip(0x23, &light);
    b.with_imu(&imu).with_mag(&mag).with_light(&light).with_camera(&camera, None, None).with_i2c(bus)
}

pub fn board() -> Board { build(false) }
pub fn board_se() -> Board { build(true) }

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device("cores3"), build: Box::new(board) }, Device { info: family().device("cores3-se"), build: Box::new(board_se) }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use esp_periph::i2c::I2cDevice;
    use esp_soc::board::BoardModel;

    fn endpoint(b: &mut Board, addr: u8) -> Box<dyn I2cDevice> { b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == addr).unwrap().2 }
    fn i2c_write(b: &mut Board, addr: u8, reg: u8, v: u8) { let mut d = endpoint(b, addr); d.start(false); d.write(reg); d.write(v); d.stop(); b.advance_to(0); }
    fn i2c_read(b: &mut Board, addr: u8, reg: u8) -> u8 { let mut d = endpoint(b, addr); d.start(false); d.write(reg); d.start(true); let v = d.read(); d.stop(); b.advance_to(0); v }

    #[test]
    fn the_expander_releases_the_display_and_passes_the_touch_interrupt_on() {
        let mut b = board();
        assert!(b.rails.panel_reset, "the expander's outputs leave reset low");
        i2c_write(&mut b, 0x58, 0x05, 0x0c);                  // P1_2, P1_3 inputs
        i2c_write(&mut b, 0x58, 0x03, 0x02);                  // P1_1 high: LCD out of reset
        assert!(!b.rails.panel_reset);
        i2c_write(&mut b, 0x58, 0x02, 0x01);                  // P0_0 high: touch out of reset
        assert!(!b.rails.touch_reset);
        i2c_read(&mut b, 0x58, 0x01);
        b.take_edges();
        b.touch(100, 100, true);
        assert!(b.take_edges().iter().any(|e| e.pin == PIN_IO_INT && !e.level), "the interrupt reaches GPIO21");
        i2c_read(&mut b, 0x58, 0x01);                         // reading port 1 clears it
        assert!(b.input_levels().contains(&(PIN_IO_INT, true)));
    }

    #[test]
    fn the_backlight_is_dldo1() {
        let mut b = board();
        i2c_write(&mut b, 0x34, 0x99, 28);                    // 3.3 V
        i2c_write(&mut b, 0x34, 0x90, 0x80);
        assert!((b.rails.backlight - 1.0).abs() < 1e-9);
    }

    fn i2c_write16(b: &mut Board, addr: u8, reg: u8, v: u16) { let mut d = endpoint(b, addr); d.start(false); d.write(reg); for x in v.to_be_bytes() { d.write(x); } d.stop(); b.advance_to(0); }

    /// The host's sound reaches GPIO14 through the ES7210 once ALDO2 supplies it and a driver
    /// started it (M5Unified's sequence, shortened to what matters), at its gain.
    #[test]
    fn the_microphones_reach_the_i2s_input_through_the_es7210() {
        let mut b = board();
        assert_eq!(b.i2s_input(PIN_I2S_IN, 16_000, 2, 1), None, "not started");
        i2c_write(&mut b, 0x34, 0x90, 0x02);                  // ALDO2 on
        for (r, v) in [(0x00, 0xff), (0x00, 0x41), (0x06, 0x00), (0x43, 0x1b), (0x44, 0x1b), (0x47, 0x00), (0x48, 0x00), (0x4b, 0x00), (0x4c, 0xff)] { i2c_write(&mut b, 0x40, r, v); }
        b.mic_input(16_000, &[1000, 2000]);
        assert_eq!(b.i2s_input(PIN_I2S_IN, 16_000, 2, 2), Some(vec![1413, 1413, 2825, 2825]), "both microphones at 33 dB");
        i2c_write(&mut b, 0x34, 0x90, 0x00);                  // ALDO2 off: the ES7210 loses its registers
        i2c_write(&mut b, 0x34, 0x90, 0x02);
        assert_eq!(b.i2s_input(PIN_I2S_IN, 16_000, 2, 1), None);
    }

    /// GPIO13 reaches the speaker through the AW88298 while ALDO1 supplies it, the expander's
    /// P0_2 holds it out of reset and its I2S input is on.
    #[test]
    fn the_speaker_plays_gpio13_through_the_aw88298() {
        let mut b = board();
        let play = |b: &mut Board| { let mut s = [1000i16, -1000]; b.i2s_output(PIN_I2S_OUT, 48_000, 1, &mut s); s };
        assert_eq!(play(&mut b), [0, 0]);
        i2c_write(&mut b, 0x34, 0x90, 0x01);                  // ALDO1 on
        i2c_write(&mut b, 0x58, 0x02, 0x04);                  // P0_2 high: out of reset
        for (r, v) in [(0x61, 0x0673), (0x04, 0x4040), (0x05, 0x0008), (0x06, 0x14c9), (0x0c, 0x0064)] { i2c_write16(&mut b, 0x36, r, v); }
        assert_eq!(play(&mut b), [1000, -1000]);
        assert_eq!(b.rails.outputs, vec![("speaker", 1.0)]);
        i2c_write(&mut b, 0x58, 0x02, 0x00);                  // reset asserted
        assert_eq!(play(&mut b), [0, 0]);
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
