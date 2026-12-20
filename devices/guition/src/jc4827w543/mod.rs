//! Guition JC4827W543 (vendor model ESP32-4827A043): an ESP32-S3-WROOM-1-N4R8 behind a 4.3"
//! 480 × 272 NV3041A IPS panel on quad SPI, a GT911 capacitive touch panel on its own I2C bus
//! (the C variant; the R variant has an XPT2046 resistive controller on the microSD's SPI bus
//! instead, the N variant no touch), an NS4168 amplifier on I2S, a microSD slot and a BOOT key.
//!
//! | GPIO | wired to                 | GPIO | wired to                              |
//! | ---- | ------------------------ | ---- | ------------------------------------- |
//! | 45   | LCD CS                   | 8, 4 | touch I2C SDA, SCL                    |
//! | 47   | LCD SCLK                 | 3    | touch INT (and the GT911's address strap) |
//! | 21, 48, 40, 39 | LCD D0..D3     | 38   | touch RESET                           |
//! | 1    | backlight (PWM, high = lit) | 42, 2, 41 | NS4168 BCLK, LRCK, data      |
//! | 38 (R) | XPT2046 CS             | 3 (R) | XPT2046 PENIRQ; its SCLK, DIN, DOUT on 12, 11, 13 |
//! | 0    | BOOT key, and the panel's TE | 10, 12, 11, 13 | microSD CS, SCLK, MOSI, MISO |
//! | 5    | battery voltage (ADC1_CH4, 160k/220k divider) |  |                     |
//!
//! Sources: the vendor pin table (`4.3 inches IO pin distribution.pdf` in profi-max's mirror of
//! the vendor package) and xiaozhi-esp32 `main/boards/guition/jc4827w543/config.h` ("verified on
//! hardware"); the XPT2046's pins from the vendor's Arduino examples (`touch.h` of
//! `3_3-3_TFT-LVGL-Widgets`, profi-max mirror at 089cad41: SCK 12, MISO 13, MOSI 11, CS 38, INT 3). The panel has no reset line. The NS4168's CTRL is pulled to the battery rail, so
//! it plays whenever the board is powered (xiaozhi's comment). The vendor table names GPIO 11
//! "RTP_DIN/TF_MISO" and 13 "RTP_DIO/TF_MOSI"; the resistive-touch example drives DIN (the
//! controller's input) from 11, so the card's MOSI is taken to be 11 and its MISO 13 (a guess).
//!
//! The cell reads on GPIO 5 through its divider; the charger has no model (`board_kit::Battery`:
//! SW1 only wakes its boost converter). Not modelled: the TE output on GPIO 0, the optional
//! INMP441 on header P3; the NS4168 is taken to play the left slot.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring, NO_PIN};
use chips::audio::{ns4168, Src};
use chips::display::nv3041a::NV3041A;
use chips::display::PanelSpec;
use chips::storage::sdcard::SdCard;
use chips::touch::gt911::{Gt911, Gt911At, Variant as TouchVariant};
use chips::touch::xpt2046::{Calibration, Xpt2046};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_BACKLIGHT: u8 = 1;
pub const PIN_TOUCH_INT: u8 = 3;
pub const PIN_TOUCH_SCL: u8 = 4;
pub const PIN_BATTERY: u8 = 5;
pub const PIN_TOUCH_SDA: u8 = 8;
pub const PIN_SD_CS: u8 = 10;
pub const PIN_SD_MOSI: u8 = 11;
pub const PIN_SD_SCLK: u8 = 12;
pub const PIN_SD_MISO: u8 = 13;
pub const PIN_LCD_D0: u8 = 21;
pub const PIN_TOUCH_RST: u8 = 38;
/// The R variant's XPT2046 select, on the pin the C variant resets its GT911 with.
pub const PIN_RTP_CS: u8 = 38;
pub const PIN_I2S_OUT: u8 = 41;
pub const PIN_LCD_CS: u8 = 45;
pub const PIN_LCD_SCLK: u8 = 47;

/// The NV3041A as the board is drawn — in the vendor's photo, with the panel's flex cable at the
/// bottom edge, where Guition's stock firmware (Arduino_GFX rotation 2, MADCTL 00h) shows its
/// picture upright. xiaozhi and Arduino_GFX's rotation 0 (MX | MY) hold the board the other way
/// up, so their picture appears upside down here, as it would on the board held like the photo.
/// Which way up is a matter of how the board is held, not a fault of either firmware: the vendor's
/// own Arduino LVGL demo (`LvglWidgets.ino` L63) uses rotation 0 as xiaozhi does.
pub const NV3041A_JC4827: PanelSpec = PanelSpec { upside_down: false, ..NV3041A };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

/// The R variant's resistive panel against the picture of the board as drawn: both axes read
/// falling from left to right and top to bottom. Taken from the vendor's stock R image, the only
/// source: it maps X 3790..289 to columns 0..479 and Y 3820..318 to rows 0..271 (measured by
/// touching its launcher); a guess for the board, whose panels each have their own range.
pub const RTP_CALIBRATION: Calibration = Calibration { x_min: 3790, x_max: 289, y_min: 3820, y_max: 318, swap_xy: false };

