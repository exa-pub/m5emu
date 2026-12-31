//! Instruments for checking that the firmware proofs prove what they claim (scripts/regress.py
//! --coverage, --mutate): which register blocks and board parts a run reached (`m5emu --coverage
//! FILE`), and deliberate faults that break one kind of hardware (`m5emu --mutate KIND`), so that
//! the proofs claiming it can be seen to fail. Both are off unless the emulator switches them on
//! before it builds the machine, and both are process-wide, like the options that set them: a
//! co-processor in the same run is covered and mutated as well (its blocks are kept apart by its
//! SoC's name). The coverage also holds what the firmware takes the pins for (`Pins`: the signals
//! it routes through the GPIO matrix, the outputs it drives, the I2C addresses it calls), which
//! scripts/wiring_firmware.py compares with the wiring.
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;

static COVERAGE: AtomicBool = AtomicBool::new(false);
/// (SoC, block name) -> bit 0: reached a modelled device, bit 1: fell back to register RAM
static BLOCKS: Mutex<BTreeMap<(String, String), u8>> = Mutex::new(BTreeMap::new());
/// a board part -> how many transactions reached it
static PARTS: Mutex<BTreeMap<String, u64>> = Mutex::new(BTreeMap::new());

/// Record coverage from now on (call before the machine is built).
pub fn enable_coverage() { COVERAGE.store(true, Ordering::Relaxed); }
#[inline]
pub fn coverage() -> bool { COVERAGE.load(Ordering::Relaxed) }

/// A register block of `soc` was accessed, through its model or its register RAM fallback.
pub fn note_block(soc: &str, block: &str, modelled: bool) {
    let mut blocks = BLOCKS.lock().unwrap_or_else(|e| e.into_inner());
    *blocks.entry((soc.to_string(), block.to_string())).or_default() |= if modelled { 1 } else { 2 };
}

/// `n` transactions reached a part of the board (a chip, named by its model's type or its
/// panel's name).
pub fn note_part(part: &str, n: u64) {
    if n == 0 { return; }
    *PARTS.lock().unwrap_or_else(|e| e.into_inner()).entry(part.to_string()).or_default() += n;
}

/// (SoC, block, reached a model, reached register RAM) of every block accessed so far.
pub fn blocks() -> Vec<(String, String, bool, bool)> {
    BLOCKS.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|((s, b), f)| (s.clone(), b.clone(), f & 1 != 0, f & 2 != 0)).collect()
}

/// (part, transactions) of every part reached so far.
pub fn parts() -> Vec<(String, u64)> {
    PARTS.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|(p, n)| (p.clone(), *n)).collect()
}

/// What a run's firmware did with the pins of one GPIO matrix.
#[derive(Default, Clone)]
pub struct Pins {
    /// (pin, peripheral output signal) the firmware routed
    pub outputs: std::collections::BTreeSet<(u8, u32)>,
    /// (pin, peripheral input signal) the firmware routed
    pub inputs: std::collections::BTreeSet<(u8, u32)>,
    /// pins driven as plain outputs -> bit 0: low, bit 1: high
    pub driven: BTreeMap<u8, u8>,
}
/// By how many pads the matrix has, which tells a P4 from its co-processor.
static PINS: Mutex<BTreeMap<u8, Pins>> = Mutex::new(BTreeMap::new());
/// (SDA and SCL as the matrix routes them, address) -> (acknowledged, not acknowledged)
type I2cCalls = BTreeMap<(Option<(u8, u8)>, u8), (u64, u64)>;
static I2C: Mutex<I2cCalls> = Mutex::new(BTreeMap::new());

/// The firmware used pins of a matrix of `pads` pads: `f` records how.
pub fn note_pins(pads: u8, f: impl FnOnce(&mut Pins)) {
    f(PINS.lock().unwrap_or_else(|e| e.into_inner()).entry(pads).or_default());
}
/// A controller called `address` on `pins`.
pub fn note_i2c(pins: Option<(u8, u8)>, address: u8, ack: bool) {
    let mut calls = I2C.lock().unwrap_or_else(|e| e.into_inner());
    let n = calls.entry((pins, address)).or_default();
    if ack { n.0 += 1 } else { n.1 += 1 }
}
pub fn pins() -> BTreeMap<u8, Pins> { PINS.lock().unwrap_or_else(|e| e.into_inner()).clone() }
pub fn i2c_calls() -> I2cCalls { I2C.lock().unwrap_or_else(|e| e.into_inner()).clone() }

/// Faults one can switch on to see which proofs notice: each breaks one kind of hardware the way
/// a dead or missing part would, nothing else.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mutation {
    /// every chip on the board's I2C buses answers each byte read with its bits inverted
    I2cCorrupt = 1,
    /// no chip on the board's I2C buses acknowledges its address
    I2cAbsent = 2,
    /// the GPIO matrix never raises its interrupt (pin edges and levels are still seen)
    GpioIrq = 4,
    /// the glass shows nothing: the screenshot and the page see a black screen
    DisplayBlank = 8,
    /// the touch panel never feels a finger
    TouchDead = 16,
    /// the board's keys and buttons never move
    KeysDead = 32,
    /// no WiFi access point is on the air
    WifiOff = 64,
    /// PSRAM is late for every 16th GP-SPI transfer that DMA reads from it (ESP32-S3)
    PsramLate = 128,
}

impl Mutation {
    pub const ALL: [(Mutation, &'static str); 8] = [(Mutation::I2cCorrupt, "i2c-corrupt"), (Mutation::I2cAbsent, "i2c-absent"),
        (Mutation::GpioIrq, "gpio-irq"), (Mutation::DisplayBlank, "display-blank"), (Mutation::TouchDead, "touch-dead"),
        (Mutation::KeysDead, "keys-dead"), (Mutation::WifiOff, "wifi-off"),
        (Mutation::PsramLate, "psram-late")];
    pub fn parse(name: &str) -> Result<Mutation, String> {
        Mutation::ALL.iter().find(|(_, n)| *n == name).map(|(m, _)| *m)
            .ok_or_else(|| format!("unknown mutation {name} (one of {})", Mutation::ALL.map(|(_, n)| n).join(", ")))
    }
    pub fn name(self) -> &'static str { Mutation::ALL.iter().find(|(m, _)| *m == self).map_or("?", |(_, n)| n) }
}

static MUTATIONS: AtomicU32 = AtomicU32::new(0);

/// Switch a mutation on for the rest of the process.
pub fn mutate(m: Mutation) { MUTATIONS.fetch_or(m as u32, Ordering::Relaxed); }
#[inline]
pub fn mutated(m: Mutation) -> bool { MUTATIONS.load(Ordering::Relaxed) & m as u32 != 0 }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mutations_parse_by_name_and_report_unknown_ones() {
        for (m, name) in Mutation::ALL { assert_eq!(Mutation::parse(name), Ok(m)); assert_eq!(m.name(), name); }
        assert!(Mutation::parse("nothing").unwrap_err().contains("i2c-corrupt"));
    }

    #[test]
    fn coverage_merges_what_each_access_reached() {
        note_block("test-soc", "UART0", true);
        note_block("test-soc", "UART0", false);
        note_part("chips::test::part::Part", 2);
        note_part("chips::test::part::Part", 0);
        note_part("chips::test::part::Part", 1);
        assert!(blocks().contains(&("test-soc".into(), "UART0".into(), true, true)));
        assert!(parts().contains(&("chips::test::part::Part".into(), 3)));
    }
}
