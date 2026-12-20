//! MagiClick 2.5 (神奇按钮, MakerM0): the AI button of the 2.4 with its 0.85" 128 × 128 glass in
//! the keycap now on one of two controllers, told apart by a strap on GPIO 3 that the firmware
//! reads with the ADC: PCB 2.5A (GC9107, GPIO 3 tied low) and 2.5A1 (ST7735, GPIO 3 tied high).
//! A bare ESP32-S3R8 with a 16 MB W25Q128JV, an ES8311 codec with an NS4150B amplifier, two
//! WS2812 whose supply GPIO 39 switches (low = on), the main key under the cap, two side keys, a
//! TP4054 charger and a connector for an ML307 4G module.
//!
//! | GPIO | wired to                    | GPIO | wired to                            |
//! | ---- | --------------------------- | ---- | ----------------------------------- |
//! | 15, 16 | LCD SCLK, MOSI            | 5, 6 | I2C SDA, SCL (ES8311 0x18)          |
//! | 14, 18 | LCD CS, D/C               | 8, 9, 11 | I2S MCLK, BCLK, LRCK            |
//! | 17   | LCD reset                   | 12, 10 | I2S data to and from the ES8311   |
//! | 13   | backlight (PWM, low = lit)  | 4    | NS4150B enable (high = on)          |
//! | 21, 0, 47 | main, left, right key  | 38, 39 | WS2812 x2, their supply (low = on) |
//! | 48   | charger status (high = charging) | 3 | PCB strap (ADC1 channel 2)        |
//! | 7    | battery voltage (ADC1 channel 6) |   |                                     |
//! | 42, 44 | ML307 RX, TX              | 40   | ML307 power                         |
//!
//! Pins from xiaozhi-esp32 (commit 2aadcea) `main/boards/magiclick/2p5/config.h` and
//! `magiclick_2p5_board.cc`: `CheckPCBVersion` averages ten ADC readings of GPIO 3 and takes
//! below 100 mV for 2.5A, above 3200 mV for 2.5A1; 2.5A drives the GC9107 through the GC9A01
//! driver with its own init table, RGB order, not inverted or mirrored, zero offsets; 2.5A1 drives
//! the ST7735 through the ST7789 driver, BGR order, inverted, mirrored in X and Y, offsets 2 and 3;
//! the backlight PWM inverted; `power_manager.h` (GPIO 48 high = charging, the battery on ADC1
//! channel 6 with its level table). The parts from the research README (the
//! 2.5A schematic, `SCH_2.5A.png`).
//!
//! Not modelled: the ML307, the LIS2DH12 accelerometer (the firmware does not use it), the battery's
//! charge (the cell stays at 4.1 V). Guesses (in the README's discrepancies): the board is taken to be on USB with the charger
//! charging (GPIO 48 high); the 2.5A's GC9107 glass is taken to start at the first row of its RAM,
//! as xiaozhi's zero offsets imply (the AtomS3's starts at row 32).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::gc9107::GC9107;
use chips::display::st7735s::ST7735S_128X128;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_LEFT: u8 = 0;
pub const PIN_STRAP: u8 = 3;
pub const PIN_PA: u8 = 4;
pub const PIN_BATTERY: u8 = 7;
/// A charged cell (4.1 V) through a halving divider: xiaozhi's level table runs from ADC 1985 (0 %)
/// to 2606 (100 %), 3.2 V to 4.2 V of cell halved at the ADC's 12 dB scale (the divider is
/// inferred from that table).
pub const BATTERY_VOLTS: f32 = 2.05;
pub const PIN_I2C_SDA: u8 = 5;
pub const PIN_I2C_SCL: u8 = 6;
pub const PIN_I2S_IN: u8 = 10;
pub const PIN_I2S_OUT: u8 = 12;
pub const PIN_BACKLIGHT: u8 = 13;
pub const PIN_LCD_CS: u8 = 14;
pub const PIN_LCD_SCLK: u8 = 15;
pub const PIN_LCD_MOSI: u8 = 16;
pub const PIN_LCD_RST: u8 = 17;
pub const PIN_LCD_DC: u8 = 18;
pub const PIN_MAIN: u8 = 21;
pub const PIN_LED: u8 = 38;
pub const PIN_LED_POWER: u8 = 39;
pub const PIN_RIGHT: u8 = 47;
pub const PIN_CHARGING: u8 = 48;

/// The 2.5A's glass: 128 × 128 at the top of the GC9107's 128 × 160 RAM (xiaozhi's zero offsets).
pub const GC9107_MAGICLICK: PanelSpec = GC9107.glass("GC9107-128x128-0.85", 128, 128, 0, 0);

#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Pcb { A, A1 }
impl Pcb {
    fn id(self) -> &'static str { match self { Pcb::A => "magiclick-2p5", Pcb::A1 => "magiclick-2p5a1" } }
    fn panel(self) -> PanelSpec { match self { Pcb::A => GC9107_MAGICLICK, Pcb::A1 => ST7735S_128X128 } }
    /// The strap on GPIO 3: tied to ground on 2.5A, to 3.3 V on 2.5A1.
    fn strap_volts(self) -> f32 { match self { Pcb::A => 0.0, Pcb::A1 => 3.3 } }
}

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct MagiclickWiring { amp: board_kit::Shared<Ns4150b> }
impl Wiring for MagiclickWiring {
    /// GPIO 13 lights the panel while low, GPIO 17 resets it, GPIO 4 is the NS4150B's CTRL.
    fn rails(&self, lines: &Lines) -> Rails {
        self.amp.lock().unwrap().set_ctrl(lines.driven(PIN_PA) == Some(true));
        Rails { panel_reset: lines.driven(PIN_LCD_RST) == Some(false), backlight: 1.0 - lines.average(PIN_BACKLIGHT, 1.0), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RST | 1 << PIN_BACKLIGHT | 1 << PIN_PA }
    fn load_ma(&self, r: &Rails) -> f64 { 90.0 + 40.0 * r.backlight }
    /// Guess: on USB the charger's status output says charging.
    fn inputs(&self, _: &Rails, _: Option<&PanelSpec>) -> Vec<(u8, bool)> { vec![(PIN_CHARGING, true)] }
}

fn build(pcb: Pcb) -> Board {
    let (codec, amp) = (shared(Es8311::new()), shared(Ns4150b::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec);
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(pcb.panel(), PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device(pcb.id()), MagiclickWiring { amp: amp.clone() })
        .with_key("main", PIN_MAIN).with_key("left", PIN_LEFT).with_key("right", PIN_RIGHT).with_strip("led", PIN_LED, 2)
        .with_ladder(PIN_STRAP, pcb.strap_volts()).with_ladder(PIN_BATTERY, BATTERY_VOLTS)
        .with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn board_a() -> Board { build(Pcb::A) }
pub fn board_a1() -> Board { build(Pcb::A1) }

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device(Pcb::A.id()), build: Box::new(board_a) }, Device { info: family().device(Pcb::A1.id()), build: Box::new(board_a1) }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn the_strap_tells_the_pcbs_apart() {
        // xiaozhi: below 100 mV is 2.5A, above 3200 mV is 2.5A1
        assert!(Pcb::A.strap_volts() < 0.1);
        assert!(Pcb::A1.strap_volts() > 3.2);
    }
}
