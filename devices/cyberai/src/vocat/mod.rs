//! CyberAI Cyber VoCat (赛博喵伴) v2.0 and v2.1: a cat-shaped xiaozhi companion on an ESP32-S3 with
//! 16 MB of flash and octal PSRAM, a round 360 × 360 ST77916 on quad SPI with a CST816S touch
//! panel over it, an ES8311 codec with a speaker amplifier on its PA line, an ES7210 microphone
//! ADC, a BQ27220 fuel gauge, an accelerometer (a QMI8658 on v2.0, a QMA6100P on v2.1), a head
//! touch sensor, a "speaking" LED, and a power key and latch.
//!
//! | GPIO (v2.0 / v2.1) | wired to                                              |
//! | ------------------ | ----------------------------------------------------- |
//! | 2, 1               | I2C SDA, SCL (ES8311 0x18, ES7210 0x40, CST816S 0x15, BQ27220 0x55; QMI8658 0x6B / QMA6100P 0x12) |
//! | 42 / 5, 39 / 7, 40 / 15 | I2S MCLK, LRCK, BCLK                             |
//! | 41 / 6, 38 / 16    | I2S data to the ES8311, from the ES7210              |
//! | 4                  | amplifier enable (PA, high = on)                     |
//! | 14 / 21, 10        | LCD SCLK, CS                                         |
//! | 13, 9, 12, 46 / 14, 9, 13, 46 | LCD QSPI data 0..3                        |
//! | 21 / 47, 17 / 12   | LCD and touch reset (low), LCD TE                    |
//! | 3                  | backlight (PWM, high = lit)                          |
//! | 11                 | touch INT                                            |
//! | 8 / 20             | head touch sensor (high = touched)                   |
//! | 18 / 19            | "speaking" LED (low = lit)                           |
//! | 16 / 40            | power key (v2.0 low, v2.1 high = pressed)            |
//! | 7 / 38             | power latch (v2.0 high, v2.1 low = keep running)     |
//! | 0                  | v2.0: BOOT key; v2.1: the CH340's auto-download line |
//!
//! Pins from xiaozhi-esp32 v2.6.0 `main/boards/cyberai/cyber-vocat-v2.0` and `-v2.1` (config.h;
//! `cyber_vocat.cc`: the QMI8658 probed at 0x6A then 0x6B and checked for ID 05h, the QMA6100P at
//! 0x12 for ID 90h, the fuel gauge at 0x55, a touch released toggling the chat, the latch preset
//! to its running level).
//!
//! Guesses (README, known discrepancies): the QMI8658's address (0x6B, the second the driver
//! tries); the amplifier is unnamed and taken as switched by the PA line; the power latch is shown
//! but does not cut the supply; the microSD slot (v2.0) and the ML307 modem footprint are not
//! modelled.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring, NO_PIN};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::{self, Es8311};
use chips::display::st77916::ST77916;
use chips::motion::qma6100p::{self, Qma6100p};
use chips::motion::qmi8658::Qmi8658;
use chips::power::bq27220::Bq27220;
use chips::power::Cell;
use chips::touch::cst816::{self, Cst816, Variant as TouchVariant};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_I2C_SCL: u8 = 1;
pub const PIN_I2C_SDA: u8 = 2;
pub const PIN_BACKLIGHT: u8 = 3;
pub const PIN_PA: u8 = 4;
pub const PIN_LCD_CS: u8 = 10;
pub const PIN_TOUCH_INT: u8 = 11;

#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Rev { V2_0, V2_1 }

