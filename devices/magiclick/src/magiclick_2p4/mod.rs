//! MagiClick 2.4 (神奇按钮, MakerM0): an AI button whose hot-swap mechanical keycap carries a
//! 0.85" 128 × 128 NV3023 on SPI. A bare ESP32-S3R8 with a 16 MB W25Q128JV, an ES8311 codec
//! with an NS4150B amplifier and a ZTS6216 analog microphone, two WS2812 behind the shell (their
//! supply switched by GPIO 39, low = on), the main key under the cap and two side keys.
//!
//! | GPIO | wired to                    | GPIO | wired to                            |
//! | ---- | --------------------------- | ---- | ----------------------------------- |
//! | 16, 15 | LCD SCLK, MOSI            | 5, 6 | I2C SDA, SCL (ES8311 0x18)          |
//! | 17, 18 | LCD CS, D/C               | 8, 9, 11 | I2S MCLK, BCLK, LRCK            |
//! | 14   | LCD reset                   | 12, 10 | I2S data to and from the ES8311   |
//! | 13   | backlight (PWM, high = lit) | 4    | amplifier enable (2.4A boards)      |
//! | 21, 0, 47 | main, left, right key  | 38, 39 | WS2812 x2, their supply (low = on) |
//! | 48   | charger status (high = charging) | 3 | RC of the double-reset detection |
//!
//! Pins from xiaozhi-esp32 `main/boards/magiclick/2p4/config.h` ("the PA pin does nothing on PCB
//! v2.4, it is for 2.4A") and `magiclick_2p4_board.cc` (the NV3023 in BGR order, not inverted,
//! mirrored in Y; the LEDs' supply driven low at start; `PowerManager` on GPIO 48); the parts
//! from the research README (MakerM0's repository and Elecrow's listing).
//!
//! MakerM0's TinyUF2 bootloader for this board reads GPIO 3 at start ("detect double reset using
//! RC on GPIO 3"): high means the capacitor is still charged from a reset a moment ago and enters
//! the UF2 loader. The model holds the capacitor discharged (GPIO 3 reads low when not driven):
//! a reset is always a first one.
//!
//! Not modelled: the battery's ADC, the reset key and the RC's charge (no double reset). Guesses (in the README's discrepancies):
//! the board is taken to be on USB with the charger charging (GPIO 48 high); the NS4150B is taken
//! as always on (the v2.4 board leaves it unswitched); the 0.85" glass's row direction and colour
//! order are what xiaozhi's MY and BGR settings imply (as on the Xingzhi Cube 0.85").
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::es8311::Es8311;
use chips::display::nv3023::NV3023;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_LEFT: u8 = 0;
pub const PIN_RC: u8 = 3;
pub const PIN_I2C_SDA: u8 = 5;
pub const PIN_I2C_SCL: u8 = 6;
pub const PIN_I2S_IN: u8 = 10;
pub const PIN_I2S_OUT: u8 = 12;
pub const PIN_BACKLIGHT: u8 = 13;
pub const PIN_LCD_RST: u8 = 14;
pub const PIN_LCD_MOSI: u8 = 15;
pub const PIN_LCD_SCLK: u8 = 16;
pub const PIN_LCD_CS: u8 = 17;
pub const PIN_LCD_DC: u8 = 18;
pub const PIN_MAIN: u8 = 21;
pub const PIN_LED: u8 = 38;
pub const PIN_RIGHT: u8 = 47;
pub const PIN_CHARGING: u8 = 48;

/// The 0.85" glass: gate lines bottom to top, a BGR filter (xiaozhi sets MY and BGR).
pub const NV3023_MAGICLICK: PanelSpec = PanelSpec { name: "NV3023-0.85", rows_reversed: true, bgr_glass: true, ..NV3023 };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct MagiclickWiring;
impl Wiring for MagiclickWiring {
    /// GPIO 13 lights the panel, GPIO 14 resets it.
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { panel_reset: lines.driven(PIN_LCD_RST) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RST | 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 90.0 + 40.0 * r.backlight }
    /// Guess: on USB the charger's status output says charging.
    /// The RC on GPIO 3 is discharged.
    fn inputs(&self, _: &Rails, _: Option<&PanelSpec>) -> Vec<(u8, bool)> { vec![(PIN_CHARGING, true), (PIN_RC, false)] }
}

pub fn board() -> Board {
    let codec = shared(Es8311::new());
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(NV3023_MAGICLICK, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("magiclick-2p4"), MagiclickWiring)
        .with_key("main", PIN_MAIN).with_key("left", PIN_LEFT).with_key("right", PIN_RIGHT).with_strip("led", PIN_LED, 2)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("magiclick-2p4"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
