//! What firmware sees of the CoreS3's wiring, built from its `device.toml`.
use board_kit::Board;
use esp_periph::i2c::I2cDevice;
use esp_soc::board::BoardModel;

const PIN_IO_INT: u8 = 21;
const PIN_I2S_IN: u8 = 14;
const PIN_I2S_OUT: u8 = 13;

fn board() -> Board { (m5stack::devices().into_iter().find(|d| d.id() == "cores3").unwrap().build)() }
fn endpoint(b: &mut Board, addr: u8) -> Box<dyn I2cDevice> { b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == addr).unwrap().2 }
fn i2c_write(b: &mut Board, addr: u8, reg: u8, v: u8) { let mut d = endpoint(b, addr); d.start(false); d.write(reg); d.write(v); d.stop(); b.advance_to(0); }
fn i2c_read(b: &mut Board, addr: u8, reg: u8) -> u8 { let mut d = endpoint(b, addr); d.start(false); d.write(reg); d.start(true); let v = d.read(); d.stop(); b.advance_to(0); v }

#[test]
fn the_expander_releases_the_display_and_passes_the_touch_interrupt_on() {
    let mut b = board();
    assert!(b.rails.panel_reset, "the expander's outputs leave reset low");
    i2c_write(&mut b, 0x58, 0x05, 0x0c);                  // P1_2, P1_3 inputs
    i2c_write(&mut b, 0x58, 0x03, 0x02);                  // P1_1 high: LCD out of reset
    assert!(!b.rails.panel_reset);
    i2c_write(&mut b, 0x58, 0x02, 0x01);                  // P0_0 high: touch out of reset
    assert!(!b.rails.touch_reset);
    i2c_read(&mut b, 0x58, 0x01);
    b.take_edges();
    b.touch(100, 100, true);
    assert!(b.take_edges().iter().any(|e| e.pin == PIN_IO_INT && !e.level), "the interrupt reaches GPIO21");
    i2c_read(&mut b, 0x58, 0x01);                         // reading port 1 clears it
    assert!(b.input_levels().contains(&(PIN_IO_INT, true)));
}

#[test]
fn the_backlight_is_dldo1() {
    let mut b = board();
    i2c_write(&mut b, 0x34, 0x99, 28);                    // 3.3 V
    i2c_write(&mut b, 0x34, 0x90, 0x80);
    assert!((b.rails.backlight - 1.0).abs() < 1e-9);
}

fn i2c_write16(b: &mut Board, addr: u8, reg: u8, v: u16) { let mut d = endpoint(b, addr); d.start(false); d.write(reg); for x in v.to_be_bytes() { d.write(x); } d.stop(); b.advance_to(0); }

/// The host's sound reaches GPIO14 through the ES7210 once ALDO2 supplies it and a driver
/// started it (M5Unified's sequence, shortened to what matters), at its gain.
#[test]
fn the_microphones_reach_the_i2s_input_through_the_es7210() {
    let mut b = board();
    assert_eq!(b.i2s_input(PIN_I2S_IN, 16_000, 2, 1), None, "not started");
    i2c_write(&mut b, 0x34, 0x90, 0x02);                  // ALDO2 on
    for (r, v) in [(0x00, 0xff), (0x00, 0x41), (0x06, 0x00), (0x43, 0x1b), (0x44, 0x1b), (0x47, 0x00), (0x48, 0x00), (0x4b, 0x00), (0x4c, 0xff)] { i2c_write(&mut b, 0x40, r, v); }
    b.mic_input(16_000, &[10_000, 20_000]);
    let heard = b.i2s_input(PIN_I2S_IN, 16_000, 2, 2).unwrap();
    assert!(heard.iter().zip([2818i16, 2818, 5637, 5637]).all(|(h, level)| (h - level).abs() < 20), "both microphones at 33 dB: {heard:?}");
    i2c_write(&mut b, 0x34, 0x90, 0x00);                  // ALDO2 off: the ES7210 loses its registers
    i2c_write(&mut b, 0x34, 0x90, 0x02);
    assert_eq!(b.i2s_input(PIN_I2S_IN, 16_000, 2, 1), None);
}

/// GPIO13 reaches the speaker through the AW88298 while ALDO1 supplies it, the expander's
/// P0_2 holds it out of reset and its I2S input is on.
#[test]
fn the_speaker_plays_gpio13_through_the_aw88298() {
    let mut b = board();
    let play = |b: &mut Board| { let mut s = [1000i16, -1000]; b.i2s_output(PIN_I2S_OUT, 48_000, 1, &mut s); s };
    assert_eq!(play(&mut b), [0, 0]);
    i2c_write(&mut b, 0x34, 0x90, 0x01);                  // ALDO1 on
    i2c_write(&mut b, 0x58, 0x02, 0x04);                  // P0_2 high: out of reset
    for (r, v) in [(0x61, 0x0673), (0x04, 0x4040), (0x05, 0x0008), (0x06, 0x14c9), (0x0c, 0x0064)] { i2c_write16(&mut b, 0x36, r, v); }
    assert_eq!(play(&mut b), [1000, -1000]);
    assert_eq!(b.rails.outputs, vec![("speaker", 1.0)]);
    i2c_write(&mut b, 0x58, 0x02, 0x00);                  // reset asserted
    assert_eq!(play(&mut b), [0, 0]);
}
