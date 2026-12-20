//! Espressif ESP-HI: a small robot dog on an ESP32-C3-MINI-1-N4 (4 MB flash, no PSRAM) with a
//! 0.96" 160 × 80 ST7735 panel for its face, an analog microphone on the SoC's ADC, a speaker
//! driven by the SoC's I2S as PDM through an NS4150B, four WS2812, three keys and four leg servos.
//!
//! | GPIO | wired to                          | GPIO | wired to                          |
//! | ---- | --------------------------------- | ---- | --------------------------------- |
//! | 5, 4 | LCD SCLK, MOSI (CS tied low, no reset) | 10 | LCD D/C                      |
//! | 6, 7 | PDM speaker P, N (N inverted)     | 3    | NS4150B CTRL (high = on)          |
//! | 2    | microphone (ADC1 channel 2)       | 8    | the four WS2812                   |
//! | 9    | BOOT key (low = pressed)          | 0, 1 | MOVE_WAKE, AUDIO_WAKE keys (low = pressed) |
//! | 21, 19, 20, 18 | leg servos FL, FR, BL, BR (PWM) |  |                              |
//!
//! Pins from xiaozhi-esp32 v2.6.0 `main/boards/espressif/esp-hi` (config.h; `esp_hi.cc`: the ST7735
//! through the ILI9341 driver with its own init table, swapped and mirrored in Y with a gap of 24,
//! the LED string of four on GPIO 8, `adc_pdm_audio_codec.cc`: the ADC continuous mode for the
//! microphone, I2S0 in PDM TX mode for the speaker).
//!
//! Guesses (README, known discrepancies): the glass's place in the ST7735's RAM is xiaozhi's gap,
//! not a datasheet's; the microphone (the C3's ADC in continuous mode) and the PDM speaker are not
//! modelled; the servos are shown as their PWM duty.
use board_kit::{Board, Device, Family, Lines, Rails, SpiBus, Wiring, NO_PIN};
use chips::display::st7735s::ST7735S_80X160;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_MOVE_WAKE: u8 = 0;
pub const PIN_AUDIO_WAKE: u8 = 1;
pub const PIN_PA: u8 = 3;
pub const PIN_LCD_MOSI: u8 = 4;
pub const PIN_LCD_SCLK: u8 = 5;
pub const PIN_LED: u8 = 8;
pub const PIN_BOOT: u8 = 9;
pub const PIN_LCD_DC: u8 = 10;
const SERVOS: [(&str, u8); 4] = [("leg FL", 21), ("leg FR", 19), ("leg BL", 20), ("leg BR", 18)];

/// The 0.96" glass: 80 columns of the ST7735's RAM from column 24 (xiaozhi's gap, applied to the
/// RAM's columns once it swaps the axes), BGR, not inverted (xiaozhi sends no INVON and the face
/// is drawn light on dark).
pub const ST7735_ESP_HI: PanelSpec = PanelSpec { ips: false, ..ST7735S_80X160.glass("ST7735-ESP-HI", 80, 160, 24, 0) };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct EspHiWiring;
impl Wiring for EspHiWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let pa = lines.driven(PIN_PA) == Some(true);
        let mut outputs = vec![("speaker", pa as u8 as f64)];
        for (name, pin) in SERVOS { outputs.push((name, lines.average(pin, 0.0))); }
        Rails { backlight: 1.0, outputs, ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { SERVOS.iter().fold(1 << PIN_PA, |m, s| m | 1 << s.1) }
}

pub fn board() -> Board {
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(ST7735_ESP_HI, NO_PIN, PIN_LCD_DC);
    Board::new(family().device("esp-hi"), EspHiWiring)
        .with_key("boot", PIN_BOOT).with_key("move", PIN_MOVE_WAKE).with_key("audio", PIN_AUDIO_WAKE)
        .with_strip("led", PIN_LED, 4).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp-hi"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
