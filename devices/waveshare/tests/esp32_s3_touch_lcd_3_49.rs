//! What firmware sees of the ESP32-S3-Touch-LCD-3.49, built from its `device.toml`: the backlight
//! dims as its pin rises behind the expander's BL_EN, NS_MODE enables the amplifier, and the V2
//! resets its panel through EXIO5.
use board_kit::Board;
use esp_soc::board::BoardModel;

fn board(id: &str) -> Board { (waveshare::devices().into_iter().find(|d| d.id() == id).unwrap().build)() }
fn i2c_write(b: &mut Board, addr: u8, reg: u8, v: u8) {
    let mut d = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == addr).unwrap().2;
    d.start(false); d.write(reg); d.write(v); d.stop(); b.advance_to(0);
}

#[test]
fn the_backlight_dims_as_its_pin_rises_and_ns_mode_enables_the_amplifier() {
    let mut b = board("esp32-s3-touch-lcd-3.49");
    assert_eq!(b.rails.backlight, 1.0, "BL_EN pulled up, GPIO8 floating");
    b.gpio_output_at(0, &[(8, true)], 1 << 8, 1 << 8);
    assert_eq!(b.rails.backlight, 0.0);
    assert_eq!(b.rails.outputs, vec![("speaker", 0.0)]);
    i2c_write(&mut b, 0x20, 0x03, 0x3f);                  // EXIO6, EXIO7 outputs
    i2c_write(&mut b, 0x20, 0x01, 0xc0);                  // both high, as xiaozhi sets them
    assert_eq!(b.rails.outputs, vec![("speaker", 1.0)]);
}

#[test]
fn v2_resets_the_panel_through_exio5() {
    let mut b = board("esp32-s3-touch-lcd-3.49-v2");
    assert!(!b.rails.panel_reset);
    i2c_write(&mut b, 0x20, 0x01, 0x00);
    i2c_write(&mut b, 0x20, 0x03, 0xdf);                  // EXIO5 an output, low
    assert!(b.rails.panel_reset);
}
