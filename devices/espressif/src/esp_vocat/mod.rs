//! Espressif ESP-VoCat (EchoEar): a cat-eared voice companion on an ESP32-S3-WROOM-1-N16R16VA
//! (16 MB flash, 16 MB octal PSRAM) with a round 1.85" 360 × 360 ST77916 on quad SPI and a
//! CST816T touch panel over it, an ES8311 codec with an NS4150B amplifier, an ES7210 with two
//! microphones, a BMI270, a BQ27220 fuel gauge, copper-foil head touch pads, a green LED and the
//! BOOT key. Two revisions: V1.0 and V1.2, which moved the I2S input, the amplifier's enable and
//! the panel's reset (active high on V1.2) and put the codecs on a switched supply (GPIO 48).
//!
//! | GPIO | wired to                           | GPIO | wired to                          |
//! | ---- | ---------------------------------- | ---- | --------------------------------- |
//! | 2, 1 | I2C SDA, SCL (ES8311 0x18, ES7210 0x40, CST816T 0x15, BQ27220 0x55, BMI270 0x68) | 10 | touch INT |
//! | 18, 14 | LCD SCLK, CS                     | 46, 13, 11, 12 | LCD QSPI data 0..3      |
//! | 44   | backlight (PWM, high = lit)        | 42, 39, 40 | I2S MCLK, LRCK, BCLK      |
//! | 41   | I2S data to the ES8311             | 0    | BOOT key (low = pressed)          |
//! | V1.0: 15, 4, 3 | I2S data from the ES7210, PA, LCD reset (low) | V1.2: 3, 15, 47 | the same (LCD reset high) |
//! | V1.2: 48 | the codecs' supply (high = on) | 43   | green LED                         |
//!
//! Pins from xiaozhi-esp32 v2.6.0 `main/boards/espressif/esp-vocat` (config.h, the `_1` and `_2`
//! pins; `esp_vocat.cc`: `DetectPcbVersion` drives GPIO 48 low and probes the ES8311 — it answers
//! on V1.0, whose codec is not switched, and not on V1.2 until GPIO 48 is high; the panel's reset
//! is active high on V1.2; the fuel gauge at 0x55) and the V1.2 user guide and schematic (as the
//! README summarises them).
//!
//! Guesses (README, known discrepancies): the ES7210 shares the ES8311's switched supply on V1.2;
//! the BMI270's address is the driver's default; the head touch pads (the S3's touch sensor), the
//! microSD slot and the SAM8108 power switch are not modelled.
use board_kit::{power_gate, shared, Board, Device, Family, I2cBus, Lines, PowerGate, Rails, Shared, SpiBus, Wiring, NO_PIN};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::{self, Es8311};
use chips::audio::ns4150b::Ns4150b;
use chips::display::st77916::ST77916;
use chips::motion::bmi270::Bmi270;
use chips::power::bq27220::Bq27220;
use chips::power::Cell;
use chips::touch::cst816::{self, Cst816, Variant as TouchVariant};
use std::sync::atomic::Ordering;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_I2C_SCL: u8 = 1;
pub const PIN_I2C_SDA: u8 = 2;
pub const PIN_TOUCH_INT: u8 = 10;
pub const PIN_LCD_CS: u8 = 14;
pub const PIN_LCD_SCLK: u8 = 18;
pub const PIN_I2S_OUT: u8 = 41;
pub const PIN_LED: u8 = 43;
pub const PIN_BACKLIGHT: u8 = 44;
pub const PIN_LCD_D0: u8 = 46;
pub const PIN_CODEC_POWER: u8 = 48;

