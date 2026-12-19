//! Basic-block interpreter.
//!
//! `step()` pays the full per-instruction price — interrupt check, decode-cache probe and
//! validation, cycle/instruction accounting — on every instruction. Measured on real firmware,
//! that scaffolding is a third of run time and no single piece of it is removable, so this
//! module amortises it: a *block* is a straight-line run of pre-decoded instructions ending
//! at a control transfer or at anything that changes interrupt/timer state, and the checks
//! run once per block.
//!
//! What stays exact:
//! - **Timer interrupts**: a block never runs past the point where a `CCOMPARE` would match
//!   (the distance bounds the block), so the interrupt is flagged at the same instruction
//!   boundary as before. Reads and writes of `CCOUNT`/`CCOMPARE*` are forced to start a
//!   block, so they always see exact time.
//! - **Peripheral interrupts**: the bus reports when a register write may have changed an
//!   interrupt line (`Bus::block_break`) and the block ends there, so delivery latency is
//!   unchanged. Instructions that alter `PS`, `INTENABLE` or interrupt state end blocks.
//! - **Control flow**: after each instruction the actual `pc` is compared with the fall-through
//!   address, so taken branches and exceptions leave the block immediately.
//! - **Self-modifying code**: a block remembers the write-version of the (at most two) pages
//!   it was decoded from and is rebuilt when either changes. Stores from within a block
//!   into its own remaining instructions take effect at the next block entry — on silicon
//!   that case needs `isync` anyway, and `isync` ends a block.
//! - **Window overflow** checks stay per instruction; they are the one check that matters.
use crate::bus::Bus;
use crate::decode::{Insn, Op};
use crate::exec::{exec_insn, max_ar, Trap};
use crate::state::{sr, Cpu};

pub use emu_core::core::pc_bit;

#[derive(Clone, Copy)]
pub struct BlockInsn { pub insn: Insn, pub max_ar: u8, /// EX141: a static transfer target whose first instruction straddles a fetch word
 pub straddle: bool, /// Backend entry: native byte offset
 pub off: u32 }

// The entry table is `emu_core::blocks`: `chain` is EX168 s6's "the first instruction needs no
// exact block-boundary state"; `aux` is unused here (0).
use emu_core::blocks::Entry;
const _: () = assert!(crate::jit::NONE == emu_core::blocks::NONE);
/// The entry table's index mask, for generated code (block linking, `jit::x64`).
#[cfg(all(target_arch = "x86_64", target_os = "linux"))]
pub(crate) const ENTRY_MASK: u32 = ENTRIES as u32 - 1;

const ENTRIES: usize = 1 << 17;
/// Instructions per block. At most 3 bytes each, so a block spans at most two version pages.
pub const MAX_LEN: usize = 32;
/// Arena size at which decoded entries are rebuilt. The arena never reallocates:
/// native code holds pointers into it.
const ARENA_MAX: usize = 1 << 20;
/// Native code cache size; flushed together with the blocks when full.
const CODE_SIZE: usize = 256 << 20;   // address space; pages are only committed as code is written

pub struct BlockCache {
    entries: Vec<Entry>,
    arena: Vec<BlockInsn>,
    /// EX140: `exec::static_extras` of every arena instruction, filled when its block is built.
    extras: Vec<u8>,
    /// A block cut short by the caller's budget or a timer deadline resumes here rather than
    /// spawning a new block at the cut point: (entry index, arena index, pc at that index).
    pub(crate) resume: (u32, u32, u32),
    /// A cut block whose entry a flush (or a snapshot's load) took away: (its first pc, the
    /// offset of the instruction to go on with, that instruction's pc). The next dispatch at that
    /// pc builds the block again from its start and goes on inside it, so the cut instruction is
    /// charged as in the uninterrupted block (`static_extras` resets its scoreboard at a block's
    /// start); a flush or a snapshot changes no timing. `(0, 0, 1)`: none.
    rebuild: (u32, u32, u32),
    pub builds: u64,
    pub flushes: u64,
    /// Flush every this many builds (0: only when full). A debugging aid: with a small number
    /// the code cache is written over again and again, which shows quickly anything that runs
    /// stale code (`M5EMU_JIT_FLUSH_EVERY`).
    pub flush_every: u64,
    /// native code for blocks, when the host supports it and `jit_enabled`
    code: Option<crate::jit::CodeCache>,
    pub jit_enabled: bool,
    /// How the native code in the cache charges the approximate timing model (`pricing_key`);
    /// the cache is flushed when that changes.
    code_priced: u8,
    /// The machine charges `timing_extra` and the bus's timing penalty to CCOUNT after every
    /// dispatch (`Core::set_approximate_cpi`), so linked blocks must count them against timers.
    pub dispatch_penalties: bool,
    /// Where compiled code was cut by the budget: (entry index, arena index), for the resume.
    #[cfg_attr(not(all(target_arch = "x86_64", target_os = "linux")), allow(dead_code))]
    pub(crate) cut_ei: u32,
    #[cfg_attr(not(all(target_arch = "x86_64", target_os = "linux")), allow(dead_code))]
    pub(crate) cut_k: u32,
    /// A machine observer requires one callback for each individual block execution.
    pub observed: bool,
    pub compiled: u64,
    /// Instructions retired through compiled blocks (including their interpreter helpers).
    pub jit_instructions: u64,
}

