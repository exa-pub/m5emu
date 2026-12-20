//! The C5's MCPWM reaches the board: a generator routed to a pin, through the same
//! `BoardModel::pwm_changed` the LEDC uses; a reset takes it away.
use emu_core::Bus;
use std::sync::{Arc, Mutex};

/// A board that records what it is told about PWM.
#[derive(emu_snap::Snap)]
struct Heard(Arc<Mutex<Vec<(u8, Option<(f64, f64)>)>>>);
impl esp_soc::BoardModel for Heard {
    fn name(&self) -> &'static str { "heard" }
    fn pwm_changed(&mut self, pin: u8, signal: Option<(f64, f64)>) { self.0.lock().unwrap().push((pin, signal)); }
}

#[test]
fn mcpwm_signals_reach_the_board() {
    let heard = Arc::new(Mutex::new(Vec::new()));
    let mut m = esp32c5::machine([0; 6], 4 << 20, 0);
    m.bus.board = Box::new(Heard(heard.clone()));
    let b = &mut m.bus;
    // PCR_PWM_CONF (0xA4) clock on, PCR_PWM_CLK_CONF (0xA8) PLL_F160M (source 2) enabled; GPIO4
    // enabled and routed to signal 80 (PWM0_OUT0A); group prescale 16, timer 0 at 1 MHz with a
    // period of 20000, generator A high from zero to compare A 1500
    for (addr, v) in [(0x6009_60A4, 1), (0x6009_60A8, (1 << 22) | (2 << 20)), (0x6009_1038, 1 << 4), (0x6009_1AE4, 80)] { b.write32(addr, v).unwrap(); }
    for (off, v) in [(0, 15), (4, (19999 << 8) | 9), (8, 2 | (1 << 3)), (0x40, 1500), (0x50, 2 | (1 << 4))] { b.write32(0x6001_4000 + off, v).unwrap(); }
    assert_eq!(heard.lock().unwrap().last(), Some(&(4, Some((50.0, 4915.0 / 65535.0)))));
    // the crystal's 48 MHz (source 0)
    b.write32(0x6009_60A8, 1 << 22).unwrap();
    assert_eq!(heard.lock().unwrap().last(), Some(&(4, Some((15.0, 4915.0 / 65535.0)))));
    esp_soc::SocBus::reboot(b, [0; 6]);
    assert_eq!(heard.lock().unwrap().last(), Some(&(4, None)));
}
