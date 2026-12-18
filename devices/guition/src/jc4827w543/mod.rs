//! Guition JC4827W543 (vendor model ESP32-4827A043): an ESP32-S3-WROOM-1-N4R8 behind a 4.3"
//! 480 × 272 NV3041A IPS panel on quad SPI, a GT911 capacitive touch panel on its own I2C bus
//! (the C variant; the N variant has none), an NS4168 amplifier on I2S, a microSD slot and a
//! BOOT key.
//!
//! | GPIO | wired to                 | GPIO | wired to                              |
//! | ---- | ------------------------ | ---- | ------------------------------------- |
//! | 45   | LCD CS                   | 8, 4 | touch I2C SDA, SCL                    |
//! | 47   | LCD SCLK                 | 3    | touch INT (and the GT911's address strap) |
//! | 21, 48, 40, 39 | LCD D0..D3     | 38   | touch RESET                           |
//! | 1    | backlight (PWM, high = lit) | 42, 2, 41 | NS4168 BCLK, LRCK, data      |
//! | 0    | BOOT key, and the panel's TE | 10, 12, 11, 13 | microSD CS, SCLK, MOSI, MISO |
//! | 5    | battery voltage (ADC1_CH4, 160k/220k divider) |  |                     |
//!
//! Sources: the vendor pin table (`4.3 inches IO pin distribution.pdf` in profi-max's mirror of
//! the vendor package) and xiaozhi-esp32 `main/boards/guition/jc4827w543/config.h` ("verified on
//! hardware"). The panel has no reset line. The NS4168's CTRL is pulled to the battery rail, so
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

#[derive(emu_snap::Snap)]
struct Jc4827Wiring;
impl Wiring for Jc4827Wiring {
    /// USB or the battery supplies the board; GPIO 38 low holds the GT911 in reset, GPIO 1
    /// lights the panel.
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { touch_reset: lines.driven(PIN_TOUCH_RST) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT | 1 << PIN_TOUCH_RST }
    fn load_ma(&self, r: &Rails) -> f64 { 130.0 + 150.0 * r.backlight }
}

fn build(id: &'static str, touch: bool) -> Board {
    // the QSPI panel: D0 is MOSI in the controller's single-line phases, there is no D/C line
    let lcd = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_D0, None).panel(NV3041A_JC4827, PIN_LCD_CS, NO_PIN);
    let card = SpiBus::new(PIN_SD_SCLK, PIN_SD_MOSI, Some(PIN_SD_MISO)).card(PIN_SD_CS, Some(SdCard::formatted(64)));
    let amp = shared(ns4168::new(Src::Left));
    let mut b = Board::new(family().device(id), Jc4827Wiring)
        .with_key("boot", PIN_BOOT).with_audio_chip_out(PIN_I2S_OUT, &amp).with_spi(lcd).with_spi(card)
        // the cell through the fitted 160k / 220k divider (xiaozhi `config.h` BATTERY_*_RESISTOR)
        .with_battery_divider(PIN_BATTERY, 220.0 / 380.0);
    if touch {
        let gt = shared(Gt911::new(TouchVariant::Gt911, 480, 272));
        let i2c = I2cBus::new(PIN_TOUCH_SDA, PIN_TOUCH_SCL).chip(0x5d, &shared(Gt911At::new(&gt, 0x5d))).chip(0x14, &shared(Gt911At::new(&gt, 0x14)));
        b = b.with_touch(&gt, Some(PIN_TOUCH_INT), 480, 272).with_i2c(i2c);
    }
    b.ready()
}

pub fn board_c() -> Board { build("jc4827w543", true) }
pub fn board_n() -> Board { build("jc4827w543n", false) }

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device("jc4827w543"), build: board_c }, Device { info: family().device("jc4827w543n"), build: board_n }]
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
        assert!(Jc4827Wiring.rails(&lines).touch_reset);
        lines.out_level = 1 << PIN_TOUCH_RST | 1 << PIN_BACKLIGHT;
        lines.out_enable |= 1 << PIN_BACKLIGHT;
        let r = Jc4827Wiring.rails(&lines);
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