impl BlockCache {
    pub fn new() -> Self {
        let code = crate::jit::CodeCache::new(CODE_SIZE);
        BlockCache {
                     entries: vec![Entry::EMPTY; ENTRIES], arena: Vec::with_capacity(ARENA_MAX + MAX_LEN), extras: Vec::new(), resume: (0, 0, 1), rebuild: (0, 0, 1), builds: 0, flushes: 0, flush_every: emu_core::blocks::flush_every_from_env(),
                     code, jit_enabled: crate::jit::DEFAULT_ON, code_priced: 0, dispatch_penalties: false, cut_ei: 0, cut_k: 0, observed: false, compiled: 0, jit_instructions: 0 }
    }
    pub fn flush(&mut self) {
        if let Some(place) = self.cut_place() { self.rebuild = place; }
        for e in self.entries.iter_mut() { *e = Entry::EMPTY; }
        self.arena.clear(); self.extras.clear(); self.resume = (0, 0, 1);
        self.flushes += 1;
        if let Some(c) = &mut self.code { c.reset(); }
    }
    /// Where a block cut short goes on, as `rebuild` holds it, if one is.
    fn cut_place(&self) -> Option<(u32, u32, u32)> {
        let (rei, rk, rpc) = self.resume;
        if rpc == 1 { return (self.rebuild.2 != 1).then_some(self.rebuild); }
        let e = self.entries.get(rei as usize)?;
        (e.pc != 1 && rk >= e.start && rk < e.start + e.n as u32).then_some((e.pc, rk - e.start, rpc))
    }
    /// Bytes of native code currently in use.
    pub fn code_bytes(&self) -> usize { self.code.as_ref().map(|c| c.used()).unwrap_or(0) }
    pub fn jit_active(&self) -> bool { self.jit_enabled && self.code.is_some() }
    #[inline(always)]
    fn index(pc: u32) -> usize { emu_core::blocks::index(pc, ENTRIES - 1) }
    #[inline(always)]
    fn valid(e: &Entry, pv: &[u32]) -> bool { e.valid(pv) }
}

impl Default for BlockCache { fn default() -> Self { Self::new() } }
/// A clone of a CPU starts with an empty cache; compiled code is tied to the original's arena.
impl Clone for BlockCache { fn clone(&self) -> Self { let mut b = Self::new(); b.jit_enabled = self.jit_enabled; b.observed = self.observed; b.flush_every = self.flush_every; b } }

/// The instruction ends a block: control transfer, or a change to interrupt/timer/window state
/// that the per-block checks depend on.
pub(crate) fn ends_block(i: &Insn) -> bool {
    use Op::*;
    match i.op {
        Ill | IllN | Break | BreakN | Syscall | Simcall | Waiti | Rsil | Isync | Excw
        | J | Jx | Call0 | Call4 | Call8 | Call12 | Callx0 | Callx4 | Callx8 | Callx12
        | Ret | RetN | Retw | RetwN | Rotw | Rfe | Rfue | Rfde | Rfwo | Rfwu | Rfi | Rfme
        | Beqz | Bnez | Bltz | Bgez | BeqzN | BnezN | Beqi | Bnei | Blti | Bgei | Bltui | Bgeui
        | Bnone | Beq | Blt | Bltu | Ball | Bbc | Bbci | Bany | Bne | Bge | Bgeu | Bnall | Bbs | Bbsi | Bf | Bt
        | Loop | Loopnez | Loopgtz | Wsr | Xsr => true,
        _ => i.len == 0,
    }
}




/// The instruction must be the first of its block: it reads or writes state that is only exact
/// at a block boundary (`CCOUNT`, `CCOMPARE*`, `INTERRUPT`, `ICOUNT`).
pub(crate) fn must_start_block(i: &Insn) -> bool {
    // EX135: PS and INTENABLE change only through instructions that end a block (or a trap), so a
    // read of them is exact anywhere; a write ends its block and needs no boundary in front.
    matches!(i.op, Op::Rsr | Op::Wsr | Op::Xsr)
        && matches!(i.imm as u32, sr::CCOUNT | sr::INTERRUPT | sr::INTCLEAR | sr::ICOUNT | 240..=242)
}

