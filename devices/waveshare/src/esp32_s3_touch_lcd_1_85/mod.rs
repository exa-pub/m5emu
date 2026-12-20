//! Waveshare ESP32-S3-Touch-LCD-1.85, 1.85B and 1.85C: an ESP32-S3R8 (8 MB octal PSRAM) with 16 MB of
//! flash, a round 360 × 360 ST77916 on quad SPI with a CST816 touch controller over it, an ES8311
//! codec with an NS4150B amplifier, an ES7210 microphone ADC and a PCF85063A clock on one I2C
//! bus. The 1.85B (in an aluminium badge) adds a QMI8658 IMU, a BQ27220 fuel gauge and a microSD
//! slot usable in SPI mode, with its resets on GPIOs; the 1.85C (a bare round board) holds the
//! resets on a TCA9554 IO expander and wires its microSD slot for SDMMC.
//!
//! | GPIO | wired to                       | GPIO | wired to                            |
//! | ---- | ------------------------------ | ---- | ----------------------------------- |
//! | 0    | BOOT key (low = pressed)       | 21, 40 | LCD CS, SCLK                      |
//! | 2, 48, 38 | I2S MCLK, BCLK, LRCK      | 46, 45, 42, 41 | LCD QSPI data 0..3        |
//! | 4    | touch INT                      | 39   | I2S data in from the ES7210         |
//! | 5    | backlight (PWM, high = lit)    | 47   | I2S data out to the ES8311          |
//! | 10, 11 | I2C SCL, SDA                 | 18   | LCD TE                              |
//! | 1.85B: 1, 3 | touch reset, LCD reset  | 1.85C: 15 | NS4150B CTRL                   |
//! | 1.85B: 6, 9 | PCF85063A INT, NS4150B CTRL | 1.85B: 13, 14, 15, 16 | microSD D3/CS, CMD/MOSI, CLK, D0/MISO |
//!
//! 1.85C's TCA9554 (0x20): EXIO1 (P0) = touch reset, EXIO2 (P1) = LCD reset, EXIO3 (P2) =
//! microSD D3, EXIO4 (P3) = PCF85063A INT.
//!
//! From the schematics (`ESP32-S3-Touch-LCD-1.85B Rev1.1.pdf` and `ESP32-S3-Touch-LCD-1.85C_V2.pdf`,
//! the GPIO tables) and xiaozhi-esp32's boards (`main/boards/waveshare/esp32-s3-touch-lcd-1.85b`,
//! `-1.85c`: `config.h`, which resets LCD and touch together through EXIO0 and EXIO1 on the
//! 1.85C). The 1.85B's PWR key works a push-button power controller and is not modelled (USB keeps
//! the board on). Not modelled: the cell voltage on GPIO8 (1.85C), the 1.85C's SDMMC card.
//!
//! The plain 1.85 has no codecs: a PCM5101A DAC into an APA2068 amplifier on I2S (BCLK 48, LRCK
//! 38, data 47) and an I2S microphone on a port of its own (SCK 15, WS 2, data 39, the right
//! slot), and its CST816 on a second I2C bus, SDA 1 and SCL 3 (INT 4, no reset pin). On the first
//! bus a TCA9554 (0x20: EXIO1 = P0 the touch reset, EXIO2 = P1 the LCD's), the PCF85063A and a
//! QMI8658 (0x6B); the PWR key on GPIO 6, the power latch on GPIO 7, the cell on GPIO 8 through a
//! divider by 3. From Waveshare's ESP-IDF example (waveshareteam/ESP32-S3-Touch-LCD-1.85
//! de5f0ac, `examples/esp-idf/ESP32-S3-Touch-LCD-1.85-Test/main`: `Touch_Driver/CST816.h`
//! L61-L66, `I2C_Driver/I2C_Driver.h`, `EXIO/TCA9554PWR.h`, `Touch_Driver/CST816.c` L151-L156,
//! `LCD_Driver/ST77916.c` L200-L203, `Audio_Driver/PCM5101.h` L15-L19, `MIC_Driver/MIC_Speech.h`
//! L9-L16 and `MIC_Speech.c` L35, `PWR_Key/PWR_Key.h`, `BAT_Driver/BAT_Driver.c` L113,
//! `QMI8658/QMI8658.h`) and xiaozhi-esp32's `esp32-s3-touch-lcd-1.85` (`config.h`). The microphone
//! is taken to be the V2.1 board's ICS-43434 (the V1's MSM261S4030H0R answers the same way); the
//! APA2068 is taken as always on and the latch does not cut the supply (guesses); the microSD slot
//! (SDMMC, CLK 14, CMD 17, D0 16) is not modelled.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring, NO_PIN};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::st77916::ST77916;
use chips::io_expander::tca9554::{Pca953x, Variant as ExpanderVariant};
use chips::io_expander::IoExpander;
use chips::motion::qmi8658::Qmi8658;
use chips::power::bq27220::Bq27220;
use chips::power::Cell;
use chips::rtc::pcf85063a::Pcf85063a;
use chips::storage::sdcard::SdCard;
use chips::touch::cst816::{Cst816, Variant as TouchVariant};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_TOUCH_INT: u8 = 4;
pub const PIN_BACKLIGHT: u8 = 5;
pub const PIN_I2C_SCL: u8 = 10;
pub const PIN_I2C_SDA: u8 = 11;
pub const PIN_LCD_TE: u8 = 18;
pub const PIN_LCD_CS: u8 = 21;
pub const PIN_I2S_IN: u8 = 39;
pub const PIN_LCD_SCLK: u8 = 40;
pub const PIN_LCD_D0: u8 = 46;
pub const PIN_I2S_OUT: u8 = 47;

