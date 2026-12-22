//! Random register traffic into the ESP32-S31's peripherals (`crates/soc/tests/register_fuzz.rs`).
include!("../../tests/register_fuzz.rs");

#[test]
fn random_register_traffic_never_panics() {
    register_fuzz(|| esp32s31::bus::SocBus::new(4 << 20, 0, [0; 6]), &[(esp32s31::periph::PERIPH_BASE, esp32s31::periph::PERIPH_END)]);
}

#[test]
fn lazy_device_time_changes_nothing() {
    lazy_time_is_eager_time(|| esp32s31::bus::SocBus::new(4 << 20, 0, [0; 6]), &[(esp32s31::periph::PERIPH_BASE, esp32s31::periph::PERIPH_END)]);
}
