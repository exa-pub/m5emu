//! The P4's PWM units reach the board: an LEDC channel and an MCPWM generator routed to pins,
//! through the same `BoardModel::pwm_changed` the other SoCs use; a reset takes them away.
use emu_core::Bus;
use std::sync::{Arc, Mutex};

/// A board that records what it is told about PWM.
#[derive(emu_snap::Snap)]
struct Heard(Arc<Mutex<Vec<(u8, Option<(f64, f64)>)>>>);
impl esp_soc::BoardModel for Heard {
    fn name(&self) -> &'static str { "heard" }
    fn pwm_changed(&mut self, pin: u8, signal: Option<(f64, f64)>) { self.0.lock().unwrap().push((pin, signal)); }
}
fn last(heard: &Mutex<Vec<(u8, Option<(f64, f64)>)>>, pin: u8) -> Option<Option<(f64, f64)>> {
    heard.lock().unwrap().iter().rev().find(|e| e.0 == pin).map(|e| e.1)
}

#[test]
fn ledc_and_mcpwm_signals_reach_the_board() {
    let heard = Arc::new(Mutex::new(Vec::new()));
    let mut m = esp32p4::machine::<false>([0; 6], 4 << 20, 0);
    m.bus.board = Box::new(Heard(heard.clone()));
    let b = &mut m.bus;
    // the LEDC on GPIO4: XTAL (HP_SYS_CLKRST 0x9C: enable bit 2), 8-bit timer 0 at divider 1,
    // a quarter duty, the pad's output enabled and routed to LEDC signal 126
    for (addr, v) in [(0x500E_609C, 4), (0x500E_0024, 1 << 4), (0x500E_0568, 126), (0x500D_30A0, 8 | (256 << 5) | (1 << 26)),
                      (0x500D_3008, 64 << 4), (0x500D_300C, 1 << 31), (0x500D_3000, 4 | (1 << 4))] {
        b.write32(addr, v).unwrap();
    }
    assert_eq!(last(&heard, 4), Some(Some((156_250.0, 0.0))), "running, the duty not latched yet");
    esp_soc::SocBus::flush_ticks(b);
    b.tick(360_000);
    esp_soc::SocBus::flush_ticks(b);
    assert_eq!(last(&heard, 4), Some(Some((156_250.0, 16384.0 / 65535.0))));
    // MCPWM0 on GPIO5: PLL_F160M (PERI_CLK_CTRL20 0x94: source 2, enable bit 2), group prescale 16,
    // timer 0 at 1 MHz with a period of 20000, generator A high from zero to compare A 1500
    for (addr, v) in [(0x500E_6094, 2 | 4), (0x500E_0024, 1 << 5), (0x500E_056C, 89)] { b.write32(addr, v).unwrap(); }
    for (off, v) in [(0, 15), (4, (19999 << 8) | 9), (8, 2 | (1 << 3)), (0x40, 1500), (0x50, 2 | (1 << 4))] { b.write32(0x500C_0000 + off, v).unwrap(); }
    assert_eq!(last(&heard, 5), Some(Some((50.0, 4915.0 / 65535.0))));
    // its clock divided by 4 (PERI_CLK_CTRL20 DIV_NUM [10:3])
    b.write32(0x500E_6094, 2 | 4 | (3 << 3)).unwrap();
    assert_eq!(last(&heard, 5), Some(Some((12.5, 4915.0 / 65535.0))));
    esp_soc::SocBus::reboot(b, [0; 6]);
    assert_eq!((last(&heard, 4), last(&heard, 5)), (Some(None), Some(None)));
}
