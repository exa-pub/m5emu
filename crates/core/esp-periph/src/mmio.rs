//! The table a chip fills in once per peripheral, and everything derived from it: address
//! dispatch, the interrupt-source status word, clock-tick delivery, the next timer deadline,
//! unknown-register logging. `device_set!` turns the table into straight-line code with static
//! calls, so a peripheral costs what a hand-written match arm did; adding one is one line.
use crate::device::WriteEffect;
use crate::regram::RegRam;
use crate::regcheck::RegSpec;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};

thread_local! {
    /// Set by a modelled device when an access reached none of the registers it models.
    static UNMODELLED: Cell<u8> = const { Cell::new(0) };
}

/// Which storage answered an access no register model matched, and so how much of the value read
/// the SoC's register description (`DeviceSet::regspec`) supplies.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Fallback {
    /// the device's own answer: it stays (a constant, or storage the device wrote itself)
    Device = 1,
    /// storage the firmware wrote: read-only bits read their reset value, write-only, reserved and
    /// self-clearing bits 0 (what those start is taken to be over at once, as no model does it)
    Firmware = 2,
    /// storage nobody wrote: the register's reset value
    Untouched = 3,
}

/// A device calls this from the arm of its `read` or `write` that no register it models matched
/// (a read of a constant, an ignored write), so that `--log-periph` reports the register like one
/// of a block nothing models. `RegRam::fallback_read`/`fallback_write` mark their accesses too.
#[inline]
pub fn unmodelled() { unmodelled_as(Fallback::Device); }

#[inline]
pub fn unmodelled_as(how: Fallback) { UNMODELLED.with(|c| c.set(how as u8)); }

/// Whether the device marked the access since the last call (and forget it).
#[inline]
pub fn take_unmodelled() -> bool { UNMODELLED.with(|c| c.replace(0)) != 0 }

#[inline]
fn take_fallback() -> u8 { UNMODELLED.with(|c| c.replace(0)) }

/// The value a fallback read returns, completed from the register's description.
#[cold]
fn complete(spec: &[RegSpec], addr: u32, v: u32, how: u8) -> u32 {
    let Ok(i) = spec.binary_search_by_key(&(addr & !3), |r| r.addr) else { return v };
    let r = &spec[i];
    if how == Fallback::Untouched as u8 { r.reset & (r.rw | r.ro | r.vol) } else { (v & (r.rw | r.vol) & !r.sc) | (r.reset & r.ro) }
}

/// A local source the chip does not route anywhere.
pub const NO_SOURCE: usize = usize::MAX;

/// What the chip writes by hand around its `device_set!` table.
pub trait DeviceSet: Sized + 'static {
    /// Start of the peripheral address space (block 0).
    const BASE: u32;
    fn block_name(block: u32) -> &'static str;
    fn misc(&self) -> &Misc;
    fn misc_mut(&mut self) -> &mut Misc;
    /// Called before a register access reaches its device: the place for the few registers whose
    /// value depends on another device (an interrupt status read, a timestamp).
    fn pre_access(&mut self, _block: u32, _off: u32, _write: bool) {}
    /// The chip's register description (`crates/soc/<soc>/src/regspec.txt`), sorted by address:
    /// what a register no model handles reads at reset and which of its bits a write can change.
    fn regspec() -> &'static [RegSpec] { &[] }
}

/// What `device_set!` generates from the table.
pub trait Dispatch {
    /// Refresh a configured optional device after a register or external clock change.
    fn refresh_optional(&mut self, block: u32);
    fn tick_optional(&mut self, deltas: &[(emu_core::ClockDomain, u64)]) -> bool;
    fn dispatch_read(&mut self, block: u32, off: u32) -> Option<u32>;
    fn dispatch_write(&mut self, block: u32, off: u32, v: u32) -> Option<WriteEffect>;
    /// Which chip interrupt sources are asserted right now, one bit per source number.
    fn source_status(&self) -> [u32; 4];
    /// Advance device time by `cycles` CPU cycles: every clocked device receives the ticks its
    /// domain gained. Configured optional devices tick first; static devices follow table order.
    /// Advance clocked devices and report whether any device interrupt source changed.
    fn tick(&mut self, cycles: u64) -> bool;
    /// CPU cycles until the earliest timer deadline, or `u32::MAX` when nothing is armed. It is exact:
    /// asked later, it names the same moment.
    fn cycles_until_deadline(&self) -> u32;
    /// `cycles_until_deadline` as it will read once `pending` more CPU cycles have been
    /// delivered, before any deadline: what a bus that defers device time
    /// (`esp_soc::devtime`) reports from now.
    fn cycles_until_deadline_after(&self, pending: u64) -> u32;
    /// (block, name) of every modelled device, for tools and docs.
    fn devices() -> &'static [(u32, &'static str)];
    /// Switch debug output on for every device whose name starts with `area` (case-insensitive).
    fn debug(&mut self, area: &str, on: bool);
}

