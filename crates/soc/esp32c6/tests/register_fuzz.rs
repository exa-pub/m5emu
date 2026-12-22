//! Random register traffic into the ESP32-C6's peripherals (`crates/soc/tests/register_fuzz.rs`).
include!("../../tests/register_fuzz.rs");

#[test]
fn random_register_traffic_never_panics() {
    register_fuzz(|| esp32c6::bus::SocBus::new(4 << 20, [0; 6]), &[(0x6000_0000, 0x600D_0000)]);
}

#[test]
fn lazy_device_time_changes_nothing() {
    lazy_time_is_eager_time(|| esp32c6::bus::SocBus::new(4 << 20, [0; 6]), &[(0x6000_0000, 0x600D_0000)]);
}
