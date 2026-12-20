//! Xmini C3: an ESP32-C3 xiaozhi board with a 0.96" 128 × 64 SSD1306 OLED module sharing the
//! codec's I2C bus, an ES8311 codec with an NS4150B amplifier (enabled by a GPIO) and an analog
//! microphone, a WS2812 and the BOOT switch, in three revisions: the first, V3 (other pins, a
//! battery monitored through a divider) and the 4G edition (an ML307R, 8 MB of flash).
//!
//! | signal                | C3      | C3 V3  | C3 4G   |
//! | --------------------- | ------- | ------ | ------- |
//! | I2C SDA, SCL (ES8311 0x18, SSD1306 0x3C) | 3, 4 | 0, 1 | 21, 20 |
//! | I2S MCLK, BCLK, LRCK  | 10, 8, 6 | 8, 7, 5 | 10, 5, 7 |
//! | I2S data out, in      | 5, 7    | 4, 6   | 8, 6    |
//! | amplifier enable      | 11      | 10     | 13      |
//! | WS2812                | 2       | 2      | 3       |
//! | BOOT                  | 9       | 9      | 9       |
//! | battery (ADC1), charge status | — | 3, 12 | 4, 12  |
//! | ML307 TX, RX, DTR     | —       | —      | 2, 0, 1 |
//!
//! Pins from xiaozhi-esp32 `main/boards/xmini/c3/config.h`, `c3-v3/config.h` and
//! `c3-4g/config.h`; the boards' `.cc` (the SSD1306 at 0x3C on the codec's bus, mirrored in both
//! axes; `AdcBatteryMonitor` with a 100 kΩ / 100 kΩ divider on V3 and 4G).
//!
//! Not modelled: the ML307R (the 4G edition waits for it) and the charge status. Guesses (in the
//! README's discrepancies): the battery is a charged cell at 4.1 V (2.05 V at the ADC pin).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Wiring};
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::ssd1306::{Oled, SSD1306};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 9;
/// A charged cell (4.1 V) through the 100 kΩ / 100 kΩ divider.
pub const BATTERY_VOLTS: f32 = 2.05;

#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Revision { C3, V3, Cat1 }
#[derive(emu_snap::Snap)]
struct Pins { sda: u8, scl: u8, dout: u8, din: u8, pa: u8, led: u8, battery: Option<u8> }
impl Revision {
    fn id(self) -> &'static str { match self { Revision::C3 => "xmini-c3", Revision::V3 => "xmini-c3-v3", Revision::Cat1 => "xmini-c3-4g" } }
    fn pins(self) -> Pins {
        match self {
            Revision::C3 => Pins { sda: 3, scl: 4, dout: 5, din: 7, pa: 11, led: 2, battery: None },
            Revision::V3 => Pins { sda: 0, scl: 1, dout: 4, din: 6, pa: 10, led: 2, battery: Some(3) },
            Revision::Cat1 => Pins { sda: 21, scl: 20, dout: 8, din: 6, pa: 13, led: 3, battery: Some(4) },
        }
    }
}

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct XminiWiring { pa: u8, amp: board_kit::Shared<Ns4150b> }
impl Wiring for XminiWiring {
    /// The PA pin is the NS4150B's CTRL; the OLED has no backlight.
    fn rails(&self, lines: &Lines) -> Rails {
        self.amp.lock().unwrap().set_ctrl(lines.driven(self.pa) == Some(true));
        Rails { backlight: 1.0, ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << self.pa }
    fn load_ma(&self, _: &Rails) -> f64 { 70.0 }
}

fn build(rev: Revision) -> Board {
    let p = rev.pins();
    let (codec, amp, oled) = (shared(Es8311::new()), shared(Ns4150b::new()), shared(Oled::new(SSD1306)));
    let i2c = I2cBus::new(p.sda, p.scl).chip(0x18, &codec).chip(0x3c, &oled);
    let mut b = Board::new(family().device(rev.id()), XminiWiring { pa: p.pa, amp: amp.clone() })
        .with_key("boot", PIN_BOOT).with_strip("led", p.led, 1).with_display(&oled)
        .with_audio_chip_in(p.din, &codec).with_audio_chip_out_then(p.dout, &codec, &amp);
    if let Some(pin) = p.battery { b = b.with_ladder(pin, BATTERY_VOLTS); }
    b.with_i2c(i2c).ready()
}

pub fn board_c3() -> Board { build(Revision::C3) }
pub fn board_v3() -> Board { build(Revision::V3) }
pub fn board_4g() -> Board { build(Revision::Cat1) }

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device(Revision::C3.id()), build: Box::new(board_c3) }, Device { info: family().device(Revision::V3.id()), build: Box::new(board_v3) },
         Device { info: family().device(Revision::Cat1.id()), build: Box::new(board_4g) }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
