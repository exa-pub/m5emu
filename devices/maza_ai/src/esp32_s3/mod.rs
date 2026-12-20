//! Maza AI ESP32-S3: an ESP32-S3 module behind a 2.9" 128 × 296 e-paper on SPI (an SSD16xx-class
//! controller), an ES8311 codec with an NS4150B amplifier and a ZTS6216 microphone, a WS2812, a
//! control key, a touch key and two volume keys, and a supply switched by GPIO 12.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 14, 13 | EPD SCLK, MOSI              | 48, 47 | I2C SDA, SCL (ES8311 0x18)        |
//! | 46, 17 | EPD CS, D/C                 | 6, 5, 3 | I2S MCLK, BCLK, LRCK             |
//! | 18, 21 | EPD reset, BUSY             | 2, 4 | I2S data to and from the ES8311     |
//! | 9, 10 | control key, touch key       | 1    | NS4150B enable (high = on)          |
//! | 8, 0 | volume up, down               | 45   | WS2812                              |
//! | 12   | power enable (held high)      |      |                                     |
//!
//! Pins from xiaozhi-esp32 (commit 2aadcea) `main/boards/maza-ai/esp32-s3/config.h` and
//! `maza_ai_esp32_s3.cc` (GPIO 12 driven high before the e-paper is set up; the panel through the
//! shared `EpdDisplay`, which draws a 296 × 128 landscape surface into the portrait RAM, its X
//! running up the RAM's rows: `display/epd_display/epd_display.cc` L20-35, L82), the parts from
//! the research README (the vendor's README, PR #2185). The glass is therefore mounted a quarter
//! turn clockwise from the controller's scan.
//!
//! Not modelled: the battery. Guesses (in the README's discrepancies): which SSD16xx the panel
//! carries is not published (the model is the SSD16xx command set at 128 × 296); what GPIO 12
//! switches is not published, so the board is taken to be on whatever it drives.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::ssd16xx::SSD16XX_128X296;
use std::sync::OnceLock;

pub const PIN_VOL_DOWN: u8 = 0;
pub const PIN_PA: u8 = 1;
pub const PIN_I2S_OUT: u8 = 2;
pub const PIN_I2S_IN: u8 = 4;
pub const PIN_VOL_UP: u8 = 8;
pub const PIN_KEY: u8 = 9;
pub const PIN_TOUCH_KEY: u8 = 10;
pub const PIN_EPD_MOSI: u8 = 13;
pub const PIN_EPD_SCLK: u8 = 14;
pub const PIN_EPD_DC: u8 = 17;
pub const PIN_EPD_RST: u8 = 18;
pub const PIN_EPD_BUSY: u8 = 21;
pub const PIN_LED: u8 = 45;
pub const PIN_EPD_CS: u8 = 46;
pub const PIN_I2C_SCL: u8 = 47;
pub const PIN_I2C_SDA: u8 = 48;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct MazaWiring { amp: Shared<Ns4150b> }
impl Wiring for MazaWiring {
    /// GPIO 18 resets the panel; GPIO 1 is the NS4150B's CTRL.
    fn rails(&self, lines: &Lines) -> Rails {
        self.amp.lock().unwrap().set_ctrl(lines.driven(PIN_PA) == Some(true));
        Rails { panel_reset: lines.driven(PIN_EPD_RST) == Some(false), backlight: 0.0, ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_EPD_RST | 1 << PIN_PA }
    fn load_ma(&self, _: &Rails) -> f64 { 70.0 }
}

pub fn board() -> Board {
    let (codec, amp) = (shared(Es8311::new()), shared(Ns4150b::new()));
    let epd = SpiBus::new(PIN_EPD_SCLK, PIN_EPD_MOSI, None).panel_with_busy(SSD16XX_128X296, PIN_EPD_CS, PIN_EPD_DC, PIN_EPD_BUSY);
    Board::new(family().device("maza-ai-esp32-s3"), MazaWiring { amp: amp.clone() })
        .with_key("key", PIN_KEY).with_key("touch", PIN_TOUCH_KEY).with_key("vol+", PIN_VOL_UP).with_key("vol-", PIN_VOL_DOWN)
        .with_strip("led", PIN_LED, 1).with_display_turns(1)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp)
        .with_i2c(I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec)).with_spi(epd).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("maza-ai-esp32-s3"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
