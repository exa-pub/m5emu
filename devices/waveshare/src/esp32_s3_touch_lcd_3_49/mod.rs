//! Waveshare ESP32-S3-Touch-LCD-3.49, V1 and V2: an ESP32-S3R8 (8 MB octal PSRAM) with 16 MB of
//! flash in a blue bar, a 172 × 640 IPS bar panel with an AXS15231B on quad SPI mounted lying
//! down, the AXS15231B's touch side on an I2C bus of its own, and on the main I2C bus a TCA9554
//! IO expander, an ES8311 codec with an NS4150B amplifier, an ES7210 microphone ADC, a
//! PCF85063A clock and a QMI8658 IMU; a microSD slot on SPI, BOOT, PWR (with a soft power latch)
//! and RESET keys.
//!
//! | GPIO | wired to                       | GPIO | wired to                            |
//! | ---- | ------------------------------ | ---- | ----------------------------------- |
//! | 0    | BOOT key (low = pressed)       | 16   | PWR key (low = pressed, through D4) |
//! | 4    | cell voltage                   | 17, 18 | touch I2C SDA, SCL                |
//! | 6    | I2S data in from the ES7210    | 38, 39, 40, 41 | microSD CS, MOSI, MISO, SCLK |
//! | 7, 15, 46 | I2S MCLK, BCLK, LRCK      | 45   | I2S data out to the ES8311          |
//! | 9, 10 | LCD CS, SCLK                  | 47, 48 | I2C SDA, SCL                      |
//! | 11..14 | LCD QSPI data 0..3           |      |                                     |
//! | V1: 8, 21, 42 | backlight (low = bright), LCD reset, TCA9554 INT | V2: 42, 21, 8 | backlight, LCD TE, TCA9554 INT |
//!
//! TCA9554 (0x20): EXIO0 = touch INT, EXIO1 = BL_EN (the backlight converter's enable, pulled up
//! by R22), EXIO2/3 = QMI8658 INT1/2, EXIO4 = PCF85063A INT, EXIO5 = LCD TE (V1) or LCD reset
//! (V2), EXIO6 = SYS_EN (the battery latch), EXIO7 = NS_MODE (the NS4150B's CTRL).
//!
//! From the schematic (`ESP32-S3-Touch-LCD-3.49-Schematic.pdf`: the GPIO table, I/O Extensions,
//! LCD_Backlight, KEY&POWER; it shows the V1 pin-out, with 0R options for V2), the product page's
//! V2 notes (LCD_TE and LCD_RESET swapped, LCD_BL and EXIO_INT swapped) and xiaozhi-esp32's
//! boards (`main/boards/waveshare/esp32-s3-touch-lcd-3.49/config.h` and `-v2/config.h`,
//! `waveshare-s3-touch-lcd-3.49.cc`). The backlight converter (AP3032) takes GPIO8 / GPIO42 into
//! its feedback node: the higher the pin's average level, the dimmer the light (xiaozhi drives
//! it inverted). Not modelled: the battery latch (USB keeps the board on), the cell voltage, the
//! RESET key (it is the SoC's CHIP_PU).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring, NO_PIN};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::axs15231b::AXS15231B_172X640;
use chips::touch::axs15231b::Axs15231bTouch;
use chips::io_expander::tca9554::{Pca953x, Variant as ExpanderVariant};
use chips::io_expander::IoExpander;
use chips::motion::qmi8658::Qmi8658;
use chips::rtc::pcf85063a::Pcf85063a;
use chips::storage::sdcard::SdCard;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_I2S_IN: u8 = 6;
pub const PIN_LCD_CS: u8 = 9;
pub const PIN_LCD_SCLK: u8 = 10;
pub const PIN_LCD_D0: u8 = 11;
pub const PIN_PWR_KEY: u8 = 16;
pub const PIN_TOUCH_SDA: u8 = 17;
pub const PIN_TOUCH_SCL: u8 = 18;
pub const PIN_I2S_OUT: u8 = 45;
pub const PIN_I2C_SDA: u8 = 47;
pub const PIN_I2C_SCL: u8 = 48;

const EXIO_TOUCH_INT: u8 = 0;
const EXIO_BL_EN: u8 = 1;
const EXIO_RTC_INT: u8 = 4;
const EXIO_5: u8 = 5;
const EXIO_NS_MODE: u8 = 7;

