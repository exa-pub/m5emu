//! The x86-64 backend (Linux, System V ABI). It has the same contract as the AArch64 backend in
//! `mod.rs`: the same block boundaries and exit codes, interpreter fallbacks through
//! `Helpers::exec`, the same inline TLB probe, and the interpreter as the oracle. The one addition
//! is pricing. Under `price_control`, a taken branch adds its control price in its exit stub,
//! fallbacks price themselves like the block interpreter, and `block::retire` adds the static
//! extras of the instructions retired. Default timing therefore runs compiled too.
//!
//! Register plan (all callee-saved, so helpers may be called freely):
//!   rbx = &Cpu, r15 = &Bus, rbp = TLB entries, r12d = instructions left, r13d = windowbase*4,
//!   r14d = lend − block start (so the loop-end test compares with an immediate).
//! The frame holds the helper table at [rsp], the write-version counters at [rsp+8] and the
//! initial budget at [rsp+16]. Guest register `n` lives at `ar[(r13d + n) & 63]`.
use super::x64asm::{mem, mem_idx, Alu, Asm, Cond, Label, Mem, Reg, Shift, R10, R11, R12, R13, R14, R15, R8, R9, RAX, RBP, RBX, RCX, RDI, RDX, RSI, RSP};
use crate::block::BlockInsn;
use crate::bus::{Bus, FastMem, MruTags, TlbEntry, TLB_ENTRIES, TLB_INDEX_SHIFT, TLB_XOR_SHIFT, VPAGE_SHIFT};
use crate::decode::Op;
use crate::exec::{exec_insn, Trap};
use crate::state::{exc, ps, Cpu};
use std::ffi::{c_int, c_void};

pub const AVAILABLE: bool = true;
/// For the profiler (feature `profile`): each compiled block's code as (start, body, tail, end)
/// addresses and its instructions' (op, offset from the body), so that sampled instruction
/// pointers can be attributed.
#[cfg(feature = "profile")]
pub static LAYOUT: std::sync::Mutex<Vec<(usize, usize, usize, usize, Vec<(String, usize)>)>> = std::sync::Mutex::new(Vec::new());
/// Compiled code charges the approximate timing model itself.
pub const PRICES: bool = true;
/// ... including the shared instruction-fetch cache (`Cpu::touch_fetch_lines`).
pub const PRICES_FETCH: bool = true;
pub const NONE: u32 = u32::MAX;

// ------------------------------------------------------------------ executable memory
extern "C" {
    fn mmap(addr: *mut c_void, len: usize, prot: c_int, flags: c_int, fd: c_int, off: i64) -> *mut c_void;
    fn munmap(addr: *mut c_void, len: usize) -> c_int;
}

pub struct CodeCache { base: *mut u8, size: usize, used: usize }
// SAFETY: Moving the cache transfers ownership of its process-local mapping. Access to the
// mapping remains synchronized through the cache.
unsafe impl Send for CodeCache {}
// SAFETY: Shared access cannot mutate the mapping; code is written only through `&mut self`.
unsafe impl Sync for CodeCache {}

impl CodeCache {
    pub fn new(size: usize) -> Option<CodeCache> {
        // SAFETY: A null address lets the kernel choose the mapping; the arguments borrow no
        // memory, and failure is checked before the pointer is stored. PROT_READ|WRITE|EXEC,
        // MAP_PRIVATE|MAP_ANONYMOUS|MAP_NORESERVE: pages are committed only as code is written.
        let p = unsafe { mmap(std::ptr::null_mut(), size, 7, 0x02 | 0x20 | 0x4000, -1, 0) };
        if p as isize == -1 || p.is_null() { return None; }
        Some(CodeCache { base: p as *mut u8, size, used: 0 })
    }
    pub fn remaining(&self) -> usize { self.size - self.used }
    pub fn used(&self) -> usize { self.used }
    pub fn reset(&mut self) { self.used = 0; }
    /// Append machine code; returns its byte offset in the cache.
    fn write(&mut self, bytes: &[u8]) -> Option<u32> {
        // keep entry points 16-byte aligned
        let off = (self.used + 15) & !15;
        if off + bytes.len() > self.size { return None; }
        // SAFETY: The bounds check keeps the destination inside the owned mapping, the source is
        // a distinct slice, and the exclusive borrow prevents concurrent writes. x86 keeps
        // instruction fetch coherent with stores, so no cache maintenance is needed.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), self.base.add(off), bytes.len()); }
        self.used = off + bytes.len();
        Some(off as u32)
    }
    /// Copy the executable address without retaining a reference to this cache.
    pub fn entry_point(&self, off: u32) -> *const u8 { self.base.wrapping_add(off as usize) }
}
impl Drop for CodeCache {
    fn drop(&mut self) {
        // SAFETY: the mapping is owned by this cache and no code from it can run any more: running
        // code borrows the cache's owner exclusively.
        unsafe { munmap(self.base as *mut c_void, self.size); }
    }
}

// ------------------------------------------------------------------ helpers called from generated code
/// Function pointers the generated code calls; field order is the offset table below.
#[repr(C)]
pub struct Helpers { read8: *const (), read16: *const (), read32: *const (), write8: *const (), write16: *const (), write32: *const (), exec: *const (), raise_mem: *const (), overflow: *const (), pie: *const (), straddle: *const (), fetch: *const () }
const H_READ8: i32 = 0; const H_READ16: i32 = 8; const H_READ32: i32 = 16;
const H_WRITE8: i32 = 24; const H_WRITE16: i32 = 32; const H_WRITE32: i32 = 40;
const H_EXEC: i32 = 48; const H_RAISE_MEM: i32 = 56; const H_OVERFLOW: i32 = 64; const H_PIE: i32 = 72; const H_STRADDLE: i32 = 80; const H_FETCH: i32 = 88;

/// Loads return the value in the low word, bit 32 = fault, bit 33 = the bus wants the block to end,
/// bit 34 = the bus needs the machine before another block runs (`Bus::chain_allowed`).
macro_rules! read_helper {
    ($name:ident, $f:ident) => {
        extern "C" fn $name<B: Bus>(bus: *mut B, addr: u32, pc: u32) -> u64 {
            // SAFETY: Compiled blocks pass the exclusive bus pointer supplied to `run`, and the
            // helper returns before generated code resumes.
            let bus = unsafe { &mut *bus };
            emu_core::prof!(H_READ);
            bus.note_pc(pc);
            match bus.$f(addr) { Ok(v) => v as u64 | (bus.block_break() as u64) << 33 | (!bus.chain_allowed() as u64) << 34, Err(_) => 1 << 32 }
        }
    };
}
read_helper!(h_read8, read8);
read_helper!(h_read16, read16);
read_helper!(h_read32, read32);
/// Stores return bit 0 = fault, bit 1 = block must end, bit 2 = no chaining (as bit 34 of a load).
macro_rules! write_helper {
    ($name:ident, $f:ident, $t:ty) => {
        extern "C" fn $name<B: Bus>(bus: *mut B, addr: u32, v: u32, pc: u32) -> u32 {
            // SAFETY: as for the read helpers.
            let bus = unsafe { &mut *bus };
            emu_core::prof!(H_WRITE);
            bus.note_pc(pc);
            match bus.$f(addr, v as $t) { Ok(()) => (bus.block_break() as u32) << 1 | (!bus.chain_allowed() as u32) << 2, Err(_) => 1 }
        }
    };
}
write_helper!(h_write8, write8, u8);
write_helper!(h_write16, write16, u16);
write_helper!(h_write32, write32, u32);
/// Run one instruction through the interpreter, priced as the block interpreter prices it.
/// Bit 0 = trap (stored in `cpu.jit_trap`), bit 1 = block must end, bit 2 = no chaining.
extern "C" fn h_exec<B: Bus>(cpu: *mut Cpu, bus: *mut B, insn: *const BlockInsn, pc: u32) -> u32 {
    emu_core::prof!(H_EXEC);
    // SAFETY: The CPU and bus pointers are the exclusive pointers supplied to `run`, and the
    // instruction points into the stable block arena; it is copied before Cpu is borrowed.
    let i = unsafe { *insn };
    let (cpu, bus) = unsafe { (&mut *cpu, &mut *bus) };
    cpu.pc = pc;
    bus.note_pc(pc);
    match exec_insn(cpu, bus, &i.insn) {
        Ok(()) => {
            if cpu.price_control {
                let taken = crate::exec::control_taken(cpu, &i.insn);
                cpu.timing_extra += crate::exec::control_price(i.insn.op, taken)
                    + u32::from(taken && crate::exec::transfers(i.insn.op) && crate::exec::straddles(bus, cpu.pc));
            }
            (bus.block_break() as u32) << 1 | (!bus.chain_allowed() as u32) << 2
        }
        Err(t) => { cpu.jit_trap = Some(t); 1 }
    }
}
/// A PIE instruction straight into `pie::exec`; see the AArch64 backend. PIE has no control price.
extern "C" fn h_pie<B: Bus>(cpu: *mut Cpu, bus: *mut B, insn: *const BlockInsn, pc: u32) -> u32 {
    // SAFETY: as for h_exec.
    let i = unsafe { *insn };
    let (cpu, bus) = unsafe { (&mut *cpu, &mut *bus) };
    cpu.pc = pc;
    bus.note_pc(pc);
    match crate::pie::exec(cpu, bus, &i.insn) {
        Ok(()) => {
            let mut next = pc.wrapping_add(i.insn.len as u32);
            if next == cpu.lend && cpu.lcount != 0 { cpu.lcount = cpu.lcount.wrapping_sub(1); next = cpu.lbeg; }
            cpu.pc = next;
            (bus.block_break() as u32) << 1 | (!bus.chain_allowed() as u32) << 2
        }
        Err(t) => { cpu.jit_trap = Some(t); 1 }
    }
}
/// The alignment cycle of a taken transfer to a target known only at run time (`exec::straddles`).
extern "C" fn h_straddle<B: Bus>(bus: *mut B, target: u32) -> u32 {
    // SAFETY: as for the read helpers.
    let bus = unsafe { &mut *bus };
    emu_core::prof!(H_OTHER);
    u32::from(crate::exec::straddles(bus, target))
}
/// The instruction fetch of `lo..=hi` through the shared fetch cache, as the block interpreter
/// does it before each instruction (generated code skips the call when the memo test passes).
extern "C" fn h_fetch(cpu: *mut Cpu, lo: u32, hi: u32) {
    // SAFETY: the exclusive CPU pointer supplied to `run`.
    let cpu = unsafe { &mut *cpu };
    cpu.touch_fetch_lines(lo, hi);
}
extern "C" fn h_raise_mem(cpu: *mut Cpu, cause: u32, addr: u32, pc: u32) {
    // SAFETY: the exclusive CPU pointer supplied to `run`.
    let cpu = unsafe { &mut *cpu };
    cpu.pc = pc;
    let t = cpu.raise_mem(cause, addr);
    cpu.jit_trap = Some(t);
}
extern "C" fn h_overflow(cpu: *mut Cpu, max_ar: u32, pc: u32) -> u32 {
    // SAFETY: the exclusive CPU pointer supplied to `run`.
    let cpu = unsafe { &mut *cpu };
    cpu.pc = pc;
    match cpu.check_overflow(max_ar as u8) { Some(t) => { cpu.jit_trap = Some(t); 1 } None => 0 }
}

