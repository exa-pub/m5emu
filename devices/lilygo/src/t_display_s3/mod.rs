//! LILYGO T-Display-S3: an ESP32-S3R8 (8 MB octal PSRAM) with 16 MB of flash and a 1.9" 170 × 320
//! ST7789V on an 8-bit Intel 8080 bus, which the S3's LCD_CAM drives in i80 mode; two keys, the
//! battery's divider on IO4. The touch version adds a CST816 over the glass.
//!
//! Pins from LilyGO's factory example (`examples/factory/pin_config.h`): D0..D7 on 39, 40, 41,
//! 42, 45, 46, 47, 48; WR 8, RD 9, D/C 7, CS 6, reset 5; the backlight driver on 38; POWER_ON
//! 15; keys IO0 (BOOT) and IO14, low when pressed; the battery through a 1:2 divider on IO4
//! (`analogRead(PIN_BAT_VOLT) * 2 * 3.3`); the CST816 at 0x15 on SDA 18, SCL 17, its interrupt on
//! IO16 and its reset on IO21. The panel's glass is 170 columns of the ST7789's 240 starting at
//! column 35 (`esp_lcd_panel_set_gap(panel, 0, 35)` with X and Y swapped).
//!
//! Guesses: the backlight (an AW9364 LED driver whose brightness the factory sets by counting
//! pulses on IO38) is on at full brightness while IO38 is high; the panel's supply does not
//! follow POWER_ON (IO15), which matters only on battery (the factory's comment); the battery
//! is a cell behind a charger without a model (`board_kit::Battery`).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::display::st7789::ST7789;
use chips::display::PanelSpec;
use chips::touch::cst816::{Cst816, Variant as TouchVariant};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_BATTERY: u8 = 4;
pub const PIN_LCD_RESET: u8 = 5;
pub const PIN_LCD_CS: u8 = 6;
pub const PIN_LCD_DC: u8 = 7;
pub const PIN_LCD_WR: u8 = 8;
pub const PIN_KEY: u8 = 14;
pub const PIN_TOUCH_INT: u8 = 16;
pub const PIN_TOUCH_SCL: u8 = 17;
pub const PIN_TOUCH_SDA: u8 = 18;
pub const PIN_TOUCH_RESET: u8 = 21;
pub const PIN_BACKLIGHT: u8 = 38;
pub const PIN_LCD_DATA: [u8; 8] = [39, 40, 41, 42, 45, 46, 47, 48];

/// The ST7789V behind the 170 × 320 glass, at column 35 of its RAM.
pub const ST7789_170X320: PanelSpec = ST7789.glass("ST7789-170x320", 170, 320, 35, 0);

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct TDisplayWiring { touch: bool }
impl Wiring for TDisplayWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0),
                touch_reset: self.touch && lines.driven(PIN_TOUCH_RESET) == Some(false), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RESET | 1 << PIN_BACKLIGHT | 1 << PIN_TOUCH_RESET }
}

fn build(touch: bool) -> Board {
    let lcd = SpiBus::i80(PIN_LCD_WR, PIN_LCD_DATA).panel(ST7789_170X320, PIN_LCD_CS, PIN_LCD_DC);
    let id = if touch { "t-display-s3-touch" } else { "t-display-s3" };
    let b = Board::new(family().device(id), TDisplayWiring { touch }).with_key("boot", PIN_BOOT).with_key("key", PIN_KEY)
        .with_battery_divider(PIN_BATTERY, 0.5).with_spi(lcd);
    if touch {
        let tp = shared(Cst816::new(TouchVariant::Cst816s));
        b.with_touch(&tp, Some(PIN_TOUCH_INT), 170, 320).with_i2c(I2cBus::new(PIN_TOUCH_SDA, PIN_TOUCH_SCL).chip(0x15, &tp)).ready()
    } else {
        b.ready()
    }
}

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device("t-display-s3"), build: Box::new(|| build(false)) },
         Device { info: family().device("t-display-s3-touch"), build: Box::new(|| build(true)) }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::{BoardModel, I80Phase, I80Pins, I80Transfer};

    /// esp_lcd's i80 routing of the factory example: WR, D/C, CS and D0..D7 through the matrix.
    fn pins() -> I80Pins {
        let mut data = [u8::MAX; 16];
        data[..8].copy_from_slice(&PIN_LCD_DATA);
        I80Pins { wr: 1 << PIN_LCD_WR, dc: 1 << PIN_LCD_DC, cs: 1 << PIN_LCD_CS, data }
    }
    fn send(b: &mut Board, cmd: u8, params: &[u8]) {
        let words: Vec<u16> = params.iter().map(|&p| p as u16).collect();
        let phases = [I80Phase { dc: false, words: &[cmd as u16] }, I80Phase { dc: true, words: &words }];
        b.i80_transfer(&I80Transfer { pins: pins(), width: 8, phases: &phases });
    }

    #[test]
    fn the_panel_takes_commands_and_pixels_from_the_i80_bus() {
        let mut b = build(false);
        for (c, p) in [(0x11u8, &[][..]), (0x21, &[][..]), (0x3a, &[0x55][..]), (0x29, &[][..]), (0x2a, &[0, 35, 0, 35][..]), (0x2b, &[0, 0, 0, 0][..]), (0x2c, &[0xf8, 0x00][..])] { send(&mut b, c, p); }
        let (w, h, frame, _) = b.display().unwrap();
        assert_eq!((w, h), (170, 320));
        assert_eq!(frame[0], 0xf800, "the first pixel of the glass is RAM column 35");
    }

    #[test]
    fn data_lines_routed_elsewhere_do_not_reach_the_panel() {
        let mut b = build(false);
        let mut p = pins();
        p.data[0] = 3;
        // SLPOUT (11h) without D0 arrives as SLPIN (10h)
        b.i80_transfer(&I80Transfer { pins: p, width: 8, phases: &[I80Phase { dc: false, words: &[0x11] }] });
        assert!(b.panel().unwrap().status().sleeping);
        b.i80_transfer(&I80Transfer { pins: pins(), width: 8, phases: &[I80Phase { dc: false, words: &[0x11] }] });
        assert!(!b.panel().unwrap().status().sleeping);
    }

    #[test]
    fn the_touch_version_has_its_cst816() {
        let mut b = build(true);
        assert!(b.i2c_devices().iter().any(|(_, a, _)| *a == 0x15));
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
