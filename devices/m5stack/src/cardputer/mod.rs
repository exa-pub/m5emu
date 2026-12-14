//! M5Stack Cardputer: an M5Stamp-S3 (ESP32-S3FN8, 8 MB flash, no PSRAM) on a board with a 1.14"
//! 240 × 135 ST7789V2 on SPI, a 56-key keyboard scanned through a 74HC138 decoder, an NS4168
//! I2S amplifier, an SPM1423 PDM microphone, a microSD slot, an IR LED and the Stamp's RGB LED.
//!
//! Pins from xiaozhi `m5stack/cardputer/config.h` and M5GFX's Cardputer data (pinned in the
//! README): LCD MOSI 35, SCLK 36, CS 37, D/C 34, reset 33 (active low), backlight 38 (PWM,
//! high = on); I2S BCLK 41, LRCK 43, data 42 to the NS4168; the microphone's clock on 43 (shared
//! with LRCK, as the schematic's net shows) and data on 46; microSD SCLK 40, MOSI 14, MISO 39,
//! CS 12; the G0 key; IR 44; the WS2812 on 21; the battery's half voltage on GPIO10.
//!
//! The keyboard: GPIO8, 9 and 11 drive the 74HC138's A0-A2, whose output Yn (active low) is the
//! selected scan line; seven inputs with pull-ups (13, 15, 3, 4, 5, 6, 7) read the keys on it. The
//! physical 4 × 14 layout maps onto the 8 × 7 matrix as M5Cardputer's X_map_chart does (xiaozhi
//! `matrix_keyboard.cc` Scan): an even column `c` of row `r` sits on line 4 + (3 - r), input c / 2;
//! an odd column on line 3 - r, input (c - 1) / 2.
//!
//! The ST7789V2's RAM is portrait (135 × 240 at offset 52, 40): the glass is mounted a quarter
//! turn round in the landscape case.
use board_kit::{shared, Board, Device, Family, Lines, Rails, SpiBus, Wiring};
use chips::audio::{ns4168, spm1423, Src};
use chips::display::ST7789V2_135X240;
use chips::storage::sdcard::SdCard;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

pub const PIN_KEY: u8 = 0;
pub const PIN_BATTERY: u8 = 10;
pub const PIN_SD_CS: u8 = 12;
pub const PIN_SD_MOSI: u8 = 14;
pub const PIN_LED: u8 = 21;
pub const PIN_LCD_RESET: u8 = 33;
pub const PIN_LCD_DC: u8 = 34;
pub const PIN_MOSI: u8 = 35;
pub const PIN_SCLK: u8 = 36;
pub const PIN_LCD_CS: u8 = 37;
pub const PIN_BACKLIGHT: u8 = 38;
pub const PIN_SD_MISO: u8 = 39;
pub const PIN_SD_SCLK: u8 = 40;
pub const PIN_I2S_OUT: u8 = 42;
pub const PIN_IR: u8 = 44;
pub const PIN_MIC: u8 = 46;
/// the 74HC138's A0-A2 and the matrix's inputs
pub const ADDRESS: [u8; 3] = [8, 9, 11];
pub const INPUTS: [u8; 7] = [13, 15, 3, 4, 5, 6, 7];

/// The keys row by row, as the page names them (ids) and as their caps read.
pub const KEYS: [[(&str, &str); 14]; 4] = [
    [("grave", "`"), ("1", "1"), ("2", "2"), ("3", "3"), ("4", "4"), ("5", "5"), ("6", "6"), ("7", "7"), ("8", "8"), ("9", "9"), ("0", "0"), ("minus", "-"), ("equal", "="), ("del", "del")],
    [("tab", "tab"), ("q", "q"), ("w", "w"), ("e", "e"), ("r", "r"), ("t", "t"), ("y", "y"), ("u", "u"), ("i", "i"), ("o", "o"), ("p", "p"), ("lbracket", "["), ("rbracket", "]"), ("backslash", "\\")],
    [("shift", "shift"), ("caps", "aA"), ("a", "a"), ("s", "s"), ("d", "d"), ("f", "f"), ("g", "g"), ("h", "h"), ("j", "j"), ("k", "k"), ("l", "l"), ("semicolon", ";"), ("quote", "'"), ("enter", "ok")],
    [("ctrl", "ctrl"), ("opt", "opt"), ("alt", "alt"), ("z", "z"), ("x", "x"), ("c", "c"), ("v", "v"), ("b", "b"), ("n", "n"), ("m", "m"), ("comma", ","), ("dot", "."), ("slash", "/"), ("space", "space")],
];

