//! What firmware sees of the UNIHIKER K10's wiring, built from its `device.toml`: the backlight
//! and keys A and B on the XL9535.
use board_kit::Board;
use esp_periph::i2c::I2cDevice;
use esp_soc::board::BoardModel;
use esp_soc::json::parse_json;

fn board() -> Board { (dfrobot::devices().into_iter().find(|d| d.id() == "unihiker-k10").unwrap().build)() }
fn endpoint(b: &mut Board, addr: u8) -> Box<dyn I2cDevice> { b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == addr).unwrap().2 }
fn i2c_write(b: &mut Board, addr: u8, reg: u8, v: u8) { let mut d = endpoint(b, addr); d.start(false); d.write(reg); d.write(v); d.stop(); b.advance_to(0); }
fn i2c_read(b: &mut Board, addr: u8, reg: u8) -> u8 { let mut d = endpoint(b, addr); d.start(false); d.write(reg); d.start(true); let v = d.read(); d.stop(); v }

/// xiaozhi's sequence: pins 0 and 1 outputs, low, then high — the backlight comes on.
#[test]
fn the_expander_lights_the_backlight() {
    let mut b = board();
    assert_eq!(b.rails.backlight, 0.0);
    i2c_write(&mut b, 0x20, 0x06, 0xfc);                  // P0.0, P0.1 outputs
    i2c_write(&mut b, 0x20, 0x02, 0x00);
    assert_eq!(b.rails.backlight, 0.0);
    i2c_write(&mut b, 0x20, 0x02, 0x03);
    assert_eq!(b.rails.backlight, 1.0);
}

/// Keys A and B pull expander inputs low; xiaozhi polls the input registers.
#[test]
fn keys_a_and_b_are_expander_inputs() {
    let mut b = board();
    assert_eq!(i2c_read(&mut b, 0x20, 0x01) & 0x10, 0x10, "P1.4 high while A is up");
    b.host_command(&parse_json(r#"{"t":"key","name":"a","down":true}"#).unwrap()).unwrap();
    assert_eq!(i2c_read(&mut b, 0x20, 0x01) & 0x10, 0);
    b.host_command(&parse_json(r#"{"t":"key","name":"b","down":true}"#).unwrap()).unwrap();
    assert_eq!(i2c_read(&mut b, 0x20, 0x00) & 0x04, 0);
    assert!(!b.input_levels().iter().any(|&(p, _)| p == board_kit::NO_PIN), "expander keys are not SoC pins");
}
