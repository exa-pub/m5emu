//! Zhengchen 1.54" TFT (征辰科技): an ESP32-S3 (16 MB flash, octal PSRAM by xiaozhi's defaults)
//! with a 1.54" 240 × 240 ST7789 on SPI, an I2S microphone and an I2S amplifier (parts not
//! named), BOOT and volume keys, a LiPo on an ADC pad with a charge-status input, and in the 4G
//! build an ML307 on UART.
//!
//! | GPIO | wired to                      | GPIO | wired to                              |
//! | ---- | ----------------------------- | ---- | ------------------------------------- |
//! | 42, 41 | LCD SCLK, MOSI              | 5, 4, 6 | microphone SCK, WS, data           |
//! | 21, 40 | LCD CS, D/C                 | 15, 16, 7 | amplifier BCLK, LRCK, data       |
//! | 45   | LCD reset                     | 0, 10, 39 | BOOT, volume up, volume down      |
//! | 20   | backlight (PWM, high = lit)   | 8    | battery (ADC1_CH7)                    |
//! | 9    | charge status (high = charging) | 2  | held high (RTC GPIO; a power latch)   |
//! | 11, 12 | ML307: the SoC's RX, TX (4G build) |  |                                   |
//!
//! Pins from xiaozhi-esp32 `main/boards/zhengchen/1.54tft-wifi/config.h` and `-ml307/config.h`
//! (identical in v2.2.6 and v2.6.0), the panel's set-up from the boards' `.cc` (SPI mode 3, RGB
//! order, inverted, no offsets) and the battery from `power_manager.h` (ADC1 channel 7 at 12 dB,
//! GPIO 9 high = charging). The board code holds GPIO 2 high through the RTC GPIO at start.
//!
//! Guesses (in the README's discrepancies): the battery's divider halves the cell (the levels of
//! `power_manager.h`, 2030..2606 counts for 0..100 %, fit 3.3..4.2 V through two equal
//! resistors); the board sits on USB with the charger charging; GPIO 2 is taken to hold the
//! power on and is not modelled.
use board_kit::{shared, Board, Device, Family, Lines, Rails, SpiBus, Wiring};
use chips::audio::i2s_amp::{I2sAmp, Variant as AmpVariant};
use chips::audio::i2s_mic::{I2sMic, Variant as MicVariant};
use chips::audio::Src;
use chips::display::st7789::ST7789_240X240;
use chips::display::PanelSpec;
use chips::radio::ml307::Ml307;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_MIC_WS: u8 = 4;
pub const PIN_MIC_SCK: u8 = 5;
pub const PIN_MIC_DATA: u8 = 6;
pub const PIN_SPK_DATA: u8 = 7;
pub const PIN_BATTERY: u8 = 8;
pub const PIN_CHARGING: u8 = 9;
pub const PIN_VOL_UP: u8 = 10;
pub const PIN_MODEM_RX: u8 = 11;
pub const PIN_MODEM_TX: u8 = 12;
pub const PIN_BACKLIGHT: u8 = 20;
pub const PIN_LCD_CS: u8 = 21;
pub const PIN_VOL_DOWN: u8 = 39;
pub const PIN_LCD_DC: u8 = 40;
pub const PIN_LCD_MOSI: u8 = 41;
pub const PIN_LCD_SCLK: u8 = 42;
pub const PIN_LCD_RST: u8 = 45;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Tft154Wiring;
impl Wiring for Tft154Wiring {
    /// GPIO 20 lights the panel, GPIO 45 resets it.
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { panel_reset: lines.driven(PIN_LCD_RST) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RST | 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 90.0 + 50.0 * r.backlight }
    /// Guess: on USB the charger's status output says charging.
    fn inputs(&self, _: &Rails, _: Option<&PanelSpec>) -> Vec<(u8, bool)> { vec![(PIN_CHARGING, true)] }
}

/// One board for both builds; the 4G one has the ML307 fitted.
pub fn board() -> Board {
    Board::new(family().device("zhengchen-1.54tft"), Tft154Wiring)
        .with_key("boot", PIN_BOOT).with_key("vol+", PIN_VOL_UP).with_key("vol-", PIN_VOL_DOWN)
        .with_audio_chip_out(PIN_SPK_DATA, &shared(I2sAmp::new(AmpVariant::Generic, Src::Left)))
        .with_audio_chip_in(PIN_MIC_DATA, &shared(I2sMic::new(MicVariant::Generic, false)))
        .with_uart(PIN_MODEM_TX, PIN_MODEM_RX, &shared(Ml307::new()))
        .with_battery_divider(PIN_BATTERY, 0.5)
        .with_spi(SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7789_240X240, PIN_LCD_CS, PIN_LCD_DC))
        .ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("zhengchen-1.54tft"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn the_panel_and_its_reset_follow_their_pins() {
        assert_eq!(board().panel().unwrap().spec().name, "ST7789-240x240");
        let mut lines = Lines::default();
        lines.out_enable = 1 << PIN_LCD_RST;
        assert!(Tft154Wiring.rails(&lines).panel_reset);
    }
}
