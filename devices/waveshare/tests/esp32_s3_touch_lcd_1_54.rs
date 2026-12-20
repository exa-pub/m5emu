//! What firmware sees of the ESP32-S3-Touch-LCD-1.54, built from its `device.toml`: the speaker
//! behind the NS4150B's CTRL on GPIO7.
use board_kit::Board;
use esp_soc::board::BoardModel;

const PIN_PA: u8 = 7;
const PIN_I2S_OUT: u8 = 12;

fn board() -> Board { (waveshare::devices().into_iter().find(|d| d.id() == "esp32-s3-touch-lcd-1.54").unwrap().build)() }
fn i2c_write(b: &mut Board, addr: u8, reg: u8, v: u8) {
    let mut d = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == addr).unwrap().2;
    d.start(false); d.write(reg); d.write(v); d.stop(); b.advance_to(0);
}

#[test]
fn the_speaker_needs_gpio7() {
    let mut b = board();
    for (r, v) in [(0x00, 0x80), (0x01, 0x3f), (0x0d, 0x01), (0x12, 0x00), (0x32, 0xbf), (0x09, 0x0c)] { i2c_write(&mut b, 0x18, r, v); }
    let play = |b: &mut Board| { let mut s = [500i16]; b.i2s_output(PIN_I2S_OUT, 24_000, 1, &mut s); s[0] };
    assert_eq!(play(&mut b), 0);
    b.gpio_output_at(0, &[], 1 << PIN_PA, 1 << PIN_PA);
    assert_eq!(play(&mut b), 500);
}
