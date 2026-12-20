//! The S31's LEDCs reach the board: a channel of the second LEDC routed to a pin, through the
//! same `BoardModel::pwm_changed` the other SoCs use; a reset takes it away.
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
fn ledc_signals_reach_the_board() {
    let heard = Arc::new(Mutex::new(Vec::new()));
    let mut m = esp32s31::machine([0; 6], 4 << 20, 0);
    m.bus.board = Box::new(Heard(heard.clone()));
    let b = &mut m.bus;
    // LEDC1 on GPIO4: XTAL (HP_SYS_CLKRST_LEDC_CTRL0 0x148: LEDC1's enable bit 11), 8-bit timer 0
    // at divider 1, a quarter duty, the pad's output enabled and routed to LEDC1 signal 230
    for (addr, v) in [(0x2058_7148, 1 << 11), (0x2058_3038, 1 << 4), (0x2058_3B04, 230), (0x2039_C0A0, 8 | (256 << 5) | (1 << 26)),
                      (0x2039_C008, 64 << 4), (0x2039_C00C, 1 << 31), (0x2039_C000, 4 | (1 << 4))] {
        b.write32(addr, v).unwrap();
    }
    assert_eq!(heard.lock().unwrap().last(), Some(&(4, Some((156_250.0, 0.0)))), "running, the duty not latched yet");
    esp_soc::SocBus::flush_ticks(b);
    b.tick(320_000);
    esp_soc::SocBus::flush_ticks(b);
    assert_eq!(heard.lock().unwrap().last(), Some(&(4, Some((156_250.0, 16384.0 / 65535.0)))));
    // the PLL's 80 MHz (source 2 in [10:9])
    b.write32(0x2058_7148, (1 << 11) | (2 << 9)).unwrap();
    assert_eq!(heard.lock().unwrap().last(), Some(&(4, Some((312_500.0, 16384.0 / 65535.0)))));
    // LEDC0's signals start at 126: the pin routed there hears LEDC0, which runs nothing
    b.write32(0x2058_3B04, 126).unwrap();
    assert_eq!(heard.lock().unwrap().last(), Some(&(4, None)));
    b.write32(0x2058_3B04, 230).unwrap();
    esp_soc::SocBus::reboot(b, [0; 6]);
    assert_eq!(heard.lock().unwrap().last(), Some(&(4, None)));
}
