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

#[test]
fn no_device_acts_later_than_with_eager_time() {
    no_deadline_is_late(|| esp32s31::bus::SocBus::new(4 << 20, 0, [0; 6]), &[(esp32s31::periph::PERIPH_BASE, esp32s31::periph::PERIPH_END)],
                        |r| systimer_alarm(0x2039_9000, r), |b| esp_periph::mmio::Dispatch::source_status(&b.periph), |_| None);
}

#[test]
fn firmware_sees_an_attached_debugger() { debugger_is_seen::<esp32s31::S31>(esp32s31::bus::SocBus::new(4 << 20, 0, [0; 6])); }
