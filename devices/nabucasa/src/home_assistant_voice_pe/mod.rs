//! Home Assistant Voice Preview Edition: an ESP32-S3R8 (8 MB octal PSRAM) with 16 MB of flash, an
//! XMOS XU316 voice front end with two PDM microphones, a TLV320AIC3204 DAC behind it with a
//! TPA6211A1 amplifier and a 3.5 mm jack, a ring of twelve WS2812B LEDs, a dial on a rotary
//! encoder, a centre button and a mute switch.
//!
//! Pins from ESPHome's `home-assistant-voice.yaml` and the KiCad schematic (both in
//! esphome/home-assistant-voice-pe): the internal I2C on SDA 5, SCL 6 with the AIC3204 (0x18) and
//! the XU316 (0x42); the XU316's reset on GPIO4 (high = reset, ESPHome pulses it); the XMOS
//! drives the I2S clocks of both links — the ESP32 plays on GPIO10 (clocks 7/8) and hears on
//! GPIO15 (clocks 13/14), as the I2S slave; the amplifier's enable on GPIO47; the LED ring's data
//! on GPIO21 and its supply on GPIO45; the centre button on GPIO0 (low = pressed); the dial's
//! encoder on GPIO16 (A) and GPIO18 (B); the mute switch on GPIO3 (high = muted, it cuts the
//! microphones' supply); the jack's detect on GPIO17 (high = plugged).
//!
//! What the ESP32 plays goes through the XU316 to the AIC3204's DAC and the amplifier; the
//! microphones reach the ESP32 through the XU316 (`chips::dsp::xu316`, a pass-through). The jack
//! is modelled unplugged; the mute switch is a key that toggles it. The XU316 reports firmware
//! 1.3.1, the version ESPHome's configuration expects (a guess for the image on a new unit).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, Wiring};
use chips::audio::tlv320aic3204::{self, Output, Tlv320aic3204};
use chips::audio::tpa6211a1::Tpa6211a1;
use chips::audio::{AudioChip, ChipOut};
use chips::dsp::xu316::{self, Xu316};
use std::sync::OnceLock;

pub const PIN_CENTER: u8 = 0;
pub const PIN_MUTE: u8 = 3;
pub const PIN_XMOS_RESET: u8 = 4;
pub const PIN_I2C_SDA: u8 = 5;
pub const PIN_I2C_SCL: u8 = 6;
pub const PIN_I2S_OUT: u8 = 10;
pub const PIN_I2S_IN: u8 = 15;
pub const PIN_ENC_A: u8 = 16;
pub const PIN_JACK: u8 = 17;
pub const PIN_ENC_B: u8 = 18;
pub const PIN_LEDS: u8 = 21;
pub const PIN_LED_POWER: u8 = 45;
pub const PIN_AMP: u8 = 47;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct VoicePeWiring { xmos: Shared<Xu316>, amp: Shared<Tpa6211a1>, muted: bool }
impl Wiring for VoicePeWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let mut x = self.xmos.lock().unwrap();
        x.set_reset(lines.driven(PIN_XMOS_RESET) == Some(true));
        x.set_mic_muted(self.muted);
        let amp = lines.driven(PIN_AMP) == Some(true);
        self.amp.lock().unwrap().set_shutdown_pin(amp);
        Rails { backlight: 0.0,
                outputs: vec![("speaker", amp as u8 as f64), ("mute", self.muted as u8 as f64), ("led power", lines.average(PIN_LED_POWER, 0.0))],
                ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_XMOS_RESET | 1 << PIN_AMP | 1 << PIN_LED_POWER }
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> { vec![(PIN_MUTE, self.muted), (PIN_JACK, false)] }
    /// The mute switch is a slide switch: each press of its key moves it.
    fn key(&mut self, id: &str, down: bool) -> bool {
        if id != "mute" { return false; }
        if down { self.muted = !self.muted; }
        true
    }
}

pub fn board() -> Board {
    let (xmos, dac, amp) = (shared(Xu316::new([1, 3, 1])), shared(Tlv320aic3204::new(Output::LineOut)), shared(Tpa6211a1::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(tlv320aic3204::ADDRESS, &dac).chip(xu316::ADDRESS, &xmos);
    Board::new(family().device("home-assistant-voice-pe"), VoicePeWiring { xmos: xmos.clone(), amp: amp.clone(), muted: false })
        .with_key("center", PIN_CENTER).with_encoder("dial", PIN_ENC_A, PIN_ENC_B).with_strip("ring", PIN_LEDS, 12)
        .with_audio_chip_in(PIN_I2S_IN, &xmos)
        .with_audio_out(PIN_I2S_OUT, &shared(ChipOut::new(xmos.clone()).then(dac).then(amp)))
        .with_i2c(i2c).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("home-assistant-voice-pe"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;
    use esp_soc::json::parse_json;

    #[test]
    fn the_mute_switch_toggles_gpio3_and_the_xmos_reset_follows_gpio4() {
        let mut b = board();
        assert!(b.input_levels().contains(&(PIN_MUTE, false)));
        b.host_command(&parse_json(r#"{"t":"key","name":"mute","down":true}"#).unwrap()).unwrap();
        b.host_command(&parse_json(r#"{"t":"key","name":"mute","down":false}"#).unwrap()).unwrap();
        assert!(b.input_levels().contains(&(PIN_MUTE, true)));
        b.gpio_output_at(0, &[], 1 << PIN_XMOS_RESET, 1 << PIN_XMOS_RESET);
        let mut x = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == xu316::ADDRESS).unwrap().2;
        assert!(!x.start(false), "held in reset");
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
