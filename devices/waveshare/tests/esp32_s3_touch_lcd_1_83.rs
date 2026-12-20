//! What firmware sees of the ESP32-S3-Touch-LCD-1.83, built from its `device.toml`: the PWR key
//! on GPIO41, the speaker behind the ES8311 and the NS4150B, the microphones behind ALDO1.
use board_kit::Board;
use esp_periph::i2c::I2cDevice;
use esp_soc::board::BoardModel;

const PIN_I2S_OUT: u8 = 8;
const PIN_I2S_IN: u8 = 10;
const PIN_PWR_KEY: u8 = 41;
const PIN_PA: u8 = 46;

fn board() -> Board { (waveshare::devices().into_iter().find(|d| d.id() == "esp32-s3-touch-lcd-1.83").unwrap().build)() }
fn endpoint(b: &mut Board, addr: u8) -> Box<dyn I2cDevice> { b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == addr).unwrap().2 }
fn i2c_write(b: &mut Board, addr: u8, reg: u8, v: u8) { let mut d = endpoint(b, addr); d.start(false); d.write(reg); d.write(v); d.stop(); b.advance_to(0); }
fn drive(b: &mut Board, pins: &[(u8, bool)]) {
    let (mut en, mut lv) = (b.lines.out_enable, b.lines.out_level);
    for &(p, l) in pins { en |= 1 << p; if l { lv |= 1 << p } else { lv &= !(1 << p) } }
    b.gpio_output_at(0, &[], en, lv);
}

#[test]
fn the_pwr_key_reads_high_on_gpio41() {
    let mut b = board();
    assert!(b.input_levels().contains(&(PIN_PWR_KEY, false)));
    b.host_command(&esp_soc::json::parse_json(r#"{"t":"key","name":"power","down":true}"#).unwrap()).unwrap();
    b.advance_to(240_000_000 / 100);
    assert!(b.input_levels().contains(&(PIN_PWR_KEY, true)));
}

/// xiaozhi's BoxAudioCodec: the ES8311 started by esp_codec_dev (shortened to the registers that
/// open the DAC path), GPIO46 high for the NS4150B.
#[test]
fn the_speaker_plays_gpio8_through_the_es8311_and_the_ns4150b() {
    let mut b = board();
    let play = |b: &mut Board| { let mut s = [1000i16, 1000]; b.i2s_output(PIN_I2S_OUT, 24_000, 2, &mut s); s };
    for (r, v) in [(0x00, 0x80), (0x01, 0x3f), (0x0d, 0x01), (0x12, 0x00), (0x32, 0xbf), (0x09, 0x0c)] { i2c_write(&mut b, 0x18, r, v); }
    assert_eq!(play(&mut b), [0, 0], "the amplifier is off");
    drive(&mut b, &[(PIN_PA, true)]);
    assert_eq!(play(&mut b), [1000, 0]);
    assert_eq!(b.rails.outputs, vec![("speaker", 1.0)]);
}

/// ALDO1 (A3V3) supplies the ES7210; it starts on.
#[test]
fn the_microphones_need_aldo1() {
    let mut b = board();
    let start = |b: &mut Board| for (r, v) in [(0x00, 0xff), (0x00, 0x41), (0x06, 0x00), (0x43, 0x1a), (0x44, 0x1a), (0x47, 0x00), (0x48, 0x00), (0x4b, 0x00)] { i2c_write(b, 0x40, r, v); };
    start(&mut b);
    b.mic_input(16_000, &[1000, 1000]);
    assert!(b.i2s_input(PIN_I2S_IN, 16_000, 2, 1).is_some(), "ALDO1 starts on");
    i2c_write(&mut b, 0x34, 0x90, 0x00);
    start(&mut b);
    assert_eq!(b.i2s_input(PIN_I2S_IN, 16_000, 2, 1), None, "unpowered");
}
