//! Blocks: the core decodes a straight run of instructions once, remembers it in an entry table
//! (`emu_core::blocks`), and runs it again without fetching and decoding each instruction —
//! compiled to native code where a backend exists (`jit`), else interpreted from the decoded
//! arena (on other hosts, and for blocks the backend does not take). `Core::run` goes through
//! here; `--no-jit` (`Cpu::set_jit(false)`) keeps the single-step interpreter of `exec.rs`,
//! which is the oracle.
//!
//! What stays exactly as the single-step interpreter has it:
//! - **Dispatches** stop where `exec::run_steps` stops: after a trap, after an instruction that
//!   made the bus ask for the machine (`Bus::block_break`), at a pc the machine intercepts
//!   (`Cpu::boundary_bloom`), and when the budget is spent. A block never holds a boundary pc
//!   beyond its first instruction, and a dispatch that starts while the bus already asks for
//!   the machine runs one instruction.
//! - **Interrupts**: the interrupt input changes only between dispatches; what decides whether
//!   it is taken (`mstatus.MIE`, the CLIC level and threshold) changes only through CSR
//!   instructions, `mret` and traps, which end blocks. So the check runs before each block,
//!   and a waiting or interrupted core takes the single-step path.
//! - **Counters**: every instruction counts one cycle, as in the interpreter. Compiled code adds
//!   them after it returns (`emu_core::blocks`), so the counter CSRs start a block that linking
//!   never enters, and the block interpreter counts per instruction.
//! - **Hardware loops** (the P4's): while a loop counter is non-zero, blocks are interpreted,
//!   where `exec_insn` takes the loop back-edge; the instructions that arm a loop end blocks.
//! - **Self-modifying code**: a block is valid while the versions of the (at most two) pages it
//!   was decoded from hold. A store into the block's own pages ends it after the store, so the
//!   next instruction is fetched again, as the interpreter would.
//! - **The pc the bus sees** (`Bus::note_pc`; the C5 and C6 keep the last one as the "saved PC"
//!   a reset reports): helpers show it as the interpreter would, and compiled code records the
//!   last instruction it ran at each exit (`Cpu::last_pc`), which the core shows the bus when the
//!   code returns. Only `--debug pcs`, which counts every pc, needs `--no-jit`.
use crate::bus::Bus;
use crate::decode::{Insn, Op};
use crate::exec::{exec_insn, Trap};
use crate::state::{csr, Cpu};
use emu_core::blocks::{Entry, NONE};
use emu_core::core::pc_bit;

#[derive(Clone, Copy)]
pub struct BlockInsn {
    pub insn: Insn,
    /// the instruction's entry offset in the block's compiled code
    pub off: u32,
}

/// log2 of the entry table's size
pub(crate) const ENTRY_BITS: u32 = if cfg!(target_arch = "wasm32") { 15 } else { 17 };
const ENTRIES: usize = 1 << ENTRY_BITS;
/// Instructions per block: at most 128 bytes, so a block spans at most two 256-byte version pages.
pub const MAX_LEN: usize = 32;
/// Arena size at which decoded blocks are thrown away. The arena never reallocates: compiled
/// code holds pointers into it.
const ARENA_MAX: usize = if cfg!(target_arch = "wasm32") { 1 << 17 } else { 1 << 19 };   // 2.5 MB per core in the browser
/// Native code cache size (address space; pages are committed as code is written).
const CODE_SIZE: usize = 128 << 20;