/// Decode a block starting at `pc0` and register it. Only the first fetch can fault: a later
/// unmapped instruction simply ends the block and faults when it is reached as a block start.
fn build<B: Bus>(cpu: &mut Cpu, bus: &mut B, pc0: u32) -> Result<(u32, u32, u16), Trap> {
    match decode_block(cpu, bus, pc0) {
        Some(b) => Ok(b),
        None => Err(cpu.raise_mem(crate::state::exc::IFETCH_ERROR, pc0)),
    }
}

/// `build` without the exception: `None` when the first fetch faults, before anything changes
/// (review T1: speculative head recovery must not enter an exception for a PC it is not at).
fn decode_block<B: Bus>(cpu: &mut Cpu, bus: &mut B, pc0: u32) -> Option<(u32, u32, u16)> {
    let mut bytes = bus.fetch(pc0).ok()?;
    #[cfg(any(
        all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux")),
        all(target_arch = "x86_64", target_os = "linux")
    ))]
    let code_short = cpu.blocks.jit_active() && cpu.blocks.code.as_ref().unwrap().remaining() < crate::jit::MAX_BLOCK_CODE;
    #[cfg(not(any(
        all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux")),
        all(target_arch = "x86_64", target_os = "linux")
    )))]
    let code_short = false;
    let every = cpu.blocks.flush_every;
    if cpu.blocks.arena.len() + MAX_LEN > ARENA_MAX || code_short || (every != 0 && cpu.blocks.builds % every == every - 1) { cpu.blocks.flush(); }
    let start = cpu.blocks.arena.len() as u32;
    let (mut pc, mut n, mut last) = (pc0, 0u16, pc0);
    loop {
        let i = crate::decode::decode_for(cpu.lx6, pc, bytes);
        if n > 0 && (must_start_block(&i) || cpu.boundary_bloom & pc_bit(pc) != 0) { break; }
        cpu.blocks.arena.push(BlockInsn { insn: i, max_ar: max_ar(&i), straddle: cpu.price_control && crate::exec::static_target(&i).is_some_and(|t| crate::exec::straddles(bus, t)), off: 0 });
        n += 1; last = pc;
        pc = pc.wrapping_add(i.len as u32);
        if ends_block(&i) || n as usize == MAX_LEN { break; }
        match bus.fetch(pc) { Ok(b) => bytes = b, Err(_) => break }
    }
    cpu.blocks.extras.truncate(start as usize);
    if cpu.price_control {
        let extras = crate::exec::static_extras(cpu.blocks.arena[start as usize..].iter().map(|b| &b.insn));
        cpu.blocks.extras.extend(extras);
    } else {
        cpu.blocks.extras.resize(cpu.blocks.arena.len(), 0);
    }
    let last_byte = last.wrapping_add(cpu.blocks.arena[(start + n as u32 - 1) as usize].insn.len.max(1) as u32 - 1);
    let vidx0 = bus.code_page(pc0);
    let vidx1 = if last_byte >> 7 != pc0 >> 7 { bus.code_page(last_byte) } else { vidx0 };   // pages are >= 128 B
    // EX110: watch both pages before reading the versions this entry will compare against.
    bus.note_code_page(vidx0);
    if vidx1 != vidx0 { bus.note_code_page(vidx1); }
    let pv = bus.page_versions();
    let ver = [pv.get(vidx0 as usize).copied().unwrap_or(0), pv.get(vidx1 as usize).copied().unwrap_or(0)];
    // linked code checks the versions itself, so both must exist
    let versioned = (vidx0 as usize) < pv.len() && (vidx1 as usize) < pv.len();
    let ei = BlockCache::index(pc0);
    let mut code = crate::jit::NONE;
    let fast = bus.fast_mem().is_some();
    // Code that prices itself is compiled for one setting of `price_control` (see `run_block`).
    let key = pricing_key(cpu, bus);
    if crate::jit::PRICES && cpu.blocks.code_bytes() == 0 { cpu.blocks.code_priced = key; }
    if cpu.blocks.jit_active() && (!crate::jit::PRICES || cpu.blocks.code_priced == key) {
        let (fast, price, priced) = {
            // A priced run reaches the bus for every access the bus prices; a bus that does not
            // say which those are gets no inline memory accesses while pricing is on.
            let priced = match bus.priced_sources() { Some(p) => Some(p), None if !cpu.price_control => Some(0), None => None };
            (fast && priced.is_some(), cpu.price_control, priced.unwrap_or(0))
        };
        let b = &mut cpu.blocks;
        let (s, e) = (start as usize, start as usize + n as usize);
        #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
        let c = {
            let tags = if key & 2 != 0 { bus.mru_tags() } else { None };
            let literals = literals(&b.arena[s..e], pc0, bus, priced, tags);
            let link = crate::jit::Link { ei: ei as u32, start, vidx: [vidx0, vidx1], ver, extras: &b.extras[s..e], tags, literals };
            crate::jit::compile(b.code.as_mut().unwrap(), &mut b.arena[s..e], pc0, fast, price, priced, link)
        };
        #[cfg(not(all(target_arch = "x86_64", target_os = "linux")))]
        let c = crate::jit::compile(b.code.as_mut().unwrap(), &mut b.arena[s..e], pc0, fast, price, priced);
        if let Some(c) = c { code = c; b.compiled += 1; }
    }
    let chain = !must_start_block(&cpu.blocks.arena[start as usize].insn) && versioned;
    cpu.blocks.entries[ei] = Entry { pc: pc0, start, n, chain, aux: 0, vidx: [vidx0, vidx1], ver, code };
    cpu.blocks.builds += 1;
    Some((ei as u32, start, n))
}