impl Helpers {
    pub const fn new<B: Bus>() -> Helpers {
        Helpers {
            read8: h_read8::<B> as *const (), read16: h_read16::<B> as *const (), read32: h_read32::<B> as *const (),
            write8: h_write8::<B> as *const (), write16: h_write16::<B> as *const (), write32: h_write32::<B> as *const (),
            exec: h_exec::<B> as *const (), raise_mem: h_raise_mem as *const (), overflow: h_overflow as *const (),
            pie: h_pie::<B> as *const (), straddle: h_straddle::<B> as *const (), fetch: h_fetch as *const (),
        }
    }
    /// The immutable table for this concrete Bus type.
    pub fn shared<B: Bus>() -> &'static Helpers { &const { Helpers::new::<B>() } }
}

const _: () = {
    assert!(std::mem::size_of::<Helpers>() == 96);
    assert!(std::mem::offset_of!(Helpers, read8) == H_READ8 as usize);
    assert!(std::mem::offset_of!(Helpers, read16) == H_READ16 as usize);
    assert!(std::mem::offset_of!(Helpers, read32) == H_READ32 as usize);
    assert!(std::mem::offset_of!(Helpers, write8) == H_WRITE8 as usize);
    assert!(std::mem::offset_of!(Helpers, write16) == H_WRITE16 as usize);
    assert!(std::mem::offset_of!(Helpers, write32) == H_WRITE32 as usize);
    assert!(std::mem::offset_of!(Helpers, exec) == H_EXEC as usize);
    assert!(std::mem::offset_of!(Helpers, raise_mem) == H_RAISE_MEM as usize);
    assert!(std::mem::offset_of!(Helpers, overflow) == H_OVERFLOW as usize);
    assert!(std::mem::offset_of!(Helpers, pie) == H_PIE as usize);
    assert!(std::mem::offset_of!(Helpers, straddle) == H_STRADDLE as usize);
    assert!(std::mem::offset_of!(Helpers, fetch) == H_FETCH as usize);
};

// ------------------------------------------------------------------ chaining
/// What generated code needs to go on into the next block without returning (block linking):
/// built by `block.rs` for each dispatch.
#[repr(C)]
pub struct ChainCtx {
    /// `BlockCache::entries`, and the code cache base minus `CHAIN_ENTRY`
    pub entries: *const u8, pub code: *const u8,
    /// the timing penalty the bus has collected (`Bus::timing_penalty_view`)
    pub penalty: *const u32,
    /// nonzero when this dispatch may run several blocks
    pub ok: u32,
    /// cycles from CCOUNT at dispatch start to the nearest comparator that the machine's charge
    /// for `timing_extra` and the penalty could reach (u32::MAX when it charges nothing)
    pub deadline: u32,
    /// the bus's tag array and hit counter (`Bus::mru_tags`) for code compiled with them
    pub tags: *mut u32, pub hits: *mut u64,
}
const CTX_ENTRIES: i32 = std::mem::offset_of!(ChainCtx, entries) as i32;
const CTX_CODE: i32 = std::mem::offset_of!(ChainCtx, code) as i32;
const CTX_PENALTY: i32 = std::mem::offset_of!(ChainCtx, penalty) as i32;
const CTX_OK: i32 = std::mem::offset_of!(ChainCtx, ok) as i32;
const CTX_DEADLINE: i32 = std::mem::offset_of!(ChainCtx, deadline) as i32;
const CTX_TAGS: i32 = std::mem::offset_of!(ChainCtx, tags) as i32;
const CTX_HITS: i32 = std::mem::offset_of!(ChainCtx, hits) as i32;
/// The chain entry of a block sits this many bytes before the entry `compile` returns.
pub const CHAIN_ENTRY: usize = 16;
/// What compiled code needs to know of the block cache it lives in.
pub struct Link<'a> { pub ei: u32, pub start: u32, pub vidx: [u32; 2], pub ver: [u32; 2], pub extras: &'a [u8], pub tags: Option<MruTags>,
    /// per instruction: an `l32r` literal resolved while compiling (see `Literal`)
    pub literals: Vec<Option<Literal>> }
/// The literal of an `l32r`, in memory that maps where the block's own code does: a remap of one
/// moves the page versions of the other, so the block is built again. `line` is the
/// (byte offset of the set in the tag array, tag) its priced access must hit.
#[derive(Clone, Copy)]
pub struct Literal { pub host: u64, pub line: Option<(i32, u32)> }

// ------------------------------------------------------------------ the compiler
const OFF_PC: i32 = std::mem::offset_of!(Cpu, pc) as i32;
const OFF_AR: i32 = std::mem::offset_of!(Cpu, ar) as i32;
const OFF_WB: i32 = std::mem::offset_of!(Cpu, windowbase) as i32;
const OFF_WS: i32 = std::mem::offset_of!(Cpu, windowstart) as i32;
const OFF_SAR: i32 = std::mem::offset_of!(Cpu, sar) as i32;
const OFF_LBEG: i32 = std::mem::offset_of!(Cpu, lbeg) as i32;
const OFF_LEND: i32 = std::mem::offset_of!(Cpu, lend) as i32;
const OFF_LCOUNT: i32 = std::mem::offset_of!(Cpu, lcount) as i32;
const OFF_BR: i32 = std::mem::offset_of!(Cpu, br) as i32;
const OFF_EXTRA: i32 = std::mem::offset_of!(Cpu, timing_extra) as i32;
const OFF_PS: i32 = std::mem::offset_of!(Cpu, ps) as i32;
const OFF_CPENABLE: i32 = std::mem::offset_of!(Cpu, cpenable) as i32;
const OFF_FR: i32 = std::mem::offset_of!(Cpu, fr) as i32;
const OFF_MEMO_LINE: i32 = (std::mem::offset_of!(Cpu, fetch_memo) + std::mem::offset_of!((u32, u64), 0)) as i32;
const OFF_MEMO_VER: i32 = (std::mem::offset_of!(Cpu, fetch_memo) + std::mem::offset_of!((u32, u64), 1)) as i32;
const OFF_FETCH_VER: i32 = std::mem::offset_of!(Cpu, fetch_version_addr) as i32;
const OFF_BLOOM: i32 = std::mem::offset_of!(Cpu, boundary_bloom) as i32;
const OFF_CUT_EI: i32 = std::mem::offset_of!(Cpu, blocks.cut_ei) as i32;
const OFF_CUT_K: i32 = std::mem::offset_of!(Cpu, blocks.cut_k) as i32;

const TLB_LO: i32 = std::mem::offset_of!(TlbEntry, lo) as i32;
const TLB_HI: i32 = std::mem::offset_of!(TlbEntry, hi) as i32;
const TLB_BASE: i32 = std::mem::offset_of!(TlbEntry, base) as i32;
const TLB_VBASE: i32 = std::mem::offset_of!(TlbEntry, vbase) as i32;
const TLB_WRITABLE: i32 = std::mem::offset_of!(TlbEntry, writable) as i32;
const TLB_SRC: i32 = std::mem::offset_of!(TlbEntry, src) as i32;
const TLB_OFF: i32 = std::mem::offset_of!(TlbEntry, off) as i32;
const TLB_SHIFT: u8 = std::mem::size_of::<TlbEntry>().trailing_zeros() as u8;
const _: () = {
    assert!(std::mem::size_of::<TlbEntry>().is_power_of_two());
    assert!(TLB_ENTRIES.is_power_of_two());
    assert!(VPAGE_SHIFT <= 12);
};