pub struct BlockCache {
    entries: Vec<Entry>,
    /// Blocks pushed out of their slot by another block with the same index: the arena and the
    /// code cache only grow until a flush, so they can come back without being built again.
    victims: std::collections::HashMap<u32, Entry>,
    pub(crate) arena: Vec<BlockInsn>,
    /// A block cut short by the budget resumes here: (entry index, arena index, pc there).
    resume: (u32, u32, u32),
    /// Where compiled code was cut: (entry index, arena index), for the resume.
    pub(crate) cut_ei: u32,
    pub(crate) cut_k: u32,
    code: Option<crate::jit::CodeCache>,
    /// blocks on (`Core::set_jit`); they are compiled where the host has a backend and gives
    /// executable memory, interpreted from the arena otherwise
    pub jit_enabled: bool,
    /// the boundary bloom the blocks were built for
    bloom: u64,
    pub builds: u64,
    pub flushes: u64,
    /// Flush every this many builds (0: only when full); `M5EMU_JIT_FLUSH_EVERY`, as on Xtensa.
    pub flush_every: u64,
    pub compiled: u64,
    /// instructions retired through compiled code (including its interpreter helpers)
    pub jit_instructions: u64,
}

impl Default for BlockCache { fn default() -> Self { Self::new() } }

impl BlockCache {
    /// An empty cache; the tables and the code memory come with the first use (`ensure`).
    pub fn new() -> Self {
        BlockCache {
            entries: Vec::new(), victims: Default::default(), arena: Vec::new(), resume: (0, 0, 1), cut_ei: 0, cut_k: 0,
            code: None, jit_enabled: true, bloom: 0, builds: 0, flushes: 0, flush_every: emu_core::blocks::flush_every_from_env(), compiled: 0, jit_instructions: 0,
        }
    }
    /// Allocate the entry table, the arena and the code memory, once.
    fn ensure(&mut self) {
        if !self.entries.is_empty() { return; }
        self.entries = vec![Entry::EMPTY; ENTRIES];
        self.arena = Vec::with_capacity(ARENA_MAX + MAX_LEN);
        // a host that refuses executable memory interprets the blocks; so does a run with
        // M5EMU_INTERPRET_BLOCKS set, which tells a block bug from a code-generation bug
        if crate::jit::AVAILABLE && std::env::var_os("M5EMU_INTERPRET_BLOCKS").is_none() { self.code = crate::jit::CodeCache::new(CODE_SIZE); }
    }
    pub fn flush(&mut self) {
        if self.entries.is_empty() { return; }
        for e in self.entries.iter_mut() { *e = Entry::EMPTY; }
        self.victims.clear();
        self.arena.clear();
        self.resume = (0, 0, 1);
        self.flushes += 1;
        if let Some(c) = &mut self.code { c.reset(); }
    }
    /// Turn blocks on or off. The code cache is mapped on first use.
    pub fn set_enabled(&mut self, on: bool) {
        self.jit_enabled = on;
        if self.jit_enabled { self.ensure(); } else if !self.entries.is_empty() { self.flush(); }
    }
    /// Whether blocks are compiled: enabled, and the host gave executable memory.
    pub fn active(&self) -> bool { self.jit_enabled && self.code.is_some() }
    pub fn code_bytes(&self) -> usize { self.code.as_ref().map_or(0, |c| c.used()) }
    #[inline(always)]
    fn index(pc: u32) -> usize { emu_core::blocks::index_mul(pc, ENTRY_BITS) }
    /// Put `e` in slot `ei`; a different block there moves to the victims.
    fn place(&mut self, ei: usize, e: Entry) {
        let old = std::mem::replace(&mut self.entries[ei], e);
        if old.pc != 1 && old.pc != e.pc { self.victims.insert(old.pc, old); }
    }
    /// Forget where a cut block resumes (the pc may now mean something else).
    pub fn forget_resume(&mut self) { self.resume = (0, 0, 1); }
}

/// The instruction ends its block: an unconditional control transfer, anything that changes what
/// the dispatch checks before a block (interrupt admission, waiting, the hardware loops), or a
/// trap. A conditional branch does not: when it is taken the block is left there (a side exit),
/// as it is when any instruction leaves the next pc.
pub(crate) fn ends_block(i: &Insn) -> bool {
    use Op::*;
    matches!(i.op, Illegal | Jal | Jalr | Ecall | Ebreak | Mret | Wfi | FenceI
        | Csrrw | Csrrs | Csrrc | Csrrwi | Csrrsi | Csrrci | CmPopret | CmPopretz | CmJt | CmJalt
        | LpStarti | LpEndi | LpCount | LpCounti | LpSetup | LpSetupi)
}

