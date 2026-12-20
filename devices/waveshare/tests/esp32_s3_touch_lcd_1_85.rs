//! What firmware sees of the ESP32-S3-Touch-LCD-1.85B and 1.85C, built from their `device.toml`:
//! the resets on GPIOs on the B, on the expander's pins on the C.
use board_kit::Board;
use esp_soc::board::BoardModel;

fn board(id: &str) -> Board { (waveshare::devices().into_iter().find(|d| d.id() == id).unwrap().build)() }

#[test]
fn the_resets_are_gpios_on_the_b_and_expander_pins_on_the_c() {
    let mut b = board("esp32-s3-touch-lcd-1.85b");
    b.gpio_output_at(0, &[], 1 << 1 | 1 << 3, 0);
    assert!(b.rails.panel_reset && b.rails.touch_reset);
    let mut c = board("esp32-s3-touch-lcd-1.85c");
    c.gpio_output_at(0, &[], 1 << 1 | 1 << 3, 0);
    assert!(!c.rails.panel_reset);
    let mut d = c.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == 0x20).unwrap().2;
    d.start(false); d.write(0x01); d.write(0x00); d.stop();
    d.start(false); d.write(0x03); d.write(0xfc); d.stop();      // EXIO1, EXIO2 outputs, low
    c.advance_to(0);
    assert!(c.rails.panel_reset && c.rails.touch_reset);
}
