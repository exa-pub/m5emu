//! Waveshare ESP32-C6-LCD-0.85: an ESP32-C6FH8 (8 MB of flash in the package) in a white cube, a
//! 0.85" 128 × 128 ST7735 IPS panel and a microSD slot on one SPI bus, an ES8311 codec with an
//! NS4150B amplifier and an ES7210 microphone ADC on I2C, a ring of eight WS2812B, and three keys;
//! the PWR key switches the cell on through a latch the SoC does not see.
//!
//! | GPIO | wired to                     | GPIO | wired to                            |
//! | ---- | ---------------------------- | ---- | ----------------------------------- |
//! | 0    | battery / 3 (ADC)            | 9    | BOOT / − key (low = pressed)        |
//! | 1, 2, 16 | SPI SCK, MOSI, MISO      | 14   | WS2812B ring data                   |
//! | 3, 4, 5 | LCD D/C, reset, CS        | 15   | NS4150B CTRL (high = on)            |
//! | 6    | backlight (PWM, high = lit)  | 17   | microSD CS                          |
//! | 7, 8 | I2C SCL, SDA                 | 18   | + / KEY key (low = pressed)         |
//! | 19, 20, 22 | I2S MCLK, BCLK, LRCK   | 21, 23 | I2S in from the ES7210, out to the ES8311 |
//!
//! From Waveshare's factory example (`Example/ESP-IDF/01_factory/components/esp_bsp`: the pins,
//! the ST7735 with the gap (2, 3), inverted; the ring on GPIO14) and xiaozhi-esp32
//! (`main/boards/waveshare/esp32-c6-lcd-0.85/config.h`: the codec pins, eight LEDs, the battery
//! read as three times the pad's voltage). The schematic has no IMU fitted.
//!
//! The glass is mounted half a turn from the controller's scan: both drivers set MX and MY
//! (MADCTL C8h). Guesses (README): the ST7735 strapped for 132 × 132 (with 132 × 162 the pictures
//! of both firmware images leave rows uncovered) with the glass at (2, 3); the board runs
//! as on USB, so the PWR key changes nothing; the cell reads 3.9 V.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::PanelSpec;
use chips::storage::sdcard::SdCard;
use std::sync::OnceLock;

pub const PIN_BATTERY: u8 = 0;
pub const PIN_SCLK: u8 = 1;
pub const PIN_MOSI: u8 = 2;
pub const PIN_LCD_DC: u8 = 3;
pub const PIN_LCD_RESET: u8 = 4;
pub const PIN_LCD_CS: u8 = 5;
pub const PIN_BACKLIGHT: u8 = 6;
pub const PIN_I2C_SCL: u8 = 7;
pub const PIN_I2C_SDA: u8 = 8;
pub const PIN_BOOT: u8 = 9;
pub const PIN_RING: u8 = 14;
pub const PIN_PA: u8 = 15;
pub const PIN_MISO: u8 = 16;
pub const PIN_SD_CS: u8 = 17;
pub const PIN_KEY_PLUS: u8 = 18;
pub const PIN_I2S_IN: u8 = 21;
pub const PIN_I2S_OUT: u8 = 23;
const BATTERY_PAD_VOLTS: f32 = 3.9 / 3.0;

/// The ST7735 behind the 0.85" 128 × 128 IPS glass at (2, 3) of its RAM (the factory BSP's gap),
/// mounted half a turn round.
pub const ST7735_128X128: PanelSpec = PanelSpec { bgr_glass: true, ips: true, upside_down: true, ..PanelSpec::dcs("ST7735", 132, 132, [0x7c, 0x89, 0xf0]).glass("ST7735-128x128", 128, 128, 2, 3) };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Lcd085Wiring { pa: Shared<Ns4150b> }
impl Wiring for Lcd085Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let pa = lines.driven(PIN_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        Rails { panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0),
                outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA | 1 << PIN_LCD_RESET | 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 80.0 + 30.0 * r.backlight }
    /// The PWR key works the cell's latch; on USB it changes nothing the SoC sees.
    fn key(&mut self, id: &str, _down: bool) -> bool { id == "pwr" }
}

pub fn board() -> Board {
    let (codec, adc, pa) = (shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(chips::audio::es8311::address(false), &codec).chip(0x40, &adc);
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, Some(PIN_MISO)).panel(ST7735_128X128, PIN_LCD_CS, PIN_LCD_DC).card(PIN_SD_CS, Some(SdCard::formatted(64)));
    Board::new(family().device("esp32-c6-lcd-0.85"), Lcd085Wiring { pa: pa.clone() })
        .with_key("boot", PIN_BOOT).with_key("plus", PIN_KEY_PLUS).with_strip("ring", PIN_RING, 8)
        // echo reference: the ES8311's OUTP into ADC_MIC3_P through the AEC divider (2.2k, 470 nF,
        // 10k/20k, 220 nF), ESP32-C6-LCD-0.85 schematic, block "AEC"
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_ladder(PIN_BATTERY, BATTERY_PAD_VOLTS)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-c6-lcd-0.85"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