/// What moved between the revisions.
#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Revision { V1, V2 }
impl Revision {
    fn id(self) -> &'static str { match self { Revision::V1 => "esp32-s3-touch-lcd-3.49", Revision::V2 => "esp32-s3-touch-lcd-3.49-v2" } }
    fn backlight(self) -> u8 { match self { Revision::V1 => 8, Revision::V2 => 42 } }
    fn expander_int(self) -> u8 { match self { Revision::V1 => 42, Revision::V2 => 8 } }
}

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Lcd349Wiring { rev: Revision, io: Shared<Pca953x>, pa: Shared<Ns4150b>, rtc: Shared<Pcf85063a>, touch: Shared<Axs15231bTouch> }
impl Wiring for Lcd349Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let io = self.io.lock().unwrap();
        // an expander pin left an input reads its pull-up: BL_EN (R22) on, NS_MODE off (a guess)
        let pa = io.output(EXIO_NS_MODE) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        let bl_en = io.output(EXIO_BL_EN) != Some(false);
        // the pin into the converter's feedback dims it as its level rises; floating, it is full
        let backlight = if bl_en { 1.0 - lines.average(self.rev.backlight(), 0.0) } else { 0.0 };
        let panel_reset = match self.rev {
            Revision::V1 => lines.driven(21) == Some(false),
            Revision::V2 => io.output(EXIO_5) == Some(false),
        };
        Rails { powered: true, panel_power: true, card_power: true, panel_reset, touch_reset: false, backlight,
                audio_in_power: true, audio_out_power: true, outputs: vec![("speaker", pa as u8 as f64)] }
    }
    fn watched_pins(&self) -> u64 { 1 << self.rev.backlight() | 1 << 21 }
    fn load_ma(&self, r: &Rails) -> f64 { 110.0 + 120.0 * r.backlight }
    /// The touch, clock and IMU interrupts reach the SoC through the expander's INT.
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> {
        let mut io = self.io.lock().unwrap();
        io.set_input(EXIO_TOUCH_INT, !self.touch.lock().unwrap().int_low());
        io.set_input(EXIO_RTC_INT, !self.rtc.lock().unwrap().int_low());
        vec![(self.rev.expander_int(), !io.int_low())]
    }
}

fn build(rev: Revision) -> Board {
    let (io, rtc, imu) = (shared(Pca953x::new(ExpanderVariant::Tca9554)), shared(Pcf85063a::new()), shared(Qmi8658::new()));
    let (codec, adc, pa) = (shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()));
    let touch = shared(Axs15231bTouch::default());
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x20, &io).chip(0x51, &rtc).chip(0x6b, &imu)
        .chip(chips::audio::es8311::address(false), &codec).chip(0x40, &adc);
    let touch_bus = I2cBus::new(PIN_TOUCH_SDA, PIN_TOUCH_SCL).chip(chips::touch::axs15231b::ADDRESS, &touch);
    let mut lcd = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_D0, None).panel(AXS15231B_172X640, PIN_LCD_CS, NO_PIN);
    if rev == Revision::V2 { lcd = lcd.te(21); }
    let sd = SpiBus::new(41, 39, Some(40)).card(38, Some(SdCard::formatted(64)));
    Board::new(family().device(rev.id()), Lcd349Wiring { rev, io: io.clone(), pa: pa.clone(), rtc: rtc.clone(), touch: touch.clone() })
        .with_rtc(&rtc).with_imu(&imu).with_touch(&touch, None, 172, 640)
        .with_key("boot", PIN_BOOT).with_key("pwr", PIN_PWR_KEY)
        // echo reference: the ES8311's OUTP into ADC_MIC3_P through the AEC divider (2.2k, 470 nF,
        // 10k/20k, 220 nF), ESP32-S3-Touch-LCD-3.49 schematic, block "AEC"
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_i2c(i2c).with_i2c(touch_bus).with_spi(lcd).with_spi(sd).ready()
}

pub fn board_v1() -> Board { build(Revision::V1) }
pub fn board_v2() -> Board { build(Revision::V2) }

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device(Revision::V1.id()), build: Box::new(board_v1) },
         Device { info: family().device(Revision::V2.id()), build: Box::new(board_v2) }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    fn i2c_write(b: &mut Board, addr: u8, reg: u8, v: u8) {
        let mut d = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == addr).unwrap().2;
        d.start(false); d.write(reg); d.write(v); d.stop(); b.advance_to(0);
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn the_backlight_dims_as_its_pin_rises_and_ns_mode_enables_the_amplifier() {
        let mut b = board_v1();
        assert_eq!(b.rails.backlight, 1.0, "BL_EN pulled up, GPIO8 floating");
        b.gpio_output_at(0, &[(8, true)], 1 << 8, 1 << 8);
        assert_eq!(b.rails.backlight, 0.0);
        assert_eq!(b.rails.outputs, vec![("speaker", 0.0)]);
        i2c_write(&mut b, 0x20, 0x03, 0x3f);                  // EXIO6, EXIO7 outputs
        i2c_write(&mut b, 0x20, 0x01, 0xc0);                  // both high, as xiaozhi sets them
        assert_eq!(b.rails.outputs, vec![("speaker", 1.0)]);
    }

    #[test]
    fn v2_resets_the_panel_through_exio5() {
        let mut b = board_v2();
        assert!(!b.rails.panel_reset);
        i2c_write(&mut b, 0x20, 0x01, 0x00);
        i2c_write(&mut b, 0x20, 0x03, 0xdf);                  // EXIO5 an output, low
        assert!(b.rails.panel_reset);
    }
}
