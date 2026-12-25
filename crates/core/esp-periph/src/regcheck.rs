//! Register truth: every register of a SoC's table (`crates/soc/<soc>/src/regspec.txt`, written by
//! `scripts/regtruth.py` from Espressif's SVDs and ESP-IDF's register headers at pinned commits)
//! checked against the models through the same dispatch the CPU uses: its value after reset, and
//! what writing all ones and then all zeros leaves in each class of bits. Each register is probed
//! on a fresh set of peripherals, so one probe cannot disturb another and none disturbs a machine.
//!
//! The SoC crates run it as a test against a list of known differences
//! (`tests/regtruth.known`), each with the reason it stays; `REGTRUTH_BLESS=1` rewrites the list,
//! keeping the reasons of entries that remain.
use crate::mmio::{self, DeviceSet, Dispatch};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// The table of a SoC crate's `regspec.txt`, parsed once.
#[macro_export]
macro_rules! regspec {
    ($file:literal) => {{
        static TABLE: std::sync::OnceLock<Vec<$crate::regcheck::RegSpec>> = std::sync::OnceLock::new();
        TABLE.get_or_init(|| $crate::regcheck::parse(include_str!($file))).as_slice()
    }};
}

/// One register of the table: its reset value and its bits by class (bits in no class are reserved
/// and read 0).
#[derive(Clone, Copy, Debug)]
pub struct RegSpec {
    pub addr: u32,
    pub reset: u32,
    /// read-write: a write stores, a read returns it
    pub rw: u32,
    /// read-only: a write leaves it
    pub ro: u32,
    /// write-only or write-trigger: reads 0
    pub wo: u32,
    /// also changed by the hardware (self-clearing, set by hardware, cleared by writing 1)
    pub vol: u32,
    /// those of `vol` that software sets and the hardware clears when it is done
    pub sc: u32,
    pub name: &'static str,
}
impl RegSpec {
    pub fn reserved(&self) -> u32 { !(self.rw | self.ro | self.wo | self.vol) }
}

/// The table's registers, by address.
pub fn parse(text: &'static str) -> Vec<RegSpec> {
    let mut out = Vec::new();
    for line in text.lines() {
        if line.starts_with('#') || line.trim().is_empty() { continue; }
        let mut it = line.split_ascii_whitespace();
        let mut h = || u32::from_str_radix(it.next().expect("regspec: short line"), 16).expect("regspec: not hex");
        let (addr, reset, rw, ro, wo, vol) = (h(), h(), h(), h(), h(), h());
        let name = it.next().unwrap_or("");
        let sc = it.next().map_or(0, |v| u32::from_str_radix(v, 16).expect("regspec: not hex"));
        out.push(RegSpec { addr, reset, rw, ro, wo, vol, sc, name });
    }
    out
}

/// How a register differs from its description.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// after reset, a read-write, read-only or hardware-changed bit is not the reset value
    Reset,
    /// a reserved bit reads 1 after reset
    Reserved,
    /// a reserved bit keeps a written 1
    ReservedWritten,
    /// a read-only bit changed when the register was written
    RoWritten,
    /// a read-write bit did not keep a written 1 or 0
    RwLost,
    /// a write-only (write-trigger) bit reads back what was written
    WoEcho,
    /// a self-clearing bit still reads the 1 written: a driver that waits for it never goes on
    ScHeld,
    /// the model panicked on the access
    Panic,
}
impl Kind {
    pub fn name(self) -> &'static str {
        match self { Kind::Reset => "reset", Kind::Reserved => "reserved", Kind::ReservedWritten => "reserved-written", Kind::RoWritten => "ro-written", Kind::RwLost => "rw-lost", Kind::WoEcho => "wo-echo", Kind::ScHeld => "sc-held", Kind::Panic => "panic" }
    }
}

#[derive(Clone, Debug)]
pub struct Finding {
    pub addr: u32,
    pub name: &'static str,
    pub kind: Kind,
    /// the bits that differ
    pub bits: u32,
    /// what was read where the description says otherwise
    pub got: u32,
    /// whether a probe reached the device's fallback storage (`mmio::unmodelled`) rather than a
    /// register it models
    pub fallback: bool,
}

/// What the probes of one register found, and whether it is modelled at all.
pub enum Probe { Unmodelled, Checked(Vec<Finding>) }

