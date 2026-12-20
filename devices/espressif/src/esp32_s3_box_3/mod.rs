//! Espressif ESP32-S3-BOX-3: an ESP32-S3-WROOM-1 (16 MB flash, 16 MB octal PSRAM), a 320 × 240
//! ILI9342C on SPI, a GT911 touch panel, an ES8311 codec with an NS4150 amplifier, an ES7210
//! ADC with two analog microphones, an ICM-42607-P IMU and a mute key that cuts the microphones
//! off in hardware.
//!
//! Pins from esp-bsp `bsp/esp-box-3/include/bsp/esp-box-3.h` L71-L138 (pinned in the README)
//! and the xiaozhi board `esp32-s3-box-3/config.h`; the rest from the main board's overview
//! schematic (`SCH_ESP32-S3-BOX-3-MB_V1.1`, sheet 1):
//!
//! | GPIO | wired to                                | GPIO | wired to                           |
//! | ---- | --------------------------------------- | ---- | ---------------------------------- |
//! | 7    | LCD SCLK                                | 8    | I2C SDA                            |
//! | 6    | LCD MOSI                                | 18   | I2C SCL                            |
//! | 5    | LCD CS                                  | 3    | touch interrupt                    |
//! | 4    | LCD D/C                                 | 2, 17, 45 | I2S MCLK, BCLK, LRCK          |
//! | 48   | LCD and touch reset, active high        | 15   | I2S data out to the ES8311         |
//! | 47   | backlight (PWM, high = on)              | 16   | I2S data in from the ES7210        |
//! | 0    | Boot key (low = pressed)                | 46   | NS4150 enable (PA)                 |
//! | 1    | MUTE_STATUS_L (low = muted)             |      |                                    |
//!
//! The reset of the LCD is active high (esp-bsp `reset_active_high = 1`, esp-box-3.c L597) and
//! the touch panel shares it (L596, L701). The mute key goes through a buffer into a D flip-flop
//! (SN74LVC2G74) that toggles on each press: its MUTE_PWR output cuts the ES7210's supply,
//! MUTE_DATA gates the ES7210's data line to the SoC, MUTE_STATUS_L tells GPIO1 (schematic
//! sheet 1). The green power LED hangs on the 3.3 V rail. The ATECC608A is not fitted (NC).
//! I2C: ES8311 0x18, ES7210 0x40, GT911 0x5D / 0x14, ICM-42607-P 0x68.
//!
//! Guesses (in the README): the flip-flop starts unmuted at power-on; the backlight's luminance
//! is the duty of GPIO47. Earlier units have a TT21100 touch controller instead of the GT911
//! (esp-bsp probes both): `esp32-s3-box-3-tt21100`.
use board_kit::{TouchMount, shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::{self, Es8311};
use chips::audio::ns4150b::Ns4150b;
use chips::display::{PanelSpec, ILI9342C};
use chips::motion::icm_42607_p::Icm42607;
use chips::touch::gt911::{self, Gt911, Gt911At, Variant};
use chips::touch::tt21100::{self, Tt21100};
use std::sync::OnceLock;

pub const PIN_MUTE_STATUS: u8 = 1;
pub const PIN_TOUCH_INT: u8 = 3;
pub const PIN_LCD_DC: u8 = 4;
pub const PIN_LCD_CS: u8 = 5;
pub const PIN_MOSI: u8 = 6;
pub const PIN_SCLK: u8 = 7;
pub const PIN_I2C_SDA: u8 = 8;
pub const PIN_I2C_SCL: u8 = 18;
pub const PIN_I2S_OUT: u8 = 15;
pub const PIN_I2S_IN: u8 = 16;
pub const PIN_PA: u8 = 46;
pub const PIN_BACKLIGHT: u8 = 47;
pub const PIN_LCD_RESET: u8 = 48;
pub const PIN_BOOT: u8 = 0;

/// The glass is mounted half a turn from the controller's scan: esp-bsp mirrors both axes
/// (esp-box-3.c L613, xiaozhi `DISPLAY_MIRROR_X/Y true`) to show the picture upright.
pub(crate) const PANEL: PanelSpec = PanelSpec { upside_down: true, ..ILI9342C };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

/// The wiring the BOX family shares (the ESP32-S3-BOX differs in its pins and reset polarity):
/// the NS4150's enable on a pin, the LCD and touch reset on one pin, the backlight on a PWM pin,
/// the mute flip-flop that cuts the ES7210 off and reports on GPIO1.
#[derive(emu_snap::Snap)]
pub(crate) struct BoxWiring { pub amp: Shared<Ns4150b>, pub muted: bool, pub reset_pin: u8, pub reset_active_high: bool, pub backlight_pin: u8 }
impl Wiring for BoxWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let pa = lines.driven(PIN_PA) == Some(true);
        self.amp.lock().unwrap().set_ctrl(pa);
        let reset = lines.driven(self.reset_pin) == Some(self.reset_active_high);
        Rails { panel_reset: reset, touch_reset: reset, backlight: lines.average(self.backlight_pin, 0.0),
                audio_in_power: !self.muted,
                outputs: vec![("speaker", pa as u8 as f64), ("power", 1.0), ("mute", self.muted as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA | 1 << self.reset_pin | 1 << self.backlight_pin }
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> { vec![(PIN_MUTE_STATUS, !self.muted)] }
    /// The mute key clocks the flip-flop: each press toggles it.
    fn key(&mut self, id: &str, down: bool) -> bool {
        if id != "mute" { return false; }
        if down { self.muted = !self.muted; }
        true
    }
}

/// The audio parts on I2C and I2S, as on all the BOXes with an ES8311 and ES7210.
pub(crate) fn audio(i2c: I2cBus) -> (I2cBus, Shared<Es8311>, Shared<Es7210>, Shared<Ns4150b>) { audio_at(i2c, 0x40) }
/// The same with the ES7210 strapped to `es7210` (0x40-0x43 by its AD pins).
pub(crate) fn audio_at(i2c: I2cBus, es7210: u8) -> (I2cBus, Shared<Es8311>, Shared<Es7210>, Shared<Ns4150b>) {
    let (codec, adc, amp) = (shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()));
    (i2c.chip(es8311::address(false), &codec).chip(es7210, &adc), codec, adc, amp)
}

fn build(id: &str, tt21100: bool) -> Board {
    let imu = shared(Icm42607::new());
    let (i2c, codec, adc, amp) = audio(I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x68, &imu));
    // the echo reference: the ES8311's DAC_AOUTLP into the ES7210's MIC3P through R52 (0 Ω, fitted;
    // PA_OUTL+ through R53 not fitted), SCH_ESP32-S3-BOX-3-MB_V1.1 sheet "AEC"
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, None).panel(PANEL, PIN_LCD_CS, PIN_LCD_DC);
    let b = Board::new(family().device(id), BoxWiring { amp: amp.clone(), muted: false, reset_pin: PIN_LCD_RESET, reset_active_high: true, backlight_pin: PIN_BACKLIGHT })
        .with_imu(&imu).with_key("boot", PIN_BOOT).with_touch_key("home", 0)
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3).with_spi(spi);
    if tt21100 {
        // its x runs against the picture's (esp-bsp mirrors x for the TT21100, esp-box-3.c L726)
        let touch = shared(Tt21100::new());
        b.with_touch(&touch, Some(PIN_TOUCH_INT), 320, 240).touch_mounted(TouchMount { mirror_x: true, ..TouchMount::default() }).with_i2c(i2c.chip(tt21100::ADDRESS, &touch)).ready()
    } else {
        let touch = shared(Gt911::new(Variant::Gt911, 320, 240));
        let i2c = i2c.chip(gt911::ADDRESS, &shared(Gt911At::new(&touch, gt911::ADDRESS))).chip(gt911::ADDRESS_BACKUP, &shared(Gt911At::new(&touch, gt911::ADDRESS_BACKUP)));
        b.with_touch(&touch, Some(PIN_TOUCH_INT), 320, 240).with_i2c(i2c).ready()
    }
}

