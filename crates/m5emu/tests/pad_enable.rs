//! What the board hears of a pad whose output driver goes on and off while GPIO_OUT keeps it low,
//! on every SoC: no level changes, but a pad driven low holds a line the board pulls up.
use emu_core::Bus;
use std::sync::{Arc, Mutex};

#[derive(emu_snap::Snap)]
struct Enables(Arc<Mutex<Vec<u64>>>);
impl esp_soc::BoardModel for Enables {
    fn name(&self) -> &'static str { "enables" }
    fn gpio_output_at(&mut self, _cycle: u64, _changes: &[(u8, bool)], enabled: u64, _output: u64) { self.0.lock().unwrap().push(enabled & 1 << PIN); }
}
const PIN: u8 = 7;

/// `w1ts`: GPIO_ENABLE_W1TS; GPIO_ENABLE_W1TC follows it.
fn check<B: Bus>(name: &str, mut bus: B, attach: fn(&mut B, esp_soc::Board), w1ts: u32) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    attach(&mut bus, Box::new(Enables(seen.clone())));
    for (reg, want) in [(w1ts, 1 << PIN), (w1ts + 4, 0)] {
        seen.lock().unwrap().clear();
        bus.write32(reg, 1 << PIN).unwrap();
        assert_eq!(seen.lock().unwrap().last(), Some(&want), "{name}");
    }
}

#[test]
fn the_board_hears_a_low_pad_start_and_stop_driving() {
    const F: usize = 4 << 20;
    check("esp32", esp32::bus::SocBus::new(F, 0, [0; 6]), |b, m| b.board = m, 0x3FF4_4024);
    check("esp32s3", esp32s3::bus::SocBus::new(F, 0, [0; 6]), |b, m| b.board = m, 0x6000_4024);
    check("esp32c3", esp32c3::bus::SocBus::new(F, [0; 6]), |b, m| b.board = m, 0x6000_4024);
    check("esp32c5", esp32c5::bus::SocBus::new(F, 0, [0; 6]), |b, m| b.board = m, 0x6009_1038);
    check("esp32c6", esp32c6::bus::SocBus::new(F, [0; 6]), |b, m| b.board = m, 0x6009_1024);
    check("esp32p4", esp32p4::bus::SocBus::new(F, 0, [0; 6], (3, 0)), |b, m| b.board = m, 0x500E_0024);
    check("esp32s31", esp32s31::bus::SocBus::new(F, 0, [0; 6]), |b, m| b.board = m, 0x2058_3038);
}
