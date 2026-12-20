//! Waveshare ESP32-S3-Touch-LCD-1.54 and ESP32-S3-LCD-1.54: an ESP32-S3R8 (8 MB octal PSRAM)
//! with 16 MB of flash in a white cube, a 240 × 240 ST7789 IPS panel on SPI, a CST816 touch
//! controller (the touch version only), an ES8311 codec with an NS4150B amplifier, an ES7210
//! microphone ADC, a QMI8658 IMU, a microSD slot and three keys; an ETA6098 charges the cell,
//! which the PWR key and a latch on GPIO2 switch onto the system rail.
//!
//! | GPIO | wired to                       | GPIO | wired to                          |
//! | ---- | ------------------------------ | ---- | --------------------------------- |
//! | 0    | BOOT / − key (low = pressed)   | 13, 14 | microSD D2, D3 (CS in SPI mode) |
//! | 1    | battery voltage / 3            | 15, 16, 17, 18 | microSD CMD, CLK, D0, D1 |
//! | 2    | BAT_EN: holds the cell on      | 21, 38, 39 | LCD CS, CLK, DIN              |
//! | 3    | ETA6098 STAT (low = charging)  | 40, 45 | LCD reset, D/C                  |
//! | 4    | + / KEY key (low = pressed)    | 41, 42 | I2C SCL, SDA                    |
//! | 5    | PWR key (low = pressed)        | 46   | backlight (PWM, high = lit)       |
//! | 6    | QMI8658 INT                    | 47, 48 | touch reset, interrupt          |
//! | 7    | NS4150B CTRL (high = on)       |      |                                   |
//! | 8, 9, 10 | I2S MCLK, BCLK, LRCK       | 11, 12 | I2S in from the ES7210, out to the ES8311 |
//!
//! From the schematic (`ESP32-S3-LCD-1.54-Schematic.pdf`: the GPIO table, BAT, Core, Codec),
//! Waveshare's factory example (`examples/ESP32-S3-Touch-LCD-1.54-demo/ESP-IDF-5.5.1/01_factory`,
//! `components/esp_bsp`) and xiaozhi-esp32's board
//! (`main/boards/waveshare/esp32-s3-touch-lcd-1.54/config.h`). The codecs hang on the 3.3 V rail,
//! which is up while USB or the latched cell supplies the board. The PWR key pulls its pin low
//! through a Schottky diode (B5819WS, about 0.3 V: read as low) while it switches the cell on.
//! The cell is the ETA6098's (`chips::power::eta6098`): GPIO1 reads it through the 1:3 divider and
//! STAT follows its charging. The microSD socket has all four data lines: the SD host reaches the
//! card in SD mode (the SD card test mounts it with four lines), a SPI master on CLK, CMD, D0 and
//! D3 in SPI mode.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SdPins, Shared, SpiBus, Wiring};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::power::eta6098::Eta6098;
use chips::display::st7789::ST7789_240X240;
use chips::motion::qmi8658::Qmi8658;
use chips::storage::sdcard::SdCard;
use chips::touch::cst816::{Cst816, Variant as TouchVariant};
use std::sync::OnceLock;