/// Per-chip dispatch state that is not a device: the register RAM behind unmodelled blocks,
/// first-touch logging, pc attribution.
#[derive(emu_snap::Snap)]
pub struct Misc {
    pub generic: HashMap<u32, RegRam>,
    pub active_optional: Vec<u32>,
    pub optional_sources: [u32; 4],
    seen: HashSet<(u32, bool)>,
    /// registers reported by `LOG_TOUCH` (diagnostics)
    #[snap(skip)]
    touched: HashSet<(u32, bool)>,
    pub log_unknown: bool,
    pub log_all: bool,
    /// pc of the instruction making the access (`Bus::note_pc`)
    pub cur_pc: u32,
    /// (pc, addr, value, write) of every access, while an observer wants them
    pub mmio_log: Option<Vec<(u32, u32, u32, bool)>>,
    /// The chip's CORE_n_DEBUG_MODE registers while a debugger is attached to its RISC-V cores:
    /// they then read DEBUG_MODULE_ACTIVE (bit 1).
    #[snap(skip)]
    pub debug_mode: &'static [u32],
    /// accesses no register model handled, so far (diagnostics: `regcheck`)
    #[snap(skip)]
    pub fallbacks: u64,
    /// While coverage is recorded (`audit::coverage`): what each block was reached through so
    /// far, bit 0 its model, bit 1 the register RAM, so that only a first access goes to the record.
    #[snap(skip)]
    covered: Vec<u8>,
}
impl Misc {
    pub fn new() -> Misc {
        Misc { generic: HashMap::new(), active_optional: Vec::new(), optional_sources: [0; 4], seen: HashSet::new(), touched: HashSet::new(), log_unknown: false, log_all: false, cur_pc: 0, mmio_log: None, debug_mode: &[], fallbacks: 0,
               covered: if crate::audit::coverage() { vec![0; COVERED_BLOCKS] } else { Vec::new() } }
    }
    /// What a register at `addr` that holds `v` reads as while a debugger is attached (`debug_mode`).
    pub fn with_debugger(&self, addr: u32, v: u32) -> u32 { if self.debug_mode.contains(&addr) { v | 1 << 1 } else { v } }
}

/// Blocks whose coverage `Misc` keeps a flag for; accesses further out are recorded every time.
const COVERED_BLOCKS: usize = 4096;

#[cold]
fn cover<P: DeviceSet>(p: &mut P, block: u32, modelled: bool) {
    let bit = if modelled { 1 } else { 2 };
    if let Some(seen) = p.misc_mut().covered.get_mut(block as usize) {
        if *seen & bit != 0 { return; }
        *seen |= bit;
    }
    let name = match P::block_name(block) { "?" => format!("{:#010x}", P::BASE.wrapping_add(block << 12)), name => name.to_string() };
    let soc = std::any::type_name::<P>().split("::").next().unwrap_or("?");
    crate::audit::note_block(soc, &name, modelled);
}
impl Default for Misc { fn default() -> Self { Self::new() } }

/// With `--log-periph`, also report the first read and write of every register, modelled or not
/// (`[periph-touch] R 0x60000004`), for the census of which registers proofs use
/// (`scripts/census.py`). One switch for the process.
pub static LOG_TOUCH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cold]
fn touch(m: &mut Misc, addr: u32, write: bool) {
    if m.touched.insert((addr & !3, write)) { eprintln!("[periph-touch] {} {:#010x}", if write { "W" } else { "R" }, addr & !3); }
}

/// Report the first read and the first write of a register nothing models: in a block without a
/// model (`[periph] R UART2+0x004 ...`) or in a modelled block whose device does not handle the
/// offset (`[periph] R UART0+0x0a4 ... in model`). A read shows the value it returned.
fn note<P: DeviceSet>(p: &mut P, addr: u32, block: u32, off: u32, write: bool, v: u32, in_model: bool) {
    let m = p.misc_mut();
    m.fallbacks += 1;
    if !m.log_unknown { return; }
    if m.seen.insert((addr & !3, write)) {
        eprintln!("[periph] {} {}+0x{:03x} ({:#010x}) {} {}{}pc={:#010x}", if write { "W" } else { "R" }, P::block_name(block), off, addr,
                  if write { "=" } else { "->" }, format_args!("{v:#x} "), if in_model { "in model " } else { "" }, m.cur_pc);
    }
}