/// Run a block (or a cut continuation) at `cpu.pc`, at most `budget` instructions.
/// Returns `(iterations, trap)` where iterations is what a loop over `step()` would have
/// consumed: executed instructions, plus one for a trap taken before an instruction ran.
pub fn run_block<B: Bus>(cpu: &mut Cpu, bus: &mut B, budget: u32) -> (u32, Option<Trap>) {
    emu_core::prof!(RUN_BLOCK);
    // Code that prices itself was compiled for one setting of `price_control`.
    if crate::jit::PRICES {
        let key = pricing_key(cpu, bus);
        if cpu.blocks.code_priced != key {
            if cpu.blocks.code_bytes() != 0 { cpu.blocks.flush(); }
            cpu.blocks.code_priced = key;
        }
    }
    let result = run_block_profiled(cpu, bus, budget);
    // Trap entry is independent of instruction retirement and profiling.
    if cpu.price_control && matches!(result.1, Some(Trap::Exception(_) | Trap::Interrupt(_))) { cpu.timing_extra += 6; }
    result
}

fn run_block_profiled<B: Bus>(cpu: &mut Cpu, bus: &mut B, budget: u32) -> (u32, Option<Trap>) {
    run_block_inner(cpu, bus, budget)
}

// Keep this boundary visible to a sampling profiler without adding per-block clocks.
fn run_block_inner<B: Bus>(cpu: &mut Cpu, bus: &mut B, budget: u32) -> (u32, Option<Trap>) {
    if cpu.check_interrupts_pending() != 0 { if let Some(t) = cpu.check_interrupts() { return (1, Some(t)); } }
    if cpu.waiting { cpu.advance_ccount(cpu.approximate_cpi); return (1, None); }
    let found = { emu_core::prof!(FIND_BLOCK); find_block(cpu, bus) };
    let (ei, k, end) = match found { Ok(b) => b, Err(t) => return (1, Some(t)) };
    cpu.blocks.resume.2 = 1;

    run_decoded(cpu, bus, budget, ei, k, end)
}

/// A store may bump a code-page version without changing this block's instructions.
/// Preserve its dependency history across a budget/step cut when the bytes still match.
/// Changed instructions still force decoding and compilation through the normal path.
fn refresh_priced_continuation<B: Bus>(cpu: &mut Cpu, bus: &mut B, ei: u32) {
    let e = &cpu.blocks.entries[ei as usize];
    if !cpu.price_control || e.pc == 1 || BlockCache::valid(e, bus.page_versions()) { return; }
    let mut pc = e.pc;
    for cached in &cpu.blocks.arena[e.start as usize..(e.start + e.n as u32) as usize] {
        let Ok(bytes) = bus.fetch(pc) else { return; };
        if crate::decode::decode_for(cpu.lx6, pc, bytes) != cached.insn { return; }
        pc = pc.wrapping_add(cached.insn.len as u32);
    }
    let indices = [bus.code_page(e.pc), bus.code_page(pc.wrapping_sub(1))];
    if indices != e.vidx { return; }
    let pv = bus.page_versions();
    cpu.blocks.entries[ei as usize].ver = indices.map(|i| pv.get(i as usize).copied().unwrap_or(0));
}