/// Scan line and input of the key in row `r`, column `c`.
pub fn matrix(r: usize, c: usize) -> (usize, usize) { if c % 2 == 0 { (4 + (3 - r), c / 2) } else { (3 - r, (c - 1) / 2) } }

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

/// The keys held, bit `line * 7 + input`.
struct CardputerWiring { held: Arc<AtomicU64>, line: std::sync::atomic::AtomicU8 }
impl Wiring for CardputerWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        // the decoder's address as the SoC drives it (an undriven pin reads low)
        let a = ADDRESS.iter().enumerate().fold(0u8, |acc, (k, &p)| acc | ((lines.driven(p) == Some(true)) as u8) << k);
        self.line.store(a, Ordering::Relaxed);
        Rails { panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0),
                outputs: vec![("ir", lines.average(PIN_IR, 0.0))], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { ADDRESS.iter().fold(1 << PIN_LCD_RESET | 1 << PIN_BACKLIGHT | 1 << PIN_IR, |m, &p| m | 1 << p) }
    /// An input reads low while a held key joins it to the selected line.
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> {
        let (held, line) = (self.held.load(Ordering::Relaxed), self.line.load(Ordering::Relaxed) as u64);
        INPUTS.iter().enumerate().map(|(j, &p)| (p, held >> (line * 7 + j as u64) & 1 == 0)).collect()
    }
    fn key(&mut self, id: &str, down: bool) -> bool {
        for (r, row) in KEYS.iter().enumerate() {
            if let Some(c) = row.iter().position(|k| k.0 == id) {
                let (line, j) = matrix(r, c);
                let bit = 1u64 << (line * 7 + j);
                if down { self.held.fetch_or(bit, Ordering::Relaxed); } else { self.held.fetch_and(!bit, Ordering::Relaxed); }
                return true;
            }
        }
        false
    }
}

pub fn board() -> Board {
    let amp = shared(ns4168::new(Src::Left));
    let lcd = SpiBus::new(PIN_SCLK, PIN_MOSI, None).panel(ST7789V2_135X240, PIN_LCD_CS, PIN_LCD_DC);
    let sd = SpiBus::new(PIN_SD_SCLK, PIN_SD_MOSI, Some(PIN_SD_MISO)).card(PIN_SD_CS, Some(SdCard::formatted(64)));
    Board::new(family().device("cardputer"), CardputerWiring { held: Arc::new(AtomicU64::new(0)), line: Default::default() })
        .with_display_turns(3)
        .with_key("g0", PIN_KEY).with_strip("led", PIN_LED, 1)
        .with_audio_chip_out(PIN_I2S_OUT, &amp).with_audio_chip_in(PIN_MIC, &shared(spm1423::new(false)))
        .with_spi(lcd).with_spi(sd).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("cardputer"), build: board }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;
    use esp_soc::json::parse_json;

    fn select(b: &mut Board, line: u8) {
        let mask = ADDRESS.iter().fold(0u64, |m, &p| m | 1 << p);
        let level = ADDRESS.iter().enumerate().fold(0u64, |m, (k, &p)| m | (((line >> k) & 1) as u64) << p);
        b.gpio_output_at(0, &[], mask, level);
    }

    /// xiaozhi's Scan: line by line through the decoder, the inputs low where a key is held.
    #[test]
    fn the_matrix_scans_like_the_driver() {
        let mut b = board();
        b.host_command(&parse_json(r#"{"t":"key","name":"q","down":true}"#).unwrap()).unwrap();
        let (line, j) = matrix(1, 1);
        assert_eq!((line, j), (2, 0));
        for l in 0..8u8 {
            select(&mut b, l);
            let low: Vec<u8> = b.input_levels().iter().filter(|&&(p, v)| INPUTS.contains(&p) && !v).map(|&(p, _)| p).collect();
            assert_eq!(low, if l as usize == line { vec![INPUTS[j]] } else { vec![] }, "line {l}");
        }
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
