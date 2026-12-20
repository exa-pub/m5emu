//! Alientek ATK-DNESP32S3-BOX2 (正点原子): an ESP32-S3 (16 MB flash, 8 MB octal PSRAM) box with a
//! 2.0" 240 × 320 ST7789 on an 8-bit Intel 8080 bus, an ES8389 codec, an XL9555 expander (keys, the
//! amplifier's enable, the supply latch and power switches), BOOT and three more keys; the 4G
//! edition adds an ML307 modem and a microSD slot.
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 48, 47 | I2C SDA, SCL (ES8389 0x10, XL9555 0x20) | 2 | XL9555 INT                    |
//! | 38, 40, 42 | I2S MCLK, BCLK, LRCK       | 41, 39 | I2S data to and from the ES8389  |
//! | 14, 12, 11, 10 | LCD CS, D/C, WR, RD (held high) | 13, 9, 8, 7, 6, 5, 4, 3 | LCD D0..D7 |
//! | 21   | backlight (PWM, high = lit)      | 0    | BOOT key "R" (low = pressed)       |
//!
//! XL9555 (0x20): P0.5 key L (low = pressed), P0.6 key Q and P0.7 key M (high = pressed), P1.1 the
//! speaker's enable, P1.2 SYS_POW (the supply latch), P1.4 the modem's enable, P1.5 the 3.3 V A
//! rail, P1.0 USB_SEL, P1.3 VBUS_EN, P1.6 CHG_CTRL (outputs), P1.7 CHRG (low = on USB).
//!
//! Pins from xiaozhi-esp32 v2.6.0 `main/boards/alientek/atk-dnesp32s3-box2-wifi` (config.h L14-69;
//! the `.cc` L150-428: the expander's outputs set with mask 0x3F18, the panel on the i80 bus
//! inverted in RGB order, its MADCTL left at 00h by the driver's mirror and swap calls, the ES8389
//! with MCLK) and the `-4g` build, which shares them and puts the ML307 on GPIO 43 (the SoC's TX)
//! and 44 (its RX), its supply switched by P1.4 (`atk-dnesp32s3-box2-4g/config.h` L43, L77-78:
//! `XIO_EN_4G`, `Module_4G_TX_PIN`, `Module_4G_RX_PIN`; the `.cc` L169 sets P1.4 high).
//!
//! Guesses (README, known discrepancies): the amplifier behind P1.1 is not named and is modelled as
//! the speaker's enable; the SC7A20 the unit carries is not used by the image and not modelled; the
//! battery is not modelled; the modem is fitted (the 4G edition), and the Wi-Fi build leaves it
//! switched off.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es8389::Es8389;
use chips::display::st7789::ST7789;
use chips::io_expander::xl9555::{self, Pca953x};
use chips::io_expander::IoExpander;
use chips::radio::ml307::Ml307;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_LCD_WR: u8 = 11;
pub const PIN_LCD_DC: u8 = 12;
pub const PIN_LCD_CS: u8 = 14;
pub const PIN_BACKLIGHT: u8 = 21;
pub const PIN_I2S_IN: u8 = 39;
pub const PIN_I2S_OUT: u8 = 41;
pub const PIN_I2C_SCL: u8 = 47;
pub const PIN_I2C_SDA: u8 = 48;
pub const PIN_LCD_DATA: [u8; 8] = [13, 9, 8, 7, 6, 5, 4, 3];
pub const PIN_MODEM_TX: u8 = 43;
pub const PIN_MODEM_RX: u8 = 44;
/// XL9555 pins (P1.n = 8 + n)
const IO_KEY_L: u8 = 5;
const IO_KEY_Q: u8 = 6;
const IO_KEY_M: u8 = 7;
const IO_SPK_EN: u8 = 9;
const IO_SYS_POW: u8 = 10;
const IO_EN_4G: u8 = 12;
const IO_CHRG: u8 = 15;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Box2Wiring { io: Shared<Pca953x> }
impl Wiring for Box2Wiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let io = self.io.lock().unwrap();
        let spk = io.output(IO_SPK_EN) == Some(true);
        Rails { backlight: lines.average(PIN_BACKLIGHT, 0.0), audio_out_power: spk,
                outputs: vec![("speaker", spk as u8 as f64), ("power latch", (io.output(IO_SYS_POW) == Some(true)) as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 120.0 + 80.0 * r.backlight }
    /// P1.4 switches the 4G module's supply.
    fn uart_power(&self, _: &Rails) -> bool { self.io.lock().unwrap().output(IO_EN_4G) == Some(true) }
    /// Keys Q and M read high while pressed; the charger reports USB (CHRG low).
    fn key(&mut self, id: &str, down: bool) -> bool {
        let n = match id { "q" => IO_KEY_Q, "m" => IO_KEY_M, _ => return false };
        self.io.lock().unwrap().set_input(n, down);
        true
    }
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> {
        let mut io = self.io.lock().unwrap();
        io.set_input(IO_CHRG, false);
        Vec::new()
    }
}

pub fn board() -> Board {
    let (io, codec) = (shared(xl9555::new()), shared(Es8389::new()));
    {
        let mut e = io.lock().unwrap();
        e.set_input(IO_KEY_Q, false);
        e.set_input(IO_KEY_M, false);
    }
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x10, &codec).chip(0x20, &io);
    let lcd = SpiBus::i80(PIN_LCD_WR, PIN_LCD_DATA).panel(ST7789, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("atk-dnesp32s3-box2"), Box2Wiring { io: io.clone() })
        .with_key("r", PIN_BOOT).with_expander_key("l", &io, IO_KEY_L)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(i2c).with_spi(lcd).with_uart(PIN_MODEM_TX, PIN_MODEM_RX, &shared(Ml307::new())).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("atk-dnesp32s3-box2"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
