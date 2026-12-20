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
//!
//! The Cardputer-Adv keeps the display, microSD, LED and IR pins and changes the rest (xiaozhi
//! `m5stack/cardputer-adv/config.h`, M5Unified's CardputerADV row): an I2C bus on SDA 8, SCL 9
//! with a TCA8418 keypad controller (0x34, interrupt on G11), an ES8311 codec (0x18) and a BMI270
//! (0x68); I2S BCLK 41, LRCK 43, data 42 to the ES8311 and 46 from it, no MCLK; an NS4150B that
//! is always on; an analog microphone on the ES8311. The keyboard is a 7 × 8 matrix on the
//! TCA8418 (rows R0-R6, columns C0-C7): the key in row `r`, column `c` of the 4 × 14 layout sits
//! on raw row `c / 2`, raw column `r + 4 × (c % 2)` (the inverse of M5Cardputer's
//! `TCA8418KeyboardReader::remap`, which xiaozhi copies).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es8311::{self, Es8311};
use chips::audio::ns4150b::Ns4150b;
use chips::audio::{ns4168, spm1423, Src};
use chips::display::ST7789V2_135X240;
use chips::io_expander::tca8418::{self, Tca8418};
use chips::motion::bmi270::Bmi270;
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
/// the Cardputer-Adv's I2C, the TCA8418's interrupt and the ES8311's data from it
pub const PIN_ADV_SDA: u8 = 8;
pub const PIN_ADV_SCL: u8 = 9;
pub const PIN_ADV_KEY_INT: u8 = 11;
pub const PIN_ADV_I2S_IN: u8 = 46;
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

/// The Cardputer-Adv's TCA8418 row and column of the key in row `r`, column `c`.
pub fn adv_matrix(r: usize, c: usize) -> (u8, u8) { ((c / 2) as u8, (r + 4 * (c % 2)) as u8) }

/// Scan line and input of the key in row `r`, column `c`.
pub fn matrix(r: usize, c: usize) -> (usize, usize) { if c % 2 == 0 { (4 + (3 - r), c / 2) } else { (3 - r, (c - 1) / 2) } }

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

/// The keys held, bit `line * 7 + input`.
#[derive(emu_snap::Snap)]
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
    /// An input is pulled low while a held key joins it to the selected line; otherwise nothing
    /// on the board drives it (the firmware turns the pad's pull-up on, M5Cardputer's
    /// `IOMatrix.cpp`), and M5GFX's board detection reads it floating.
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> {
        let (held, line) = (self.held.load(Ordering::Relaxed), self.line.load(Ordering::Relaxed) as u64);
        INPUTS.iter().enumerate().filter(|&(j, _)| held >> (line * 7 + j as u64) & 1 != 0).map(|(_, &p)| (p, false)).collect()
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

/// The Cardputer-Adv: the keys go to the TCA8418, whose INT reaches G11.
#[derive(emu_snap::Snap)]
struct AdvWiring { keypad: Shared<Tca8418> }
impl Wiring for AdvWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0),
                outputs: vec![("ir", lines.average(PIN_IR, 0.0))], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RESET | 1 << PIN_BACKLIGHT | 1 << PIN_IR }
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> { vec![(PIN_ADV_KEY_INT, !self.keypad.lock().unwrap().int_low())] }
    fn key(&mut self, id: &str, down: bool) -> bool {
        for (r, row) in KEYS.iter().enumerate() {
            if let Some(c) = row.iter().position(|k| k.0 == id) {
                let (row, col) = adv_matrix(r, c);
                self.keypad.lock().unwrap().key(row, col, down);
                return true;
            }
        }
        false
    }
}

pub fn board_adv() -> Board {
    let (keypad, codec, amp, imu) = (shared(Tca8418::new()), shared(Es8311::new()), shared(Ns4150b::new()), shared(Bmi270::new()));
    // the NS4150B's CTRL is tied on (xiaozhi: "NS4150B is always on")
    amp.lock().unwrap().set_ctrl(true);
    let i2c = I2cBus::new(PIN_ADV_SDA, PIN_ADV_SCL).chip(tca8418::ADDRESS, &keypad).chip(es8311::address(false), &codec).chip(0x68, &imu);
    let lcd = SpiBus::new(PIN_SCLK, PIN_MOSI, None).panel(ST7789V2_135X240, PIN_LCD_CS, PIN_LCD_DC);
    let sd = SpiBus::new(PIN_SD_SCLK, PIN_SD_MOSI, Some(PIN_SD_MISO)).card(PIN_SD_CS, Some(SdCard::formatted(64)));
    Board::new(family().device("cardputer-adv"), AdvWiring { keypad })
        .with_display_turns(3)
        .with_key("g0", PIN_KEY).with_strip("led", PIN_LED, 1).with_imu(&imu)
        .with_audio_chip_in(PIN_ADV_I2S_IN, &codec).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp)
        .with_i2c(i2c).with_spi(lcd).with_spi(sd).ready()
}

pub fn board() -> Board {
    let amp = shared(ns4168::new(Src::Left));
    let lcd = SpiBus::new(PIN_SCLK, PIN_MOSI, None).panel(ST7789V2_135X240, PIN_LCD_CS, PIN_LCD_DC);
    let sd = SpiBus::new(PIN_SD_SCLK, PIN_SD_MOSI, Some(PIN_SD_MISO)).card(PIN_SD_CS, Some(SdCard::formatted(64)));
    Board::new(family().device("cardputer"), CardputerWiring { held: Arc::new(AtomicU64::new(0)), line: Default::default() })
        // the IR LED's driver holds G44 low even against the pad's pull-up, which M5GFX reads to
        // tell the Cardputer from the VAMeter (M5GFX 0.1.17 `M5GFX.cpp` L1474-1486)
        .with_pull(PIN_IR, false)
        .with_display_turns(3)
        .with_key("g0", PIN_KEY).with_strip("led", PIN_LED, 1)
        .with_audio_chip_out(PIN_I2S_OUT, &amp).with_audio_chip_in(PIN_MIC, &shared(spm1423::new(false)))
        .with_spi(lcd).with_spi(sd).ready()
}

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device("cardputer"), build: Box::new(board) }, Device { info: family().device("cardputer-adv"), build: Box::new(board_adv) }]
}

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

    /// M5Cardputer's reader decodes the TCA8418's event back to the key pressed on the page.
    #[test]
    fn an_adv_key_reaches_the_tca8418_as_m5cardputer_reads_it() {
        let mut b = board_adv();
        let mut kp = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == tca8418::ADDRESS).unwrap().2;
        for (r, v) in [(0x1d, 0x7f), (0x1e, 0xff), (0x01, 0x03)] { kp.start(false); kp.write(r); kp.write(v); kp.stop(); }
        assert!(b.input_levels().contains(&(PIN_ADV_KEY_INT, true)));
        b.host_command(&parse_json(r#"{"t":"key","name":"slash","down":true}"#).unwrap()).unwrap();
        assert!(b.input_levels().contains(&(PIN_ADV_KEY_INT, false)), "INT asserted");
        kp.start(false); kp.write(0x04); kp.start(true); let ev = kp.read(); kp.stop();
        assert_eq!(ev & 0x80, 0x80);
        // TCA8418KeyboardReader: raw row/col from the key number, then remap
        let n = (ev & 0x7f) - 1;
        let (raw_row, raw_col) = (n / 10, n % 10);
        let (row, col) = ((raw_col + 4) % 4, raw_row * 2 + (raw_col > 3) as u8);
        assert_eq!((row, col), (3, 12), "slash is row 3, column 12");
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