/// Probe one register on fresh peripherals from `make`.
pub fn probe<P: DeviceSet + Dispatch>(make: &dyn Fn() -> P, r: &RegSpec) -> Probe {
    let block = r.addr.wrapping_sub(P::BASE) >> 12;
    if r.addr < P::BASE || !P::devices().iter().any(|&(b, _)| b == block) { return Probe::Unmodelled; }
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut p = make();
        p.misc_mut().log_unknown = false;
        let v0 = mmio::read32(&mut p, r.addr);
        if p.misc().generic.contains_key(&block) { return None; } // a range-limited entry that does not cover it
        mmio::write32(&mut p, r.addr, !0);
        let v1 = mmio::read32(&mut p, r.addr);
        mmio::write32(&mut p, r.addr, 0);
        let v2 = mmio::read32(&mut p, r.addr);
        Some((v0, v1, v2, p.misc().fallbacks != 0))
    }));
    let (v0, v1, v2, fallback) = match run {
        Ok(None) => return Probe::Unmodelled,
        Ok(Some(t)) => t,
        Err(_) => return Probe::Checked(vec![Finding { addr: r.addr, name: r.name, kind: Kind::Panic, bits: 0, got: 0, fallback: false }]),
    };
    let mut out = Vec::new();
    let mut add = |kind, bits: u32, got: u32| if bits != 0 { out.push(Finding { addr: r.addr, name: r.name, kind, bits, got, fallback }); };
    let res = r.reserved();
    add(Kind::Reset, (v0 ^ r.reset) & (r.rw | r.ro | r.vol), v0);
    add(Kind::Reserved, v0 & res, v0);
    add(Kind::ReservedWritten, (v1 | v2) & res & !v0, v1);
    add(Kind::RoWritten, ((v1 ^ v0) | (v2 ^ v0)) & r.ro, v1);
    add(Kind::RwLost, (!v1 | v2) & r.rw, v1 & !v2);
    add(Kind::WoEcho, v1 & r.wo, v1);
    add(Kind::ScHeld, v1 & r.sc, v1);
    Probe::Checked(out)
}

/// Every finding of a table, and how many registers were modelled.
pub fn check<P: DeviceSet + Dispatch>(make: &dyn Fn() -> P, specs: &[RegSpec]) -> (Vec<Finding>, usize) {
    let mut out = Vec::new();
    let mut modelled = 0;
    for r in specs {
        if let Probe::Checked(f) = probe(make, r) { modelled += 1; out.extend(f); }
    }
    (out, modelled)
}

/// One line of the known list: `address kind in-model|fallback name  # reason`.
fn key(f: &Finding) -> String { format!("{:08x} {} {}", f.addr, f.kind.name(), if f.fallback { "fallback" } else { "in-model" }) }

/// The SoC crates' test: the findings must be the list in `known` (a path under the crate),
/// or rewrite it with `REGTRUTH_BLESS=1`.
pub fn run_test<P: DeviceSet + Dispatch>(make: &dyn Fn() -> P, table: &'static str, crate_dir: &str, known: &str) {
    let specs = parse(table);
    let silent = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let (findings, modelled) = check(make, &specs);
    std::panic::set_hook(silent);
    let path = std::path::Path::new(crate_dir).join(known);
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let mut reasons: BTreeMap<String, String> = BTreeMap::new();
    let mut header = String::new();
    for line in old.lines() {
        if line.starts_with('#') { if reasons.is_empty() { header.push_str(line); header.push('\n'); } continue; }
        let mut parts = line.splitn(4, ' ');
        let k = [parts.next(), parts.next(), parts.next()].iter().map(|s| s.unwrap_or("")).collect::<Vec<_>>().join(" ");
        let reason = line.split_once("  # ").map(|(_, r)| r.to_string()).unwrap_or_default();
        reasons.insert(k, reason);
    }
    let mut now = String::new();
    let mut new = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for f in &findings {
        let k = key(f);
        seen.insert(k.clone());
        let reason = match reasons.get(&k) { Some(r) => r.clone(), None => { new.push(f.clone()); String::new() } };
        let _ = write!(now, "{k} {} bits={:08x} got={:08x}", f.name, f.bits, f.got);
        if !reason.is_empty() { let _ = write!(now, "  # {reason}"); }
        now.push('\n');
    }
    let gone: Vec<&String> = reasons.keys().filter(|k| !seen.contains(*k)).collect();
    if std::env::var_os("REGTRUTH_BLESS").is_some() {
        if header.is_empty() {
            header = "# Known differences between the models and the register truth (src/regspec.txt), written by\n\
                      # REGTRUTH_BLESS=1 cargo test --test regtruth: address kind where name bits got  # reason\n".into();
        }
        std::fs::write(&path, format!("{header}{now}")).expect("write the known list");
        eprintln!("{}: {} findings over {modelled} modelled registers", path.display(), findings.len());
        return;
    }
    let mut msg = String::new();
    for f in new.iter().take(40) { let _ = writeln!(msg, "new: {} {} bits={:08x} got={:08x}", key(f), f.name, f.bits, f.got); }
    if new.len() > 40 { let _ = writeln!(msg, "... {} more new", new.len() - 40); }
    for k in gone.iter().take(40) { let _ = writeln!(msg, "fixed (remove from the list): {k}"); }
    assert!(new.is_empty() && gone.is_empty(), "register truth of {} modelled registers differs from {}:\n{msg}(REGTRUTH_BLESS=1 rewrites the list)", modelled, path.display());
}