#[inline(always)]
fn find_block<B: Bus>(cpu: &mut Cpu, bus: &mut B) -> Result<(u32, u32, u32), Trap> {
    let pc = cpu.pc;
    Ok({
        let (rei, rk, rpc) = cpu.blocks.resume;
        // taken: a flush while building must not keep it (the caller resets it after us anyway)
        cpu.blocks.resume.2 = 1;
        let rebuild = std::mem::replace(&mut cpu.blocks.rebuild, (0, 0, 1));
        let resumed = if rpc == pc {
            refresh_priced_continuation(cpu, bus, rei);
            let e = &cpu.blocks.entries[rei as usize];
            (e.pc != 1 && BlockCache::valid(e, bus.page_versions()) && rk >= e.start && rk < e.start + e.n as u32)
                .then_some((rei, rk, e.start + e.n as u32))
        } else if rebuild.2 == pc { rebuilt(cpu, bus, rebuild) } else { None };
        if let Some(hit) = resumed { hit } else {
            let ei = BlockCache::index(pc);
            let e = &cpu.blocks.entries[ei];
            if e.pc == pc && BlockCache::valid(e, bus.page_versions()) { (ei as u32, e.start, e.start + e.n as u32) }
            else { let (ei, s, n) = build(cpu, bus, pc)?; (ei, s, s + n as u32) }
        }
    })
}

/// The block a flush or a snapshot took away while it was cut short (`BlockCache::rebuild`),
/// found or built again from its first pc: where to go on in it, when it still holds the
/// instruction at the cut's pc there.
fn rebuilt<B: Bus>(cpu: &mut Cpu, bus: &mut B, (pc0, offset, pc): (u32, u32, u32)) -> Option<(u32, u32, u32)> {
    let ei = BlockCache::index(pc0);
    let e = &cpu.blocks.entries[ei];
    let (ei, start, n) = if e.pc == pc0 && BlockCache::valid(e, bus.page_versions()) { (ei as u32, e.start, e.n as u32) }
        else { let (ei, start, n) = decode_block(cpu, bus, pc0)?; (ei, start, n as u32) };
    if offset >= n { return None; }
    let at = cpu.blocks.arena[start as usize..(start + offset) as usize].iter().fold(pc0, |a, b| a.wrapping_add(b.insn.len as u32));
    (at == pc).then_some((ei, start + offset, start + n))
}

/// For `#[snap(with = ...)]` on `Cpu::blocks`: decoded and compiled blocks are a cache, which a
/// snapshot does not hold, but where a block cut short goes on is state of the timing model;
/// the snapshot keeps that place and the loaded machine builds the block again there.
pub(crate) fn snap_blocks(b: &mut BlockCache, s: &mut emu_snap::Snapper) {
    let mut place = if s.loading() { (0, 0, 1) } else { b.cut_place().unwrap_or((0, 0, 1)) };
    emu_snap::Snap::snap(&mut place, s);
    if s.loading() { b.resume = (0, 0, 1); b.rebuild = place; }
}

/// Share decoded dependency prices and continuation state with single stepping.
/// The model intentionally resets scoreboards at decoded block boundaries, not budget cuts.
pub(crate) fn step_extra<B: Bus>(cpu: &mut Cpu, bus: &mut B, i: &Insn) -> u32 {
    let Ok((ei, k, end)) = find_block(cpu, bus) else { return 0; };
    cpu.blocks.resume = if k + 1 < end { (ei, k + 1, cpu.pc.wrapping_add(i.len as u32)) } else { (0, 0, 1) };
    cpu.blocks.extras[k as usize] as u32
}

use self::run_decoded_once as run_decoded;

type DecodedResult = (u32, Option<Trap>);


/// What linked code needs for this dispatch: the entry table and code cache, whether it may go
/// on into other blocks at all, and the cycle budget the machine's charge for penalties leaves
/// before a comparator matches. Going on is exact only when the machine would do nothing between
/// the blocks: no observer wants each one, the bus has nothing for it (`Bus::chain_allowed`), and,
/// when the machine charges penalties after each dispatch, they are known and one instruction
/// is one cycle.
#[cfg(all(target_arch = "x86_64", target_os = "linux"))]
fn chain_ctx<B: Bus>(cpu: &Cpu, bus: &mut B, fast: bool) -> crate::jit::ChainCtx {
    static ZERO: u32 = 0;
    let b = &cpu.blocks;
    let mut ok = fast && !b.observed && bus.chain_allowed();
    let (penalty, deadline) = if b.dispatch_penalties {
        let penalty = match bus.timing_penalty_view() {
            emu_core::bus::PenaltyView::At(p) => p,
            emu_core::bus::PenaltyView::Zero => &ZERO as *const u32,
            emu_core::bus::PenaltyView::Unknown => { ok = false; &ZERO as *const u32 }
        };
        if cpu.approximate_cpi != 1 { ok = false; }
        let d = cpu.ccompare.iter().map(|&c| c.wrapping_sub(cpu.ccount)).filter(|&d| d != 0).min().unwrap_or(u32::MAX);
        (penalty, d)
    } else { (&ZERO as *const u32, u32::MAX) };
    let code = b.code.as_ref().map_or(std::ptr::null(), |c| c.entry_point(0).wrapping_sub(crate::jit::CHAIN_ENTRY));
    let (tags, hits) = match bus.mru_tags() { Some(t) => (t.sets, t.hits), None => (std::ptr::null_mut(), std::ptr::null_mut()) };
    crate::jit::ChainCtx { entries: b.entries.as_ptr() as *const u8, code, penalty, ok: ok as u32, deadline, tags, hits }
}

