//! What firmware sees of the ESP32-S3-Touch-LCD-4.3C's wiring, built from its `device.toml`: the
//! CH32V003's DISP output and inverted PWM light the RGB panel, EXIO3 switches the amplifier.
use board_kit::Board;
use esp_soc::board::BoardModel;

fn board() -> Board { (waveshare::devices().into_iter().find(|d| d.id() == "esp32-s3-touch-lcd-4.3c").unwrap().build)() }
fn expander(b: &mut Board, reg: u8, v: u8) {
    let mut d = b.i2c_devices().into_iter().find(|(_, a, _)| *a == 0x24).unwrap().2;
    d.start(false); d.write(reg); d.write(v); d.stop();
    b.advance_to(0);
}

#[test]
fn disp_and_the_inverted_pwm_set_the_backlight() {
    let mut b = board();
    assert!(b.display().is_some(), "the ST7262 on the RGB lines is the display");
    assert_eq!(b.rails.backlight, 0.0, "DISP low at power-on");
    expander(&mut b, 0x02, 0xff);                         // all outputs
    expander(&mut b, 0x03, 0x0c);                         // EXIO2 DISP and EXIO3 the amplifier high
    expander(&mut b, 0x05, 0x40);
    assert_eq!(b.rails.backlight, 1.0 - 0x40 as f64 / 255.0);
    assert_eq!(b.rails.outputs, vec![("speaker", 1.0)]);
    expander(&mut b, 0x03, 0x00);
    assert_eq!((b.rails.backlight, b.rails.touch_reset), (0.0, true), "EXIO1 low resets the touch panel");
}
