//! LILYGO T-Deck: an ESP32-S3 (16 MB flash, 8 MB octal PSRAM) with a 2.8" 320 × 240 ST7789 on SPI
//! under a GT911, a keyboard scanned by an ESP32-C3 on I2C, a trackball, an ES7210 microphone ADC,
//! a MAX98357A amplifier, an SX1262 LoRa radio and a microSD slot on the same SPI bus.
//!
//! Pins from LILYGO's `examples/UnitTest/utilities.h`: BOARD_POWERON 10 (high powers the
//! peripherals); SPI SCK 40, MOSI 41, MISO 38 with the LCD (CS 12, D/C 11, no reset line,
//! backlight 42), the microSD (CS 39) and the SX1262 (CS 9); I2C SDA 18, SCL 8 with the GT911
//! (0x5D, interrupt 16), the keyboard (0x55) and the ES7210 (0x40); I2S out to the MAX98357A on
//! BCK 7, WS 5, DOUT 6; the ES7210's I2S on MCLK 48, LRCK 21, SCK 47, DIN 14; the trackball's
//! four hall sensors on GPIO2 (right), 3 (up), 1 (left), 15 (down) — each roll toggles its line,
//! the UnitTest's `mouse_read` counts changes — and its press on GPIO0 (BOOT); the battery's
//! divider on GPIO4.
//!
//! The keyboard is modelled at the protocol of LILYGO's C3 firmware (`chips::io_expander::
//! t_keyboard`). The panel's RAM is portrait (240 × 320); the firmware draws in landscape and the
//! look shows it so. The SX1262 is a stub (`chips::radio::sx1262`): found and set up, it sends
//! nothing. Not modelled: the backlight driver's pulse dimming (the panel is lit while GPIO42 is high).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::{es7210::Es7210, max98357a, Src};
use chips::display::st7789::ST7789;
use chips::io_expander::t_keyboard::{self, TKeyboard};
use chips::radio::sx1262::Sx1262;
use chips::storage::sdcard::SdCard;
use chips::touch::gt911::{self, Gt911, Variant as TouchVariant};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_BALL_LEFT: u8 = 1;
pub const PIN_BALL_RIGHT: u8 = 2;
pub const PIN_BALL_UP: u8 = 3;
pub const PIN_BATTERY: u8 = 4;
pub const PIN_I2S_OUT: u8 = 6;
pub const PIN_I2C_SCL: u8 = 8;
pub const PIN_RADIO_CS: u8 = 9;
pub const PIN_POWER_ON: u8 = 10;
pub const PIN_LCD_DC: u8 = 11;
pub const PIN_LCD_CS: u8 = 12;
pub const PIN_RADIO_BUSY: u8 = 13;
pub const PIN_MIC_DATA: u8 = 14;
pub const PIN_BALL_DOWN: u8 = 15;
pub const PIN_TOUCH_INT: u8 = 16;
pub const PIN_I2C_SDA: u8 = 18;
pub const PIN_SPI_MISO: u8 = 38;
pub const PIN_SD_CS: u8 = 39;
pub const PIN_SPI_SCK: u8 = 40;
pub const PIN_SPI_MOSI: u8 = 41;
pub const PIN_BACKLIGHT: u8 = 42;

/// The keys of the look by id, and their place in the keyboard's matrix (column, row).
pub const KEYS: [(&str, (usize, usize)); 35] = [
    ("q", (0, 0)), ("w", (0, 1)), ("e", (1, 0)), ("r", (2, 0)), ("t", (2, 2)), ("y", (3, 2)), ("u", (3, 0)), ("i", (4, 2)), ("o", (4, 0)), ("p", (1, 3)),
    ("a", (0, 3)), ("s", (1, 1)), ("d", (1, 2)), ("f", (2, 6)), ("g", (2, 1)), ("h", (3, 1)), ("j", (3, 6)), ("k", (4, 6)), ("l", (4, 1)), ("backspace", (4, 3)),
    ("alt", (0, 4)), ("z", (1, 5)), ("x", (1, 4)), ("c", (2, 5)), ("v", (2, 4)), ("b", (3, 4)), ("n", (3, 5)), ("m", (4, 5)), ("dollar", (4, 4)), ("enter", (3, 3)),
    ("lshift", (1, 6)), ("mic", (0, 6)), ("space", (0, 5)), ("sym", (0, 2)), ("rshift", (2, 3)),
];

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct TDeckWiring { keyboard: Shared<TKeyboard> }
impl Wiring for TDeckWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let on = lines.driven(PIN_POWER_ON) == Some(true);
        Rails { panel_power: on, card_power: on, audio_in_power: on, audio_out_power: on, backlight: if on { lines.average(PIN_BACKLIGHT, 0.0) } else { 0.0 },
                outputs: vec![("keyboard light", self.keyboard.lock().unwrap().light())], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_POWER_ON | 1 << PIN_BACKLIGHT }
    fn key(&mut self, id: &str, down: bool) -> bool {
        let Some(&(_, (col, row))) = KEYS.iter().find(|k| k.0 == id) else { return false };
        self.keyboard.lock().unwrap().key(col, row, down);
        true
    }
}

pub fn board() -> Board {
    let keyboard = shared(TKeyboard::new());
    let touch = shared(Gt911::new(TouchVariant::Gt911, 240, 320));
    let mic = shared(Es7210::new());
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(gt911::ADDRESS, &touch).chip(t_keyboard::ADDRESS, &keyboard).chip(0x40, &mic);
    let spi = SpiBus::new(PIN_SPI_SCK, PIN_SPI_MOSI, Some(PIN_SPI_MISO)).panel(ST7789, PIN_LCD_CS, PIN_LCD_DC).card(PIN_SD_CS, Some(SdCard::formatted(64)))
        .device(&shared(Sx1262::new()), PIN_RADIO_CS, Some(PIN_RADIO_BUSY));
    Board::new(family().device("t-deck"), TDeckWiring { keyboard })
        .with_touch(&touch, Some(PIN_TOUCH_INT), 240, 320)
        .with_key("click", PIN_BOOT).with_key("up", PIN_BALL_UP).with_key("down", PIN_BALL_DOWN)
        .with_key("left", PIN_BALL_LEFT).with_key("right", PIN_BALL_RIGHT)
        .with_ladder(PIN_BATTERY, 1.95)
        .with_audio_chip_out(PIN_I2S_OUT, &shared(max98357a::new(Src::Mix))).with_audio_in(PIN_MIC_DATA, &mic)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("t-deck"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;
    use esp_soc::json::parse_json;

    #[test]
    fn a_key_on_the_page_is_read_at_0x55() {
        let mut b = board();
        b.host_command(&parse_json(r#"{"t":"key","name":"h","down":true}"#).unwrap()).unwrap();
        let mut kb = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == t_keyboard::ADDRESS).unwrap().2;
        kb.start(true);
        assert_eq!(kb.read(), b'h');
    }

    #[test]
    fn every_key_of_the_look_is_in_the_matrix() {
        let look: Vec<&str> = family().device("t-deck").look.keys.iter().map(|k| k.id.as_str()).collect();
        for (id, _) in KEYS { assert!(look.contains(&id), "{id}"); }
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
