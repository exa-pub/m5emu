//! Yunliao S3 (小智云聊): an ESP32-S3 box with a 2.8" 320 × 240 IPS ST7789 on SPI, an ES8388 codec
//! with an amplifier enable, one key, a 5 V boost, a Bluetooth audio module whose link state
//! reaches GPIO 4, and an ML307R 4G module with its own supply and enable.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 42, 40 | LCD SCLK, MOSI (no CS)      | 18, 21 | I2C SDA, SCL (ES8388 0x10)        |
//! | 41, 45 | LCD D/C, reset              | 14, 13, 11 | I2S MCLK, BCLK, LRCK          |
//! | 46   | backlight (PWM, high = lit)   | 12, 10 | I2S data to and from the ES8388   |
//! | 2    | the key (power, talk, modes)  | 17   | amplifier enable (high = on)        |
//! | 3    | 5 V boost enable              | 4    | Bluetooth link state                |
//! | 5, 6 | 4G supply, 4G enable          | 16, 15 | ML307 RX, TX (UART)               |
//! | 47   | USB in (high = plugged)       | 43   | PMU battery indicator               |
//!
//! Pins and parts from xiaozhi-esp32 `main/boards/yunliao-s3/config.h`, `yunliao_s3.cc` (the
//! ST7789 in SPI mode 3, RGB order, inverted unless the "ips_mode" setting says otherwise, drawn
//! landscape with X and Y swapped and Y mirrored; a `DualNetworkBoard` starting on Wi-Fi) and
//! `power_manager.cc` (USB presence on GPIO 47; the 5 V boost, the 4G supply and enable driven by
//! the board code; the key's level read at start).
//!
//! Not modelled: the ML307R, the Bluetooth module (its link line reads low: not connected), the
//! PMU's battery indicator and the 5 V boost (the board is taken to be on USB). Guesses (in the
//! README's discrepancies): the speaker is taken from the ES8388's first output pair; the glass's
//! mounting is what xiaozhi's swap and mirror imply; the amplifier is not named.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring, NO_PIN};
use chips::audio::es8388::{Es8388, Output};
use chips::display::st7789::ST7789;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_KEY: u8 = 2;
pub const PIN_BT_LINK: u8 = 4;
pub const PIN_I2S_IN: u8 = 10;
pub const PIN_I2S_OUT: u8 = 12;
pub const PIN_PA: u8 = 17;
pub const PIN_I2C_SDA: u8 = 18;
pub const PIN_I2C_SCL: u8 = 21;
pub const PIN_LCD_MOSI: u8 = 40;
pub const PIN_LCD_DC: u8 = 41;
pub const PIN_LCD_SCLK: u8 = 42;
pub const PIN_LCD_RST: u8 = 45;
pub const PIN_BACKLIGHT: u8 = 46;
pub const PIN_USB_IN: u8 = 47;

/// The 2.8" glass: the ST7789's 240 × 320 mounted landscape with its source lines reversed (what
/// xiaozhi's swap of X and Y and mirror of Y need to show the picture upright).
pub const ST7789_YUNLIAO: PanelSpec = PanelSpec { swap_xy: true, cols_reversed: true, ..ST7789.glass("ST7789-320x240-Yunliao", 240, 320, 0, 0) };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct YunliaoWiring;
impl Wiring for YunliaoWiring {
    /// GPIO 46 lights the panel, GPIO 45 resets it, GPIO 17 enables the amplifier.
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { panel_reset: lines.driven(PIN_LCD_RST) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0),
                audio_out_power: lines.driven(PIN_PA) == Some(true), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RST | 1 << PIN_BACKLIGHT | 1 << PIN_PA }
    fn load_ma(&self, r: &Rails) -> f64 { 140.0 + 90.0 * r.backlight }
    /// USB is plugged in; the Bluetooth module reports no link.
    fn inputs(&self, _: &Rails, _: Option<&PanelSpec>) -> Vec<(u8, bool)> { vec![(PIN_USB_IN, true), (PIN_BT_LINK, false)] }
}

pub fn board() -> Board {
    let codec = shared(Es8388::new(Output::Out1));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x10, &codec);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7789_YUNLIAO, NO_PIN, PIN_LCD_DC);
    Board::new(family().device("yunliao-s3"), YunliaoWiring)
        .with_key("key", PIN_KEY)
        // echo reference: xiaozhi's yunliao-s3/config.h sets AUDIO_INPUT_REFERENCE and its
        // Es8388AudioCodec takes
        // the reference from the right ADC channel; no schematic is published: which input carries the
        // codec's output is unverified (the model wires the right one)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, 2)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("yunliao-s3"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