#[inline]
pub fn read32<P: DeviceSet + Dispatch>(p: &mut P, addr: u32) -> u32 {
    let (block, off) = (addr.wrapping_sub(P::BASE) >> 12, addr & 0xfff);
    p.pre_access(block, off, false);
    take_fallback();
    let v = match p.dispatch_read(block, off) {
        Some(v) => {
            if !p.misc().covered.is_empty() { cover(p, block, true); }
            match take_fallback() {
                0 => v,
                how => {
                    let v = if how > Fallback::Device as u8 { complete(P::regspec(), addr, v, how) } else { v };
                    note(p, addr, block, off, false, v, true);
                    v
                }
            }
        }
        None => {
            if !p.misc().covered.is_empty() { cover(p, block, false); }
            let v = p.misc_mut().generic.entry(block).or_default().fallback_read(off);
            let v = complete(P::regspec(), addr, v, take_fallback());
            note(p, addr, block, off, false, v, false);
            v
        }
    };
    let m = p.misc_mut();
    let v = m.with_debugger(addr, v);
    if m.log_unknown && LOG_TOUCH.load(std::sync::atomic::Ordering::Relaxed) { touch(m, addr, false); }
    if m.log_all { eprintln!("[rd] {}+0x{:03x} ({:#010x}) -> {:#010x} pc={:#010x}", P::block_name(block), off, addr, v, m.cur_pc); }
    if let Some(l) = &mut m.mmio_log { l.push((m.cur_pc, addr, v, false)); }
    v
}

#[inline]
pub fn write32<P: DeviceSet + Dispatch>(p: &mut P, addr: u32, v: u32) -> WriteEffect {
    let (block, off) = (addr.wrapping_sub(P::BASE) >> 12, addr & 0xfff);
    let m = p.misc_mut();
    if m.log_unknown && LOG_TOUCH.load(std::sync::atomic::Ordering::Relaxed) { touch(m, addr, true); }
    if m.log_all { eprintln!("[wr] {}+0x{:03x} ({:#010x}) <- {:#010x} pc={:#010x}", P::block_name(block), off, addr, v, m.cur_pc); }
    if let Some(l) = &mut m.mmio_log { l.push((m.cur_pc, addr, v, true)); }
    p.pre_access(block, off, true);
    take_fallback();
    match p.dispatch_write(block, off, v) {
        Some(fx) => { if !p.misc().covered.is_empty() { cover(p, block, true); } if take_fallback() != 0 { note(p, addr, block, off, true, v, true); } fx }
        None => {
            if !p.misc().covered.is_empty() { cover(p, block, false); }
            note(p, addr, block, off, true, v, false); p.misc_mut().generic.entry(block).or_default().fallback_write(off, v); take_fallback(); WriteEffect::NONE
        }
    }
}

/// Byte and halfword accesses to peripheral registers, the same on every SoC. The peripheral bus
/// moves only 32-bit words: "For ESP chips, the peripheral bus only allows 32-bit read/writes"
/// (ESP-IDF bd705822, components/hal/platform_port/include/hal/misc.h:21-33), and the CPU turns a
/// narrower access into a word access (C3 TRM v1.4 §14.7.6, S3 TRM v1.8 §15.6.6: "CPU can convert
/// some non-word aligned access to word aligned access"; the optional PMS alignment interrupt
/// there is not modelled). A load reads the whole word, with that word's read side effects, and
/// takes its lane. A store reads the word, puts the bytes into their lane and writes the word
/// back: "Non-32-bit access would lead to a read-modify-write operation to the register" (ESP-IDF
/// bd705822, components/esp_hal_uart/esp32c3/include/hal/uart_ll.h:463-469, on the UART FIFO,
/// where "any read operation would cause data lost"). So a byte store to a FIFO register pops a
/// byte and one to an interrupt clear register writes back what its other bytes read. Whether
/// the read is the CPU's or the bus bridge's is not documented.
pub fn subword_load(word: u32, addr: u32, size: u32) -> u32 {
    match size { 1 => (word >> ((addr & 3) * 8)) & 0xff, 2 => (word >> ((addr & 2) * 8)) & 0xffff, _ => word }
}

/// The word a byte or halfword store of `v` at `addr` writes, from the word `old` it read
/// (`subword_load` has the policy).
pub fn subword_store(old: u32, addr: u32, v: u32, size: u32) -> u32 {
    match size {
        1 => { let sh = (addr & 3) * 8; (old & !(0xff << sh)) | ((v & 0xff) << sh) }
        2 => { let sh = (addr & 2) * 8; (old & !(0xffff << sh)) | ((v & 0xffff) << sh) }
        _ => v,
    }
}