/// The `l32r` literals of a block that compiled code may load from a host address directly: in
/// memory that maps where the block's code does, and, if the bus prices it, with a tag array
/// whose line the code can check.
#[cfg(all(target_arch = "x86_64", target_os = "linux"))]
fn literals<B: Bus>(ops: &[BlockInsn], pc0: u32, bus: &mut B, priced: u32, tags: Option<emu_core::bus::MruTags>) -> Vec<Option<crate::jit::Literal>> {
    let Some(code) = bus.tlb_entry(pc0) else { return Vec::new() };
    ops.iter().map(|b| {
        if b.insn.op != Op::L32r { return None; }
        let addr = b.insn.imm as u32;
        let e = bus.tlb_entry(addr)?;
        if e.src != code.src || addr < e.lo || e.hi - addr < 4 || e.base.is_null() { return None; }
        let host = e.base.wrapping_add((addr - e.lo) as usize) as u64;
        let line = if e.src < 32 && priced & (1 << e.src) != 0 {
            let t = tags?;
            let line = (e.off + (addr - e.lo)) >> t.line_shift;
            Some((((line & t.set_mask) * 8) as i32, (line + 1) | if e.src == t.psram_src { t.psram_bit } else { 0 }))
        } else { None };
        Some(crate::jit::Literal { host, line })
    }).collect()
}

/// What compiled code assumes about pricing: bit 0 `price_control`, bit 1 the bus's tag array
/// for inline cache hits (`Bus::mru_tags`).
#[inline(always)]
fn pricing_key<B: Bus>(cpu: &Cpu, bus: &mut B) -> u8 {
    cpu.price_control as u8 | (bus.mru_tags().is_some() as u8) << 1
}

/// Never run past a CCOMPARE match: the timer interrupt must land on the same instruction.
#[inline(always)]
fn timer_limit(cpu: &mut Cpu, mut limit: u32) -> u32 {
    for i in 0..3 {
        let d = cpu.ccompare[i].wrapping_sub(cpu.ccount);
        let d = if cpu.approximate_cpi == 1 { d } else { d.div_ceil(cpu.approximate_cpi) };
        if d != 0 && d < limit { limit = d; }
    }
    // event-s1: the nearest comparator bounds the others (div_ceil is monotonic), so one distance.
    limit
}



/// Account a compiled call's result: retired instructions, the refused device access, traps and
/// the continuation of a cut.
#[inline(always)]
#[allow(unused_variables)]
fn retire<B: Bus>(cpu: &mut Cpu, bus: &mut B, r: u32, ei: u32, k: u32, end: u32) -> (u32, Option<Trap>) {
    let (mut done, exit) = (r & 0xffff, (r >> 16) & 7);
    // EX133: the helper refused a device-register access; its instruction was counted
    // but did not run, and the pc still names it.
    if exit == crate::jit::CODE_TRAP && bus.deferred() { done -= 1; }

    {
        cpu.blocks.jit_instructions += done as u64;
        // The static extras (load-use, FP readiness) of every instruction that completed; the
        // code charged its taken branches, its fallbacks priced themselves. A trapping
        // instruction pays nothing, as in the block interpreter.
        // (compiled code that prices itself charges the static extras of each instruction it
        // completes, load-use and FP readiness, as the block interpreter does)
    }
    cpu.insn_count += done as u64;
    cpu.advance_ccount(done * cpu.approximate_cpi);
    match exit {
        crate::jit::CODE_TRAP => (done, cpu.jit_trap.take()),
        crate::jit::CODE_TRAP_PRE => (done + 1, cpu.jit_trap.take()),
        crate::jit::CODE_CUT => {
            // Linked code may stop in a later block than it entered; it says which.
            #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
            {
                let _ = (ei, k, end);
                let (cei, ck) = (cpu.blocks.cut_ei, cpu.blocks.cut_k);
                let e = &cpu.blocks.entries[cei as usize];
                if ck >= e.start && ck < e.start + e.n as u32 { cpu.blocks.resume = (cei, ck, cpu.pc); }
            }
            #[cfg(not(all(target_arch = "x86_64", target_os = "linux")))]
            if k + done < end { cpu.blocks.resume = (ei, k + done, cpu.pc); }
            (done, None)
        }
        _ => (done, None),
    }
}

