//! What firmware sees of the XIAO ESP32-S3's wiring, built from its `device.toml`.
use esp_soc::board::BoardModel;

const PIN_LED: u8 = 21;

#[test]
fn the_led_lights_while_g21_is_low() {
    let mut b = (seeed::devices().into_iter().find(|d| d.id() == "xiao-esp32s3-sense").unwrap().build)();
    b.gpio_output_at(0, &[(PIN_LED, false)], 1 << PIN_LED, 0);
    assert!(b.host_state().contains("\"led\":1.000"));
}