/// The peripheral table of a chip. One line per device:
///
/// ```text
/// device_set! { Peripherals; clock: (clock) CPU_HZ, [(ClockDomain::Apb, 3), ...];
///     0x00 "UART0" (uart[0]) => [SRC_UART0];                    // block, name, field, chip source numbers
///     0x08 "EFUSE" (efuse) delta -0x800 @ 0x800..=0xfff => [];   // mounted at an offset, only that range
///     0x34 "WIFI_MAC" alias (wifi) delta 0x1000 => [];           // a further block of a device listed above
/// }
/// ```
///
/// `clock` names the `ClockTree` field and the divider table (CPU cycles per tick per domain).
/// Entries are tried in order, so a range-limited entry goes before the full-block one behind it.
/// An `alias` entry only dispatches: its device already ticks and reports sources once.
/// Optional `inline always;` keeps clock/source operations inline when optional service paths add callers.
/// An `optional` entry joins tick delivery only while configured. Its interrupt bits are
/// cached on writes and ticks; unused devices are absent from the per-round source scan.
#[macro_export]
macro_rules! device_set {
    ($P:ident; $(inline $hint:ident;)? clock: ($clk:ident) $cpu_hz:expr, [$(($dom:expr, $div:expr)),* $(,)?];
     $( $block:literal $name:literal $($alias:ident)? ($($f:tt)+) $(delta $d:literal)? $(@ $lo:literal ..= $hi:literal)? => [$($src:expr),* $(,)?]; )* ) => {
        impl $P {
            pub const CLOCKS: $crate::__Dividers<{ $crate::__count!($($dom)*) }> = [$(($dom, $div)),*];
            pub const fn new_clock() -> $crate::__ClockTree<{ $crate::__count!($($dom)*) }> { $crate::__ClockTree::new($cpu_hz) }
        }
        impl $crate::mmio::Dispatch for $P {
            #[inline]
            fn dispatch_read(&mut self, block: u32, off: u32) -> Option<u32> {
                match block {
                    $( $block $(if ($lo..=$hi).contains(&off))? => Some($crate::Device::read(&mut self.$($f)+, off $(.wrapping_add(($d as i32) as u32))?)), )*
                    _ => None,
                }
            }
            #[inline]
            fn dispatch_write(&mut self, block: u32, off: u32, v: u32) -> Option<$crate::WriteEffect> {
                match block {
                    $( $block $(if ($lo..=$hi).contains(&off))? => {
                        let effect = $crate::Device::write(&mut self.$($f)+, off $(.wrapping_add(($d as i32) as u32))?, v);
                        if false $(|| stringify!($alias) == "optional")? { self.refresh_optional(block); }
                        Some(effect)
                    }, )*
                    _ => None,
                }
            }
            fn refresh_optional(&mut self, block: u32) {
                match block {
                    $( $block if false $(|| stringify!($alias) == "optional")? => {
                        let active = $crate::Device::clock(&self.$($f)+).is_some();
                        let bits = $crate::Device::irq_sources(&self.$($f)+);
                        let misc = $crate::DeviceSet::misc_mut(self);
                        let present = misc.active_optional.iter().position(|&b| b == block);
                        match (active, present) {
                            (true, None) => misc.active_optional.push(block),
                            (false, Some(i)) => { misc.active_optional.remove(i); }
                            _ => {}
                        }
                        let mut b = 0u32;
                        $( if $src != $crate::NO_SOURCE {
                            misc.optional_sources[$src / 32] &= !(1 << ($src % 32));
                            if bits & (1u64 << b) != 0 { misc.optional_sources[$src / 32] |= 1 << ($src % 32); }
                        } b += 1; )* let _ = (b, bits);
                    }, )*
                    _ => {}
                }
            }
            #[inline$(($hint))?]
            fn source_status(&self) -> [u32; 4] {
                let mut st = [0u32; 4];
                $( if !(false $(|| matches!(stringify!($alias), "alias" | "optional"))?) {
                    let bits = $crate::Device::irq_sources(&self.$($f)+);
                    if bits != 0 { let mut b = 0u32; $( if $src != $crate::NO_SOURCE && bits & (1u64 << b) != 0 { st[$src / 32] |= 1 << ($src % 32); } b += 1; )* let _ = b; }
                } )*
                // Preserve known-zero source bits so the matrix can eliminate unused routes.
                const OPTIONAL_SOURCES: [u32; 4] = {
                    let mut words = [0; 4];
                    $( if $crate::__optional!($($alias)?) {
                        $( if $src != $crate::NO_SOURCE { words[$src / 32] |= 1 << ($src % 32); } )*
                    } )*
                    words
                };
                for word in 0..4 {
                    if OPTIONAL_SOURCES[word] != 0 { st[word] |= $crate::DeviceSet::misc(self).optional_sources[word] & OPTIONAL_SOURCES[word]; }
                }
                st
            }
            #[inline$(($hint))?]
            fn tick(&mut self, cycles: u64) -> bool {
                let mut irq_changed = false;
                let mut deltas = [($crate::__ClockDomain::Cpu, 0u64); Self::CLOCKS.len()]; let mut n = 0usize;
                self.$clk.advance(&Self::CLOCKS, cycles, |d, t| { deltas[n] = (d, t); n += 1; });
                if !$crate::DeviceSet::misc(self).active_optional.is_empty() { irq_changed |= self.tick_optional(&deltas[..n]); }
                for &(d, t) in &deltas[..n] {
                    $( if !(false $(|| matches!(stringify!($alias), "alias" | "optional"))?) && $crate::Device::clock(&self.$($f)+) == Some(d) {
                        // Only clocked devices can change here. Do not scan unclocked
                        // GPIO/GDMA sources on every short MMIO-driven time flush.
                        let before = $crate::Device::irq_sources(&self.$($f)+);
                        $crate::Device::tick(&mut self.$($f)+, t);
                        irq_changed |= before != $crate::Device::irq_sources(&self.$($f)+);
                    } )*
                }
                irq_changed
            }
            #[inline(never)]
            fn tick_optional(&mut self, deltas: &[($crate::__ClockDomain, u64)]) -> bool {
                let mut irq_changed = false;
                let mut i = 0;
                while i < $crate::DeviceSet::misc(self).active_optional.len() {
                    let block = $crate::DeviceSet::misc(self).active_optional[i];
                    match block {
                        $( $block if false $(|| stringify!($alias) == "optional")? => {
                            let clock = $crate::Device::clock(&self.$($f)+);
                            let before = $crate::Device::irq_sources(&self.$($f)+);
                            for &(d, t) in deltas {
                                if clock == Some(d) { $crate::Device::tick(&mut self.$($f)+, t); }
                            }
                            irq_changed |= before != $crate::Device::irq_sources(&self.$($f)+);
                        }, )*
                        _ => unreachable!(),
                    }
                    let len = $crate::DeviceSet::misc(self).active_optional.len();
                    self.refresh_optional(block);
                    if $crate::DeviceSet::misc(self).active_optional.len() == len { i += 1; }
                }
                irq_changed
            }
            #[inline$(($hint))?]
            fn cycles_until_deadline(&self) -> u32 { $crate::Dispatch::cycles_until_deadline_after(self, 0) }
            fn cycles_until_deadline_after(&self, pending: u64) -> u32 {
                let mut best = u64::MAX;
                $( if !(false $(|| stringify!($alias) == "alias")?) && $crate::Device::has_deadline(&self.$($f)+) {
                    if let Some(t) = $crate::Device::next_deadline(&self.$($f)+) {
                        let div = $crate::__divider(&Self::CLOCKS, match $crate::Device::clock(&self.$($f)+) { Some(c) => c, None => $crate::__ClockDomain::Cpu });
                        // tick t of the device's clock from now, which is into its present tick already
                        best = best.min(t.saturating_mul(div).saturating_sub(self.$clk.cycles() % div).saturating_sub(pending));
                    }
                } )*
                best.min(u32::MAX as u64) as u32
            }
            fn devices() -> &'static [(u32, &'static str)] { &[$(($block, $name)),*] }
            fn debug(&mut self, area: &str, on: bool) {
                let area = area.to_ascii_lowercase();
                $( if $name.to_ascii_lowercase().starts_with(&area) { $crate::Device::debug(&mut self.$($f)+, on); } )*
            }
        }
    };
}
#[doc(hidden)] #[macro_export]
macro_rules! __count { () => { 0usize }; ($x:tt $($rest:tt)*) => { 1usize + $crate::__count!($($rest)*) }; }
#[doc(hidden)] pub use emu_core::{ClockDomain as __ClockDomain, ClockTree as __ClockTree, Dividers as __Dividers};
#[doc(hidden)] pub use emu_core::clock::divider as __divider;

#[doc(hidden)] #[macro_export]
macro_rules! __optional { (optional) => { true }; ($($tag:ident)?) => { false }; }