/// The instruction reads or writes the cycle or instruction counters, which compiled code only
/// brings up to date when it returns: it is a block of its own (it starts one, and as a CSR
/// instruction it ends it), which is interpreted and which linking does not enter.
pub(crate) fn must_start_block(i: &Insn) -> bool {
    use csr::*;
    matches!(i.op, Op::Csrrw | Op::Csrrs | Op::Csrrc | Op::Csrrwi | Op::Csrrsi | Op::Csrrci)
        && matches!(i.imm as u32, MCYCLE | MCYCLEH | MINSTRET | MINSTRETH | CYCLE | CYCLEH | INSTRET | INSTRETH | MPCCR | PCCR_U)
}

/// The instruction may write memory (and so the block's own code).
#[inline(always)]
fn stores(op: Op) -> bool {
    use Op::*;
    matches!(op, Sb | Sh | Sw | Fsw | ScW | AmoSwapW | AmoAddW | AmoXorW | AmoAndW | AmoOrW | AmoMinW | AmoMaxW | AmoMinuW | AmoMaxuW | CmPush | Pie)
}

/// Decode the block at `pc0` and enter it in the table: `None` when its first fetch faults
/// (the single-step path then takes the fault).
fn build<B: Bus>(cpu: &mut Cpu, bus: &mut B, pc0: u32) -> Option<(u32, u32, u32)> {
    let mut bytes = bus.fetch(pc0).ok()?;
    let code_short = cpu.blocks.code.as_ref().is_some_and(|c| c.remaining() < crate::jit::MAX_BLOCK_CODE);
    let every = cpu.blocks.flush_every;
    if cpu.blocks.arena.len() + MAX_LEN > ARENA_MAX || code_short || (every != 0 && cpu.blocks.builds % every == every - 1) { cpu.blocks.flush(); }
    let c3 = cpu.misa == crate::state::MISA_RV32IMC;
    let b = &mut cpu.blocks;
    let start = b.arena.len() as u32;
    let (mut pc, mut n, mut last) = (pc0, 0u32, pc0);
    loop {
        let i = crate::exec::decode_core(c3, pc, bytes);
        if n > 0 && (must_start_block(&i) || b.bloom & pc_bit(pc) != 0) { break; }
        b.arena.push(BlockInsn { insn: i, off: 0 });
        n += 1; last = pc;
        pc = pc.wrapping_add(i.len as u32);
        if ends_block(&i) || n as usize == MAX_LEN { break; }
        match bus.fetch(pc) { Ok(x) => bytes = x, Err(_) => break }
    }
    let last_byte = last.wrapping_add(b.arena[(start + n - 1) as usize].insn.len as u32 - 1);
    let vidx0 = bus.code_page(pc0);
    let vidx1 = bus.code_page(last_byte);
    bus.note_code_page(vidx0);
    if vidx1 != vidx0 { bus.note_code_page(vidx1); }
    let pv = bus.page_versions();
    let ver = [pv.get(vidx0 as usize).copied().unwrap_or(0), pv.get(vidx1 as usize).copied().unwrap_or(0)];
    let ei = BlockCache::index(pc0);
    let mut code = NONE;
    // compiled code reaches memory and the page versions through the bus's TLB
    let fast = bus.fast_mem().is_some();
    let b = &mut cpu.blocks;
    // a counter CSR (the block's only instruction) reads the count of instructions including
    // itself, which compiled code would only add when it returns: the block interpreter runs it
    let counter = must_start_block(&b.arena[start as usize].insn);
    if let (true, false, Some(cc)) = (fast, counter, b.code.as_mut()) {
        let (s, e) = (start as usize, (start + n) as usize);
        let link = crate::jit::Link { ei: ei as u32, start, vidx: [vidx0, vidx1], ver };
        if let Some(c) = crate::jit::compile(cc, &mut b.arena[s..e], pc0, fast, link) { code = c; b.compiled += 1; }
    }
    let chain = !must_start_block(&b.arena[start as usize].insn);
    b.place(ei, Entry { pc: pc0, start, n: n as u16, chain, aux: 0, vidx: [vidx0, vidx1], ver, code });
    b.builds += 1;
    Some((ei as u32, start, start + n))
}

