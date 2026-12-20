//! What firmware sees of the ESP32-S3-Touch-AMOLED-2.06's power chip, built from its
//! `device.toml`: ALDO2 enables the AMOLED, ALDO3 feeds the vibration motor on GPIO18.
use board_kit::Board;
use esp_soc::board::BoardModel;

const PIN_MOTOR: u8 = 18;

fn board() -> Board { (waveshare::devices().into_iter().find(|d| d.id() == "esp32-s3-touch-amoled-2.06").unwrap().build)() }
fn i2c_write(b: &mut Board, addr: u8, reg: u8, v: u8) {
    let mut d = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == addr).unwrap().2;
    d.start(false); d.write(reg); d.write(v); d.stop(); b.advance_to(0);
}

#[test]
fn aldo2_enables_the_amoled_and_aldo3_feeds_the_motor() {
    // the factory image's Vibration app: GPIO18 alone, the LDOs as they start
    let mut b = board();
    b.gpio_output_at(0, &[(PIN_MOTOR, true)], 1 << PIN_MOTOR, 1 << PIN_MOTOR);
    assert!(b.rails.outputs.contains(&("vibration", 1.0)));
    b.gpio_output_at(0, &[(PIN_MOTOR, false)], 1 << PIN_MOTOR, 1 << PIN_MOTOR);
    assert!(b.rails.panel_power);
    i2c_write(&mut b, 0x34, 0x90, 0x01);                  // ALDO2 off
    assert!(!b.rails.panel_power);
    i2c_write(&mut b, 0x34, 0x90, 0x07);                  // ALDO1..3 on
    b.gpio_output_at(0, &[(PIN_MOTOR, true)], 1 << PIN_MOTOR, 1 << PIN_MOTOR);
    assert!(b.rails.outputs.contains(&("vibration", 1.0)));
}