#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Model { B, C }
impl Model {
    fn id(self) -> &'static str { match self { Model::B => "esp32-s3-touch-lcd-1.85b", Model::C => "esp32-s3-touch-lcd-1.85c" } }
    fn pa(self) -> u8 { match self { Model::B => 9, Model::C => 15 } }
}

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Lcd185Wiring { model: Model, io: Option<Shared<Pca953x>>, pa: Shared<Ns4150b>, rtc: Shared<Pcf85063a> }
impl Wiring for Lcd185Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        // the NS4150B's CTRL follows its GPIO (held off while the pin floats: a guess)
        let pa = lines.driven(self.model.pa()) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        let (panel_reset, touch_reset) = match &self.io {
            Some(io) => { let io = io.lock().unwrap(); (io.output(1) == Some(false), io.output(0) == Some(false)) }
            None => (lines.driven(3) == Some(false), lines.driven(1) == Some(false)),
        };
        Rails { powered: true, panel_power: true, card_power: true, panel_reset, touch_reset,
                backlight: lines.average(PIN_BACKLIGHT, 0.0), audio_in_power: true, audio_out_power: true,
                outputs: vec![("speaker", pa as u8 as f64)] }
    }
    fn watched_pins(&self) -> u64 { 1 << self.model.pa() | 1 << PIN_BACKLIGHT | 1 << 1 | 1 << 3 }
    fn load_ma(&self, r: &Rails) -> f64 { 100.0 + 80.0 * r.backlight }
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> {
        let rtc_high = !self.rtc.lock().unwrap().int_low();
        match &self.io {
            Some(io) => { io.lock().unwrap().set_input(3, rtc_high); Vec::new() }
            None => vec![(6, rtc_high)],
        }
    }
}

fn build(model: Model) -> Board {
    let (codec, adc, pa, rtc) = (shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()), shared(Pcf85063a::new()));
    let touch = shared(Cst816::new(TouchVariant::Cst816s));
    let mut i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(chips::audio::es8311::address(false), &codec).chip(0x40, &adc)
        .chip(0x51, &rtc).chip(chips::touch::cst816::ADDRESS, &touch);
    let lcd = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_D0, None).panel(ST77916, PIN_LCD_CS, NO_PIN).te(PIN_LCD_TE);
    let (mut io, mut imu, mut gauge, mut sd) = (None, None, None, None);
    match model {
        Model::B => {
            let (q, g) = (shared(Qmi8658::new()), shared(Bq27220::new(Cell::new(500.0, 0.8))));
            i2c = i2c.chip(0x6b, &q).chip(0x55, &g);
            imu = Some(q); gauge = Some(g);
            sd = Some(SpiBus::new(15, 14, Some(16)).card(13, Some(SdCard::formatted(64))));
        }
        Model::C => {
            let x = shared(Pca953x::new(ExpanderVariant::Tca9554));
            i2c = i2c.chip(0x20, &x);
            io = Some(x);
        }
    }
    let mut b = Board::new(family().device(model.id()), Lcd185Wiring { model, io, pa: pa.clone(), rtc: rtc.clone() })
        .with_rtc(&rtc).with_touch(&touch, Some(PIN_TOUCH_INT), 360, 360).with_key("boot", PIN_BOOT)
        // echo reference: the ES8311's OUTP into ADC_MIC3_P through the AEC divider (2.2k, 470 nF,
        // 10k/20k, 220 nF), ESP32-S3-Touch-LCD-1.85B Rev1.1 and 1.85C V2 schematics, block "AEC"
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_i2c(i2c).with_spi(lcd);
    if let Some(q) = imu { b = b.with_imu(&q); }
    if let Some(g) = gauge { b = b.with_pmic(&g); }
    if let Some(sd) = sd { b = b.with_spi(sd); }
    b.ready()
}

