//! Maza AI ESP32-S31: the Maza AI ESP32-S3 board's design on an ESP32-S31: a 2.9" 128 × 296
//! e-paper on GP-SPI3 (an SSD16xx-class controller), an ES8311 with an NS4150B amplifier, a
//! ZTS6216 microphone, a control key, a touch key and volume keys, a supply switched by GPIO 6.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 34, 33 | EPD SCLK, MOSI              | 3, 0 | I2C SDA, SCL (ES8311 0x18)          |
//! | 17, 35 | EPD CS, D/C                 | 7, 11, 9 | I2S MCLK, BCLK, LRCK            |
//! | 14, 13 | EPD reset, BUSY             | 8, 10 | I2S data to and from the ES8311    |
//! | 1, 12 | control key, touch key       | 2    | NS4150B enable (high = on)          |
//! | 4, 61 | volume up, down              | 5    | the built-in LED                    |
//! | 6    | power enable                  |      |                                     |
//!
//! Pins from xiaozhi-esp32 (commit 2aadcea) `main/boards/maza-ai/esp32-s31/config.h` (`EPD_SPI_NUM`
//! is `SPI3_HOST`); the e-paper is driven by the shared `EpdDisplay`, as on the S3 board, so the
//! glass is mounted a quarter turn from the controller's scan there too.
//!
//! Not modelled: the battery, the built-in LED (GPIO 5; on the S3 board a WS2812, which needs the
//! RMT the S31 model lacks), the volume-down key (GPIO 61: the S31 model's GPIO matrix has the first
//! 49 pins). Guesses as on the S3 board: the panel's exact SSD16xx and what GPIO 6 switches.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::ssd16xx::SSD16XX_128X296;
use std::sync::OnceLock;

pub const PIN_I2C_SCL: u8 = 0;
pub const PIN_KEY: u8 = 1;
pub const PIN_PA: u8 = 2;
pub const PIN_I2C_SDA: u8 = 3;
pub const PIN_VOL_UP: u8 = 4;
pub const PIN_I2S_OUT: u8 = 8;
pub const PIN_I2S_IN: u8 = 10;
pub const PIN_TOUCH_KEY: u8 = 12;
pub const PIN_EPD_BUSY: u8 = 13;
pub const PIN_EPD_RST: u8 = 14;
pub const PIN_EPD_CS: u8 = 17;
pub const PIN_EPD_MOSI: u8 = 33;
pub const PIN_EPD_SCLK: u8 = 34;
pub const PIN_EPD_DC: u8 = 35;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

struct MazaS31Wiring { amp: Shared<Ns4150b> }
impl Wiring for MazaS31Wiring {
    /// GPIO 14 resets the panel; GPIO 2 is the NS4150B's CTRL.
    fn rails(&self, lines: &Lines) -> Rails {
        self.amp.lock().unwrap().set_ctrl(lines.driven(PIN_PA) == Some(true));
        Rails { panel_reset: lines.driven(PIN_EPD_RST) == Some(false), backlight: 0.0, ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_EPD_RST | 1 << PIN_PA }
    fn load_ma(&self, _: &Rails) -> f64 { 80.0 }
}

pub fn board() -> Board {
    let (codec, amp) = (shared(Es8311::new()), shared(Ns4150b::new()));
    let epd = SpiBus::new(PIN_EPD_SCLK, PIN_EPD_MOSI, None).panel_with_busy(SSD16XX_128X296, PIN_EPD_CS, PIN_EPD_DC, PIN_EPD_BUSY);
    Board::new(family().device("maza-ai-esp32-s31"), MazaS31Wiring { amp: amp.clone() })
        .with_key("key", PIN_KEY).with_key("touch", PIN_TOUCH_KEY).with_key("vol+", PIN_VOL_UP)
        .with_display_turns(1)
        .with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp)
        .with_i2c(I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec)).with_spi(epd).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("maza-ai-esp32-s31"), build: board }] }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
