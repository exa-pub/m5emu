//! What a reset leaves of the RTC (LP) domain, on every SoC: a word in its first STORE register,
//! which ESP-IDF keeps things in across a restart, survives a software reset and not a power-on
//! (each TRM's "Reset and Clock", the reset levels: only a chip reset reaches this domain).
use emu_core::Bus;
use esp_soc::SocBus;

fn check<B: SocBus + Bus>(name: &str, mut bus: B, store0: u32) {
    let at_reset = bus.read32(store0).unwrap();
    for (cause, kept) in [(esp_periph::RST_SW_SYS, true), (esp_periph::RST_POWERON, false)] {
        bus.write32(store0, 0x1234_5678).unwrap();
        bus.request_reset(cause);
        assert_eq!(bus.reboot([0; 6]), cause, "{name}");
        assert_eq!(bus.read32(store0).unwrap(), if kept { 0x1234_5678 } else { at_reset }, "{name}, reset cause {cause}");
        assert!(!bus.sw_reset(), "{name}: the reset is over");
    }
}

#[test]
fn the_rtc_domain_survives_a_software_reset_and_not_a_power_on() {
    const F: usize = 4 << 20;
    check("esp32", esp32::bus::SocBus::new(F, 0, [0; 6]), 0x3FF4_804C);
    check("esp32s3", esp32s3::bus::SocBus::new(F, 0, [0; 6]), 0x6000_8050);
    check("esp32c3", esp32c3::bus::SocBus::new(F, [0; 6]), 0x6000_8050);
    check("esp32c5", esp32c5::bus::SocBus::new(F, 0, [0; 6]), 0x600B_1000);
    check("esp32c6", esp32c6::bus::SocBus::new(F, [0; 6]), 0x600B_1000);
    check("esp32p4", esp32p4::bus::SocBus::new(F, 0, [0; 6], (3, 0)), 0x5011_002C);
    check("esp32s31", esp32s31::bus::SocBus::new(F, 0, [0; 6]), 0x2070_002C);
}
