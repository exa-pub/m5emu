//! Random register traffic into the ESP32-S3's peripherals (`crates/soc/tests/register_fuzz.rs`).
include!("../../tests/register_fuzz.rs");

#[test]
fn random_register_traffic_never_panics() {
    register_fuzz(|| esp32s3::bus::SocBus::new(4 << 20, 0, [0; 6]), &[(0x6000_0000, 0x600D_0000), (0x600F_E000, 0x6010_0000)]);
}

#[test]
fn lazy_device_time_changes_nothing() {
    lazy_time_is_eager_time(|| esp32s3::bus::SocBus::new(4 << 20, 0, [0; 6]), &[(0x6000_0000, 0x600D_0000), (0x600F_E000, 0x6010_0000)]);
}

#[test]
fn no_device_acts_later_than_with_eager_time() {
    no_deadline_is_late(|| esp32s3::bus::SocBus::new(4 << 20, 0, [0; 6]), &[(0x6000_0000, 0x600D_0000), (0x600F_E000, 0x6010_0000)],
                        |r| systimer_alarm(0x6002_3000, r), |b| esp_periph::mmio::Dispatch::source_status(&b.periph), |b| esp_soc::SocBus::next_event(b));
}
