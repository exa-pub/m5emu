//! The co-processor's restart from outside (`SocBus::reset_coprocessor`): it is lined up with the
//! main chip's time first, and a board without a running one says why not.
use esp_periph::sdio_slave::{self, HostCard};
use esp_soc::coproc::{Coprocessor, CoprocessorWiring, BOARD_ENABLE};
use esp_soc::{BoardModel, SocBus as _};
use std::sync::{Arc, Mutex};

/// Notes what the main chip's bus asks of it.
#[derive(emu_snap::Snap)]
struct Second { #[snap(skip)] calls: Arc<Mutex<Vec<String>>>, held: bool }
impl Coprocessor for Second {
    fn name(&self) -> String { "second".into() }
    fn run_until_ns(&mut self, ns: u64) { self.calls.lock().unwrap().push(format!("run to {ns}")); }
    fn set_enable(&mut self, high: bool) { self.held = !high; }
    fn pulse_enable(&mut self) -> Result<(), String> { if self.held { return Err("held".into()); } self.calls.lock().unwrap().push("pulse".into()); Ok(()) }
}

/// A board with a second chip on SD slot 1, its enable driven by the board.
#[derive(emu_snap::Snap)]
struct Hosted { on: bool }
impl BoardModel for Hosted {
    fn name(&self) -> &'static str { "hosted" }
    fn coprocessor(&self) -> Option<CoprocessorWiring> { Some(CoprocessorWiring { soc: "esp32c6", enable_pin: BOARD_ENABLE, sdio_slot: 1, flash_mb: 4 }) }
    fn coprocessor_enable(&self) -> Option<bool> { Some(self.on) }
}

fn bus() -> esp32p4::bus::SocBus { esp32p4::bus::SocBus::new(1 << 20, 1 << 20, [0x24, 0x0a, 0xc4, 0, 0, 1], (1, 0)) }

#[test]
fn a_restart_from_outside_or_why_not() {
    assert_eq!(bus().reset_coprocessor(), Err("this device has no co-processor".into()));

    let mut b = bus();
    b.board = Box::new(Hosted { on: true });
    assert!(b.reset_coprocessor().unwrap_err().contains("no firmware"));

    let calls = Arc::new(Mutex::new(Vec::new()));
    let attach = |b: &mut esp32p4::bus::SocBus| b.attach_coprocessor(Box::new(Second { calls: calls.clone(), held: false }), Box::new(HostCard::new(sdio_slave::link())), 1, BOARD_ENABLE);
    attach(&mut b);
    b.cycles = esp32p4::periph::CPU_HZ / 1000;
    assert_eq!(b.reset_coprocessor(), Ok(()));
    assert_eq!(*calls.lock().unwrap(), ["run to 1000000", "pulse"]);

    // the board holds its enable low from power-on
    let mut b = bus();
    b.board = Box::new(Hosted { on: false });
    attach(&mut b);
    assert_eq!(b.reset_coprocessor(), Err("held".into()));
}