const CPU: Reg = RBX; const BUS: Reg = R15; const TLB: Reg = RBP; const LEFT: Reg = R12; const WB4: Reg = R13; const LOFF: Reg = R14;
/// The index scratch register of guest-register accesses; nothing else may hold a value across one.
const IDX: Reg = R11;
/// "the bus wants the block to end", set by every memory access and fallback
const FLAG: Reg = R10;
const FRAME: i32 = 40; const F_HELP: i32 = 0; const F_PVER: i32 = 8; const F_BUDGET: i32 = 16; const F_NOCHAIN: i32 = 20;
const F_SCRATCH: i32 = 24; const F_CTX: i32 = 32;
/// The seventh and eighth arguments (write versions, chaining), above the six saved registers
/// and the return address.
const ARG7: i32 = FRAME + 6 * 8 + 8; const ARG8: i32 = ARG7 + 8;
const EXIT_END: u32 = 0; const EXIT_LEFT: u32 = 1; const EXIT_TRAP: u32 = 2; const EXIT_CUT: u32 = 3; const EXIT_TRAP_PRE: u32 = 4;
/// Most code one block can need, with slack; the cache is flushed when less than this is free.
pub const MAX_BLOCK_CODE: usize = 32 * 1024;

type Stub<'a> = Box<dyn FnOnce(&mut Asm) + 'a>;

struct Gen<'a> {
    a: Asm,
    exit_trap: Label, exit_trap_pre: Label, exit_left: Label,
    /// shared tails: eax holds the pc to store, then leave with EXIT_CUT / EXIT_LEFT, or go on
    /// into the block at that pc (`chain_eax`)
    cut_eax: Label, left_eax: Label, chain_eax: Label,
    pc0: u32,
    stubs: Vec<Stub<'a>>,
}

/// After a helper whose result is in eax/rax: if bit `bit` says the bus needs the machine, no block
/// may follow in this dispatch.
fn nochain_bit(a: &mut Asm, bit: u8) {
    let ok = a.label();
    a.bt_imm_x(RAX, bit); a.jcc(Cond::Ae, ok);
    a.store_imm(mem(RSP, F_NOCHAIN), 1);
    a.bind(ok);
}

impl<'a> Gen<'a> {
    fn ar() -> Mem { mem_idx(CPU, IDX, 4, OFF_AR) }
    fn idx(&mut self, n: u8) { self.a.lea(IDX, mem(WB4, n as i32)); self.a.alu_imm(Alu::And, IDX, 63); }
    fn ld_ar(&mut self, dst: Reg, n: u8) { self.idx(n); self.a.load(dst, Self::ar()); }
    fn st_ar(&mut self, n: u8, src: Reg) { debug_assert!(src != IDX); self.idx(n); self.a.store(Self::ar(), src); }
    fn call(&mut self, h: i32) { self.a.load_x(RAX, mem(RSP, F_HELP)); self.a.call_mem(mem(RAX, h)); }
    /// Out-of-line stub for a taken transfer to `pc`, adding `price` cycles: on into that block
    /// if it may be chained, else leave with EXIT_LEFT.
    fn left_stub(&mut self, pc: u32, price: u32) -> Label {
        let l = self.a.label();
        let tail = self.chain_eax;
        self.stubs.push(Box::new(move |a: &mut Asm| {
            a.bind(l);
            if price != 0 { a.alu_mem_imm(Alu::Add, mem(CPU, OFF_EXTRA), price as i32); }
            a.mov_imm(RAX, pc); a.jmp(tail);
        }));
        l
    }
    /// Leave at `pc` with EXIT_LEFT whatever comes next (the bus asked the block to end).
    fn left_nochain(&mut self, pc: u32, price: u32) -> Label {
        let l = self.a.label();
        let tail = self.left_eax;
        self.stubs.push(Box::new(move |a: &mut Asm| {
            a.bind(l);
            if price != 0 { a.alu_mem_imm(Alu::Add, mem(CPU, OFF_EXTRA), price as i32); }
            a.mov_imm(RAX, pc); a.jmp(tail);
        }));
        l
    }
    /// Out of line: the instruction through the interpreter (for the cases the inline code does
    /// not handle: a disabled coprocessor, an illegal window state, an exception), then back to
    /// `back`, exactly as the inline fallback continues. `insn` stays valid while the code can run.
    fn fallback_stub(&mut self, insn: *const BlockInsn, pc: u32, next: u32, back: Label, extra: u32) -> Label {
        let l = self.a.label();
        let (tr, el, pc0) = (self.exit_trap, self.exit_left, self.pc0);
        self.stubs.push(Box::new(move |a: &mut Asm| {
            a.bind(l);
            a.mov_x(RDI, CPU); a.mov_x(RSI, BUS); a.mov_imm64(RDX, insn as u64); a.mov_imm(RCX, pc);
            a.load_x(RAX, mem(RSP, F_HELP)); a.call_mem(mem(RAX, H_EXEC));
            a.test_imm(RAX, 1); a.jcc(Cond::Ne, tr);
            nochain_bit(a, 2);
            if extra != 0 { a.alu_mem_imm(Alu::Add, mem(CPU, OFF_EXTRA), extra as i32); }
            a.mov(FLAG, RAX); a.shift_imm(Shift::Shr, FLAG, 1); a.alu_imm(Alu::And, FLAG, 1);
            a.load(WB4, mem(CPU, OFF_WB)); a.shift_imm(Shift::Shl, WB4, 2);
            a.load(LOFF, mem(CPU, OFF_LEND)); a.alu_imm(Alu::Sub, LOFF, pc0 as i32);
            a.alu_mem_imm(Alu::Cmp, mem(CPU, OFF_PC), next as i32); a.jcc(Cond::Ne, el);
            a.test(FLAG, FLAG); a.jcc(Cond::Ne, el);
            a.jmp(back);
        }));
        l
    }
    /// Leave through a taken transfer to the target in ESI, adding `price` and, when pricing, the
    /// alignment cycle of that target.
    fn left_dynamic(&mut self, price: u32, priced: bool) {
        if priced {
            let skip = self.a.label();
            self.a.alu_mem_imm(Alu::Add, mem(CPU, OFF_EXTRA), price as i32);
            self.a.mov(RAX, RSI); self.a.alu_imm(Alu::And, RAX, 3); self.a.alu_imm(Alu::Cmp, RAX, 2); self.a.jcc(Cond::B, skip);
            self.a.store(mem(RSP, F_SCRATCH), RSI);
            self.a.mov_x(RDI, BUS);
            self.a.load_x(RAX, mem(RSP, F_HELP)); self.a.call_mem(mem(RAX, H_STRADDLE));
            self.a.load(RCX, mem(CPU, OFF_EXTRA)); self.a.alu(Alu::Add, RCX, RAX); self.a.store(mem(CPU, OFF_EXTRA), RCX);
            self.a.load(RSI, mem(RSP, F_SCRATCH));
            self.a.bind(skip);
        }
        self.a.mov(RAX, RSI); let l = self.chain_eax; self.a.jmp(l);
    }
    /// Cut by the budget before the instruction at arena index `k`, which a later dispatch resumes.
    fn cut_stub(&mut self, pc: u32, k: u32) -> Label {
        let l = self.a.label();
        let tail = self.cut_eax;
        self.stubs.push(Box::new(move |a: &mut Asm| { a.bind(l); a.store_imm(mem(CPU, OFF_CUT_K), k); a.mov_imm(RAX, pc); a.jmp(tail); }));
        l
    }
    fn reload_after_helper(&mut self) {
        self.a.load(WB4, mem(CPU, OFF_WB)); self.a.shift_imm(Shift::Shl, WB4, 2);
        self.a.load(LOFF, mem(CPU, OFF_LEND)); self.a.alu_imm(Alu::Sub, LOFF, self.pc0 as i32);
    }
    /// Probe the TLB for `size` bytes at esi. On a hit: rax = &entry, r9 = host base of the
    /// entry, r8 = offset of the access within it. Otherwise jumps to `slow`. Keeps esi and edx.
    /// A store must also find the mapping writable and its version bump on one page. An access
    /// the bus prices (`priced`) is taken inline only as a hit in the most recent way of `tags`,
    /// which it then counts, exactly as the bus would.
    fn tlb_probe(&mut self, size: u32, priced: u32, tags: Option<MruTags>, write: bool, slow: Label) {
        let a = &mut self.a;
        a.mov(RAX, RSI); a.shift_imm(Shift::Shr, RAX, TLB_INDEX_SHIFT as u8);
        a.mov(RCX, RSI); a.shift_imm(Shift::Shr, RCX, TLB_XOR_SHIFT as u8);
        a.alu(Alu::Xor, RAX, RCX); a.alu_imm(Alu::And, RAX, TLB_ENTRIES as i32 - 1);
        a.shift_imm(Shift::Shl, RAX, TLB_SHIFT); a.alu_x(Alu::Add, RAX, TLB);
        a.alu_load(Alu::Cmp, RSI, mem(RAX, TLB_LO)); a.jcc(Cond::B, slow);
        a.load(R8, mem(RAX, TLB_HI)); a.alu(Alu::Cmp, RSI, R8); a.jcc(Cond::Ae, slow);
        // subtract only after ordering the endpoints: addr + size could wrap at 4 GiB
        a.alu(Alu::Sub, R8, RSI); a.alu_imm(Alu::Cmp, R8, size as i32); a.jcc(Cond::B, slow);
        a.mov(R8, RSI); a.alu_load(Alu::Sub, R8, mem(RAX, TLB_LO));
        if write {
            a.cmp16_mem_imm(mem(RAX, TLB_WRITABLE), 0); a.jcc(Cond::E, slow);
            // stay on the fast path only when the write-version bump touches one page and not
            // its first three bytes (an instruction may straddle into it)
            let page = (1u32 << VPAGE_SHIFT) - 1;
            a.mov(RCX, R8); a.alu_imm(Alu::And, RCX, page as i32); a.alu_imm(Alu::Sub, RCX, emu_core::bus::PREV_PAGE_BYTES as i32);
            a.alu_imm(Alu::Cmp, RCX, (page + 1 - emu_core::bus::PREV_PAGE_BYTES - size) as i32); a.jcc(Cond::A, slow);
        }
        if priced != 0 {
            // the bus prices CPU accesses to these sources (the flash/PSRAM cache model)
            a.load(RCX, mem(RAX, TLB_SRC)); a.alu_imm(Alu::Cmp, RCX, 31); a.jcc(Cond::A, slow);
            a.mov_imm(R9, priced); a.bt(R9, RCX);
            match tags {
                None => a.jcc(Cond::B, slow),
                Some(t) => {
                    let plain = a.label();
                    a.jcc(Cond::Ae, plain);
                    // line and tag of the access in the backing memory
                    a.mov(R9, R8); a.alu_load(Alu::Add, R9, mem(RAX, TLB_OFF)); a.shift_imm(Shift::Shr, R9, t.line_shift as u8);
                    a.lea(R10, mem(R9, 1));
                    let (t1, t2) = (a.label(), a.label());
                    a.alu_imm(Alu::Cmp, RCX, t.psram_src as i32); a.jcc(Cond::Ne, t1); a.alu_imm(Alu::Or, R10, t.psram_bit as i32); a.bind(t1);
                    a.alu_imm(Alu::And, R9, t.set_mask as i32);
                    a.load_x(R11, mem(RSP, F_CTX)); a.load_x(R11, mem(R11, CTX_TAGS)); a.lea_x(R11, mem_idx(R11, R9, 8, 0));
                    a.load(R9, mem(R11, 0)); a.alu_imm(Alu::And, R9, 0x7fff_ffff); a.alu(Alu::Cmp, R9, R10); a.jcc(Cond::Ne, slow);
                    if write { a.alu_imm(Alu::Cmp, RCX, t.psram_src as i32); a.jcc(Cond::Ne, t2); a.alu_mem_imm(Alu::Or, mem(R11, 0), i32::MIN); a.bind(t2); }
                    a.load_x(R11, mem(RSP, F_CTX)); a.load_x(R11, mem(R11, CTX_HITS)); a.alu_mem_imm_x(Alu::Add, mem(R11, 0), 1);
                    a.bind(plain);
                }
            }
        }
        a.load_x(R9, mem(RAX, TLB_BASE));
    }
}