pub const PIN_KEY_MINUS: u8 = 0;
pub const PIN_BATTERY: u8 = 1;
pub const PIN_KEY_PLUS: u8 = 4;
pub const PIN_KEY_PWR: u8 = 5;
pub const PIN_PA: u8 = 7;
/// I2S data: in from the ES7210, out to the ES8311
pub const PIN_I2S_IN: u8 = 11;
pub const PIN_I2S_OUT: u8 = 12;
/// microSD CLK, CMD, D0..D3
pub const SD_PINS: SdPins = SdPins { clk: 16, cmd: 15, data: [17, 18, 13, 14] };
pub const PIN_LCD_CS: u8 = 21;
pub const PIN_LCD_SCLK: u8 = 38;
pub const PIN_LCD_MOSI: u8 = 39;
pub const PIN_LCD_RESET: u8 = 40;
pub const PIN_I2C_SCL: u8 = 41;
pub const PIN_I2C_SDA: u8 = 42;
pub const PIN_LCD_DC: u8 = 45;
pub const PIN_BACKLIGHT: u8 = 46;
pub const PIN_TOUCH_RESET: u8 = 47;
pub const PIN_TOUCH_INT: u8 = 48;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Lcd154Wiring { pa: Shared<Ns4150b>, charger: Shared<Eta6098> }
impl Wiring for Lcd154Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        // the NS4150B's CTRL follows GPIO7 (held off while the pin floats: a guess)
        let pa = lines.driven(PIN_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        Rails { powered: true, panel_power: true, card_power: true,
                panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), touch_reset: lines.driven(PIN_TOUCH_RESET) == Some(false),
                backlight: lines.average(PIN_BACKLIGHT, 0.0), audio_in_power: true, audio_out_power: true,
                outputs: vec![("speaker", pa as u8 as f64)] }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA | 1 << PIN_LCD_RESET | 1 << PIN_TOUCH_RESET | 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 100.0 + 60.0 * r.backlight }
    /// The ETA6098's open-drain STAT is pulled low while it charges.
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> { vec![(3, !self.charger.lock().unwrap().stat_low())] }
}

fn build(id: &str, touch: bool) -> Board {
    let (codec, adc, pa, imu) = (shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()), shared(Qmi8658::new()));
    let tp = shared(Cst816::new(TouchVariant::Cst816s));
    // ES8311 CE low (0x18), ES7210 0x40, QMI8658 SA0 high (0x6B)
    let mut i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(chips::audio::es8311::address(false), &codec).chip(0x40, &adc).chip(0x6b, &imu);
    if touch { i2c = i2c.chip(0x15, &tp); }
    let lcd = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7789_240X240, PIN_LCD_CS, PIN_LCD_DC);
    let charger = shared(Eta6098::new());
    let mut b = Board::new(family().device(id), Lcd154Wiring { pa: pa.clone(), charger: charger.clone() })
        .with_pmic(&charger).with_battery_divider(PIN_BATTERY, 1.0 / 3.0)
        .with_imu(&imu).with_key("boot", PIN_KEY_MINUS).with_key("plus", PIN_KEY_PLUS).with_key("pwr", PIN_KEY_PWR)
        // echo reference: the ES8311's OUTP into ADC_MIC3_P through the AEC divider (2.2k, 470 nF,
        // 10k/20k, 220 nF), ESP32-S3-LCD-1.54 schematic, block "AEC"
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3);
    if touch { b = b.with_touch(&tp, Some(PIN_TOUCH_INT), 240, 240); }
    b.with_i2c(i2c).with_spi(lcd).with_sd_card(SD_PINS, Some(SdCard::formatted(64))).ready()
}

pub fn touch_board() -> Board { build("esp32-s3-touch-lcd-1.54", true) }
pub fn plain_board() -> Board { build("esp32-s3-lcd-1.54", false) }

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device("esp32-s3-touch-lcd-1.54"), build: Box::new(touch_board) },
         Device { info: family().device("esp32-s3-lcd-1.54"), build: Box::new(plain_board) }]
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
    fn only_the_touch_version_answers_at_0x15() {
        let has = |b: &mut Board| b.i2c_devices().iter().any(|(_, a, _)| *a == 0x15);
        assert!(has(&mut touch_board()));
        assert!(!has(&mut plain_board()));
    }

    #[test]
    fn the_speaker_needs_gpio7() {
        let mut b = touch_board();
        for (r, v) in [(0x00, 0x80), (0x01, 0x3f), (0x0d, 0x01), (0x12, 0x00), (0x32, 0xbf), (0x09, 0x0c)] { i2c_write(&mut b, 0x18, r, v); }
        let play = |b: &mut Board| { let mut s = [500i16]; b.i2s_output(PIN_I2S_OUT, 24_000, 1, &mut s); s[0] };
        assert_eq!(play(&mut b), 0);
        b.gpio_output_at(0, &[], 1 << PIN_PA, 1 << PIN_PA);
        assert_eq!(play(&mut b), 500);
    }
}
