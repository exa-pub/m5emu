//! Random register traffic into the ESP32-P4's peripherals (`crates/soc/tests/register_fuzz.rs`).
include!("../../tests/register_fuzz.rs");

#[test]
fn random_register_traffic_never_panics() {
    register_fuzz(|| esp32p4::bus::SocBus::new(4 << 20, 0, [0; 6], (3, 0)), &[(esp32p4::periph::PERIPH_BASE, 0x5010_0000)]);
}

#[test]
fn lazy_device_time_changes_nothing() {
    lazy_time_is_eager_time(|| esp32p4::bus::SocBus::new(4 << 20, 0, [0; 6], (3, 0)), &[(esp32p4::periph::PERIPH_BASE, 0x5010_0000)]);
}