pub fn board() -> Board { build("esp32-s3-box-3", false) }
pub fn board_tt21100() -> Board { build("esp32-s3-box-3-tt21100", true) }

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device("esp32-s3-box-3"), build: Box::new(board) }, Device { info: family().device("esp32-s3-box-3-tt21100"), build: Box::new(board_tt21100) }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;
    use esp_soc::json::parse_json;

    fn endpoint(b: &mut Board, addr: u8) -> Box<dyn esp_periph::i2c::I2cDevice> { b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == addr).unwrap().2 }
    fn wr(mut d: Box<dyn esp_periph::i2c::I2cDevice>, reg: u8, v: u8) -> Box<dyn esp_periph::i2c::I2cDevice> { d.start(false); d.write(reg); d.write(v); d.stop(); d }
    fn key(b: &mut Board, name: &str, down: bool) { b.host_command(&parse_json(&format!("{{\"t\":\"key\",\"name\":\"{name}\",\"down\":{down}}}")).unwrap()).unwrap(); }

    #[test]
    fn the_mute_key_toggles_the_flip_flop() {
        let mut b = board();
        assert!(b.input_levels().contains(&(PIN_MUTE_STATUS, true)));
        assert!(b.rails.audio_in_power);
        key(&mut b, "mute", true); key(&mut b, "mute", false);
        assert!(b.input_levels().contains(&(PIN_MUTE_STATUS, false)), "MUTE_STATUS_L low");
        assert!(!b.rails.audio_in_power, "MUTE_PWR cuts the ES7210 off");
        assert_eq!(b.i2s_input(PIN_I2S_IN, 16_000, 2, 1), None);
        key(&mut b, "mute", true); key(&mut b, "mute", false);
        assert!(b.rails.audio_in_power);
    }

    #[test]
    fn the_speaker_needs_the_pa_pin() {
        let mut b = board();
        let play = |b: &mut Board| { let mut s = [1000i16, -1000]; b.i2s_output(PIN_I2S_OUT, 48_000, 2, &mut s); s };
        // the ES8311's DAC on and unmuted (esp_codec_dev es8311 open, shortened)
        let codec = endpoint(&mut b, 0x18);
        let mut codec = codec;
        for (r, v) in [(0x00, 0x80), (0x01, 0x3f), (0x0d, 0x01), (0x12, 0x00), (0x13, 0x10), (0x31, 0x00), (0x32, 0xbf), (0x37, 0x08)] { codec = wr(codec, r, v); }
        let on = play(&mut b);
        b.gpio_output_at(0, &[(PIN_PA, true)], 1 << PIN_PA, 1 << PIN_PA);
        assert_eq!(b.rails.outputs[0], ("speaker", 1.0));
        let pa = play(&mut b);
        assert_eq!(on, [0, 0], "the amplifier is off");
        assert!(pa[0] > 900 && pa[0] < 1100, "{pa:?}");
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
