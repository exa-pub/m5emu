//! What firmware sees of the ESP32-P4-WIFI6-Touch-LCD's wiring, built from its `device.toml`.
use esp_soc::board::BoardModel;

#[test]
fn the_c6_hangs_on_slot_1() {
    let b = (waveshare::devices().into_iter().find(|d| d.id() == "esp32-p4-wifi6-touch-lcd-4b").unwrap().build)();
    assert_eq!(b.coprocessor().map(|w| (w.soc, w.enable_pin, w.sdio_slot)), Some(("esp32c6", 54, 1)));
}
