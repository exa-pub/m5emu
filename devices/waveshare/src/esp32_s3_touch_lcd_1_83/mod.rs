//! Waveshare ESP32-S3-Touch-LCD-1.83: an ESP32-S3R8 (8 MB octal PSRAM) with 16 MB of flash, a
//! 240 × 284 ST7789P IPS panel on SPI, and on one I2C bus an AXP2101 that makes the board's
//! 3.3 V and the audio supply, a CST816D touch controller, an ES8311 codec (speaker side, through
//! an NS4150B amplifier), an ES7210 microphone ADC (two microphones and the echo reference), a
//! PCF85063A clock and a QMI8658 IMU; a microSD slot, a BOOT key and a PWR key.
//!
//! | GPIO | wired to                     | GPIO | wired to                              |
//! | ---- | ---------------------------- | ---- | ------------------------------------- |
//! | 0    | BOOT key (low = pressed)     | 12   | PCF85063A INT                         |
//! | 1, 2, 3, 42 | microSD CMD/MOSI, CLK, D0/MISO, CS | 13 | CST816D INT                |
//! | 4, 5 | LCD D/C, CS                  | 14, 15 | I2C SCL, SDA                        |
//! | 6, 7 | LCD SCL, SDA (SPI clock, data) | 16, 9, 45 | I2S MCLK, BCLK, LRCK           |
//! | 8    | I2S data out to the ES8311   | 10   | I2S data in from the ES7210 (SDOUT1)  |
//! | 11, 21 | QMI8658 INT1, INT2         | 38, 39 | LCD reset, touch reset (low = reset) |
//! | 40   | backlight (PWM, high = lit)  | 41   | PWR key (high = pressed, through T1)  |
//! | 46   | NS4150B CTRL (high = on)     |      |                                       |
//!
//! From the schematic (`ESP32-S3-Touch-LCD-1.83-schematic.pdf`, page 1: the GPIO table, KEYS,
//! PMC, Codec, ADC), Waveshare's ESP-IDF BSP (`waveshare/esp32_s3_touch_lcd_1_83` 2.0.0,
//! `include/bsp/esp32_s3_touch_lcd_1_83.h`) and xiaozhi-esp32's board
//! (`main/boards/waveshare/esp32-s3-touch-lcd-1.83/config.h`, `esp32-s3-touch-lcd-1.83.cc`).
//!
//! The AXP2101's DCDC1 is the 3.3 V rail of the SoC and every chip; ALDO1 is A3V3, the analog
//! supply of the ES7210 (and of the ES8311's AVDD), which xiaozhi switches on as "MIC". Its PWROK
//! is the SoC's CHIP_PU. The PWR key pulls PWRON low and, through the BSS138 T1, lets GPIO41 rise
//! to its 10 k pull-up: the SoC reads the key high while it is held. The ES8311's ASDOUT is not
//! connected: the microphones reach the SoC only through the ES7210. The SD slot is wired for
//! both SPI and the SDMMC host in one-bit mode; only the SPI side is modelled (the BSP mounts it
//! with the SDMMC host, which the SoC model lacks — a known discrepancy).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::st7789::ST7789_240X284;
use chips::motion::qmi8658::Qmi8658;
use chips::power::axp2101::{Axp2101, Ldo};
use chips::rtc::pcf85063a::Pcf85063a;
use chips::storage::sdcard::SdCard;
use chips::touch::cst816::{Cst816, Variant as TouchVariant};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_SD_MOSI: u8 = 1;
pub const PIN_SD_CLK: u8 = 2;
pub const PIN_SD_MISO: u8 = 3;
pub const PIN_LCD_DC: u8 = 4;
pub const PIN_LCD_CS: u8 = 5;
pub const PIN_LCD_SCLK: u8 = 6;
pub const PIN_LCD_MOSI: u8 = 7;
/// I2S data: out to the ES8311, in from the ES7210
pub const PIN_I2S_OUT: u8 = 8;
pub const PIN_I2S_IN: u8 = 10;
pub const PIN_RTC_INT: u8 = 12;
pub const PIN_TOUCH_INT: u8 = 13;
pub const PIN_I2C_SCL: u8 = 14;
pub const PIN_I2C_SDA: u8 = 15;
pub const PIN_LCD_RESET: u8 = 38;
pub const PIN_TOUCH_RESET: u8 = 39;
pub const PIN_BACKLIGHT: u8 = 40;
pub const PIN_PWR_KEY: u8 = 41;
pub const PIN_SD_CS: u8 = 42;
pub const PIN_PA: u8 = 46;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

/// The AXP2101 starts ALDO1 (A3V3) at 3.3 V: Waveshare's factory firmware (XPowersLib's
/// `pmu_init` in esp-brookesia's settings) never writes the LDO enables, and its spectrum
/// analyser hears the microphones behind it. A guess from that; the OTP is not documented.
const AXP2101_OTP: &[(u8, u8)] = &[(0x90, 0x01), (0x92, 0x1c)];

#[derive(emu_snap::Snap)]
struct Lcd183Wiring { pmic: Shared<Axp2101>, pa: Shared<Ns4150b>, rtc: Shared<Pcf85063a> }
impl Wiring for Lcd183Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let p = self.pmic.lock().unwrap();
        // the NS4150B's CTRL follows GPIO46 (a pull-down holds it off while the pin floats: a guess)
        let pa = lines.driven(PIN_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        Rails { powered: p.powered, panel_power: true, card_power: true,
                panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), touch_reset: lines.driven(PIN_TOUCH_RESET) == Some(false),
                backlight: lines.average(PIN_BACKLIGHT, 0.0),
                audio_in_power: p.ldo_on(Ldo::Aldo1), audio_out_power: true,
                outputs: vec![("speaker", pa as u8 as f64)] }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA | 1 << PIN_LCD_RESET | 1 << PIN_TOUCH_RESET | 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 100.0 + 60.0 * r.backlight }
    /// The PWR key reaches GPIO41 inverted by T1; the clock's INT is open drain with a pull-up.
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> {
        vec![(PIN_PWR_KEY, self.pmic.lock().unwrap().key_down()), (PIN_RTC_INT, !self.rtc.lock().unwrap().int_low())]
    }
}

