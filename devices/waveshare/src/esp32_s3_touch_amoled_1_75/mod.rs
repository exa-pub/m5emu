//! Waveshare ESP32-S3-Touch-AMOLED-1.75 and 1.75C: an ESP32-S3R8 (8 MB octal PSRAM) with 16 MB
//! of flash (32 MB on the 1.75C image), a round 466 × 466 AMOLED with a CO5300 on quad SPI and a
//! CST9217 touch controller over it, and on one I2C bus an AXP2101, an ES8311 codec with an
//! NS4150B amplifier, an ES7210 microphone ADC and a QMI8658 IMU. The bare 1.75 board adds a
//! TCA9554 IO expander, a PCF85063A clock and a microSD slot; the 1.75C sits in an aluminium
//! case without them.
//!
//! | GPIO | wired to                       | GPIO | wired to                            |
//! | ---- | ------------------------------ | ---- | ----------------------------------- |
//! | 0    | BOOT key (low = pressed)       | 12, 38 | AMOLED CS, SCLK                   |
//! | 4..7 | AMOLED QSPI data 0..3          | 13   | AMOLED TE                            |
//! | 8    | I2S data out to the ES8311     | 10   | I2S data in from the ES7210         |
//! | 9, 45 | I2S BCLK, LRCK                | 11   | CST9217 INT                         |
//! | 14, 15 | I2C SCL, SDA                 | 46   | NS4150B CTRL (high = on)            |
//! | 1.75: 42 | I2S MCLK                   | 1.75C: 16 | I2S MCLK                       |
//! | 1.75: 39, 40 | AMOLED reset, touch reset | 1.75C: 1, 2 | AMOLED reset, touch reset   |
//! | 1.75: 1, 2, 3, 41 | microSD MOSI, SCK, MISO, CS | 1.75C: 3 | PWR key (high = pressed) |
//!
//! TCA9554 (1.75, I2C 0x20): EXIO3 = PCF85063A INT, EXIO4 = PWR key (high = pressed), EXIO5 =
//! AXP2101 IRQ, EXIO6 = QMI8658 INT1, EXIO7 = GNSS reset (GPS version). The PWR key pulls the
//! AXP2101's PWRON low and, through the BSS138 T1, lets SYS_OUT rise to its pull-up.
//!
//! From the schematics (`ESP32-S3-Touch-AMOLED-1.75.pdf` and
//! `ESP32-S3-Touch-AMOLED-1.75C-schematic.pdf`, page 1: the GPIO tables, KEYS, I/O Extensions),
//! Waveshare's ESP-IDF BSP (`waveshare/esp32_s3_touch_amoled_1_75` 3.0.2, whose touch is
//! mirrored in both axes) and xiaozhi-esp32's board
//! (`main/boards/waveshare/esp32-s3-touch-amoled-1.75/config.h`, `esp32-s3-touch-amoled-1.75.cc`).
//! The AMOLED's brightness is its own WRDISBV register; the panel and the codecs hang on the
//! AXP2101's DCDC1 3.3 V rail. Not modelled: the battery's fuel gauge beyond the AXP2101's, the
//! GNSS module, the SD card in SDMMC mode.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, TouchMount, Wiring, NO_PIN};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::co5300::CO5300_466X466;
use chips::io_expander::tca9554::{Pca953x, Variant as ExpanderVariant};
use chips::io_expander::IoExpander;
use chips::motion::qmi8658::Qmi8658;
use chips::power::axp2101::{Axp2101, Ldo};
use chips::rtc::pcf85063a::Pcf85063a;
use chips::storage::sdcard::SdCard;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_LCD_D0: u8 = 4;
pub const PIN_I2S_OUT: u8 = 8;
pub const PIN_I2S_IN: u8 = 10;
pub const PIN_TOUCH_INT: u8 = 11;
pub const PIN_LCD_CS: u8 = 12;
pub const PIN_LCD_TE: u8 = 13;
pub const PIN_I2C_SCL: u8 = 14;
pub const PIN_I2C_SDA: u8 = 15;
pub const PIN_LCD_SCLK: u8 = 38;
pub const PIN_PA: u8 = 46;

/// What differs between the two boards.
#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Model { Amoled175, Amoled175C }
impl Model {
    fn id(self) -> &'static str { match self { Model::Amoled175 => "esp32-s3-touch-amoled-1.75", Model::Amoled175C => "esp32-s3-touch-amoled-1.75c" } }
    /// AMOLED reset and touch reset
    fn resets(self) -> (u8, u8) { match self { Model::Amoled175 => (39, 40), Model::Amoled175C => (1, 2) } }
}

/// TCA9554 pins of the 1.75
const EXIO_RTC_INT: u8 = 3;
const EXIO_PWR_KEY: u8 = 4;
const EXIO_PMU_IRQ: u8 = 5;
/// the 1.75C's PWR key line
const PIN_PWR_KEY_175C: u8 = 3;

