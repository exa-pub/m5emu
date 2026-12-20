//! Waveshare ESP32-S3-LCD-0.85: an ESP32-S3-PICO-1-N8R8 (8 MB flash, 8 MB octal PSRAM) in a white
//! cube, a 0.85" 128 × 128 IPS panel on SPI, an ES8311 codec with an NS4150B amplifier and an
//! ES7210 with two microphones on I2C, a ring of eight WS2812s, BOOT/−, + and PWR keys, a battery
//! latch and a microSD slot (SDMMC).
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 38, 39 | LCD SCLK, MOSI                 | 21, 45, 40 | LCD CS, D/C, reset (low)     |
//! | 46   | backlight (PWM, high = lit)      | 7    | NS4150B CTRL (high = on)           |
//! | 8, 9, 10 | I2S MCLK, BCLK, LRCK         | 12, 11 | I2S data to the ES8311, from the ES7210 |
//! | 42, 41 | I2C SDA, SCL (ES8311 0x18, ES7210 0x40) | 48 | WS2812 ring (8)             |
//! | 0    | BOOT / − key (low = pressed)     | 4, 5 | + and PWR keys (low = pressed)     |
//! | 1    | battery voltage (ADC, × 3)       | 2, 3 | battery latch (high = hold), charging (low) |
//! | 16, 15 | microSD CLK, CMD               | 17, 18, 13, 14 | microSD D0..D3           |
//!
//! Pins from xiaozhi-esp32 v2.6.0 `main/boards/waveshare/esp32-s3-lcd-0.85` (config.h L10-53; the
//! `.cc`: BoxAudioCodec for the ES8311 and ES7210, the panel inverted, BGR, mirrored in X and Y
//! with a gap of (2, 1)) and Waveshare's factory BSP (`ESP32-S3-LCD-0.85` `01_factory`: the same
//! window with its ST7735 driver; `components/esp_bsp/bsp_sdcard.h` for the microSD card's pins,
//! all four data lines).
//!
//! The glass: the images draw columns 2..129 and rows 1..128 of a 132 × 132 RAM mirrored both ways,
//! which is rows 3..130 unmirrored — the ESP32-C6-LCD-0.85's glass, half a turn round. Guesses
//! (README, known discrepancies): which controller it is (the images drive it as an ST7735, a
//! GC9107 and an ST7789, none reads an ID); the latch is shown but does not cut the supply.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SdPins, Shared, SpiBus, Wiring};
use chips::storage::sdcard::SdCard;
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_BATTERY: u8 = 1;
pub const PIN_LATCH: u8 = 2;
pub const PIN_KEY_PLUS: u8 = 4;
pub const PIN_PWR_KEY: u8 = 5;
pub const PIN_PA: u8 = 7;
pub const PIN_I2S_IN: u8 = 11;
pub const PIN_I2S_OUT: u8 = 12;
pub const PIN_LCD_CS: u8 = 21;
pub const PIN_SCLK: u8 = 38;
pub const PIN_MOSI: u8 = 39;
pub const PIN_LCD_RESET: u8 = 40;
pub const PIN_I2C_SCL: u8 = 41;
pub const PIN_I2C_SDA: u8 = 42;
/// microSD CLK, CMD, D0..D3
pub const SD_PINS: SdPins = SdPins { clk: 16, cmd: 15, data: [17, 18, 13, 14] };
pub const PIN_LCD_DC: u8 = 45;
pub const PIN_BACKLIGHT: u8 = 46;
pub const PIN_RING: u8 = 48;

/// The 0.85" 128 × 128 IPS glass at (2, 3) of a 132 × 132 RAM, mounted half a turn round (as on the
/// ESP32-C6-LCD-0.85).
pub const ST7735_128X128: PanelSpec = PanelSpec { bgr_glass: true, ips: true, upside_down: true, ..PanelSpec::dcs("ST7735", 132, 132, [0x7c, 0x89, 0xf0]).glass("ST7735-128x128", 128, 128, 2, 3) };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct S3Lcd085Wiring { pa: Shared<Ns4150b> }
impl Wiring for S3Lcd085Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let pa = lines.driven(PIN_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        Rails { panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0),
                outputs: vec![("speaker", pa as u8 as f64), ("power latch", (lines.driven(PIN_LATCH) == Some(true)) as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA | 1 << PIN_LCD_RESET | 1 << PIN_BACKLIGHT | 1 << PIN_LATCH }
    fn load_ma(&self, r: &Rails) -> f64 { 90.0 + 30.0 * r.backlight }
}

pub fn board() -> Board {
    let (codec, adc, pa) = (shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(chips::audio::es8311::address(false), &codec).chip(0x40, &adc);
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, None).panel(ST7735_128X128, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("esp32-s3-lcd-0.85"), S3Lcd085Wiring { pa: pa.clone() })
        .with_key("boot", PIN_BOOT).with_key("plus", PIN_KEY_PLUS).with_key("pwr", PIN_PWR_KEY).with_strip("ring", PIN_RING, 8)
        // echo reference: the ES8311's OUTP into ADC_MIC3_P through the AEC divider (2.2k, 470 nF,
        // 10k/20k, 220 nF), ESP32-S3-LCD-0.85 schematic, block "AEC"
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_battery_divider(PIN_BATTERY, 1.0 / 3.0)
        .with_i2c(i2c).with_spi(spi).with_sd_card(SD_PINS, Some(SdCard::formatted(64))).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-s3-lcd-0.85"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
