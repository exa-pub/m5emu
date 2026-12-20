//! Waveshare ESP32-S3-ePaper-1.54 V2 (ESP32-S3-PICO-1-N8R8: 8 MB flash, 8 MB octal PSRAM) and V1
//! (ESP32-S3FH4R2: 4 MB flash, 2 MB quad PSRAM): a white box with a 200 × 200 SSD1681 e-paper on
//! SPI, an ES8311 codec (speaker through an NS4150B, one analog microphone), a PCF85063A clock and
//! an SHTC3 on one I2C bus, a green LED, BOOT and PWR keys, an ETA6098 charger with a battery
//! latch, and a microSD slot wired for the SDMMC host only.
//!
//! | GPIO | wired to                       | GPIO | wired to                            |
//! | ---- | ------------------------------ | ---- | ----------------------------------- |
//! | 0    | BOOT key (low = pressed)       | 14, 15, 38 | I2S MCLK, BCLK, LRCK          |
//! | 3    | green LED (low = lit)          | 16   | I2S data in from the ES8311 (ASDOUT) |
//! | 4    | cell voltage / 2               | 17   | BAT_Control: holds the cell on      |
//! | 5    | PCF85063A INT                  | 18   | PWR key (low = pressed)             |
//! | 6    | e-paper supply (low = on, Q2)  | 39, 40, 41 | microSD CLK, D0, CMD (SDMMC)  |
//! | 8    | e-paper BUSY (high = busy)     | 42   | audio supply A3V3 / PAVCC (low = on, Q6) |
//! | 9, 10, 11 | e-paper reset, D/C, CS    | 45   | I2S data out to the ES8311 (DSDIN)  |
//! | 12, 13 | e-paper SCLK, SDI            | 46   | NS4150B CTRL (high = on, R69 pull-down) |
//! | 47, 48 | I2C SDA, SCL                 |      |                                     |
//!
//! From the schematic (`04_Hardware/Schematics/ESP32-S3-Touch-ePaper-1.54-Schematic.pdf`, the GPIO
//! table and the net labels by U9), Waveshare's factory program
//! (`02_Example/ESP-IDF/V2/11_FactoryProgram/components/port_bsp/epaper_config.h`,
//! `port_power.cpp`, `externlib/codec_board/board_cfg.txt`; the V1 files are the same) and
//! xiaozhi-esp32's board (`main/boards/waveshare/esp32-s3-epaper-1.54/config.h`). The e-paper's
//! and the audio parts' supplies are P-MOSFETs whose gates are pulled up: off while their pins
//! float. The ES8311's digital side hangs on the 3.3 V rail, so switching A3V3 does not reset its
//! registers; the model takes the amplifier to play only while PAVCC is on and lets the
//! microphone be heard whatever A3V3 does (a simplification). The microSD slot's DAT3/CS is not
//! connected to the SoC, so the card cannot be used in SPI mode and is left out (the SDMMC host
//! is not modelled). The cell is the ETA6098's (`chips::power::eta6098`), read on GPIO4 through
//! its 1:2 divider (xiaozhi `waveshare-s3-epaper-1.54.cc` `BatterygetVoltage`: ADC1 channel 3,
//! twice the reading). Not modelled: the battery latch (USB keeps the board on).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::ssd1681::SSD1681;
use chips::power::eta6098::Eta6098;
use chips::rtc::pcf85063a::Pcf85063a;
use chips::sensor::shtc3::{Shtc3, Variant as Shtc3Variant};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_LED: u8 = 3;
pub const PIN_BATTERY: u8 = 4;
pub const PIN_RTC_INT: u8 = 5;
pub const PIN_EPD_POWER: u8 = 6;
pub const PIN_EPD_BUSY: u8 = 8;
pub const PIN_EPD_RESET: u8 = 9;
pub const PIN_EPD_DC: u8 = 10;
pub const PIN_EPD_CS: u8 = 11;
pub const PIN_EPD_SCLK: u8 = 12;
pub const PIN_EPD_MOSI: u8 = 13;
pub const PIN_I2S_IN: u8 = 16;
pub const PIN_PWR_KEY: u8 = 18;
pub const PIN_AUDIO_POWER: u8 = 42;
pub const PIN_I2S_OUT: u8 = 45;
pub const PIN_PA: u8 = 46;
pub const PIN_I2C_SDA: u8 = 47;
pub const PIN_I2C_SCL: u8 = 48;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct EpaperWiring { pa: Shared<Ns4150b>, rtc: Shared<Pcf85063a> }
impl Wiring for EpaperWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let audio = lines.driven(PIN_AUDIO_POWER) == Some(false);
        // the NS4150B plays while PAVCC is on and its CTRL is high
        let pa = audio && lines.driven(PIN_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        Rails { powered: true, panel_power: lines.driven(PIN_EPD_POWER) == Some(false), card_power: true,
                panel_reset: lines.driven(PIN_EPD_RESET) == Some(false), touch_reset: false, backlight: 0.0,
                audio_in_power: true, audio_out_power: true,
                outputs: vec![("led", 1.0 - lines.average(PIN_LED, 1.0)), ("speaker", pa as u8 as f64)] }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LED | 1 << PIN_EPD_POWER | 1 << PIN_EPD_RESET | 1 << PIN_AUDIO_POWER | 1 << PIN_PA }
    fn load_ma(&self, _: &Rails) -> f64 { 60.0 }
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> { vec![(PIN_RTC_INT, !self.rtc.lock().unwrap().int_low())] }
}

fn build(id: &str) -> Board {
    let (codec, pa) = (shared(Es8311::new()), shared(Ns4150b::new()));
    let (rtc, env) = (shared(Pcf85063a::new()), shared(Shtc3::new(Shtc3Variant::Shtc3)));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(chips::audio::es8311::address(false), &codec).chip(0x51, &rtc).chip(0x70, &env);
    let epd = SpiBus::new(PIN_EPD_SCLK, PIN_EPD_MOSI, None).panel_with_busy(SSD1681, PIN_EPD_CS, PIN_EPD_DC, PIN_EPD_BUSY);
    Board::new(family().device(id), EpaperWiring { pa: pa.clone(), rtc: rtc.clone() })
        .with_pmic(&shared(Eta6098::new())).with_battery_divider(PIN_BATTERY, 0.5)
        .with_rtc(&rtc).with_env(&env).with_key("boot", PIN_BOOT).with_key("pwr", PIN_PWR_KEY)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa)
        .with_i2c(i2c).with_spi(epd).ready()
}

pub fn board_v2() -> Board { build("esp32-s3-epaper-1.54-v2") }
pub fn board_v1() -> Board { build("esp32-s3-epaper-1.54-v1") }

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device("esp32-s3-epaper-1.54-v2"), build: Box::new(board_v2) },
         Device { info: family().device("esp32-s3-epaper-1.54-v1"), build: Box::new(board_v1) }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn the_panel_and_the_amplifier_have_switched_supplies() {
        let mut b = board_v2();
        assert!(!b.rails.panel_power, "Q2's gate is pulled up: off while GPIO6 floats");
        b.gpio_output_at(0, &[], 1 << PIN_EPD_POWER | 1 << PIN_PA, 1 << PIN_PA);
        assert!(b.rails.panel_power);
        assert_eq!(b.rails.outputs[1], ("speaker", 0.0), "PAVCC off");
        b.gpio_output_at(0, &[], 1 << PIN_EPD_POWER | 1 << PIN_PA | 1 << PIN_AUDIO_POWER, 1 << PIN_PA);
        assert_eq!(b.rails.outputs[1], ("speaker", 1.0));
    }
}