/// ALDO1 (A3V3, the ES7210's supply, xiaozhi's "MIC") starts at 3.3 V, as on the
/// ESP32-S3-Touch-LCD-1.83 of the same design: a guess, the factory programming is not documented.
const AXP2101_OTP: &[(u8, u8)] = &[(0x90, 0x01), (0x92, 0x1c)];

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct AmoledWiring { model: Model, pmic: Shared<Axp2101>, pa: Shared<Ns4150b>, io: Option<(Shared<Pca953x>, Shared<Pcf85063a>)> }
impl Wiring for AmoledWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let p = self.pmic.lock().unwrap();
        let (lcd_reset, touch_reset) = self.model.resets();
        // the NS4150B's CTRL follows GPIO46 (held off while the pin floats: a guess)
        let pa = lines.driven(PIN_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        Rails { powered: p.powered, panel_power: true, card_power: true,
                panel_reset: lines.driven(lcd_reset) == Some(false), touch_reset: lines.driven(touch_reset) == Some(false),
                // an AMOLED makes its own light: the brightness is its WRDISBV register
                backlight: 1.0,
                audio_in_power: p.ldo_on(Ldo::Aldo1), audio_out_power: true,
                outputs: vec![("speaker", pa as u8 as f64)] }
    }
    fn watched_pins(&self) -> u64 { let (a, b) = self.model.resets(); 1 << PIN_PA | 1 << a | 1 << b }
    fn load_ma(&self, _: &Rails) -> f64 { 150.0 }
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> {
        let pmic = self.pmic.lock().unwrap();
        match &self.io {
            // the 1.75's key, clock and PMU interrupts reach the SoC only by polling the expander
            Some((io, rtc)) => {
                let mut io = io.lock().unwrap();
                io.set_input(EXIO_PWR_KEY, pmic.key_down());
                io.set_input(EXIO_RTC_INT, !rtc.lock().unwrap().int_low());
                io.set_input(EXIO_PMU_IRQ, true);
                Vec::new()
            }
            None => vec![(PIN_PWR_KEY_175C, pmic.key_down())],
        }
    }
}

fn build(model: Model) -> Board {
    let (pmic, imu) = (shared(Axp2101::with_otp(AXP2101_OTP)), shared(Qmi8658::new()));
    let (codec, adc, pa) = (shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()));
    let touch = shared(chips::touch::cst9217::new(466, 466));
    // ES8311 CE low (0x18), ES7210 0x40, QMI8658 SA0 high (0x6B), CST9217 0x5A
    let mut i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x34, &pmic).chip(0x6b, &imu).chip(chips::audio::es8311::address(false), &codec)
        .chip(0x40, &adc).chip(chips::touch::cst9217::ADDRESS, &touch);
    let lcd = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_D0, None).panel(CO5300_466X466, PIN_LCD_CS, NO_PIN).te(PIN_LCD_TE);
    let mut io = None;
    let mut sd = None;
    if model == Model::Amoled175 {
        let (expander, rtc) = (shared(Pca953x::new(ExpanderVariant::Tca9554)), shared(Pcf85063a::new()));
        i2c = i2c.chip(0x20, &expander).chip(0x51, &rtc);
        sd = Some(SpiBus::new(2, 1, Some(3)).card(41, Some(SdCard::formatted(64))));
        io = Some((expander, rtc));
    }
    let rtc = io.as_ref().map(|(_, r)| r.clone());
    let mut b = Board::new(family().device(model.id()), AmoledWiring { model, pmic: pmic.clone(), pa: pa.clone(), io })
        .with_pmic(&pmic).with_imu(&imu)
        .with_touch(&touch, Some(PIN_TOUCH_INT), 466, 466).touch_mounted(TouchMount { mirror_x: true, mirror_y: true, ..Default::default() })
        .with_key("boot", PIN_BOOT)
        // echo reference: the ES8311's OUTP into ADC_MIC3_P through the AEC divider (2.2k, 470 nF,
        // 10k/20k, 220 nF), ESP32-S3-Touch-AMOLED-1.75 and 1.75C schematics, block "AEC"
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_i2c(i2c).with_spi(lcd);
    if let Some(rtc) = rtc { b = b.with_rtc(&rtc); }
    if let Some(sd) = sd { b = b.with_spi(sd); }
    b.ready()
}

pub fn board_175() -> Board { build(Model::Amoled175) }
pub fn board_175c() -> Board { build(Model::Amoled175C) }

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device(Model::Amoled175.id()), build: Box::new(board_175) },
         Device { info: family().device(Model::Amoled175C.id()), build: Box::new(board_175c) }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn the_pwr_key_reaches_the_expander_on_the_175_and_gpio3_on_the_175c() {
        let press = |b: &mut Board| { b.host_command(&esp_soc::json::parse_json(r#"{"t":"key","name":"power","down":true}"#).unwrap()).unwrap(); b.advance_to(240_000_000 / 100); };
        let mut c = board_175c();
        press(&mut c);
        assert!(c.input_levels().contains(&(PIN_PWR_KEY_175C, true)));
        let mut b = board_175();
        press(&mut b);
        let mut d = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == 0x20).unwrap().2;
        d.start(false); d.write(0x00); d.start(true);
        assert_ne!(d.read() & 1 << EXIO_PWR_KEY, 0, "EXIO4 high while the key is held");
    }

    #[test]
    fn touch_is_mirrored_in_both_axes() {
        let mut b = board_175();
        b.touch(10, 20, true);
        let t = b.touch.as_ref().unwrap();
        assert_eq!(t.panel_point(10, 20), (455, 445));
    }
}
