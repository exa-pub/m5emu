//! Seeed ReSpeaker Lite with a XIAO ESP32-S3 (ESP32-S3R8, 8 MB flash, 8 MB octal PSRAM) soldered
//! on: an XMOS XU316 voice front end with two PDM microphones, a TLV320AIC3204 DAC behind it for
//! the speaker and the jack, a WS2812 RGB LED, a USR button and a Mute button the XMOS reads.
//!
//! Pins from formatBCE's ESPHome package (`packages/respeaker-lite/hardware.yaml` and
//! `packages/lite/device.yaml`, Seeed-endorsed) and Seeed's pinout picture: the I2C on SDA 5,
//! SCL 6 (XIAO D4/D5) with the AIC3204 (0x18) and the XU316 (0x42); the XU316's reset on GPIO2;
//! one full-duplex I2S link whose clocks the XMOS drives — LRCLK 7, BCLK 8, MCLK 9, the
//! microphones in on GPIO44, the speaker out on GPIO43; the USR button on GPIO3 (low =
//! pressed); GPIO4 pulsed low toggles the XMOS's microphone mute (formatBCE's `mute_toggle`); the
//! LED on GPIO1.
//!
//! The XU316 reports firmware 1.1.0, the version formatBCE's package expects (a guess for the
//! image on the unit). Which edge of the GPIO4 pulse the XMOS takes is a guess (the falling one).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, Wiring};
use chips::audio::tlv320aic3204::{self, Output, Tlv320aic3204};
use chips::audio::{AudioChip, ChipOut};
use chips::dsp::xu316::{self, Xu316};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

pub const PIN_LED: u8 = 1;
pub const PIN_XMOS_RESET: u8 = 2;
pub const PIN_USER: u8 = 3;
pub const PIN_MUTE_TOGGLE: u8 = 4;
pub const PIN_I2C_SDA: u8 = 5;
pub const PIN_I2C_SCL: u8 = 6;
pub const PIN_I2S_OUT: u8 = 43;
pub const PIN_I2S_IN: u8 = 44;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct LiteWiring { xmos: Shared<Xu316>, muted: AtomicBool, toggle_low: AtomicBool }
impl LiteWiring {
    fn toggle(&self) { let m = !self.muted.load(Ordering::Relaxed); self.muted.store(m, Ordering::Relaxed); self.xmos.lock().unwrap().set_mic_muted(m); }
}
impl Wiring for LiteWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        self.xmos.lock().unwrap().set_reset(lines.driven(PIN_XMOS_RESET) == Some(true));
        let low = lines.driven(PIN_MUTE_TOGGLE) == Some(false);
        if low && !self.toggle_low.swap(true, Ordering::Relaxed) { self.toggle(); }
        if !low { self.toggle_low.store(false, Ordering::Relaxed); }
        Rails { outputs: vec![("mute", self.muted.load(Ordering::Relaxed) as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_XMOS_RESET | 1 << PIN_MUTE_TOGGLE }
    /// The Mute button goes to the XMOS, which toggles its mute.
    fn key(&mut self, id: &str, down: bool) -> bool {
        if id != "mute" { return false; }
        if down { self.toggle(); }
        true
    }
}

pub fn board() -> Board {
    let (xmos, dac) = (shared(Xu316::new([1, 1, 0])), shared(Tlv320aic3204::new(Output::LineOut)));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(tlv320aic3204::ADDRESS, &dac).chip(xu316::ADDRESS, &xmos);
    let wiring = LiteWiring { xmos: xmos.clone(), muted: AtomicBool::new(false), toggle_low: AtomicBool::new(false) };
    Board::new(family().device("respeaker-lite"), wiring)
        .with_key("user", PIN_USER).with_strip("led", PIN_LED, 1)
        .with_audio_chip_in(PIN_I2S_IN, &xmos)
        .with_audio_out(PIN_I2S_OUT, &shared(ChipOut::new(xmos.clone()).then(dac)))
        .with_i2c(i2c).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("respeaker-lite"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    #[test]
    fn a_low_pulse_on_gpio4_toggles_the_xmos_mute() {
        let mut b = board();
        b.gpio_output_at(0, &[], 1 << PIN_MUTE_TOGGLE, 0);
        b.gpio_output_at(1, &[], 1 << PIN_MUTE_TOGGLE, 1 << PIN_MUTE_TOGGLE);
        let mut x = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == xu316::ADDRESS).unwrap().2;
        x.start(false); for v in [241u8, 0x81, 1] { x.write(v); } x.stop();
        x.start(true); let (_, m) = (x.read(), x.read()); x.stop();
        assert_eq!(m, 1);
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
