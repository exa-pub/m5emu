//! Random register traffic into the ESP32's peripherals (`crates/soc/tests/register_fuzz.rs`).
include!("../../tests/register_fuzz.rs");

#[test]
fn random_register_traffic_never_panics() {
    register_fuzz(|| esp32::bus::SocBus::new(4 << 20, 0, [0; 6]), &[(0x3FF0_0000, 0x3FF8_0000)]);
}

#[test]
fn lazy_device_time_changes_nothing() {
    lazy_time_is_eager_time(|| esp32::bus::SocBus::new(4 << 20, 0, [0; 6]), &[(0x3FF0_0000, 0x3FF8_0000)]);
}

#[test]
fn no_device_acts_later_than_with_eager_time() {
    no_deadline_is_late(|| esp32::bus::SocBus::new(4 << 20, 0, [0; 6]), &[(0x3FF0_0000, 0x3FF8_0000)],
                        |r| timg_alarm(0x3ff5_f000, r), |b| esp_periph::mmio::Dispatch::source_status(&b.periph), |b| esp_soc::SocBus::next_event(b));
}