/// Which touch panel the variant has.
#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Touch { Capacitive, Resistive, None }

#[derive(emu_snap::Snap)]
struct Jc4827Wiring(Touch);
impl Wiring for Jc4827Wiring {
    /// USB or the battery supplies the board; on the C variant GPIO 38 low holds the GT911 in
    /// reset (on the R variant it is the XPT2046's select); GPIO 1 lights the panel.
    fn rails(&self, lines: &Lines) -> Rails {
        let touch_reset = self.0 == Touch::Capacitive && lines.driven(PIN_TOUCH_RST) == Some(false);
        Rails { touch_reset, backlight: lines.average(PIN_BACKLIGHT, 0.0), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT | 1 << PIN_TOUCH_RST }
    fn load_ma(&self, r: &Rails) -> f64 { 130.0 + 150.0 * r.backlight }
}

fn build(id: &'static str, touch: Touch) -> Board {
    // the QSPI panel: D0 is MOSI in the controller's single-line phases, there is no D/C line
    let lcd = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_D0, None).panel(NV3041A_JC4827, PIN_LCD_CS, NO_PIN);
    let mut card = SpiBus::new(PIN_SD_SCLK, PIN_SD_MOSI, Some(PIN_SD_MISO)).card(PIN_SD_CS, Some(SdCard::formatted(64)));
    let rtp = shared(Xpt2046::new(480, 272).with_calibration(RTP_CALIBRATION));
    if touch == Touch::Resistive { card = card.device(&rtp, PIN_RTP_CS, None); }
    let amp = shared(ns4168::new(Src::Left));
    let mut b = Board::new(family().device(id), Jc4827Wiring(touch))
        .with_key("boot", PIN_BOOT).with_audio_chip_out(PIN_I2S_OUT, &amp).with_spi(lcd).with_spi(card)
        // the cell through the fitted 160k / 220k divider (xiaozhi `config.h` BATTERY_*_RESISTOR)
        .with_battery_divider(PIN_BATTERY, 220.0 / 380.0);
    if touch == Touch::Resistive { b = b.with_touch(&rtp, Some(PIN_TOUCH_INT), 480, 272); }
    if touch == Touch::Capacitive {
        let gt = shared(Gt911::new(TouchVariant::Gt911, 480, 272));
        let i2c = I2cBus::new(PIN_TOUCH_SDA, PIN_TOUCH_SCL).chip(0x5d, &shared(Gt911At::new(&gt, 0x5d))).chip(0x14, &shared(Gt911At::new(&gt, 0x14)));
        b = b.with_touch(&gt, Some(PIN_TOUCH_INT), 480, 272).with_i2c(i2c);
    }
    b.ready()
}

pub fn board_c() -> Board { build("jc4827w543", Touch::Capacitive) }
pub fn board_r() -> Board { build("jc4827w543r", Touch::Resistive) }
pub fn board_n() -> Board { build("jc4827w543n", Touch::None) }

pub fn devices() -> Vec<Device> {
    vec![
        Device { info: family().device("jc4827w543"), build: Box::new(board_c) },
        Device { info: family().device("jc4827w543r"), build: Box::new(board_r) },
        Device { info: family().device("jc4827w543n"), build: Box::new(board_n) },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn the_backlight_and_the_touch_reset_follow_their_pins() {
        let mut lines = Lines::default();
        lines.out_enable = 1 << PIN_TOUCH_RST;
        assert!(Jc4827Wiring(Touch::Capacitive).rails(&lines).touch_reset);
        assert!(!Jc4827Wiring(Touch::Resistive).rails(&lines).touch_reset);
        lines.out_level = 1 << PIN_TOUCH_RST | 1 << PIN_BACKLIGHT;
        lines.out_enable |= 1 << PIN_BACKLIGHT;
        let r = Jc4827Wiring(Touch::Capacitive).rails(&lines);
        assert!(!r.touch_reset);
        assert_eq!(r.backlight, 1.0);
    }

    /// The GT911 answers at 0x5D when INT was low as its reset ended (xiaozhi drives it so).
    #[test]
    fn the_gt911_latches_0x5d_from_int_low() {
        let mut b = board_c();
        b.gpio_output_at(0, &[], 1 << PIN_TOUCH_RST | 1 << PIN_TOUCH_INT, 0);   // reset and INT low
        b.gpio_output_at(1, &[], 1 << PIN_TOUCH_RST | 1 << PIN_TOUCH_INT, 1 << PIN_TOUCH_RST);
        let mut at = |addr: u8| { let mut d = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == addr).unwrap().2; let ok = d.start(false); d.stop(); ok };
        assert!(at(0x5d));
        assert!(!at(0x14));
        assert!(board_n().touch.is_none());
    }
}
