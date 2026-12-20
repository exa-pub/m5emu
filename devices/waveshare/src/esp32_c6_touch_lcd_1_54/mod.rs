//! Waveshare ESP32-C6-Touch-LCD-1.54 and ESP32-C6-LCD-1.54: an ESP32-C6 with 16 MB of flash in a
//! white cube, a 240 × 240 ST7789 IPS panel and a microSD slot on one SPI bus, a CST816 touch
//! controller (the touch version only), an ES8311 codec with an NS4150B amplifier, an ES7210
//! microphone ADC and a QMI8658 on I2C, and three keys; the PWR key switches the cell on through
//! a latch (ECJ23001), which the SoC does not see.
//!
//! | GPIO | wired to                     | GPIO | wired to                            |
//! | ---- | ---------------------------- | ---- | ----------------------------------- |
//! | 0    | battery / 3 (ADC)            | 9    | BOOT / − key (low = pressed)        |
//! | 1, 2, 16 | SPI SCK, MOSI, MISO      | 11   | LCD CS                              |
//! | 3, 4 | LCD D/C, reset               | 15   | NS4150B CTRL (high = on)            |
//! | 5    | touch interrupt              | 17   | microSD CS                          |
//! | 6    | backlight (PWM, high = lit)  | 18   | + / KEY key (low = pressed)         |
//! | 7, 8 | I2C SCL, SDA                 | 19, 20, 22 | I2S MCLK, BCLK, LRCK          |
//! |      |                              | 21, 23 | I2S in from the ES7210, out to the ES8311 |
//!
//! From Waveshare's factory example (`examples/ESP32-C6-Touch-LCD-1.54-demo/ESP-IDF-5.5.1/
//! 01_factory/components/esp_bsp`: the pins, QMI8658 at 0x6B, the keys on GPIO9 and 18, the
//! battery read as three times the pad's voltage) and xiaozhi-esp32
//! (`main/boards/waveshare/esp32-c6-touch-lcd-1.54/config.h`: CST816S, the touch without a
//! reset line). ES8311 CE low (0x18), ES7210 0x40, as on the S3 version of the board.
//!
//! Guesses (README): the board runs as on USB, so the PWR key changes nothing; the cell reads
//! 3.9 V.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::st7789::ST7789_240X240;
use chips::motion::qmi8658::Qmi8658;
use chips::storage::sdcard::SdCard;
use chips::touch::cst816::{Cst816, Variant as TouchVariant};
use std::sync::OnceLock;

pub const PIN_BATTERY: u8 = 0;
pub const PIN_SCLK: u8 = 1;
pub const PIN_MOSI: u8 = 2;
pub const PIN_LCD_DC: u8 = 3;
pub const PIN_LCD_RESET: u8 = 4;
pub const PIN_TOUCH_INT: u8 = 5;
pub const PIN_BACKLIGHT: u8 = 6;
pub const PIN_I2C_SCL: u8 = 7;
pub const PIN_I2C_SDA: u8 = 8;
pub const PIN_BOOT: u8 = 9;
pub const PIN_LCD_CS: u8 = 11;
pub const PIN_PA: u8 = 15;
pub const PIN_MISO: u8 = 16;
pub const PIN_SD_CS: u8 = 17;
pub const PIN_KEY_PLUS: u8 = 18;
/// I2S data: in from the ES7210, out to the ES8311
pub const PIN_I2S_IN: u8 = 21;
pub const PIN_I2S_OUT: u8 = 23;
const BATTERY_PAD_VOLTS: f32 = 3.9 / 3.0;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Lcd154Wiring { pa: Shared<Ns4150b> }
impl Wiring for Lcd154Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        // the NS4150B's CTRL follows GPIO15 (held off while the pin floats: a guess)
        let pa = lines.driven(PIN_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        Rails { panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0),
                outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA | 1 << PIN_LCD_RESET | 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 80.0 + 60.0 * r.backlight }
    /// The PWR key works the cell's latch; on USB it changes nothing the SoC sees.
    fn key(&mut self, id: &str, _down: bool) -> bool { id == "pwr" }
}

fn build(id: &str, touch: bool) -> Board {
    let (codec, adc, pa, imu) = (shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()), shared(Qmi8658::new()));
    let tp = shared(Cst816::new(TouchVariant::Cst816s));
    let mut i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(chips::audio::es8311::address(false), &codec).chip(0x40, &adc).chip(0x6b, &imu);
    if touch { i2c = i2c.chip(0x15, &tp); }
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, Some(PIN_MISO)).panel(ST7789_240X240, PIN_LCD_CS, PIN_LCD_DC).card(PIN_SD_CS, Some(SdCard::formatted(64)));
    let mut b = Board::new(family().device(id), Lcd154Wiring { pa: pa.clone() })
        .with_imu(&imu).with_key("boot", PIN_BOOT).with_key("plus", PIN_KEY_PLUS)
        // echo reference: the ES8311's OUTP into ADC_MIC3_P through the AEC divider (2.2k, 470 nF,
        // 10k/20k, 220 nF), ESP32-C6-Touch-LCD-1.54 schematic, block "AEC"
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_ladder(PIN_BATTERY, BATTERY_PAD_VOLTS);
    if touch { b = b.with_touch(&tp, Some(PIN_TOUCH_INT), 240, 240); }
    b.with_i2c(i2c).with_spi(spi).ready()
}
pub fn touch_board() -> Board { build("esp32-c6-touch-lcd-1.54", true) }
pub fn plain_board() -> Board { build("esp32-c6-lcd-1.54", false) }

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device("esp32-c6-touch-lcd-1.54"), build: Box::new(touch_board) },
         Device { info: family().device("esp32-c6-lcd-1.54"), build: Box::new(plain_board) }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn only_the_touch_version_answers_at_0x15() {
        let has = |b: &mut Board| b.i2c_devices().iter().any(|(_, a, _)| *a == 0x15);
        assert!(has(&mut touch_board()));
        assert!(!has(&mut plain_board()));
    }
}