pub fn board() -> Board {
    let (pmic, touch, rtc, imu) = (shared(Axp2101::with_otp(AXP2101_OTP)), shared(Cst816::new(TouchVariant::Cst816d)), shared(Pcf85063a::new()), shared(Qmi8658::new()));
    let (codec, adc, pa) = (shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()));
    // ES8311 CE pulled low (0x18), ES7210 AD0 = AD1 = 0 (0x40), QMI8658 SA0 high (0x6B)
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x34, &pmic).chip(0x15, &touch).chip(0x51, &rtc).chip(0x6b, &imu)
        .chip(chips::audio::es8311::address(false), &codec).chip(0x40, &adc);
    let lcd = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7789_240X284, PIN_LCD_CS, PIN_LCD_DC);
    let sd = SpiBus::new(PIN_SD_CLK, PIN_SD_MOSI, Some(PIN_SD_MISO)).card(PIN_SD_CS, Some(SdCard::formatted(64)));
    Board::new(family().device("esp32-s3-touch-lcd-1.83"), Lcd183Wiring { pmic: pmic.clone(), pa: pa.clone(), rtc: rtc.clone() })
        .with_pmic(&pmic).with_rtc(&rtc).with_imu(&imu).with_touch(&touch, Some(PIN_TOUCH_INT), 240, 284)
        .with_key("boot", PIN_BOOT)
        // echo reference: the ES8311's OUTP into ADC_MIC3_P through the AEC divider (2.2k, 470 nF,
        // 10k/20k, 220 nF), ESP32-S3-Touch-LCD-1.83 schematic, block "AEC"
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_i2c(i2c).with_spi(lcd).with_spi(sd).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-s3-touch-lcd-1.83"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_periph::i2c::I2cDevice;
    use esp_soc::board::BoardModel;

    fn endpoint(b: &mut Board, addr: u8) -> Box<dyn I2cDevice> { b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == addr).unwrap().2 }
    fn i2c_write(b: &mut Board, addr: u8, reg: u8, v: u8) { let mut d = endpoint(b, addr); d.start(false); d.write(reg); d.write(v); d.stop(); b.advance_to(0); }
    fn drive(b: &mut Board, pins: &[(u8, bool)]) {
        let (mut en, mut lv) = (b.lines.out_enable, b.lines.out_level);
        for &(p, l) in pins { en |= 1 << p; if l { lv |= 1 << p } else { lv &= !(1 << p) } }
        b.gpio_output_at(0, &[], en, lv);
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn the_pwr_key_reads_high_on_gpio41() {
        let mut b = board();
        assert!(b.input_levels().contains(&(PIN_PWR_KEY, false)));
        b.host_command(&esp_soc::json::parse_json(r#"{"t":"key","name":"power","down":true}"#).unwrap()).unwrap();
        b.advance_to(240_000_000 / 100);
        assert!(b.input_levels().contains(&(PIN_PWR_KEY, true)));
    }

    #[test]
    fn resets_follow_their_pins() {
        let mut b = board();
        drive(&mut b, &[(PIN_LCD_RESET, false), (PIN_TOUCH_RESET, false)]);
        assert!(b.rails.panel_reset && b.rails.touch_reset);
        drive(&mut b, &[(PIN_LCD_RESET, true), (PIN_TOUCH_RESET, true)]);
        assert!(!b.rails.panel_reset && !b.rails.touch_reset);
    }

    /// xiaozhi's BoxAudioCodec: the ES8311 started by esp_codec_dev (shortened to the registers
    /// that open the DAC path), GPIO46 high for the NS4150B.
    #[test]
    fn the_speaker_plays_gpio8_through_the_es8311_and_the_ns4150b() {
        let mut b = board();
        let play = |b: &mut Board| { let mut s = [1000i16, 1000]; b.i2s_output(PIN_I2S_OUT, 24_000, 2, &mut s); s };
        for (r, v) in [(0x00, 0x80), (0x01, 0x3f), (0x0d, 0x01), (0x12, 0x00), (0x32, 0xbf), (0x09, 0x0c)] { i2c_write(&mut b, 0x18, r, v); }
        assert_eq!(play(&mut b), [0, 0], "the amplifier is off");
        drive(&mut b, &[(PIN_PA, true)]);
        assert_eq!(play(&mut b), [1000, 0]);
        assert_eq!(b.rails.outputs, vec![("speaker", 1.0)]);
    }

    /// ALDO1 (A3V3) supplies the ES7210; it starts on.
    #[test]
    fn the_microphones_need_aldo1() {
        let mut b = board();
        let start = |b: &mut Board| for (r, v) in [(0x00, 0xff), (0x00, 0x41), (0x06, 0x00), (0x43, 0x1a), (0x44, 0x1a), (0x47, 0x00), (0x48, 0x00), (0x4b, 0x00)] { i2c_write(b, 0x40, r, v); };
        start(&mut b);
        b.mic_input(16_000, &[1000, 1000]);
        assert!(b.i2s_input(PIN_I2S_IN, 16_000, 2, 1).is_some(), "ALDO1 starts on");
        i2c_write(&mut b, 0x34, 0x90, 0x00);
        start(&mut b);
        assert_eq!(b.i2s_input(PIN_I2S_IN, 16_000, 2, 1), None, "unpowered");
    }
}