/// Compile one block. Fills `insns[i].off` with each instruction's byte offset from the body
/// start (the entry-point argument of `run`) and returns the code's offset in the cache.
/// `price`: emit the control prices of taken branches; `priced`: TLB sources the bus prices,
/// whose accesses must go through the helpers.
pub fn compile(cc: &mut CodeCache, insns: &mut [BlockInsn], pc0: u32, fast: bool, price: bool, priced: u32, link: Link) -> Option<u32> {
    if cc.remaining() < MAX_BLOCK_CODE { return None; }
    let mut a = Asm::new();
    let (exit, exit_trap, exit_trap_pre, exit_left) = (a.label(), a.label(), a.label(), a.label());
    let (body, chain_prep) = (a.label(), a.label());
    // the chain entry, CHAIN_ENTRY bytes before the ordinary one
    a.jmp(chain_prep);
    while a.here() < CHAIN_ENTRY { a.nop(); }
    // prologue
    for r in [RBP, RBX, R12, R13, R14, R15] { a.push(r); }
    a.alu_imm_x(Alu::Sub, RSP, FRAME);
    a.mov_x(CPU, RDI); a.mov_x(BUS, RSI); a.store_x(mem(RSP, F_HELP), RDX);
    a.mov(LEFT, RCX); a.store(mem(RSP, F_BUDGET), RCX);
    a.mov_x(TLB, R9); a.load_x(RAX, mem(RSP, ARG7)); a.store_x(mem(RSP, F_PVER), RAX);
    a.load_x(RAX, mem(RSP, ARG8)); a.store_x(mem(RSP, F_CTX), RAX); a.store_imm(mem(RSP, F_NOCHAIN), 0);
    let (cut_eax, left_eax, chain_eax) = (a.label(), a.label(), a.label());
    let mut g = Gen { a, exit_trap, exit_trap_pre, exit_left, cut_eax, left_eax, chain_eax, pc0, stubs: Vec::new() };
    g.reload_after_helper();
    g.a.mov(R8, R8);                                  // zero-extend the entry offset
    g.a.lea_rip(RAX, body); g.a.alu_x(Alu::Add, RAX, R8); g.a.jmp_reg(RAX);
    g.a.bind(body);
    let body_at = g.a.here();
    // windows already verified free within this block (reset when a helper may have rotated them)
    let mut checked_w: u32 = 0;
    let taken_price = |i: &BlockInsn| if price { crate::exec::control_price(i.insn.op, true) + u32::from(i.straddle) } else { 0 };

    let mut pc = pc0;
    let count = insns.len();
    let mut last_fallback = false;
    for (idx, block_insn) in insns.iter_mut().enumerate() {
        let i = block_insn.insn;
        let max_ar = block_insn.max_ar;
        let next = pc.wrapping_add(i.len as u32);
        block_insn.off = (g.a.here() - body_at) as u32;
        // budget: cut before this instruction if none left
        let cut = g.cut_stub(pc, link.start + idx as u32);
        // what the instruction waits beyond its cycle (load-use, FP results), charged when it completes
        let extra = if price { link.extras.get(idx).copied().unwrap_or(0) as u32 } else { 0 };
        let mut extra_done = false;
        g.a.test(LEFT, LEFT); g.a.jcc(Cond::E, cut);
        // window overflow pre-check (exact decision in the helper); windowstart cannot change
        // between two instructions of a block unless a helper ran
        if max_ar >= 4 && (max_ar / 4) as u32 > checked_w {
            let w = (max_ar / 4) as u32;
            checked_w = w;
            let (ovf, back) = (g.a.label(), g.a.label());
            g.a.load(RAX, mem(CPU, OFF_WS)); g.a.mov(RCX, RAX); g.a.shift_imm(Shift::Shl, RCX, 16); g.a.alu(Alu::Or, RAX, RCX);
            g.a.mov(RCX, WB4); g.a.shift_imm(Shift::Shr, RCX, 2); g.a.alu_imm(Alu::Add, RCX, 1);
            g.a.shift_cl(Shift::Shr, RAX); g.a.test_imm(RAX, (1 << w) - 1); g.a.jcc(Cond::Ne, ovf);
            g.a.bind(back);
            let (tp, mar) = (g.exit_trap_pre, max_ar as u32);
            g.stubs.push(Box::new(move |a: &mut Asm| {
                a.bind(ovf); a.mov_x(RDI, CPU); a.mov_imm(RSI, mar); a.mov_imm(RDX, pc);
                a.load_x(RAX, mem(RSP, F_HELP)); a.call_mem(mem(RAX, H_OVERFLOW)); a.test(RAX, RAX); a.jcc(Cond::Ne, tp); a.jmp(back);
            }));
        }
        // the fetch through the shared ICache (`Cpu::touch_fetch_lines`), where the interpreter
        // does it: after the overflow check, before the instruction. Inline is the memo test
        // that lets the interpreter return early; anything else is the helper.
        if price && (0x4200_0000..0x4400_0000).contains(&pc) {
            let last = pc.wrapping_add(i.len.max(1) as u32 - 1);
            let (slow, back) = (g.a.label(), g.a.label());
            if (pc ^ last) >> 4 == 0 {
                g.a.alu_mem_imm(Alu::Cmp, mem(CPU, OFF_MEMO_LINE), ((pc >> 4) + 1) as i32); g.a.jcc(Cond::Ne, slow);
                g.a.load_x(RAX, mem(CPU, OFF_FETCH_VER)); g.a.load_x(RAX, mem(RAX, 0));
                g.a.load_x(RCX, mem(CPU, OFF_MEMO_VER)); g.a.alu_x(Alu::Cmp, RAX, RCX); g.a.jcc(Cond::Ne, slow);
            } else {
                g.a.jmp(slow);
            }
            g.a.bind(back);
            g.stubs.push(Box::new(move |a: &mut Asm| {
                a.bind(slow); a.mov_x(RDI, CPU); a.mov_imm(RSI, pc); a.mov_imm(RDX, last);
                a.load_x(RAX, mem(RSP, F_HELP)); a.call_mem(mem(RAX, H_FETCH)); a.jmp(back);
            }));
        }
        g.a.alu_imm(Alu::Sub, LEFT, 1);

        let (r, s, t, imm, imm2) = (i.r, i.s, i.t, i.imm, i.imm2);
        let immu = imm as u32;
        // the end of this instruction's code, where an out-of-line fallback continues
        let after = g.a.label();
        let fr = |n: u8| mem(CPU, OFF_FR + 4 * (n as i32 & 15));
        // whether FLAG holds "the bus wants the block to end" after this instruction
        let mut flag = false;
        // false for unconditional transfers and fallbacks (they handle the pc themselves)
        let mut fell_through = true;
        use Op::*;
        match i.op {
            Nop | NopN | Isync | Rsync | Esync | Dsync | Excw | Memw | Extw
            | Dpfr | Dpfw | Dpfro | Dpfwo | Dhwb | Dhwbi | Dhi | Dii | Ipf | Ihi | Iii | Ipfl | Ihu | Iiu | Dpfl | Dhu | Diu => {}
            Movi => { g.a.mov_imm(RAX, immu); g.st_ar(t, RAX); }
            MoviN => { g.a.mov_imm(RAX, immu); g.st_ar(s, RAX); }
            Mov | MovN => { g.ld_ar(RAX, s); g.st_ar(t, RAX); }
            Add | AddN | Sub | And | Or | Xor => {
                let op = match i.op { Add | AddN => Alu::Add, Sub => Alu::Sub, And => Alu::And, Or => Alu::Or, _ => Alu::Xor };
                g.ld_ar(RCX, s); g.ld_ar(RDX, t); g.a.alu(op, RCX, RDX); g.st_ar(r, RCX);
            }
            Addi | Addmi => { g.ld_ar(RCX, s); g.a.alu_imm(Alu::Add, RCX, imm); g.st_ar(t, RCX); }
            AddiN => { g.ld_ar(RCX, s); g.a.alu_imm(Alu::Add, RCX, imm); g.st_ar(r, RCX); }
            Addx2 | Addx4 | Addx8 => {
                let sc = match i.op { Addx2 => 2, Addx4 => 4, _ => 8 };
                g.ld_ar(RCX, s); g.ld_ar(RDX, t); g.a.lea(RAX, mem_idx(RDX, RCX, sc, 0)); g.st_ar(r, RAX);
            }
            Subx2 | Subx4 | Subx8 => {
                let sh = match i.op { Subx2 => 1, Subx4 => 2, _ => 3 };
                g.ld_ar(RCX, s); g.a.shift_imm(Shift::Shl, RCX, sh); g.ld_ar(RDX, t); g.a.alu(Alu::Sub, RCX, RDX); g.st_ar(r, RCX);
            }
            Neg => { g.ld_ar(RCX, t); g.a.neg(RCX); g.st_ar(r, RCX); }
            Abs => { g.ld_ar(RCX, t); g.a.mov(RDX, RCX); g.a.neg(RDX); g.a.cmov(Cond::S, RDX, RCX); g.st_ar(r, RDX); }
            Extui => {
                g.ld_ar(RCX, t);
                if immu & 31 != 0 { g.a.shift_imm(Shift::Shr, RCX, (immu & 31) as u8); }
                if imm2 < 32 { g.a.alu_imm(Alu::And, RCX, ((1u64 << imm2) - 1) as i32); }
                g.st_ar(r, RCX);
            }
            Sext => {
                let sh = (31 - immu) as u8;
                g.ld_ar(RCX, s);
                if sh != 0 { g.a.shift_imm(Shift::Shl, RCX, sh); g.a.shift_imm(Shift::Sar, RCX, sh); }
                g.st_ar(r, RCX);
            }
            Slli => { g.ld_ar(RCX, s); if immu & 31 != 0 { g.a.shift_imm(Shift::Shl, RCX, (immu & 31) as u8); } g.st_ar(r, RCX); }
            Srai => { g.ld_ar(RCX, t); if immu & 31 != 0 { g.a.shift_imm(Shift::Sar, RCX, (immu & 31) as u8); } g.st_ar(r, RCX); }
            Srli => { g.ld_ar(RCX, t); if immu & 31 != 0 { g.a.shift_imm(Shift::Shr, RCX, (immu & 31) as u8); } g.st_ar(r, RCX); }
            Ssr => { g.ld_ar(RCX, s); g.a.alu_imm(Alu::And, RCX, 31); g.a.store(mem(CPU, OFF_SAR), RCX); }
            Ssl => { g.ld_ar(RCX, s); g.a.alu_imm(Alu::And, RCX, 31); g.a.mov_imm(RAX, 32); g.a.alu(Alu::Sub, RAX, RCX); g.a.store(mem(CPU, OFF_SAR), RAX); }
            Ssa8l => { g.ld_ar(RCX, s); g.a.alu_imm(Alu::And, RCX, 3); g.a.shift_imm(Shift::Shl, RCX, 3); g.a.store(mem(CPU, OFF_SAR), RCX); }
            Ssa8b => {
                g.ld_ar(RCX, s); g.a.alu_imm(Alu::And, RCX, 3); g.a.shift_imm(Shift::Shl, RCX, 3);
                g.a.mov_imm(RAX, 32); g.a.alu(Alu::Sub, RAX, RCX); g.a.store(mem(CPU, OFF_SAR), RAX);
            }
            Ssai => { g.a.store_imm(mem(CPU, OFF_SAR), immu & 31); }
            Sll => {
                g.a.mov_imm(RCX, 32); g.a.alu_load(Alu::Sub, RCX, mem(CPU, OFF_SAR)); g.a.alu_imm(Alu::And, RCX, 63);
                g.ld_ar(RAX, s); g.a.shift_cl(Shift::Shl, RAX);
                g.a.alu(Alu::Xor, RDX, RDX); g.a.alu_imm(Alu::Cmp, RCX, 32); g.a.cmov(Cond::Ae, RAX, RDX); g.st_ar(r, RAX);
            }
            Srl => {
                g.a.load(RCX, mem(CPU, OFF_SAR)); g.ld_ar(RAX, t); g.a.shift_cl(Shift::Shr, RAX);
                g.a.alu(Alu::Xor, RDX, RDX); g.a.alu_imm(Alu::Cmp, RCX, 32); g.a.cmov(Cond::Ae, RAX, RDX); g.st_ar(r, RAX);
            }
            Sra => {
                g.a.load(RCX, mem(CPU, OFF_SAR)); g.ld_ar(RAX, t); g.a.mov(RDX, RAX); g.a.shift_imm(Shift::Sar, RDX, 31);
                g.a.shift_cl(Shift::Sar, RAX); g.a.alu_imm(Alu::Cmp, RCX, 32); g.a.cmov(Cond::Ae, RAX, RDX); g.st_ar(r, RAX);
            }
            Src => {
                g.ld_ar(RAX, s); g.a.shift_imm_x(Shift::Shl, RAX, 32); g.ld_ar(RDX, t); g.a.alu_x(Alu::Or, RAX, RDX);
                g.a.load(RCX, mem(CPU, OFF_SAR)); g.a.alu_imm(Alu::And, RCX, 63); g.a.shift_cl_x(Shift::Shr, RAX); g.st_ar(r, RAX);
            }
            Nsau => {
                g.ld_ar(RCX, s); g.a.bsr(RDX, RCX); g.a.mov_imm(RAX, 31); g.a.alu(Alu::Sub, RAX, RDX);
                g.a.test(RCX, RCX); g.a.mov_imm(RDX, 32); g.a.cmov(Cond::E, RAX, RDX); g.st_ar(t, RAX);
            }
            Min | Max | Minu | Maxu => {
                let c = match i.op { Min => Cond::L, Max => Cond::G, Minu => Cond::B, _ => Cond::A };
                g.ld_ar(RCX, s); g.ld_ar(RDX, t); g.a.alu(Alu::Cmp, RCX, RDX); g.a.mov(RAX, RDX); g.a.cmov(c, RAX, RCX); g.st_ar(r, RAX);
            }
            Moveqz | Movnez | Movltz | Movgez => {
                let skip = g.a.label();
                g.ld_ar(RDX, t); g.a.test(RDX, RDX);
                g.a.jcc(match i.op { Moveqz => Cond::Ne, Movnez => Cond::E, Movltz => Cond::Ns, _ => Cond::S }, skip);
                g.ld_ar(RCX, s); g.st_ar(r, RCX); g.a.bind(skip);
            }
            Movf | Movt => {
                let skip = g.a.label();
                g.a.test_mem_imm(mem(CPU, OFF_BR), 1 << (t & 15));
                g.a.jcc(if i.op == Movf { Cond::Ne } else { Cond::E }, skip);
                g.ld_ar(RCX, s); g.st_ar(r, RCX); g.a.bind(skip);
            }
            Mull => { g.ld_ar(RCX, s); g.ld_ar(RDX, t); g.a.imul(RCX, RDX); g.st_ar(r, RCX); }
            Muluh | Mulsh => {
                g.ld_ar(RAX, s); g.ld_ar(RCX, t);
                if i.op == Muluh { g.a.mul(RCX); } else { g.a.imul1(RCX); }
                g.st_ar(r, RDX);
            }
            Mul16u | Mul16s => {
                g.ld_ar(RCX, s); g.ld_ar(RDX, t);
                if i.op == Mul16u { g.a.zext16(RCX, RCX); g.a.zext16(RDX, RDX); } else { g.a.sext16(RCX, RCX); g.a.sext16(RDX, RDX); }
                g.a.imul(RCX, RDX); g.st_ar(r, RCX);
            }
            Salt | Saltu => {
                g.ld_ar(RCX, s); g.ld_ar(RDX, t); g.a.alu(Alu::Cmp, RCX, RDX);
                g.a.setcc(if i.op == Salt { Cond::L } else { Cond::B }, RAX); g.a.zext8(RAX, RAX); g.st_ar(r, RAX);
            }

            // ---- loads and stores: inline TLB probe, bus helpers otherwise
            L8ui | L16ui | L16si | L32i | L32iN | L32ai | L32r | Lsi => {
                let (h, size) = match i.op { L8ui => (H_READ8, 1), L16ui | L16si => (H_READ16, 2), _ => (H_READ32, 4) };
                // LSI loads into an FP register, with the coprocessor enabled
                let fr_dst = i.op == Lsi;
                if fr_dst { let fb = g.fallback_stub(&raw const *block_insn, pc, next, after, extra); g.a.test_mem_imm(mem(CPU, OFF_CPENABLE), 1); g.a.jcc(Cond::E, fb); }
                // address in esi (kept intact for the slow path)
                if i.op == L32r { g.a.mov_imm(RSI, immu); } else { g.ld_ar(RSI, s); g.a.alu_imm(Alu::Add, RSI, imm); }
                let (slow, done) = (g.a.label(), g.a.label());
                let literal = if i.op == L32r { link.literals.get(idx).copied().flatten() } else { None };
                if let (true, Some(lit)) = (fast, literal) {
                    // the literal's address is known: no TLB probe, only the cache hit to check
                    if let Some((set, tag)) = lit.line {
                        g.a.load_x(R11, mem(RSP, F_CTX)); g.a.load_x(R11, mem(R11, CTX_TAGS));
                        g.a.load(R9, mem(R11, set)); g.a.alu_imm(Alu::And, R9, 0x7fff_ffff); g.a.alu_imm(Alu::Cmp, R9, tag as i32); g.a.jcc(Cond::Ne, slow);
                        g.a.load_x(R11, mem(RSP, F_CTX)); g.a.load_x(R11, mem(R11, CTX_HITS)); g.a.alu_mem_imm_x(Alu::Add, mem(R11, 0), 1);
                    }
                    g.a.mov_imm64(RAX, lit.host); g.a.load(RCX, mem(RAX, 0));
                    g.st_ar(t, RCX);
                    g.a.alu(Alu::Xor, FLAG, FLAG);
                    g.a.jmp(done);
                } else if fast {
                    g.tlb_probe(size, priced, link.tags, false, slow);
                    let m = mem_idx(R9, R8, 1, 0);
                    match i.op { L8ui => g.a.load8u(RCX, m), L16ui => g.a.load16u(RCX, m), L16si => g.a.load16s(RCX, m), _ => g.a.load(RCX, m) }
                    if fr_dst { g.a.store(fr(t), RCX); } else { g.st_ar(t, RCX); }
                    g.a.alu(Alu::Xor, FLAG, FLAG);
                    g.a.jmp(done);
                } else { g.a.jmp(slow); }
                flag = true;
                let (tr, op) = (g.exit_trap, i.op);
                g.stubs.push(Box::new(move |a: &mut Asm| {
                    a.bind(slow);
                    a.mov_x(RDI, BUS); a.mov_imm(RDX, pc);
                    a.load_x(RAX, mem(RSP, F_HELP)); a.call_mem(mem(RAX, h));
                    let fault = a.label();
                    a.bt_imm_x(RAX, 32); a.jcc(Cond::B, fault);
                    nochain_bit(a, 34);
                    a.mov_x(FLAG, RAX); a.shift_imm_x(Shift::Shr, FLAG, 33); a.alu_imm(Alu::And, FLAG, 1);
                    if op == Op::L16si { a.sext16(RAX, RAX); }
                    if fr_dst { a.store(fr(t), RAX); } else { a.lea(IDX, mem(WB4, t as i32)); a.alu_imm(Alu::And, IDX, 63); a.store(mem_idx(CPU, IDX, 4, OFF_AR), RAX); }
                    a.jmp(done);
                    a.bind(fault);                                  // recompute the address: nothing changed
                    a.mov_x(RDI, CPU); a.mov_imm(RSI, exc::LOAD_PROHIBITED);
                    if op == Op::L32r { a.mov_imm(RDX, immu); } else { a.lea(IDX, mem(WB4, s as i32)); a.alu_imm(Alu::And, IDX, 63); a.load(RDX, mem_idx(CPU, IDX, 4, OFF_AR)); a.alu_imm(Alu::Add, RDX, imm); }
                    a.mov_imm(RCX, pc);
                    a.load_x(RAX, mem(RSP, F_HELP)); a.call_mem(mem(RAX, H_RAISE_MEM)); a.jmp(tr);
                }));
                g.a.bind(done);
            }
            S8i | S16i | S32i | S32iN | S32ri | Ssi => {
                let (h, size) = match i.op { S8i => (H_WRITE8, 1), S16i => (H_WRITE16, 2), _ => (H_WRITE32, 4) };
                if i.op == Ssi { let fb = g.fallback_stub(&raw const *block_insn, pc, next, after, extra); g.a.test_mem_imm(mem(CPU, OFF_CPENABLE), 1); g.a.jcc(Cond::E, fb); }
                g.ld_ar(RSI, s); g.a.alu_imm(Alu::Add, RSI, imm);          // esi = address, edx = value
                if i.op == Ssi { g.a.load(RDX, fr(t)); } else { g.ld_ar(RDX, t); }
                let (slow, done) = (g.a.label(), g.a.label());
                if fast {
                    g.tlb_probe(size, priced, link.tags, true, slow);
                    let m = mem_idx(R9, R8, 1, 0);
                    match i.op { S8i => g.a.store8(m, RDX), S16i => g.a.store16(m, RDX), _ => g.a.store(m, RDX) }
                    // unconditional version bump, as the AArch64 backend does
                    g.a.load(RCX, mem(RAX, TLB_VBASE)); g.a.shift_imm(Shift::Shr, R8, VPAGE_SHIFT as u8); g.a.alu(Alu::Add, RCX, R8);
                    g.a.load_x(R9, mem(RSP, F_PVER)); g.a.inc_mem(mem_idx(R9, RCX, 4, 0));
                    g.a.alu(Alu::Xor, FLAG, FLAG);
                    g.a.jmp(done);
                } else { g.a.jmp(slow); }
                flag = true;
                let tr = g.exit_trap;
                g.stubs.push(Box::new(move |a: &mut Asm| {
                    a.bind(slow);
                    a.mov_x(RDI, BUS); a.mov_imm(RCX, pc);
                    a.load_x(RAX, mem(RSP, F_HELP)); a.call_mem(mem(RAX, h));
                    let fault = a.label();
                    a.test_imm(RAX, 1); a.jcc(Cond::Ne, fault);
                    nochain_bit(a, 2);
                    a.mov(FLAG, RAX); a.shift_imm(Shift::Shr, FLAG, 1); a.alu_imm(Alu::And, FLAG, 1);
                    a.jmp(done);
                    a.bind(fault);
                    a.mov_x(RDI, CPU); a.mov_imm(RSI, exc::STORE_PROHIBITED);
                    a.lea(IDX, mem(WB4, s as i32)); a.alu_imm(Alu::And, IDX, 63); a.load(RDX, mem_idx(CPU, IDX, 4, OFF_AR)); a.alu_imm(Alu::Add, RDX, imm);
                    a.mov_imm(RCX, pc);
                    a.load_x(RAX, mem(RSP, F_HELP)); a.call_mem(mem(RAX, H_RAISE_MEM)); a.jmp(tr);
                }));
                g.a.bind(done);
            }

            // ---- control transfers
            J => { let tk = g.left_stub(immu, taken_price(block_insn) + extra); g.a.jmp(tk); fell_through = false; extra_done = true; }
            Beqz | BeqzN | Bnez | BnezN | Bltz | Bgez | Beqi | Bnei | Blti | Bgei | Bltui | Bgeui
            | Bnone | Bany | Ball | Bnall | Beq | Bne | Blt | Bge | Bltu | Bgeu | Bbc | Bbs | Bbci | Bbsi | Bf | Bt => {
                // taken: the transfer's price and the extra; not taken: the extra below
                let tk = g.left_stub(immu, taken_price(block_insn) + extra);
                match i.op {
                    Beqz | BeqzN | Bnez | BnezN | Bltz | Bgez => {
                        g.ld_ar(RCX, s); g.a.test(RCX, RCX);
                        g.a.jcc(match i.op { Beqz | BeqzN => Cond::E, Bnez | BnezN => Cond::Ne, Bltz => Cond::S, _ => Cond::Ns }, tk);
                    }
                    Beqi | Bnei | Blti | Bgei | Bltui | Bgeui => {
                        let c = match i.op { Beqi => Cond::E, Bnei => Cond::Ne, Blti => Cond::L, Bgei => Cond::Ge, Bltui => Cond::B, _ => Cond::Ae };
                        g.ld_ar(RCX, s); g.a.alu_imm(Alu::Cmp, RCX, imm2); g.a.jcc(c, tk);
                    }
                    Bnone | Bany => { g.ld_ar(RCX, s); g.ld_ar(RDX, t); g.a.test(RCX, RDX); g.a.jcc(if i.op == Bnone { Cond::E } else { Cond::Ne }, tk); }
                    Ball | Bnall => { g.ld_ar(RCX, s); g.a.not(RCX); g.ld_ar(RDX, t); g.a.test(RCX, RDX); g.a.jcc(if i.op == Ball { Cond::E } else { Cond::Ne }, tk); }
                    Beq | Bne | Blt | Bge | Bltu | Bgeu => {
                        let c = match i.op { Beq => Cond::E, Bne => Cond::Ne, Blt => Cond::L, Bge => Cond::Ge, Bltu => Cond::B, _ => Cond::Ae };
                        g.ld_ar(RCX, s); g.ld_ar(RDX, t); g.a.alu(Alu::Cmp, RCX, RDX); g.a.jcc(c, tk);
                    }
                    Bbc | Bbs => { g.ld_ar(RCX, s); g.ld_ar(RDX, t); g.a.bt(RCX, RDX); g.a.jcc(if i.op == Bbc { Cond::Ae } else { Cond::B }, tk); }
                    Bbci | Bbsi => { g.ld_ar(RCX, s); g.a.bt_imm(RCX, (imm2 & 31) as u8); g.a.jcc(if i.op == Bbci { Cond::Ae } else { Cond::B }, tk); }
                    _ => { g.a.test_mem_imm(mem(CPU, OFF_BR), 1 << (s & 15)); g.a.jcc(if i.op == Bf { Cond::E } else { Cond::Ne }, tk); }
                }
            }

            // ---- FPU register moves and the arithmetic Rust's f32 compiles to the same SSE for
            Wfr | Rfr | MovS | AddS | SubS | MulS => {
                let fb = g.fallback_stub(&raw const *block_insn, pc, next, after, extra);
                g.a.test_mem_imm(mem(CPU, OFF_CPENABLE), 1); g.a.jcc(Cond::E, fb);
                match i.op {
                    Wfr => { g.ld_ar(RAX, s); g.a.store(fr(r), RAX); }
                    Rfr => { g.a.load(RAX, fr(s)); g.st_ar(r, RAX); }
                    MovS => { g.a.load(RAX, fr(s)); g.a.store(fr(r), RAX); }
                    _ => {
                        g.a.load(RAX, fr(s)); g.a.movd_to_xmm(0, RAX); g.a.load(RCX, fr(t)); g.a.movd_to_xmm(1, RCX);
                        match i.op { AddS => g.a.addss(0, 1), SubS => g.a.subss(0, 1), _ => g.a.mulss(0, 1) }
                        g.a.movd_from_xmm(RAX, 0); g.a.store(fr(r), RAX);
                    }
                }
            }

            // ---- windowed calls and returns; anything illegal or an underflow goes to the interpreter
            Call4 | Call8 | Call12 | Callx4 | Callx8 | Callx12 => {
                let fb = g.fallback_stub(&raw const *block_insn, pc, next, after, extra);
                g.a.test_mem_imm(mem(CPU, OFF_PS), ps::WOE); g.a.jcc(Cond::E, fb);
                let n = match i.op { Call4 | Callx4 => 1u32, Call8 | Callx8 => 2, _ => 3 };
                let dynamic = matches!(i.op, Callx4 | Callx8 | Callx12);
                if dynamic { g.ld_ar(RSI, s); }                         // the target, read before a(4n) changes
                g.a.load(RAX, mem(CPU, OFF_PS)); g.a.alu_imm(Alu::And, RAX, !ps::CALLINC_MASK as i32); g.a.alu_imm(Alu::Or, RAX, (n << ps::CALLINC_SHIFT) as i32); g.a.store(mem(CPU, OFF_PS), RAX);
                g.a.mov_imm(RAX, (n << 30) | (next & 0x3fff_ffff)); g.st_ar((n * 4) as u8, RAX);
                if dynamic { g.left_dynamic(crate::exec::control_price(i.op, true) + extra, price); }
                else { let tk = g.left_stub(immu, taken_price(block_insn) + extra); g.a.jmp(tk); }
                fell_through = false; extra_done = true;
            }
            Ret | RetN | Jx => {
                g.ld_ar(RSI, if i.op == Jx { s } else { 0 });
                g.left_dynamic(crate::exec::control_price(i.op, true) + extra, price);
                fell_through = false; extra_done = true;
            }
            Entry if s <= 3 => {
                let fb = g.fallback_stub(&raw const *block_insn, pc, next, after, extra);
                g.a.test_mem_imm(mem(CPU, OFF_PS), ps::WOE); g.a.jcc(Cond::E, fb);
                g.ld_ar(RSI, s); g.a.alu_imm(Alu::Sub, RSI, imm);       // the new stack pointer
                // windowbase += callinc; windowstart |= 1 << windowbase
                g.a.load(RCX, mem(CPU, OFF_PS)); g.a.shift_imm(Shift::Shr, RCX, ps::CALLINC_SHIFT as u8); g.a.alu_imm(Alu::And, RCX, 3);
                g.a.load(RDX, mem(CPU, OFF_WB)); g.a.alu(Alu::Add, RDX, RCX); g.a.alu_imm(Alu::And, RDX, 15); g.a.store(mem(CPU, OFF_WB), RDX);
                g.a.mov(RCX, RDX); g.a.mov_imm(R8, 1); g.a.shift_cl(Shift::Shl, R8);
                g.a.load(R9, mem(CPU, OFF_WS)); g.a.alu(Alu::Or, R9, R8); g.a.store(mem(CPU, OFF_WS), R9);
                g.a.mov(WB4, RDX); g.a.shift_imm(Shift::Shl, WB4, 2);
                g.st_ar(s, RSI);
                checked_w = 0;
            }
            Retw | RetwN => {
                let fb = g.fallback_stub(&raw const *block_insn, pc, next, after, extra);
                g.a.test_mem_imm(mem(CPU, OFF_PS), ps::WOE); g.a.jcc(Cond::E, fb);
                g.ld_ar(RAX, 0);
                g.a.mov(R9, RAX); g.a.shift_imm(Shift::Shr, R9, 30); g.a.jcc(Cond::E, fb);   // n = 0: illegal
                g.a.mov(RSI, RAX); g.a.alu_imm(Alu::And, RSI, 0x3fff_ffff);
                if pc & 0xc000_0000 != 0 { g.a.alu_imm(Alu::Or, RSI, (pc & 0xc000_0000) as i32); }
                g.a.load(R10, mem(CPU, OFF_WB));
                g.a.mov(RDX, R10); g.a.alu(Alu::Sub, RDX, R9); g.a.alu_imm(Alu::And, RDX, 15);
                // the caller's frame must be live, else the underflow exception (interpreter)
                g.a.load(R8, mem(CPU, OFF_WS)); g.a.bt(R8, RDX); g.a.jcc(Cond::Ae, fb);
                g.a.mov(RCX, R10); g.a.mov_imm(R11, 1); g.a.shift_cl(Shift::Shl, R11); g.a.not(R11); g.a.alu(Alu::And, R8, R11); g.a.store(mem(CPU, OFF_WS), R8);
                g.a.store(mem(CPU, OFF_WB), RDX);
                g.a.load(RAX, mem(CPU, OFF_PS)); g.a.alu_imm(Alu::And, RAX, !ps::CALLINC_MASK as i32);
                g.a.shift_imm(Shift::Shl, R9, ps::CALLINC_SHIFT as u8); g.a.alu(Alu::Or, RAX, R9); g.a.store(mem(CPU, OFF_PS), RAX);
                g.left_dynamic(crate::exec::control_price(i.op, true) + extra, price);
                fell_through = false; extra_done = true;
            }

            // ---- everything else: the interpreter
            _ => {
                g.a.mov_x(RDI, CPU); g.a.mov_x(RSI, BUS);
                g.a.mov_imm64(RDX, (&raw const *block_insn) as u64);
                g.a.mov_imm(RCX, pc);
                g.call(if i.op == Op::Pie { H_PIE } else { H_EXEC });
                g.a.test_imm(RAX, 1); g.a.jcc(Cond::Ne, g.exit_trap);
                nochain_bit(&mut g.a, 2);
                if extra != 0 { g.a.alu_mem_imm(Alu::Add, mem(CPU, OFF_EXTRA), extra as i32); }
                extra_done = true;
                // what the interpreter ran may change interrupt state; such instructions end
                // blocks, and the block that ends with one does not chain
                last_fallback = idx + 1 == count;
                g.a.mov(FLAG, RAX); g.a.shift_imm(Shift::Shr, FLAG, 1); g.a.alu_imm(Alu::And, FLAG, 1);
                g.reload_after_helper();
                g.a.alu_mem_imm(Alu::Cmp, mem(CPU, OFF_PC), next as i32); g.a.jcc(Cond::Ne, g.exit_left);
                g.a.test(FLAG, FLAG); g.a.jcc(Cond::Ne, g.exit_left);
                fell_through = false;
                checked_w = 0;
            }
        }

        if !extra_done && extra != 0 { g.a.alu_mem_imm(Alu::Add, mem(CPU, OFF_EXTRA), extra as i32); }
        // zero-overhead loop back-edge on fall-through, then the bus's request to stop
        if fell_through {
            // At LEND with LCOUNT left the loop goes back to LBEG. When that is the next
            // instruction anyway, the block interpreter sees a fall-through and carries on, so
            // the code does too; otherwise the block ends there.
            let (cont, back) = (g.a.label(), g.a.label());
            g.a.alu_imm(Alu::Cmp, LOFF, next.wrapping_sub(pc0) as i32); g.a.jcc(Cond::E, back);
            g.a.bind(cont);
            let left = g.chain_eax;
            g.stubs.push(Box::new(move |a: &mut Asm| {
                a.bind(back);
                a.alu_mem_imm(Alu::Cmp, mem(CPU, OFF_LCOUNT), 0); a.jcc(Cond::E, cont);
                a.dec_mem(mem(CPU, OFF_LCOUNT));
                a.alu_mem_imm(Alu::Cmp, mem(CPU, OFF_LBEG), next as i32); a.jcc(Cond::E, cont);
                a.load(RAX, mem(CPU, OFF_LBEG)); a.jmp(left);
            }));
            if flag { let nx = g.left_nochain(next, 0); g.a.test(FLAG, FLAG); g.a.jcc(Cond::Ne, nx); }
        }
        g.a.bind(after);
        pc = next;
    }
    #[cfg(feature = "profile")]
    let (tail_at, ops): (usize, Vec<(String, usize)>) = (g.a.here(), insns.iter().map(|b| (format!("{:?}", b.insn.op), b.off as usize)).collect());
    // fell off the end of the block: on into the next one, unless the interpreter ran the last
    // instruction
    if last_fallback { g.a.store_imm(mem(CPU, OFF_PC), pc); g.a.mov_imm(RAX, EXIT_END); g.a.jmp(exit); }
    else { g.a.mov_imm(RAX, pc); g.a.jmp(chain_eax); }

    // entered from another block: this block's code must still be what is in memory
    g.a.bind(chain_prep);
    {
        let stale = g.a.label();
        g.a.load_x(RAX, mem(RSP, F_PVER));
        g.a.alu_mem_imm(Alu::Cmp, mem(RAX, 4 * link.vidx[0] as i32), link.ver[0] as i32); g.a.jcc(Cond::Ne, stale);
        if link.vidx[1] != link.vidx[0] { g.a.alu_mem_imm(Alu::Cmp, mem(RAX, 4 * link.vidx[1] as i32), link.ver[1] as i32); g.a.jcc(Cond::Ne, stale); }
        g.reload_after_helper();
        g.a.jmp(body);
        g.a.bind(stale); g.a.mov_imm(RAX, EXIT_LEFT); g.a.jmp(exit);        // the pc is already ours
    }

    // the next block, when the dispatch may go on into it: eax = its pc
    g.a.bind(chain_eax);
    {
        let (out, no_cap) = (g.a.label(), g.a.label());
        g.a.store(mem(CPU, OFF_PC), RAX);
        g.a.alu_mem_imm(Alu::Cmp, mem(RSP, F_NOCHAIN), 0); g.a.jcc(Cond::Ne, out);
        g.a.load_x(RDX, mem(RSP, F_CTX));
        g.a.alu_mem_imm(Alu::Cmp, mem(RDX, CTX_OK), 0); g.a.jcc(Cond::E, out);
        g.a.test(LEFT, LEFT); g.a.jcc(Cond::E, out);
        // a stub or probe there: the machine looks at every block start
        g.a.mov(RCX, RAX); g.a.shift_imm(Shift::Shr, RCX, 2); g.a.load_x(R8, mem(CPU, OFF_BLOOM)); g.a.bt_x(R8, RCX); g.a.jcc(Cond::B, out);
        // the cycles the machine will charge (instructions, extras, the bus's penalty) must not
        // reach a comparator before the next block, which may only run up to it
        g.a.load(RCX, mem(RSP, F_BUDGET)); g.a.alu(Alu::Sub, RCX, LEFT);
        g.a.alu_load(Alu::Add, RCX, mem(CPU, OFF_EXTRA));
        g.a.load_x(R8, mem(RDX, CTX_PENALTY)); g.a.alu_load(Alu::Add, RCX, mem(R8, 0));
        g.a.load(R8, mem(RDX, CTX_DEADLINE)); g.a.alu(Alu::Cmp, RCX, R8); g.a.jcc(Cond::Ae, out);
        g.a.alu(Alu::Sub, R8, RCX); g.a.alu(Alu::Cmp, R8, LEFT); g.a.jcc(Cond::Ae, no_cap);
        g.a.mov(RCX, LEFT); g.a.alu(Alu::Sub, RCX, R8);
        g.a.load(R9, mem(RSP, F_BUDGET)); g.a.alu(Alu::Sub, R9, RCX); g.a.store(mem(RSP, F_BUDGET), R9);
        g.a.mov(LEFT, R8);
        g.a.bind(no_cap);
        // the block at that pc, compiled, chainable (not a CCOUNT reader)
        g.a.mov(RCX, RAX); g.a.shift_imm(Shift::Shr, RCX, 1); g.a.mov(R8, RAX); g.a.shift_imm(Shift::Shr, R8, 16);
        g.a.alu(Alu::Xor, RCX, R8); g.a.alu_imm(Alu::And, RCX, crate::block::entry_layout::MASK as i32);
        g.a.shift_imm_x(Shift::Shl, RCX, crate::block::entry_layout::SHIFT); g.a.alu_load_x(Alu::Add, RCX, mem(RDX, CTX_ENTRIES));
        g.a.alu_load(Alu::Cmp, RAX, mem(RCX, crate::block::entry_layout::PC)); g.a.jcc(Cond::Ne, out);
        g.a.load8u(R8, mem(RCX, crate::block::entry_layout::CHAIN)); g.a.test(R8, R8); g.a.jcc(Cond::E, out);
        g.a.load(R8, mem(RCX, crate::block::entry_layout::CODE)); g.a.alu_imm(Alu::Cmp, R8, NONE as i32); g.a.jcc(Cond::E, out);
        g.a.alu_load_x(Alu::Add, R8, mem(RDX, CTX_CODE)); g.a.jmp_reg(R8);
        g.a.bind(out); g.a.mov_imm(RAX, EXIT_LEFT); g.a.jmp(exit);
    }

    // shared exits
    g.a.bind(exit_trap); g.a.mov_imm(RAX, EXIT_TRAP); g.a.jmp(exit);
    g.a.bind(exit_trap_pre); g.a.mov_imm(RAX, EXIT_TRAP_PRE); g.a.jmp(exit);
    g.a.bind(exit_left); g.a.mov_imm(RAX, EXIT_LEFT); g.a.jmp(exit);
    g.a.bind(left_eax); g.a.store(mem(CPU, OFF_PC), RAX); g.a.mov_imm(RAX, EXIT_LEFT); g.a.jmp(exit);
    g.a.bind(cut_eax); g.a.store(mem(CPU, OFF_PC), RAX); g.a.store_imm(mem(CPU, OFF_CUT_EI), link.ei); g.a.mov_imm(RAX, EXIT_CUT); g.a.jmp(exit);
    g.a.bind(exit);
    g.a.shift_imm(Shift::Shl, RAX, 16);
    g.a.load(RCX, mem(RSP, F_BUDGET)); g.a.alu(Alu::Sub, RCX, LEFT); g.a.alu(Alu::Or, RAX, RCX);
    g.a.alu_imm_x(Alu::Add, RSP, FRAME);
    for r in [R15, R14, R13, R12, RBX, RBP] { g.a.pop(r); }
    g.a.ret();
    for s in std::mem::take(&mut g.stubs) { s(&mut g.a); }
    let bytes = g.a.finish();
    debug_assert!(bytes.len() <= MAX_BLOCK_CODE);
    let at = cc.write(&bytes);
    #[cfg(feature = "profile")]
    if let Some(off) = at { let b = cc.base as usize + off as usize; LAYOUT.lock().unwrap().push((b, b + body_at, b + tail_at, b + bytes.len(), ops)); }
    at.map(|off| off + CHAIN_ENTRY as u32)
}