/// One block (linked native code may run on into the blocks after it).
#[inline(always)]
fn run_decoded_once<B: Bus>(cpu: &mut Cpu, bus: &mut B, budget: u32, ei: u32, mut k: u32, end: u32) -> DecodedResult {
    // Linked code runs on past the block, within the budget and the timer bound.
    // (compiled code reports what it retired in 16 bits of its result word: `retire`)
    let limit = timer_limit(cpu, if crate::jit::LINKS { budget } else { (end - k).min(budget) }).min(0xffff);

    let code = cpu.blocks.entries[ei as usize].code;
    // Native code has no price collector or deferred-access guard. Keep its default
    // fast path, but execute opt-in pricing and deferred quanta in the interpreter.
    let observed_timing = cpu.price_control && (!crate::jit::PRICES || (cpu.icache_fill != 0 && !crate::jit::PRICES_FETCH));
    let native_deferred = bus.defer_armed();
    if !observed_timing && !native_deferred && code != crate::jit::NONE && cpu.blocks.jit_enabled && crate::jit::ready(cpu.blocks.code.as_ref().unwrap(), code, cpu.lend) {
        let entry = cpu.blocks.arena[k as usize].off;
        let fm = bus.fast_mem();
        let r = {
            // Copy the executable pointer, ending the cache borrow before borrowing Cpu.
            // Native execution needs no cache metadata while generated code is running.
            let target = cpu.blocks.code.as_ref().unwrap().entry_point(code);
            let helpers = crate::jit::Helpers::shared::<B>();
            // SAFETY: `code` and `entry` identify published code in this CPU's live cache.
            // Neither generated code nor its interpreter helpers reset or compile the cache.
            // The arena stays unmoved, and fallback helpers copy instructions before borrowing
            // Cpu. Helpers are static for B; `fm` describes this exclusive bus borrow.
            #[cfg(all(target_arch = "x86_64", target_os = "linux"))]
            {
                let chain = chain_ctx(cpu, bus, fm.is_some());
                emu_core::prof!(GENERATED);
                // SAFETY: as below; `chain` names this CPU's live entry table and code cache.
                unsafe { crate::jit::run(target, cpu, bus, helpers, limit, entry, fm, &chain) }
            }
            #[cfg(not(all(target_arch = "x86_64", target_os = "linux")))]
            unsafe { crate::jit::run(target, cpu, bus, helpers, limit, entry, fm) }
        };
        let (done, trap) = retire(cpu, bus, r, ei, k, end);
        return (done, trap);
    }

    let limit = limit.min(end - k);
    let (mut done, mut trap, mut pre, mut broke) = (0u32, None, false, false);
    while done < limit {
        let e = cpu.blocks.arena[k as usize];
        if let Some(t) = cpu.check_overflow(e.max_ar) { trap = Some(t); pre = true; break; }
        let at = cpu.pc;
        if crate::exec::defer_instruction(cpu, bus, &e.insn) { break; }
        bus.note_pc(at);
        if cpu.price_control && cpu.icache_fill != 0 {
            cpu.touch_fetch_lines(at, at.wrapping_add(e.insn.len.max(1) as u32 - 1));
        }
        let expected = at.wrapping_add(e.insn.len as u32);
        let r = exec_insn(cpu, bus, &e.insn);
        done += 1; k += 1;
        if cpu.price_control && r.is_ok() {
            let taken = crate::exec::control_taken(cpu, &e.insn);
            cpu.timing_extra += crate::exec::control_price(e.insn.op, taken) + cpu.blocks.extras[k as usize - 1] as u32
                + u32::from(taken && crate::exec::transfers(e.insn.op) && crate::exec::straddles(bus, cpu.pc));
        }
        if let Err(t) = r { trap = Some(t); break; }
        // a store into the block's own code ends it, so that what follows is fetched again as
        // the interpreter fetches every instruction
        if cpu.pc != expected || bus.block_break() || !BlockCache::valid(&cpu.blocks.entries[ei as usize], bus.page_versions()) { broke = true; break; }
    }
    cpu.insn_count += done as u64;
    cpu.advance_ccount(done * cpu.approximate_cpi);
    // cut short by the budget or a timer deadline while still inside the block: resume there
    if trap.is_none() && !broke && k < end { cpu.blocks.resume = (ei, k, cpu.pc); }
    (done + pre as u32, trap)
}

