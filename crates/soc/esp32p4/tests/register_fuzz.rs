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

#[test]
fn no_device_acts_later_than_with_eager_time() {
    no_deadline_is_late(|| esp32p4::bus::SocBus::new(4 << 20, 0, [0; 6], (3, 0)), &[(esp32p4::periph::PERIPH_BASE, 0x5010_0000)],
                        |r| systimer_alarm(0x500e_2000, r), |b| esp_periph::mmio::Dispatch::source_status(&b.periph), |_| None);
}

#[test]
fn firmware_sees_an_attached_debugger() { debugger_is_seen::<esp32p4::P4X>(esp32p4::bus::SocBus::new(4 << 20, 0, [0; 6], (3, 0))); }