/// The block at `cpu.pc`: (entry index, arena index to start at, arena end).
#[inline(always)]
fn find_block<B: Bus>(cpu: &mut Cpu, bus: &mut B) -> Option<(u32, u32, u32)> {
    let pc = cpu.pc;
    let (rei, rk, rpc) = cpu.blocks.resume;
    if rpc == pc {
        cpu.blocks.resume.2 = 1;
        let e = &cpu.blocks.entries[rei as usize];
        if e.pc != 1 && e.valid(bus.page_versions()) && rk >= e.start && rk < e.start + e.n as u32 { return Some((rei, rk, e.start + e.n as u32)); }
    }
    let ei = BlockCache::index(pc);
    let e = &cpu.blocks.entries[ei];
    if e.pc == pc && e.valid(bus.page_versions()) { return Some((ei as u32, e.start, e.start + e.n as u32)); }
    if e.pc != pc {
        if let Some(v) = cpu.blocks.victims.remove(&pc) {
            if v.valid(bus.page_versions()) { cpu.blocks.place(ei, v); return Some((ei as u32, v.start, v.start + v.n as u32)); }
        }
    }
    build(cpu, bus, pc)
}

/// `Core::run` with blocks: up to `budget` iterations of what `exec::run_steps` would do, with
/// the same result.
pub fn run<B: Bus>(cpu: &mut Cpu, bus: &mut B, budget: u32) -> (u32, Option<Trap>) {
    emu_core::prof!(RUN_BLOCK);
    // a bus that cannot say when code changes gets no blocks
    if !cpu.blocks.jit_enabled || bus.page_versions().is_empty() { return crate::exec::run_steps(cpu, bus, budget); }
    cpu.blocks.ensure();
    // one instruction when the bus already wants the machine, as the interpreter stops after it
    if bus.block_break() { return crate::exec::run_steps(cpu, bus, budget.min(1)); }
    if cpu.blocks.bloom != cpu.boundary_bloom { cpu.blocks.flush(); cpu.blocks.bloom = cpu.boundary_bloom; }
    let mut done = 0u32;
    while done < budget {
        let admitted = cpu.irq.is_some_and(|l| cpu.level_admits(l));
        if cpu.waiting || (admitted && cpu.mie_enabled()) {
            if cpu.waiting && !admitted && cpu.boundary_bloom & pc_bit(cpu.pc) == 0 {
                // asleep until the next dispatch: the interpreter's idle steps, all at once
                let left = (budget - done) as u64;
                cpu.insn_count += left; cpu.cycle_count += left;
                return (budget, None);
            }
            // an interrupt, or the wake-up from WFI: the single-step path
            let (n, trap) = crate::exec::run_steps(cpu, bus, 1);
            done += n;
            if trap.is_some() || bus.block_break() || cpu.boundary_bloom & pc_bit(cpu.pc) != 0 { return (done, trap); }
            continue;
        }
        let found = { emu_core::prof!(FIND_BLOCK); find_block(cpu, bus) };
        let Some((ei, k, end)) = found else {
            // the fetch faults: the single-step path takes the exception
            let (n, trap) = crate::exec::run_steps(cpu, bus, 1);
            done += n;
            if trap.is_some() || bus.block_break() || cpu.boundary_bloom & pc_bit(cpu.pc) != 0 { return (done, trap); }
            continue;
        };
        let (n, trap) = run_decoded(cpu, bus, budget - done, ei, k, end);
        done += n;
        if trap.is_some() || bus.block_break() || cpu.boundary_bloom & pc_bit(cpu.pc) != 0 { return (done, trap); }
    }
    (done, None)
}