#[cfg(test)]
pub(crate) mod ownership_tests {
    use super::*;
    use crate::bus::{FastMem, TlbEntry, TLB_ENTRIES};
    use crate::{Fault, FlatRam};

    // Distinct Bus types with deliberately identical layout: the regression observes wrong
    // helper selection without relying on a layout mismatch or invalid memory access.
    #[repr(transparent)]
    struct TaggedBus<const VALUE: u32>(FlatRam);
    impl<const VALUE: u32> Bus for TaggedBus<VALUE> {
        fn note_code_page(&mut self, _vidx: u32) {} // All writes already update versions, or this bus has no decode cache.
        fn read8(&mut self, a: u32) -> Result<u8, Fault> { self.0.read8(a) }
        fn read16(&mut self, a: u32) -> Result<u16, Fault> { self.0.read16(a) }
        fn read32(&mut self, _: u32) -> Result<u32, Fault> { Ok(VALUE) }
        fn write8(&mut self, a: u32, v: u8) -> Result<(), Fault> { self.0.write8(a, v) }
        fn write16(&mut self, a: u32, v: u16) -> Result<(), Fault> { self.0.write16(a, v) }
        fn write32(&mut self, a: u32, v: u32) -> Result<(), Fault> { self.0.write32(a, v) }
        fn fetch(&mut self, pc: u32) -> Result<[u8; 4], Fault> { self.0.fetch(pc) }
        fn page_versions(&self) -> &[u32] { self.0.page_versions() }
        fn fast_mem(&mut self) -> Option<FastMem> {
            // Admit compiled loads but force their slow helper path.
            static TLB: [TlbEntry; TLB_ENTRIES] = [TlbEntry::EMPTY; TLB_ENTRIES];
            Some(FastMem { tlb: TLB.as_ptr(), page_ver: self.0.ver.as_mut_ptr() })
        }
    }
    fn bus<const VALUE: u32>() -> TaggedBus<VALUE> {
        let mut ram = FlatRam::new(0x4037_0000, 64);
        // l32i.n a3,a4,0; j self
        ram.mem[..5].copy_from_slice(&[0x38, 0x04, 0x06, 0xff, 0xff]);
        TaggedBus(ram)
    }

    #[cfg_attr(test, test)]
    pub(crate) fn compiled_helpers_follow_the_current_bus_type() {
        let mut cpu = Cpu::new(0);
        cpu.ps = 0;
        // native code is opt-in on some hosts (`jit::DEFAULT_ON`)
        cpu.blocks.jit_enabled = crate::jit::AVAILABLE;
        let mut first = bus::<11>();
        let mut second = bus::<22>();
        // one instruction at a time
        for _ in 0..40 {
            cpu.pc = first.0.base;
            assert_eq!(run_block(&mut cpu, &mut first, 1), (1, None));
            assert_eq!(cpu.get_ar(3), 11);
        }
        let compiled = cpu.blocks.jit_instructions;
        cpu.pc = second.0.base;
        assert_eq!(run_block(&mut cpu, &mut second, 1), (1, None));
        assert_eq!(cpu.get_ar(3), 22);
        if crate::jit::AVAILABLE {
            assert!(compiled > 0, "must exercise compiled helpers");
            assert_eq!(cpu.blocks.jit_instructions, compiled + 1);
        }
        // Repeated switches reuse the compiled block but must select each bus's helpers.
        for _ in 0..4 {
            cpu.pc = first.0.base;
            assert_eq!(run_block(&mut cpu, &mut first, 1), (1, None));
            assert_eq!(cpu.get_ar(3), 11);
            cpu.pc = second.0.base;
            assert_eq!(run_block(&mut cpu, &mut second, 1), (1, None));
            assert_eq!(cpu.get_ar(3), 22);
        }
        if crate::jit::AVAILABLE {
            assert_eq!(cpu.blocks.jit_instructions, compiled + 9);
            assert!(cpu.blocks.code.is_some(), "execution must restore cache ownership");
        }
        // Execution must restore cache ownership for subsequent invalidation and reuse.
        cpu.blocks.flush();
        cpu.pc = first.0.base;
        assert_eq!(run_block(&mut cpu, &mut first, 1), (1, None));
        assert_eq!(cpu.get_ar(3), 11);
    }
}