#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Rev { V1_0, V1_2 }
impl Rev {
    fn id(self) -> &'static str { match self { Rev::V1_2 => "esp-vocat", Rev::V1_0 => "esp-vocat-v1.0" } }
    /// I2S data in, the amplifier's enable, the panel's reset
    fn pins(self) -> (u8, u8, u8) { match self { Rev::V1_0 => (15, 4, 3), Rev::V1_2 => (3, 15, 47) } }
}

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct VocatWiring { rev: Rev, amp: Shared<Ns4150b>, codecs: PowerGate }
impl Wiring for VocatWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let (_, pa_pin, reset_pin) = self.rev.pins();
        // V1.2 switches the codecs' supply with GPIO 48 (a pin left floating reads as off)
        let codecs = self.rev == Rev::V1_0 || lines.driven(PIN_CODEC_POWER) == Some(true);
        self.codecs.store(codecs, Ordering::Relaxed);
        let pa = codecs && lines.driven(pa_pin) == Some(true);
        self.amp.lock().unwrap().set_ctrl(pa);
        let reset = match self.rev { Rev::V1_0 => lines.driven(reset_pin) == Some(false), Rev::V1_2 => lines.driven(reset_pin) == Some(true) };
        Rails { panel_reset: reset, touch_reset: reset, backlight: lines.average(PIN_BACKLIGHT, 0.0), audio_in_power: codecs, audio_out_power: codecs,
                outputs: vec![("speaker", pa as u8 as f64), ("led", lines.average(PIN_LED, 0.0))], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { let (_, pa, reset) = self.rev.pins(); 1 << PIN_CODEC_POWER | 1 << pa | 1 << reset | 1 << PIN_BACKLIGHT | 1 << PIN_LED }
    fn load_ma(&self, r: &Rails) -> f64 { 120.0 + 100.0 * r.backlight }
}

fn build(rev: Rev) -> Board {
    let (in_pin, _, _) = rev.pins();
    let codecs = power_gate(rev == Rev::V1_0);
    let (codec, adc, amp) = (shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()));
    let (touch, gauge, imu) = (shared(Cst816::new(TouchVariant::Cst816t)), shared(Bq27220::new(Cell::new(1000.0, 0.8))), shared(Bmi270::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip_powered(es8311::address(false), &codec, &codecs).chip_powered(0x40, &adc, &codecs)
        .chip(cst816::ADDRESS, &touch).chip(0x55, &gauge).chip(0x68, &imu);
    let lcd = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_D0, None).panel(ST77916, PIN_LCD_CS, NO_PIN);
    Board::new(family().device(rev.id()), VocatWiring { rev, amp: amp.clone(), codecs })
        .with_pmic(&gauge).with_imu(&imu).with_touch(&touch, Some(PIN_TOUCH_INT), 360, 360).with_key("boot", PIN_BOOT)
        // echo reference: the ES8311's OUTP through the AEC divider into ADC_MIC3_P (ESP-
        // VoCat_SCH_V1_2, block "AEC")
        .with_audio_in(in_pin, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp).with_audio_reference(in_pin, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_i2c(i2c).with_spi(lcd).ready()
}

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device(Rev::V1_2.id()), build: Box::new(|| build(Rev::V1_2)) }, Device { info: family().device(Rev::V1_0.id()), build: Box::new(|| build(Rev::V1_0)) }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    /// xiaozhi's `DetectPcbVersion`: with GPIO 48 low the V1.2's ES8311 does not answer.
    #[test]
    fn the_v12_codec_answers_only_while_supplied() {
        let probe = |b: &mut Board| { let mut d = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == 0x18).unwrap().2; let ack = d.start(false); d.stop(); ack };
        let mut b = build(Rev::V1_2);
        b.gpio_output_at(0, &[(PIN_CODEC_POWER, false)], 1 << PIN_CODEC_POWER, 0);
        assert!(!probe(&mut b));
        b.gpio_output_at(1, &[(PIN_CODEC_POWER, true)], 1 << PIN_CODEC_POWER, 1 << PIN_CODEC_POWER);
        assert!(probe(&mut b));
        assert!(probe(&mut build(Rev::V1_0)), "V1.0's codec is always supplied");
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
