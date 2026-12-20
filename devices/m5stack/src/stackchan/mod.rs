//! M5Stack StackChan: the desktop robot built on a CoreS3-class head ("StackChan Core": the CoreS3's
//! ESP32-S3 with 16 MB of flash and 8 MB of PSRAM, ILI9342C panel, FT6336U touch, AXP2101,
//! AW9523B, ES7210 + AW88298, BMI270 with BMM150, LTR-553, BM8563, GC0308 — see `cores3`) on a base
//! with two Feetech SCS0009 servos for its neck, a ring of 12 WS2812C LEDs, a three-zone touch
//! sensor, an IR transmitter and receiver, a battery and a PY32L020 that runs M5Stack's M5IOE1
//! expander firmware.
//!
//! The head is the CoreS3 as `cores3` models it. The base, from xiaozhi-esp32
//! `main/boards/m5stack/stackchan` (config.h: servos on UART1, TX GPIO 6, RX GPIO 7 at 1 Mbaud,
//! IDs 1 and 2; `stackchan.cc`: the PY32 at I2C 0x6F on the head's internal bus, its IO1 (pin
//! index 0) the servos' power enable VM_EN, driven high and read back; the LEDs from its LED RAM,
//! RGB565, latched through LED_CFG) and M5Stack's StackChan documentation (as the README
//! summarises it: 12 WS2812C, Si12T touch at 0x68, IR TX G5, RX G10).
//!
//! Not modelled (README, known discrepancies): the servos and their serial bus (xiaozhi logs that
//! the neck does not answer and carries on without it), the Si12T touch sensor, the IR parts and
//! the base's battery and power path.
use crate::cores3::{self, CoreS3Wiring};
use board_kit::{shared, Board, Device, Family, Lines, Rails, Shared, Wiring};
use chips::io_expander::m5ioe1::M5ioe1;
use chips::io_expander::IoExpander;
use std::sync::OnceLock;

/// The PY32's address on the head's internal bus.
pub const BASE_ADDRESS: u8 = 0x6f;
/// PY32 pin (0-based) enabling the servos' supply
const BASE_SERVO_POWER: u8 = 0;
const RING_LEDS: usize = 12;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct StackChanWiring { head: CoreS3Wiring, base: Shared<M5ioe1> }
impl Wiring for StackChanWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let mut r = self.head.rails(lines);
        let servo = self.base.lock().unwrap().output(BASE_SERVO_POWER) == Some(true);
        r.outputs.push(("servo power", servo as u8 as f64));
        r
    }
    fn watched_pins(&self) -> u64 { self.head.watched_pins() }
    fn load_ma(&self, r: &Rails) -> f64 { self.head.load_ma(r) }
    fn inputs(&self, r: &Rails, panel: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> { self.head.inputs(r, panel) }
}

pub fn board() -> Board {
    let base = shared(M5ioe1::with_leds(RING_LEDS));
    let b = cores3::assemble(family().device("stackchan"), false, |head| StackChanWiring { head, base: base.clone() }, |i2c| i2c.chip(BASE_ADDRESS, &base));
    b.with_led_chip("ring", &base).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("stackchan"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    #[test]
    fn the_base_powers_the_servos() {
        let mut b = board();
        let mut d = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == BASE_ADDRESS).unwrap().2;
        for (r, v) in [(0x03, 0x01), (0x05, 0x01)] { d.start(false); d.write(r); d.write(v); d.stop(); }
        b.advance_to(0);
        assert!(b.rails.outputs.contains(&("servo power", 1.0)));
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