/// Run compiled code. Returns `done | code << 16`; see the EXIT_* codes.
///
/// # Safety
/// As for the AArch64 backend: `code` must be an entry point of live code produced by
/// `compile`, `entry` an instruction offset recorded by it, the cache and the `BlockInsn` slice
/// must stay alive and unmoved while the code can run, `h` must come from `Helpers::new::<B>()`,
/// and code compiled with `fast` needs `Some(fm)` describing `bus` for the duration of the call.
pub unsafe fn run<B: Bus>(code: *const u8, cpu: &mut Cpu, bus: &mut B, h: &Helpers, budget: u32, entry: u32, fm: Option<FastMem>, chain: &ChainCtx) -> u32 {
    // SAFETY: The caller guarantees that `code` names a live compiled entry point with this ABI.
    let f: extern "C" fn(*mut Cpu, *mut B, *const Helpers, u32, u32, *const TlbEntry, *mut u32, *const ChainCtx) -> u32 = unsafe { std::mem::transmute(code) };
    let (tlb, pv) = match fm { Some(m) => (m.tlb, m.page_ver), None => (std::ptr::null(), std::ptr::null_mut()) };
    cpu.fetch_version_addr = cpu.fetch_cache.version_addr();
    f(cpu, bus, h, budget, entry, tlb, pv, chain)
}
pub const CODE_END: u32 = EXIT_END; pub const CODE_LEFT: u32 = EXIT_LEFT; pub const CODE_TRAP: u32 = EXIT_TRAP;
pub const CODE_CUT: u32 = EXIT_CUT; pub const CODE_TRAP_PRE: u32 = EXIT_TRAP_PRE;
#[allow(dead_code)] fn _uses(_: Trap) {}
