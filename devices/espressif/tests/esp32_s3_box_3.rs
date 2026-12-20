//! What firmware sees of the ESP32-S3-BOX-3's and the first ESP32-S3-BOX's wiring, built from
//! their `device.toml`: the mute flip-flop, the amplifier's enable, the reset's polarity.
use board_kit::Board;
use esp_soc::board::BoardModel;
use esp_soc::json::parse_json;

const PIN_MUTE_STATUS: u8 = 1;
const PIN_LCD_RESET: u8 = 48;
const PIN_I2S_IN: u8 = 16;
const PIN_I2S_OUT: u8 = 15;
const PIN_PA: u8 = 46;

fn board(id: &str) -> Board { (espressif::devices().into_iter().find(|d| d.id() == id).unwrap().build)() }
fn endpoint(b: &mut Board, addr: u8) -> Box<dyn esp_periph::i2c::I2cDevice> { b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == addr).unwrap().2 }
fn wr(mut d: Box<dyn esp_periph::i2c::I2cDevice>, reg: u8, v: u8) -> Box<dyn esp_periph::i2c::I2cDevice> { d.start(false); d.write(reg); d.write(v); d.stop(); d }
fn key(b: &mut Board, name: &str, down: bool) { b.host_command(&parse_json(&format!("{{\"t\":\"key\",\"name\":\"{name}\",\"down\":{down}}}")).unwrap()).unwrap(); }

#[test]
fn the_mute_key_toggles_the_flip_flop() {
    let mut b = board("esp32-s3-box-3");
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
    let mut b = board("esp32-s3-box-3");
    let play = |b: &mut Board| { let mut s = [1000i16, -1000]; b.i2s_output(PIN_I2S_OUT, 48_000, 2, &mut s); s };
    // the ES8311's DAC on and unmuted (esp_codec_dev es8311 open, shortened)
    let mut codec = endpoint(&mut b, 0x18);
    for (r, v) in [(0x00, 0x80), (0x01, 0x3f), (0x0d, 0x01), (0x12, 0x00), (0x13, 0x10), (0x31, 0x00), (0x32, 0xbf), (0x37, 0x08)] { codec = wr(codec, r, v); }
    let on = play(&mut b);
    b.gpio_output_at(0, &[(PIN_PA, true)], 1 << PIN_PA, 1 << PIN_PA);
    assert_eq!(b.rails.outputs[0], ("speaker", 1.0));
    let pa = play(&mut b);
    assert_eq!(on, [0, 0], "the amplifier is off");
    assert!(pa[0] > 900 && pa[0] < 1100, "{pa:?}");
}

/// The first BOX: its reset is active low and shared with the touch panel, whose x runs against
/// the picture's.
#[test]
fn the_box_reset_is_active_low_and_touch_x_is_mirrored() {
    let mut b = board("esp32-s3-box");
    assert!(!b.rails.panel_reset, "undriven: out of reset");
    b.gpio_output_at(0, &[(PIN_LCD_RESET, false)], 1 << PIN_LCD_RESET, 0);
    assert!(b.rails.panel_reset && b.rails.touch_reset);
    b.gpio_output_at(0, &[(PIN_LCD_RESET, true)], 1 << PIN_LCD_RESET, 1 << PIN_LCD_RESET);
    b.touch(10, 20, true);
    assert!(b.host_state().contains("\"touch\":[{\"id\":0,\"x\":10,\"y\":20}]"), "the page sees its own point");
}
