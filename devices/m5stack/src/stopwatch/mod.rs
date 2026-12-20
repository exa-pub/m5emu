//! M5Stack StopWatch: an ESP32-S3R8 (8 MB octal PSRAM) with 16 MB of flash (W25Q128JVPIQ), a
//! round 1.75" 466 × 466 AMOLED with a CO5300 on quad SPI and a CST820B touch panel over it, an
//! ES8311 codec with an AW8737A amplifier and an analog microphone, a BMI270, an RX8130CE clock,
//! the M5PM1 power MCU, the M5IOE1 IO expander that switches the panel, the codec, the amplifier
//! and the vibration motor, and two keys.
//!
//! | GPIO | wired to                        | GPIO | wired to                             |
//! | ---- | ------------------------------- | ---- | ------------------------------------ |
//! | 47, 48 | I2C SDA, SCL (ES8311 0x18, CST820B 0x15, M5IOE1 0x4F, M5PM1 0x6E, BMI270 0x68, RX8130CE 0x32) | 13 | touch INT |
//! | 39, 40 | AMOLED CS, SCLK               | 41, 42, 46, 45 | AMOLED QSPI data 0..3      |
//! | 38   | AMOLED TE                       | 18, 17, 15 | I2S MCLK, BCLK, LRCK           |
//! | 21, 16 | I2S data to and from the ES8311 | 2, 1 | KEY A, KEY B (low = pressed)       |
//!
//! M5IOE1 (0x4F): IO3 codec power, IO4 touch reset, IO5 AMOLED reset, IO8 AMOLED power, IO9
//! vibration motor, IO10 AW8737A enable (all high = on, resets low = asserted). M5PM1 (0x6E): G2
//! the charger's status (low = charging).
//!
//! Pins from xiaozhi-esp32 `main/boards/m5stack/stopwatch` (config.h and `m5stack_stopwatch.cc`:
//! the M5IOE1 pins are driven push-pull, the CO5300 starts with a column gap of 6 and its
//! brightness in WRDISBV) and the schematic `C152-SCH_Stopwatch_PRJ_Main_VA_20251201` as the
//! README summarises it (the parts on the I2C bus). The touch panel's reset is the M5IOE1's IO4.
//!
//! Guesses (README, known discrepancies): the RX8130CE's address (0x32) and the BMI270's (0x68)
//! are the parts' defaults, not read off the schematic; the AMOLED is only lit while the M5IOE1's
//! IO8 drives its supply high; the CH442E switch on the expansion port is not modelled.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring, NO_PIN};
use chips::audio::aw8737a::{self, Aw8737a};
use chips::audio::es8311::{self, Es8311};
use chips::display::co5300::CO5300_466X466;
use chips::io_expander::m5ioe1::{self, M5ioe1};
use chips::io_expander::IoExpander;
use chips::motion::bmi270::Bmi270;
use chips::power::m5pm1::{self, M5pm1};
use chips::rtc::rx8130ce::Rx8130ce;
use chips::touch::cst816;
use std::sync::OnceLock;

pub const PIN_KEY_B: u8 = 1;
pub const PIN_KEY_A: u8 = 2;
pub const PIN_TOUCH_INT: u8 = 13;
pub const PIN_I2S_IN: u8 = 16;
pub const PIN_I2S_OUT: u8 = 21;
pub const PIN_LCD_TE: u8 = 38;
pub const PIN_LCD_CS: u8 = 39;
pub const PIN_LCD_SCLK: u8 = 40;
pub const PIN_LCD_D0: u8 = 41;
pub const PIN_I2C_SDA: u8 = 47;
pub const PIN_I2C_SCL: u8 = 48;

/// M5IOE1 pins (0-based: IO1 is 0)
const IOE_CODEC_POWER: u8 = 2;
const IOE_TOUCH_RESET: u8 = 3;
const IOE_LCD_RESET: u8 = 4;
const IOE_LCD_POWER: u8 = 7;
const IOE_MOTOR: u8 = 8;
const IOE_PA: u8 = 9;
/// M5PM1 GPIO with the charger's status
const PM_CHARGING: u8 = 2;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct StopwatchWiring { ioe: Shared<M5ioe1>, pm: Shared<M5pm1>, amp: Shared<Aw8737a> }
impl Wiring for StopwatchWiring {
    fn rails(&self, _: &Lines) -> Rails {
        let io = self.ioe.lock().unwrap();
        let on = |n| io.output(n) == Some(true);
        let codec = on(IOE_CODEC_POWER);
        let pa = codec && on(IOE_PA);
        self.amp.lock().unwrap().set_ctrl(pa);
        Rails { panel_power: on(IOE_LCD_POWER), panel_reset: io.output(IOE_LCD_RESET) == Some(false), touch_reset: io.output(IOE_TOUCH_RESET) == Some(false),
                // an AMOLED makes its own light: the brightness is its WRDISBV register
                backlight: 1.0, audio_in_power: codec, audio_out_power: codec,
                outputs: vec![("speaker", pa as u8 as f64), ("vibration", on(IOE_MOTOR) as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 0 }
    fn load_ma(&self, r: &Rails) -> f64 { 90.0 + 60.0 * r.panel_power as u8 as f64 }
    /// The charger reports "not charging" on the PM1's G2.
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> {
        self.pm.lock().unwrap().set_input(PM_CHARGING, true);
        Vec::new()
    }
}

pub fn board() -> Board {
    let (ioe, pm, imu, rtc) = (shared(M5ioe1::new()), shared(M5pm1::new()), shared(Bmi270::new()), shared(Rx8130ce::new()));
    let (codec, amp) = (shared(Es8311::new()), shared(aw8737a::new()));
    let touch = shared(chips::touch::cst820::new());
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(es8311::address(false), &codec).chip(cst816::ADDRESS, &touch)
        .chip(m5ioe1::ADDRESS, &ioe).chip(m5pm1::ADDRESS, &pm).chip(0x68, &imu).chip(0x32, &rtc);
    let lcd = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_D0, None).panel(CO5300_466X466, PIN_LCD_CS, NO_PIN).te(PIN_LCD_TE);
    Board::new(family().device("stopwatch"), StopwatchWiring { ioe, pm, amp: amp.clone() })
        .with_imu(&imu).with_rtc(&rtc).with_touch(&touch, Some(PIN_TOUCH_INT), 466, 466)
        .with_key("a", PIN_KEY_A).with_key("b", PIN_KEY_B)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp)
        .with_i2c(i2c).with_spi(lcd).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("stopwatch"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    fn wr(b: &mut Board, reg: u8, v: u8) {
        let mut d = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == m5ioe1::ADDRESS).unwrap().2;
        d.start(false); d.write(reg); d.write(v); d.stop(); b.advance_to(0);
    }

    #[test]
    fn the_expander_powers_the_panel_and_the_amplifier() {
        let mut b = board();
        assert!(!b.rails.panel_power);
        wr(&mut b, 0x03, 0x94);                              // IO3, IO5, IO8 outputs
        wr(&mut b, 0x04, 0x02);                              // IO10 output
        wr(&mut b, 0x05, 0x94);
        wr(&mut b, 0x06, 0x02);
        assert!(b.rails.panel_power && !b.rails.panel_reset);
        assert_eq!(b.rails.outputs[0], ("speaker", 1.0));
        wr(&mut b, 0x05, 0x84);                              // IO5 low: the AMOLED's reset
        assert!(b.rails.panel_reset);
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
