//! Minsi (敏思科技) K08 Dual: a K08 "transparent mecha" speaker rebuilt around an ESP32-S3
//! (N16R8) with a 240 × 240 ST7789 on SPI, an INMP441 I2S microphone, a MAX98357 I2S amplifier
//! driving the K08's large speaker, a WS2812, BOOT and volume keys, a lamp output and an ML307R
//! 4G module.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 8, 17 | LCD SCLK, MOSI (no CS)       | 10, 9, 18 | microphone SCK, WS, data       |
//! | 15, 16 | LCD D/C, reset              | 5, 6, 4 | amplifier BCLK, LRCK, data       |
//! | 7    | backlight (PWM, high = lit)   | 0, 47, 46 | BOOT, volume up, volume down   |
//! | 40   | WS2812                        | 3    | charger status (high = charging)    |
//! | 18   | lamp (shares the mic's data)  | 11, 12 | ML307 RX, TX (UART)               |
//!
//! Pins and parts from xiaozhi-esp32 `main/boards/minsi-k08-dual/config.h`, its README (ESP32-S3
//! N16R8, MAX98357, INMP441) and `minsi_k08_dual.cc` (ST7789 in SPI mode 3 without chip select,
//! RGB order, inverted; X offset 80 with X and Y swapped and Y mirrored; a `SingleLed` on GPIO 40;
//! `PowerManager` on GPIO 3; a `DualNetworkBoard` that starts on the ML307).
//!
//! Not modelled: the ML307R (the build waits for it until a double click of BOOT moves it to
//! Wi-Fi), the battery's ADC and the lamp. Guesses (in the README's discrepancies): the board is
//! taken to be on USB with the charger charging (GPIO 3 high); the microphone and amplifier answer
//! and play in the left slot, as xiaozhi configures them.
use board_kit::{shared, Board, Device, Family, Lines, Rails, SpiBus, Wiring, NO_PIN};
use chips::audio::{inmp441, max98357a, Src};
use chips::display::st7789::ST7789;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_CHARGING: u8 = 3;
pub const PIN_SPK_DATA: u8 = 4;
pub const PIN_BACKLIGHT: u8 = 7;
pub const PIN_LCD_SCLK: u8 = 8;
pub const PIN_LCD_DC: u8 = 15;
pub const PIN_LCD_RST: u8 = 16;
pub const PIN_LCD_MOSI: u8 = 17;
pub const PIN_MIC_DATA: u8 = 18;
pub const PIN_LED: u8 = 40;
pub const PIN_VOL_DOWN: u8 = 46;
pub const PIN_VOL_UP: u8 = 47;

/// The glass: 240 × 240 of the ST7789's 240 × 320 RAM. xiaozhi draws with X and Y swapped, Y
/// mirrored and 80 columns of offset, which with MADCTL.MV and MY puts the picture in RAM rows
/// 0..239; that it shows upright means a glass mounted a quarter turn from the controller with
/// its source lines reversed (inferred from those settings, not from a drawing).
pub const ST7789_K08: PanelSpec = PanelSpec { swap_xy: true, cols_reversed: true, ..ST7789.glass("ST7789-240x240-K08", 240, 240, 0, 0) };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct K08Wiring;
impl Wiring for K08Wiring {
    /// GPIO 7 lights the panel, GPIO 16 resets it.
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { panel_reset: lines.driven(PIN_LCD_RST) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RST | 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 110.0 + 60.0 * r.backlight }
    /// Guess: on USB the charger's status output says charging.
    fn inputs(&self, _: &Rails, _: Option<&PanelSpec>) -> Vec<(u8, bool)> { vec![(PIN_CHARGING, true)] }
}

pub fn board() -> Board {
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7789_K08, NO_PIN, PIN_LCD_DC);
    Board::new(family().device("minsi-k08-dual"), K08Wiring)
        .with_key("boot", PIN_BOOT).with_key("vol+", PIN_VOL_UP).with_key("vol-", PIN_VOL_DOWN).with_strip("led", PIN_LED, 1)
        .with_audio_chip_out(PIN_SPK_DATA, &shared(max98357a::new(Src::Left)))
        .with_audio_chip_in(PIN_MIC_DATA, &shared(inmp441::new(false)))
        .with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("minsi-k08-dual"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