/// The pins that moved between the revisions.
#[derive(emu_snap::Snap)]
struct Pins { i2s_out: u8, i2s_in: u8, lcd_sclk: u8, lcd_d0: u8, lcd_reset: u8, lcd_te: u8, head: u8, led: u8, power_key: u8, latch: u8 }
impl Rev {
    fn id(self) -> &'static str { match self { Rev::V2_0 => "cyber-vocat-v2.0", Rev::V2_1 => "cyber-vocat-v2.1" } }
    fn pins(self) -> Pins {
        match self {
            Rev::V2_0 => Pins { i2s_out: 41, i2s_in: 38, lcd_sclk: 14, lcd_d0: 13, lcd_reset: 21, lcd_te: 17, head: 8, led: 18, power_key: 16, latch: 7 },
            Rev::V2_1 => Pins { i2s_out: 6, i2s_in: 16, lcd_sclk: 21, lcd_d0: 14, lcd_reset: 47, lcd_te: 12, head: 20, led: 19, power_key: 40, latch: 38 },
        }
    }
    /// The power key's level while pressed.
    fn key_active_high(self) -> bool { self == Rev::V2_1 }
}

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct VocatWiring { rev: Rev, head_down: bool, power_down: bool }
impl Wiring for VocatWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let p = self.rev.pins();
        let pa = lines.driven(PIN_PA) == Some(true);
        let reset = lines.driven(p.lcd_reset) == Some(false);
        let held = lines.driven(p.latch) == Some(self.rev == Rev::V2_0);
        Rails { panel_reset: reset, touch_reset: reset, backlight: lines.average(PIN_BACKLIGHT, 0.0), audio_out_power: pa,
                outputs: vec![("speaker", pa as u8 as f64), ("speaking", 1.0 - lines.average(p.led, 1.0)), ("power latch", held as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { let p = self.rev.pins(); 1 << PIN_PA | 1 << PIN_BACKLIGHT | 1 << p.lcd_reset | 1 << p.led | 1 << p.latch }
    fn load_ma(&self, r: &Rails) -> f64 { 120.0 + 100.0 * r.backlight }
    /// The head sensor drives its line high while touched; the power key its active level.
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> {
        let p = self.rev.pins();
        vec![(p.head, self.head_down), (p.power_key, self.power_down == self.rev.key_active_high())]
    }
    fn key(&mut self, id: &str, down: bool) -> bool {
        match id { "head" => self.head_down = down, "power" => self.power_down = down, _ => return false }
        true
    }
}

fn build(rev: Rev) -> Board {
    let p = rev.pins();
    let (codec, adc) = (shared(Es8311::new()), shared(Es7210::new()));
    let (touch, gauge) = (shared(Cst816::new(TouchVariant::Cst816s)), shared(Bq27220::new(Cell::new(1000.0, 0.8))));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(es8311::address(false), &codec).chip(0x40, &adc)
        .chip(cst816::ADDRESS, &touch).chip(0x55, &gauge);
    let lcd = SpiBus::new(p.lcd_sclk, p.lcd_d0, None).panel(ST77916, PIN_LCD_CS, NO_PIN).te(p.lcd_te);
    let b = Board::new(family().device(rev.id()), VocatWiring { rev, head_down: false, power_down: false })
        .with_pmic(&gauge).with_touch(&touch, Some(PIN_TOUCH_INT), 360, 360)
        // echo reference: xiaozhi's cyberai/cyber-vocat-v2.0/config.h sets AUDIO_INPUT_REFERENCE
        // (BoxAudioCodec takes the reference from TDM slot 1, the ES7210's MIC3); no schematic is
        // published: unverified
        .with_audio_in(p.i2s_in, &adc).with_audio_chip_out(p.i2s_out, &codec).with_audio_reference(p.i2s_in, p.i2s_out, chips::audio::es7210::MIC3).with_spi(lcd);
    match rev {
        Rev::V2_0 => { let imu = shared(Qmi8658::new()); b.with_key("boot", PIN_BOOT).with_imu(&imu).with_i2c(i2c.chip(0x6b, &imu)) }
        Rev::V2_1 => { let imu = shared(Qma6100p::new()); b.with_imu(&imu).with_i2c(i2c.chip(qma6100p::ADDRESS, &imu)) }
    }.ready()
}

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device(Rev::V2_0.id()), build: Box::new(|| build(Rev::V2_0)) }, Device { info: family().device(Rev::V2_1.id()), build: Box::new(|| build(Rev::V2_1)) }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
