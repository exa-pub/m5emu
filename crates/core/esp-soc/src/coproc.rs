//! A second chip on a board that runs its own firmware beside the main one: a Wi-Fi co-processor
//! on SDIO (ESP-Hosted). The board says how it is wired (`CoprocessorWiring`); the run loop builds
//! the chip and the main chip's bus advances it in turns by emulated time, so a run is as
//! deterministic with two chips as with one.
//!
//! The enable is a GPIO of the main chip or, with `BOARD_ENABLE`, a line the board drives (an IO
//! expander's output, `BoardModel::coprocessor_enable`, asked each time the board's parts catch
//! up). While it is low the chip answers nothing. Its rising edge is a power-on reset: the chip's
//! SDIO slave keeps its link to the host with the card started over, its LP domain clears, and
//! the ROM's variables go back to what the ROM boots with (`Machine::reboot`).
use crate::{Machine, RunUntil, Soc, SocBus as _, Stop};

/// How a co-processor hangs on the board.
#[derive(Clone, Debug, PartialEq, Eq, emu_snap::Snap)]
pub struct CoprocessorWiring {
    /// its SoC, as device descriptions name them (`esp32c6`, `esp32c5`)
    pub soc: &'static str,
    /// the main chip's GPIO that drives its enable (reset) input, or `BOARD_ENABLE` where
    /// something else on the board drives it
    pub enable_pin: u8,
    /// the main chip's SD host slot its SDIO slave is wired to
    pub sdio_slot: u8,
    pub flash_mb: u32,
}

/// An `enable_pin` that is no pin of the main chip: the board drives the enable (an IO
/// expander's output), and the main chip's bus follows `BoardModel::coprocessor_enable`.
pub const BOARD_ENABLE: u8 = u8::MAX;

/// The co-processor as the main chip's bus drives it.
pub trait Coprocessor: emu_snap::Snap {
    fn name(&self) -> String;
    /// Run until the board's clock reads `ns` nanoseconds since power-on.
    fn run_until_ns(&mut self, ns: u64);
    /// Its enable input: low holds the chip in reset, the rising edge starts it.
    fn set_enable(&mut self, high: bool);
    /// A pulse on its enable from outside: the power-on reset a rising edge gives. Refused while
    /// the chip does not run.
    fn pulse_enable(&mut self) -> Result<(), String>;
    fn report(&mut self) -> String { String::new() }
    /// Its chip's end-of-run summary (what its WiFi did, ...), for the main chip's report.
    fn summary(&self) -> String { String::new() }
}
emu_snap::snap_dyn!(dyn Coprocessor, dyn Coprocessor + Send);

/// A `Machine` as a co-processor: it follows the main chip's clock, restarts when its firmware
/// resets it, and holds still while its enable is low.
#[derive(emu_snap::Snap)]
pub struct MachineCoprocessor<S: Soc> {
    pub machine: Machine<S>,
    enabled: bool,
    /// how to start the firmware after a reset (an app entered directly, or from the ROM)
    #[snap(skip)]
    enter: fn(&mut Machine<S>),
    /// the main chip's time and this chip's cycle count when they were last lined up (at a reset)
    base_ns: u64,
    base_cycles: u64,
    now_ns: u64,
    /// turns that ended before the chip reached the main chip's time (`TURN_RUNS` runs that
    /// stopped short): the next turn catches up, but the end-of-run summary says so
    short_turns: u64,
}

/// Runs of the co-processor's machine in one turn before the turn ends where it got to.
const TURN_RUNS: usize = 1000;

impl<S: Soc> MachineCoprocessor<S> {
    pub fn new(mut machine: Machine<S>, enter: fn(&mut Machine<S>)) -> Self {
        // its console lines carry their source, apart from the main chip's
        machine.console.prefix = true;
        machine.console.mask = 2; // UART0 only: its USB-Serial/JTAG repeats it
        MachineCoprocessor { machine, enabled: true, enter, base_ns: 0, base_cycles: 0, now_ns: 0, short_turns: 0 }
    }
    fn cycles_at(&self, ns: u64) -> u64 { self.base_cycles + ((ns.saturating_sub(self.base_ns)) as u128 * S::CPU_HZ as u128 / 1_000_000_000) as u64 }
}

impl<S: Soc + 'static> Coprocessor for MachineCoprocessor<S> {
    fn name(&self) -> String { S::NAME.to_string() }
    fn run_until_ns(&mut self, ns: u64) {
        self.now_ns = ns;
        if !self.enabled { return; }
        // the main chip may have handed the SDIO slave something since the last turn
        self.machine.bus.touch_devices();
        let target = self.cycles_at(ns);
        let mut runs = 0;
        loop {
            runs += 1;
            match self.machine.run_until_cycle(self.machine.bus.cycles().max(target)) {
                RunUntil::Reached => break,
                RunUntil::Yield => {}
                RunUntil::Stop(Stop::SwReset) => { self.machine.reboot(); (self.enter)(&mut self.machine); }
                RunUntil::Stop(Stop::Halted) => break,
                RunUntil::Stop(other) => { eprintln!("[emu] co-processor {} stopped: {other:?}", S::NAME); self.enabled = false; break; }
            }
            if self.machine.bus.cycles() >= target { break; }
            if runs == TURN_RUNS { self.short_turns += 1; break; }
        }
        self.machine.drain_console();
    }
    fn set_enable(&mut self, high: bool) {
        if high == self.enabled { return; }
        self.enabled = high;
        self.machine.bus.hold_in_reset(!high);
        if high {
            // a power-on reset: the chip starts over from the time its enable rose
            self.machine.bus.request_reset(1);
            self.machine.reboot();
            (self.enter)(&mut self.machine);
            self.base_ns = self.now_ns;
            self.base_cycles = self.machine.bus.cycles();
        }
    }
    fn pulse_enable(&mut self) -> Result<(), String> {
        if !self.enabled { return Err(format!("the {} is held in reset, or has stopped", S::NAME)); }
        self.set_enable(false);
        self.set_enable(true);
        Ok(())
    }
    fn report(&mut self) -> String { self.machine.flush_console(); String::new() }
    fn summary(&self) -> String {
        let mut r = self.machine.bus.report();
        if self.short_turns > 0 { r += &format!("\n{} turns ended before the main chip's time ({TURN_RUNS} runs each)", self.short_turns); }
        r.lines().map(|l| format!("[emu] co-processor {}: {}", S::NAME, l.trim_start_matches("[emu] "))).collect::<Vec<_>>().join("\n")
    }
}

impl<S: Soc> Drop for MachineCoprocessor<S> {
    /// `--debug coproc`: where the co-processor's cores stand at the end of the run.
    fn drop(&mut self) {
        if crate::DebugFlags::from_env().has("coproc") { eprintln!("[emu] co-processor {}:\n{}{}", S::NAME, self.machine.dump_regs(), self.machine.bus.report()); }
    }
}