pub fn board_b() -> Board { build(Model::B) }
pub fn board_c() -> Board { build(Model::C) }

/// The plain 1.85's TCA9554 pins
const EXIO_TOUCH_RESET: u8 = 0;
const EXIO_LCD_RESET: u8 = 1;
pub const PIN_PWR_KEY: u8 = 6;
pub const PIN_LATCH: u8 = 7;
pub const PIN_BATTERY: u8 = 8;
pub const PIN_TOUCH_SDA: u8 = 1;
pub const PIN_TOUCH_SCL: u8 = 3;
pub const PIN_MIC_DATA: u8 = 39;

#[derive(emu_snap::Snap)]
struct Lcd185PlainWiring { io: Shared<Pca953x> }
impl Wiring for Lcd185PlainWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let io = self.io.lock().unwrap();
        Rails { panel_reset: io.output(EXIO_LCD_RESET) == Some(false), touch_reset: io.output(EXIO_TOUCH_RESET) == Some(false),
                backlight: lines.average(PIN_BACKLIGHT, 0.0),
                outputs: vec![("power latch", (lines.driven(PIN_LATCH) == Some(true)) as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT | 1 << PIN_LATCH }
    fn load_ma(&self, r: &Rails) -> f64 { 100.0 + 80.0 * r.backlight }
}

/// The plain ESP32-S3-Touch-LCD-1.85.
pub fn board_plain() -> Board {
    let (io, imu, rtc) = (shared(Pca953x::new(ExpanderVariant::Tca9554)), shared(Qmi8658::new()), shared(Pcf85063a::new()));
    let touch = shared(Cst816::new(TouchVariant::Cst816s));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x20, &io).chip(0x51, &rtc).chip(0x6b, &imu);
    let touch_i2c = I2cBus::new(PIN_TOUCH_SDA, PIN_TOUCH_SCL).chip(chips::touch::cst816::ADDRESS, &touch);
    let lcd = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_D0, None).panel(ST77916, PIN_LCD_CS, NO_PIN).te(PIN_LCD_TE);
    Board::new(family().device("esp32-s3-touch-lcd-1.85"), Lcd185PlainWiring { io: io.clone() })
        .with_imu(&imu).with_rtc(&rtc).with_touch(&touch, Some(PIN_TOUCH_INT), 360, 360)
        .with_key("boot", PIN_BOOT).with_key("power", PIN_PWR_KEY)
        .with_battery_divider(PIN_BATTERY, 1.0 / 3.0)
        .with_audio_chip_in(PIN_MIC_DATA, &shared(chips::audio::ics_43434::new(true)))
        .with_audio_chip_out(PIN_I2S_OUT, &shared(chips::audio::pcm5101a::new()))
        .with_i2c(i2c).with_i2c(touch_i2c).with_spi(lcd).ready()
}

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device(Model::B.id()), build: Box::new(board_b) }, Device { info: family().device(Model::C.id()), build: Box::new(board_c) },
         Device { info: family().device("esp32-s3-touch-lcd-1.85"), build: Box::new(board_plain) }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn the_resets_are_gpios_on_the_b_and_expander_pins_on_the_c() {
        let mut b = board_b();
        b.gpio_output_at(0, &[], 1 << 1 | 1 << 3, 0);
        assert!(b.rails.panel_reset && b.rails.touch_reset);
        let mut c = board_c();
        c.gpio_output_at(0, &[], 1 << 1 | 1 << 3, 0);
        assert!(!c.rails.panel_reset);
        let mut d = c.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == 0x20).unwrap().2;
        d.start(false); d.write(0x01); d.write(0x00); d.stop();
        d.start(false); d.write(0x03); d.write(0xfc); d.stop();      // EXIO1, EXIO2 outputs, low
        c.advance_to(0);
        assert!(c.rails.panel_reset && c.rails.touch_reset);
    }
}