/// Run the block `ei` from arena index `k`, at most `limit` instructions: compiled when it can be,
/// else from the arena.
#[inline(always)]
fn run_decoded<B: Bus>(cpu: &mut Cpu, bus: &mut B, limit: u32, ei: u32, k: u32, end: u32) -> (u32, Option<Trap>) {
    let code = cpu.blocks.entries[ei as usize].code;
    // the hardware loops' back-edges are the interpreter's
    if code != NONE && (cpu.hwlp[0][2] | cpu.hwlp[1][2]) == 0 {
        // the result counts in 16 bits
        let limit = limit.min(0xffff);
        let entry = cpu.blocks.arena[k as usize].off;
        let fm = bus.fast_mem();
        let r = {
            let target = cpu.blocks.code.as_ref().unwrap().entry_point(code);
            let chain = chain_ctx(cpu, bus);
            emu_core::prof!(GENERATED);
            // SAFETY: `code` and `entry` name published code in this CPU's live cache, compiled
            // for this arena, which neither the code nor its helpers flush or move. The helpers
            // are those of `B`; `fm` describes this exclusive bus borrow, and `chain` this CPU's
            // entry table and code cache.
            unsafe { crate::jit::run(target, cpu, bus, crate::jit::Helpers::shared::<B>(), limit, entry, fm, &chain) }
        };
        // the interpreter shows the bus each instruction's pc (the chips' "saved pc" after a reset)
        bus.note_pc(cpu.last_pc);
        return retire(cpu, r);
    }
    interpret(cpu, bus, limit, ei, k, end)
}

fn chain_ctx<B: Bus>(cpu: &Cpu, bus: &mut B) -> crate::jit::ChainCtx {
    let b = &cpu.blocks;
    let code = b.code.as_ref().map_or(std::ptr::null(), |c| c.entry_point(0).wrapping_sub(crate::jit::CHAIN_ENTRY));
    crate::jit::ChainCtx { entries: b.entries.as_ptr() as *const u8, code, ok: bus.chain_allowed() as u32 }
}

/// Account a compiled call's result (`emu_core::blocks`): every instruction started counts a
/// cycle; a trapping one does not retire.
#[inline(always)]
fn retire(cpu: &mut Cpu, r: u32) -> (u32, Option<Trap>) {
    let (done, exit) = (r & 0xffff, r >> 16);
    cpu.blocks.jit_instructions += done as u64;
    cpu.insn_count += done as u64;
    cpu.cycle_count += done as u64;
    match exit {
        emu_core::blocks::EXIT_TRAP => { cpu.retired_count += done.saturating_sub(1) as u64; (done, cpu.jit_trap.take()) }
        emu_core::blocks::EXIT_CUT => {
            cpu.retired_count += done as u64;
            let (cei, ck) = (cpu.blocks.cut_ei, cpu.blocks.cut_k);
            let e = &cpu.blocks.entries[cei as usize];
            if ck >= e.start && ck < e.start + e.n as u32 { cpu.blocks.resume = (cei, ck, cpu.pc); }
            (done, None)
        }
        _ => { cpu.retired_count += done as u64; (done, None) }
    }
}

/// The block interpreter: `exec_insn` over the decoded arena, with the single-step
/// interpreter's accounting and stops.
fn interpret<B: Bus>(cpu: &mut Cpu, bus: &mut B, limit: u32, ei: u32, mut k: u32, end: u32) -> (u32, Option<Trap>) {
    let mut done = 0u32;
    while done < limit && k < end {
        let i = cpu.blocks.arena[k as usize].insn;
        let at = cpu.pc;
        bus.note_pc(at);
        cpu.insn_count += 1; cpu.cycle_count += 1;
        let r = exec_insn(cpu, bus, &i, at);
        done += 1; k += 1;
        if let Err(t) = r { return (done, Some(t)); }
        cpu.retired_count += 1;
        if cpu.pc != at.wrapping_add(i.len as u32) || bus.block_break() { return (done, None); }
        // a store into the block's own code: fetch what follows again
        if stores(i.op) && !cpu.blocks.entries[ei as usize].valid(bus.page_versions()) { return (done, None); }
    }
    if k < end { cpu.blocks.resume = (ei, k, cpu.pc); }
    (done, None)
}
