//! The x86-64 backend for RISC-V (Linux, System V ABI), on the shared encoder and the shared
//! pieces of `emu_core::jit_x64` (TLB probe, version bump, block linking, bus helpers). The
//! contract is `emu_core::blocks`'s: the block interpreter is the oracle, code returns
//! `done | exit << 16`, and the core adds the cycles after the call.
//!
//! Register plan (all callee-saved, so helpers may be called anywhere):
//!   rbx = &Cpu, r15 = &Bus, rbp = TLB entries, r12d = instructions left, r13 = the page-version
//!   counters, r14 = &Helpers. The frame holds the initial budget, the "no chaining" flag and the
//!   chaining context. Guest register `n` is `[rbx + OFF_X + 4n]`; `x0` reads as zero and writes
//!   to it are dropped.
//!
//! Inline: RV32I, M (division with its defined results), the Zba/Zbb/Zbs forms with a plain x86
//! equivalent, `cm.mva01s`/`cm.mvsa01`, and loads and stores through the TLB. Everything else —
//! A, F, CSRs, the system instructions, Zcmp/Zcmt, hardware-loop setup, the PIE — calls
//! `exec_insn` (`h_exec`).
use emu_core::jit_x64::{bus_helpers::*, bump_version, chain_lookup, mem, tlb_layout, tlb_probe, Alu, Asm, Cond, Label, Mem, Reg, Shift,
                        R10, R12, R13, R14, R15, R8, R9, RAX, RBP, RBX, RCX, RDI, RDX, RSI, RSP};
pub use emu_core::jit_x64::CodeCache;
use emu_core::blocks::{EXIT_CUT, EXIT_END, EXIT_LEFT, EXIT_TRAP};
use crate::block::BlockInsn;
use crate::bus::{Bus, FastMem, TlbEntry};
use crate::decode::Op;
use crate::exec::{exec_insn, Trap};
use crate::state::{exc, Cpu};

pub const AVAILABLE: bool = true;

// ------------------------------------------------------------------ helpers called from generated code
/// Function pointers the generated code calls; field order is the offset table below.
#[repr(C)]
pub struct Helpers { read8: *const (), read16: *const (), read32: *const (), write8: *const (), write16: *const (), write32: *const (), exec: *const (), fault: *const () }
const H_READ8: i32 = 0; const H_READ16: i32 = 8; const H_READ32: i32 = 16;
const H_WRITE8: i32 = 24; const H_WRITE16: i32 = 32; const H_WRITE32: i32 = 40;
const H_EXEC: i32 = 48; const H_FAULT: i32 = 56;
const _: () = {
    assert!(std::mem::size_of::<Helpers>() == 64);
    assert!(std::mem::offset_of!(Helpers, read8) == H_READ8 as usize);
    assert!(std::mem::offset_of!(Helpers, read16) == H_READ16 as usize);
    assert!(std::mem::offset_of!(Helpers, read32) == H_READ32 as usize);
    assert!(std::mem::offset_of!(Helpers, write8) == H_WRITE8 as usize);
    assert!(std::mem::offset_of!(Helpers, write16) == H_WRITE16 as usize);
    assert!(std::mem::offset_of!(Helpers, write32) == H_WRITE32 as usize);
    assert!(std::mem::offset_of!(Helpers, exec) == H_EXEC as usize);
    assert!(std::mem::offset_of!(Helpers, fault) == H_FAULT as usize);
};

/// One instruction through the interpreter, as the block interpreter runs it. Bit 0 = trap
/// (in `cpu.jit_trap`), bit 1 = the bus wants the block to end, bit 2 = no chaining.
extern "C" fn h_exec<B: Bus>(cpu: *mut Cpu, bus: *mut B, insn: *const BlockInsn, pc: u32) -> u32 {
    emu_core::prof!(H_EXEC);
    // SAFETY: the exclusive CPU and bus pointers `run` was given; the instruction lives in the
    // block arena, which does not move while code runs, and is copied before Cpu is borrowed.
    let i = unsafe { *insn };
    let (cpu, bus) = unsafe { (&mut *cpu, &mut *bus) };
    cpu.pc = pc;
    cpu.last_pc = pc;
    bus.note_pc(pc);
    match exec_insn(cpu, bus, &i.insn, pc) {
        Ok(()) => (bus.block_break() as u32) << 1 | (!bus.chain_allowed() as u32) << 2,
        Err(t) => { cpu.jit_trap = Some(t); 1 }
    }
}
/// A load or store that faulted: the exception, as `exec_insn` takes it.
extern "C" fn h_fault(cpu: *mut Cpu, cause: u32, addr: u32, pc: u32) {
    // SAFETY: the exclusive CPU pointer `run` was given.
    let cpu = unsafe { &mut *cpu };
    cpu.last_pc = pc;
    cpu.trap(cause, addr, pc);
    cpu.jit_trap = Some(Trap::Exception(cause));
}

impl Helpers {
    pub const fn new<B: Bus>() -> Helpers {
        Helpers {
            read8: h_read8::<B> as *const (), read16: h_read16::<B> as *const (), read32: h_read32::<B> as *const (),
            write8: h_write8::<B> as *const (), write16: h_write16::<B> as *const (), write32: h_write32::<B> as *const (),
            exec: h_exec::<B> as *const (), fault: h_fault as *const (),
        }
    }
    /// The immutable table for this concrete Bus type.
    pub fn shared<B: Bus>() -> &'static Helpers { &const { Helpers::new::<B>() } }
}

// ------------------------------------------------------------------ chaining
/// What generated code needs to go on into the next block without returning, built by
/// `block.rs` for each dispatch.
#[repr(C)]
pub struct ChainCtx {
    /// the entry table, and the code cache base minus `CHAIN_ENTRY`
    pub entries: *const u8, pub code: *const u8,
    /// nonzero when this dispatch may run several blocks (`Bus::chain_allowed`)
    pub ok: u32,
}
const CTX_ENTRIES: i32 = std::mem::offset_of!(ChainCtx, entries) as i32;
const CTX_CODE: i32 = std::mem::offset_of!(ChainCtx, code) as i32;
const CTX_OK: i32 = std::mem::offset_of!(ChainCtx, ok) as i32;
/// The chain entry of a block sits this many bytes before the entry `compile` returns.
pub const CHAIN_ENTRY: usize = 16;
/// What compiled code needs to know of the block cache it lives in.
pub struct Link { pub ei: u32, pub start: u32, pub vidx: [u32; 2], pub ver: [u32; 2] }

// ------------------------------------------------------------------ the compiler
const OFF_PC: i32 = std::mem::offset_of!(Cpu, pc) as i32;
const OFF_X: i32 = std::mem::offset_of!(Cpu, x) as i32;
const OFF_BLOOM: i32 = std::mem::offset_of!(Cpu, boundary_bloom) as i32;
const OFF_LAST: i32 = std::mem::offset_of!(Cpu, last_pc) as i32;
const OFF_CUT_EI: i32 = (std::mem::offset_of!(Cpu, blocks) + std::mem::offset_of!(crate::block::BlockCache, cut_ei)) as i32;
const OFF_CUT_K: i32 = (std::mem::offset_of!(Cpu, blocks) + std::mem::offset_of!(crate::block::BlockCache, cut_k)) as i32;

const CPU: Reg = RBX; const BUS: Reg = R15; const TLB: Reg = RBP; const LEFT: Reg = R12; const PVER: Reg = R13; const HELP: Reg = R14;
/// "the bus wants the block to end" after a memory access or a fallback
const FLAG: Reg = R10;
const FRAME: i32 = 40; const F_BUDGET: i32 = 0; const F_NOCHAIN: i32 = 4; const F_CTX: i32 = 8;
/// The seventh and eighth arguments (write versions, chaining), above the six saved registers
/// and the return address.
const ARG7: i32 = FRAME + 6 * 8 + 8; const ARG8: i32 = ARG7 + 8;
/// Most code one block can need, with slack; the cache is flushed when less than this is free.
pub const MAX_BLOCK_CODE: usize = 32 * 1024;

type Stub = Box<dyn FnOnce(&mut Asm)>;

struct Gen {
    a: Asm,
    exit_trap: Label, exit_left: Label,
    /// shared tails: eax holds the pc; leave with EXIT_CUT / EXIT_LEFT, or go on into the block
    /// at that pc (`chain_eax`)
    cut_eax: Label, left_eax: Label, chain_eax: Label,
    stubs: Vec<Stub>,
    link: Link,
}

fn x(r: u8) -> Mem { mem(CPU, OFF_X + 4 * r as i32) }

/// After a helper whose result is in eax/rax: if bit `bit` says the bus needs the machine, no
/// block may follow in this dispatch.
fn nochain_bit(a: &mut Asm, bit: u8) {
    let ok = a.label();
    a.bt_imm_x(RAX, bit); a.jcc(Cond::Ae, ok);
    a.store_imm(mem(RSP, F_NOCHAIN), 1);
    a.bind(ok);
}

impl Gen {
    /// guest register `r` into `dst` (zero for x0)
    fn ld(&mut self, dst: Reg, r: u8) { if r == 0 { self.a.alu(Alu::Xor, dst, dst); } else { self.a.load(dst, x(r)); } }
    fn st(&mut self, r: u8, src: Reg) { if r != 0 { self.a.store(x(r), src); } }
    fn st_imm(&mut self, r: u8, v: u32) { if r != 0 { self.a.store_imm(x(r), v); } }
    fn call(&mut self, h: i32) { self.a.call_mem(mem(HELP, h)); }
    /// Out of line: go on at `pc` (into its block if it may be chained, else leave), after the
    /// instruction at `from`.
    fn go_stub(&mut self, pc: u32, from: u32) -> Label {
        let l = self.a.label();
        let tail = self.chain_eax;
        self.stubs.push(Box::new(move |a: &mut Asm| { a.bind(l); a.store_imm(mem(CPU, OFF_LAST), from); a.mov_imm(RAX, pc); a.jmp(tail); }));
        l
    }
    /// Out of line: leave at `pc` whatever comes next (the bus asked the block to end), after
    /// the instruction at `from`.
    fn left_stub(&mut self, pc: u32, from: u32) -> Label {
        let l = self.a.label();
        let tail = self.left_eax;
        self.stubs.push(Box::new(move |a: &mut Asm| { a.bind(l); a.store_imm(mem(CPU, OFF_LAST), from); a.mov_imm(RAX, pc); a.jmp(tail); }));
        l
    }
    /// Cut by the budget before the instruction at arena index `k`, which a later dispatch
    /// resumes; `prev` ran last (a cut never comes before the first instruction of a call).
    /// The budget went below zero taking this instruction: back to zero.
    fn cut_stub(&mut self, pc: u32, k: u32, prev: u32) -> Label {
        let l = self.a.label();
        let tail = self.cut_eax;
        self.stubs.push(Box::new(move |a: &mut Asm| { a.bind(l); a.alu_imm(Alu::Add, LEFT, 1); a.store_imm(mem(CPU, OFF_LAST), prev); a.store_imm(mem(CPU, OFF_CUT_K), k); a.mov_imm(RAX, pc); a.jmp(tail); }));
        l
    }
    /// Out of line: the instruction through the interpreter (for the cases the inline code does
    /// not take), then on at `back` as the inline code would, or out of the block where the
    /// interpreter left it. `insn` stays valid while the code can run.
    fn fallback_stub(&mut self, insn: *const BlockInsn, pc: u32, next: u32, back: Label) -> Label {
        let l = self.a.label();
        let (tr, el) = (self.exit_trap, self.exit_left);
        let stale = self.go_stub(next, pc);
        let (v, w) = (self.link.vidx, self.link.ver);
        self.stubs.push(Box::new(move |a: &mut Asm| {
            a.bind(l);
            a.mov_x(RDI, CPU); a.mov_x(RSI, BUS); a.mov_imm64(RDX, insn as u64); a.mov_imm(RCX, pc);
            a.call_mem(mem(HELP, H_EXEC));
            a.test_imm(RAX, 1); a.jcc(Cond::Ne, tr);
            nochain_bit(a, 2);
            a.alu_mem_imm(Alu::Cmp, mem(CPU, OFF_PC), next as i32); a.jcc(Cond::Ne, el);
            a.bt_imm(RAX, 1); a.jcc(Cond::B, el);
            a.alu_mem_imm(Alu::Cmp, mem(PVER, 4 * v[0] as i32), w[0] as i32); a.jcc(Cond::Ne, stale);
            if v[1] != v[0] { a.alu_mem_imm(Alu::Cmp, mem(PVER, 4 * v[1] as i32), w[1] as i32); a.jcc(Cond::Ne, stale); }
            a.jmp(back);
        }));
        l
    }
    /// After a helper that may have written memory: if this block's own code changed, what
    /// follows is fetched again (go on at `next` through its block's version check).
    fn own_code_check(&mut self, next: u32, from: u32) {
        let stale = self.go_stub(next, from);
        let (v, w) = (self.link.vidx, self.link.ver);
        self.a.alu_mem_imm(Alu::Cmp, mem(PVER, 4 * v[0] as i32), w[0] as i32); self.a.jcc(Cond::Ne, stale);
        if v[1] != v[0] { self.a.alu_mem_imm(Alu::Cmp, mem(PVER, 4 * v[1] as i32), w[1] as i32); self.a.jcc(Cond::Ne, stale); }
    }
}

/// Compile one block. Fills `insns[i].off` with each instruction's offset from the body start
/// (the entry argument of `run`) and returns the code's offset in the cache.
pub fn compile(cc: &mut CodeCache, insns: &mut [BlockInsn], pc0: u32, fast: bool, link: Link) -> Option<u32> {
    if cc.remaining() < MAX_BLOCK_CODE { return None; }
    let mut a = Asm::new();
    let (exit, exit_trap, exit_left) = (a.label(), a.label(), a.label());
    let (body, chain_prep) = (a.label(), a.label());
    // the chain entry, CHAIN_ENTRY bytes before the ordinary one
    a.jmp(chain_prep);
    while a.here() < CHAIN_ENTRY { a.nop(); }
    // prologue
    for r in [RBP, RBX, R12, R13, R14, R15] { a.push(r); }
    a.alu_imm_x(Alu::Sub, RSP, FRAME);
    a.mov_x(CPU, RDI); a.mov_x(BUS, RSI); a.mov_x(HELP, RDX);
    a.mov(LEFT, RCX); a.store(mem(RSP, F_BUDGET), RCX);
    a.mov_x(TLB, R9); a.load_x(PVER, mem(RSP, ARG7));
    a.load_x(RAX, mem(RSP, ARG8)); a.store_x(mem(RSP, F_CTX), RAX); a.store_imm(mem(RSP, F_NOCHAIN), 0);
    a.mov(R8, R8);                                    // zero-extend the entry offset
    a.lea_rip(RAX, body); a.alu_x(Alu::Add, RAX, R8); a.jmp_reg(RAX);
    a.bind(body);
    let body_at = a.here();
    let (cut_eax, left_eax, chain_eax) = (a.label(), a.label(), a.label());
    let mut g = Gen { a, exit_trap, exit_left, cut_eax, left_eax, chain_eax, stubs: Vec::new(), link };

    let mut pc = pc0;
    let mut prev = pc0;
    let count = insns.len();
    let mut last_fallback = false;
    for (idx, block_insn) in insns.iter_mut().enumerate() {
        let i = block_insn.insn;
        let next = pc.wrapping_add(i.len as u32);
        block_insn.off = (g.a.here() - body_at) as u32;
        let cut = g.cut_stub(pc, g.link.start + idx as u32, prev);
        // one instruction from the budget, or the cut when none was left (the borrow)
        g.a.alu_imm(Alu::Sub, LEFT, 1); g.a.jcc(Cond::B, cut);
        let (rd, rs1, rs2, imm) = (i.rd, i.rs1, i.rs2, i.imm);
        let immu = imm as u32;
        // whether FLAG holds "the bus wants the block to end" after this instruction
        let mut flag = false;
        // false when the instruction left the block itself
        let mut fell_through = true;
        use Op::*;
        match i.op {
            Fence => {}
            Lui => g.st_imm(rd, immu),
            Auipc => g.st_imm(rd, pc.wrapping_add(immu)),
            Addi | Xori | Ori | Andi if rd != 0 => {
                let op = match i.op { Addi => Alu::Add, Xori => Alu::Xor, Ori => Alu::Or, _ => Alu::And };
                g.ld(RAX, rs1);
                if !(imm == 0 && op != Alu::And) { g.a.alu_imm(op, RAX, imm); }
                g.st(rd, RAX);
            }
            Slti | Sltiu if rd != 0 => {
                g.a.alu(Alu::Xor, RAX, RAX); g.ld(RCX, rs1); g.a.alu_imm(Alu::Cmp, RCX, imm);
                g.a.setcc(if i.op == Slti { Cond::L } else { Cond::B }, RAX); g.st(rd, RAX);
            }
            Slli | Srli | Srai | Rori if rd != 0 => {
                let op = match i.op { Slli => Shift::Shl, Srli => Shift::Shr, Srai => Shift::Sar, _ => Shift::Ror };
                g.ld(RAX, rs1);
                if immu & 31 != 0 { g.a.shift_imm(op, RAX, (immu & 31) as u8); }
                g.st(rd, RAX);
            }
            Add | Sub | Xor | Or | And if rd != 0 => {
                let op = match i.op { Add => Alu::Add, Sub => Alu::Sub, Xor => Alu::Xor, Or => Alu::Or, _ => Alu::And };
                g.ld(RAX, rs1);
                if rs2 != 0 { g.a.alu_load(op, RAX, x(rs2)); } else if op == Alu::And { g.a.alu(Alu::Xor, RAX, RAX); }
                g.st(rd, RAX);
            }
            Sll | Srl | Sra | Rol | Ror if rd != 0 => {
                let op = match i.op { Sll => Shift::Shl, Srl => Shift::Shr, Sra => Shift::Sar, Rol => Shift::Rol, _ => Shift::Ror };
                g.ld(RCX, rs2); g.ld(RAX, rs1); g.a.shift_cl(op, RAX); g.st(rd, RAX);
            }
            Slt | Sltu if rd != 0 => {
                g.ld(RCX, rs1); g.ld(RDX, rs2); g.a.alu(Alu::Xor, RAX, RAX); g.a.alu(Alu::Cmp, RCX, RDX);
                g.a.setcc(if i.op == Slt { Cond::L } else { Cond::B }, RAX); g.st(rd, RAX);
            }
            Mul if rd != 0 => { g.ld(RAX, rs1); g.ld(RCX, rs2); g.a.imul(RAX, RCX); g.st(rd, RAX); }
            Mulh | Mulhu | Mulhsu if rd != 0 => {
                // 32-bit loads zero-extend; the signed operands are sign-extended to 64 bits
                g.ld(RAX, rs1); g.ld(RCX, rs2);
                if i.op != Mulhu { g.a.movsxd(RAX, RAX); }
                if i.op == Mulh { g.a.movsxd(RCX, RCX); }
                g.a.imul_x(RAX, RCX); g.a.shift_imm_x(Shift::Shr, RAX, 32); g.st(rd, RAX);
            }
            Div | Divu | Rem | Remu if rd != 0 => {
                // RISC-V defines both cases x86 traps on: division by zero gives all ones (the
                // quotient) and the dividend (the remainder); MIN / -1 gives MIN and 0
                let (zero, done, normal) = (g.a.label(), g.a.label(), g.a.label());
                let rem = matches!(i.op, Rem | Remu);
                g.ld(RAX, rs1); g.ld(RCX, rs2);
                g.a.test(RCX, RCX); g.a.jcc(Cond::E, zero);
                if matches!(i.op, Div | Rem) {
                    let ovf = g.a.label();
                    g.a.alu_imm(Alu::Cmp, RCX, -1); g.a.jcc(Cond::Ne, normal);
                    g.a.alu_imm(Alu::Cmp, RAX, i32::MIN); g.a.jcc(Cond::E, ovf);
                    g.a.bind(normal);
                    g.a.cdq(); g.a.idiv(RCX);
                    if rem { g.a.mov(RAX, RDX); }
                    g.a.jmp(done);
                    g.a.bind(ovf);
                    if rem { g.a.alu(Alu::Xor, RAX, RAX); }          // the quotient is the dividend
                    g.a.jmp(done);
                } else {
                    g.a.bind(normal);
                    g.a.alu(Alu::Xor, RDX, RDX); g.a.div(RCX);
                    if rem { g.a.mov(RAX, RDX); }
                    g.a.jmp(done);
                }
                g.a.bind(zero);
                if !rem { g.a.mov_imm(RAX, u32::MAX); }              // the remainder is the dividend
                g.a.bind(done);
                g.st(rd, RAX);
            }
            // ---- Zba / Zbb / Zbs
            Sh1add | Sh2add | Sh3add if rd != 0 => {
                let sh = match i.op { Sh1add => 1, Sh2add => 2, _ => 3 };
                g.ld(RAX, rs1); g.a.shift_imm(Shift::Shl, RAX, sh); if rs2 != 0 { g.a.alu_load(Alu::Add, RAX, x(rs2)); } g.st(rd, RAX);
            }
            Andn | Orn | Xnor if rd != 0 => {
                g.ld(RCX, rs2); g.a.not(RCX); g.ld(RAX, rs1);
                g.a.alu(match i.op { Andn => Alu::And, Orn => Alu::Or, _ => Alu::Xor }, RAX, RCX); g.st(rd, RAX);
            }
            Min | Max | Minu | Maxu if rd != 0 => {
                // keep rs1 unless rs2 is the smaller (larger) one
                let c = match i.op { Min => Cond::G, Max => Cond::L, Minu => Cond::A, _ => Cond::B };
                g.ld(RAX, rs1); g.ld(RCX, rs2); g.a.alu(Alu::Cmp, RAX, RCX); g.a.cmov(c, RAX, RCX); g.st(rd, RAX);
            }
            SextB | SextH | ZextH if rd != 0 => {
                g.ld(RAX, rs1);
                match i.op { SextB => g.a.sext8(RAX, RAX), SextH => g.a.sext16(RAX, RAX), _ => g.a.zext16(RAX, RAX) }
                g.st(rd, RAX);
            }
            Rev8 if rd != 0 => { g.ld(RAX, rs1); g.a.bswap(RAX); g.st(rd, RAX); }
            Clz | Ctz if rd != 0 => {
                // bsr/bsf leave the destination undefined for zero: 32 then
                g.ld(RCX, rs1); g.a.mov_imm(RAX, 32);
                let z = g.a.label();
                g.a.test(RCX, RCX); g.a.jcc(Cond::E, z);
                if i.op == Clz { g.a.bsr(RAX, RCX); g.a.alu_imm(Alu::Xor, RAX, 31); } else { g.a.bsf(RAX, RCX); }
                g.a.bind(z);
                g.st(rd, RAX);
            }
            Bclr | Bset | Binv | Bext if rd != 0 => {
                g.ld(RCX, rs2); g.a.mov_imm(RDX, 1); g.a.shift_cl(Shift::Shl, RDX); g.ld(RAX, rs1);
                match i.op {
                    Bclr => { g.a.not(RDX); g.a.alu(Alu::And, RAX, RDX); }
                    Bset => g.a.alu(Alu::Or, RAX, RDX),
                    Binv => g.a.alu(Alu::Xor, RAX, RDX),
                    _ => { g.a.shift_cl(Shift::Shr, RAX); g.a.alu_imm(Alu::And, RAX, 1); }
                }
                g.st(rd, RAX);
            }
            Bclri | Bseti | Binvi | Bexti if rd != 0 => {
                let b = immu & 31;
                g.ld(RAX, rs1);
                match i.op {
                    Bclri => { if b == 31 { g.a.alu_imm(Alu::And, RAX, i32::MAX); } else { g.a.alu_imm(Alu::And, RAX, !(1i32 << b)); } }
                    Bseti => g.a.alu_imm(Alu::Or, RAX, (1u32 << b) as i32),
                    Binvi => g.a.alu_imm(Alu::Xor, RAX, (1u32 << b) as i32),
                    _ => { if b != 0 { g.a.shift_imm(Shift::Shr, RAX, b as u8); } g.a.alu_imm(Alu::And, RAX, 1); }
                }
                g.st(rd, RAX);
            }
            // ---- Zcmp: the frame inline when it lies in one mapping (and, for a push, in one
            // version page); otherwise the interpreter, which also takes a fault part-way
            CmPush | CmPop | CmPopret | CmPopretz => {
                let regs = crate::decode::zcmp_regs(immu & 0xf);
                let (adj, size) = (immu >> 8, 4 * regs.len() as u32);
                let after = g.a.label();
                let fb = g.fallback_stub(&raw const *block_insn, pc, next, after);
                if !fast { g.a.jmp(fb); }
                g.ld(RSI, 2);
                // the lowest word of the frame: ra
                if i.op == CmPush { g.a.alu_imm(Alu::Sub, RSI, size as i32); } else { g.a.alu_imm(Alu::Add, RSI, adj as i32 - size as i32); }
                tlb_probe(&mut g.a, TLB, size, i.op == CmPush, fb);
                g.a.load_x(R9, mem(RAX, tlb_layout::BASE));
                for (j, &r) in regs.iter().enumerate() {
                    let m = emu_core::jit_x64::mem_idx(R9, R8, 1, 4 * j as i32);
                    if i.op == CmPush { g.ld(RCX, r); g.a.store(m, RCX); } else { g.a.load(RCX, m); g.st(r, RCX); }
                }
                if i.op == CmPush {
                    bump_version(&mut g.a, PVER);
                    let own = g.go_stub(next, pc);
                    let v = g.link.vidx;
                    g.ld(RAX, 2); g.a.alu_imm(Alu::Sub, RAX, adj as i32); g.st(2, RAX);
                    // a push into this block's own code: what follows is fetched again
                    g.a.alu_imm(Alu::Cmp, RCX, v[0] as i32); g.a.jcc(Cond::E, own);
                    if v[1] != v[0] { g.a.alu_imm(Alu::Cmp, RCX, v[1] as i32); g.a.jcc(Cond::E, own); }
                } else {
                    g.a.lea(RAX, mem(RSI, size as i32)); g.st(2, RAX);
                    if i.op == CmPopretz { g.st_imm(10, 0); }
                    if i.op != CmPop {
                        g.ld(RAX, 1); g.a.alu_imm(Alu::And, RAX, -2);
                        g.a.store_imm(mem(CPU, OFF_LAST), pc);
                        let t = g.chain_eax; g.a.jmp(t);
                    }
                }
                g.a.bind(after);
            }
            // ---- Zcmp register moves
            CmMvsa01 => { g.ld(RAX, 10); g.ld(RCX, 11); g.st(rs1, RAX); g.st(rs2, RCX); }
            CmMva01s => { g.ld(RAX, rs1); g.ld(RCX, rs2); g.st(10, RAX); g.st(11, RCX); }
            // ALU instructions whose destination is x0 do nothing
            Addi | Xori | Ori | Andi | Slti | Sltiu | Slli | Srli | Srai | Rori | Add | Sub | Xor | Or | And | Sll | Srl | Sra | Rol | Ror
            | Slt | Sltu | Mul | Mulh | Mulhu | Mulhsu | Div | Divu | Rem | Remu | Sh1add | Sh2add | Sh3add | Andn | Orn | Xnor
            | Min | Max | Minu | Maxu | SextB | SextH | ZextH | Rev8 | Clz | Ctz | Bclr | Bset | Binv | Bext | Bclri | Bseti | Binvi | Bexti => {}

            // ---- loads and stores: the TLB inline, the bus helpers otherwise
            Lb | Lbu | Lh | Lhu | Lw => {
                let (h, size) = match i.op { Lb | Lbu => (H_READ8, 1), Lh | Lhu => (H_READ16, 2), _ => (H_READ32, 4) };
                g.ld(RSI, rs1); if imm != 0 { g.a.alu_imm(Alu::Add, RSI, imm); }
                let (slow, done) = (g.a.label(), g.a.label());
                if fast {
                    tlb_probe(&mut g.a, TLB, size, false, slow);
                    g.a.load_x(R9, mem(RAX, tlb_layout::BASE));
                    let m = emu_core::jit_x64::mem_idx(R9, R8, 1, 0);
                    match i.op { Lb => g.a.load8s(RCX, m), Lbu => g.a.load8u(RCX, m), Lh => g.a.load16s(RCX, m), Lhu => g.a.load16u(RCX, m), _ => g.a.load(RCX, m) }
                    g.st(rd, RCX);
                    g.a.alu(Alu::Xor, FLAG, FLAG);
                    g.a.jmp(done);
                } else { g.a.jmp(slow); }
                flag = true;
                let (tr, op, stale) = (g.exit_trap, i.op, g.go_stub(next, pc));
                let (v, w) = (g.link.vidx, g.link.ver);
                g.stubs.push(Box::new(move |a: &mut Asm| {
                    a.bind(slow);
                    a.store(mem(RSP, F_CTX + 8), RSI);       // the address, for a fault
                    a.mov_x(RDI, BUS); a.mov_imm(RDX, pc);
                    a.call_mem(mem(HELP, h));
                    let fault = a.label();
                    a.bt_imm_x(RAX, 32); a.jcc(Cond::B, fault);
                    nochain_bit(a, 34);
                    a.mov_x(FLAG, RAX); a.shift_imm_x(Shift::Shr, FLAG, 33); a.alu_imm(Alu::And, FLAG, 1);
                    match op { Lb => a.sext8(RAX, RAX), Lh => a.sext16(RAX, RAX), _ => {} }
                    if rd != 0 { a.store(x(rd), RAX); }
                    // a device read may have moved memory (DMA): this block's code too
                    a.alu_mem_imm(Alu::Cmp, mem(PVER, 4 * v[0] as i32), w[0] as i32); a.jcc(Cond::Ne, stale);
                    if v[1] != v[0] { a.alu_mem_imm(Alu::Cmp, mem(PVER, 4 * v[1] as i32), w[1] as i32); a.jcc(Cond::Ne, stale); }
                    a.jmp(done);
                    a.bind(fault);
                    a.mov_x(RDI, CPU); a.mov_imm(RSI, exc::LOAD_ACCESS_FAULT); a.load(RDX, mem(RSP, F_CTX + 8)); a.mov_imm(RCX, pc);
                    a.call_mem(mem(HELP, H_FAULT)); a.jmp(tr);
                }));
                g.a.bind(done);
            }
            Sb | Sh | Sw => {
                let (h, size) = match i.op { Sb => (H_WRITE8, 1), Sh => (H_WRITE16, 2), _ => (H_WRITE32, 4) };
                g.ld(RSI, rs1); if imm != 0 { g.a.alu_imm(Alu::Add, RSI, imm); }
                g.ld(RDX, rs2);
                let (slow, done) = (g.a.label(), g.a.label());
                let own = g.go_stub(next, pc);
                if fast {
                    tlb_probe(&mut g.a, TLB, size, true, slow);
                    g.a.load_x(R9, mem(RAX, tlb_layout::BASE));
                    let m = emu_core::jit_x64::mem_idx(R9, R8, 1, 0);
                    match i.op { Sb => g.a.store8(m, RDX), Sh => g.a.store16(m, RDX), _ => g.a.store(m, RDX) }
                    bump_version(&mut g.a, PVER);
                    g.a.alu(Alu::Xor, FLAG, FLAG);
                    // a store into this block's own code: what follows is fetched again
                    let v = g.link.vidx;
                    g.a.alu_imm(Alu::Cmp, RCX, v[0] as i32); g.a.jcc(Cond::E, own);
                    if v[1] != v[0] { g.a.alu_imm(Alu::Cmp, RCX, v[1] as i32); g.a.jcc(Cond::E, own); }
                    g.a.jmp(done);
                } else { g.a.jmp(slow); }
                flag = true;
                let tr = g.exit_trap;
                let (v, w) = (g.link.vidx, g.link.ver);
                g.stubs.push(Box::new(move |a: &mut Asm| {
                    a.bind(slow);
                    a.store(mem(RSP, F_CTX + 8), RSI);
                    a.mov_x(RDI, BUS); a.mov_imm(RCX, pc);
                    a.call_mem(mem(HELP, h));
                    let fault = a.label();
                    a.test_imm(RAX, 1); a.jcc(Cond::Ne, fault);
                    nochain_bit(a, 2);
                    a.mov(FLAG, RAX); a.shift_imm(Shift::Shr, FLAG, 1); a.alu_imm(Alu::And, FLAG, 1);
                    a.alu_mem_imm(Alu::Cmp, mem(PVER, 4 * v[0] as i32), w[0] as i32); a.jcc(Cond::Ne, own);
                    if v[1] != v[0] { a.alu_mem_imm(Alu::Cmp, mem(PVER, 4 * v[1] as i32), w[1] as i32); a.jcc(Cond::Ne, own); }
                    a.jmp(done);
                    a.bind(fault);
                    a.mov_x(RDI, CPU); a.mov_imm(RSI, exc::STORE_ACCESS_FAULT); a.load(RDX, mem(RSP, F_CTX + 8)); a.mov_imm(RCX, pc);
                    a.call_mem(mem(HELP, H_FAULT)); a.jmp(tr);
                }));
                g.a.bind(done);
            }

            // ---- control transfers
            Jal => { g.st_imm(rd, next); let t = g.go_stub(immu, pc); g.a.jmp(t); fell_through = false; }
            Jalr => {
                g.ld(RAX, rs1); if imm != 0 { g.a.alu_imm(Alu::Add, RAX, imm); } g.a.alu_imm(Alu::And, RAX, -2);
                g.st_imm(rd, next);
                g.a.store_imm(mem(CPU, OFF_LAST), pc);
                let t = g.chain_eax; g.a.jmp(t); fell_through = false;
            }
            Beq | Bne | Blt | Bge | Bltu | Bgeu => {
                let c = match i.op { Beq => Cond::E, Bne => Cond::Ne, Blt => Cond::L, Bge => Cond::Ge, Bltu => Cond::B, _ => Cond::Ae };
                let t = g.go_stub(immu, pc);
                g.ld(RCX, rs1);
                if rs2 == 0 { g.a.alu_imm(Alu::Cmp, RCX, 0); } else { g.a.alu_load(Alu::Cmp, RCX, x(rs2)); }
                g.a.jcc(c, t);
            }

            // ---- everything else: the interpreter
            _ => {
                g.a.mov_x(RDI, CPU); g.a.mov_x(RSI, BUS);
                g.a.mov_imm64(RDX, (&raw const *block_insn) as u64);
                g.a.mov_imm(RCX, pc);
                g.call(H_EXEC);
                g.a.test_imm(RAX, 1); g.a.jcc(Cond::Ne, g.exit_trap);
                nochain_bit(&mut g.a, 2);
                // what the interpreter ran may change interrupt state or arm a hardware loop;
                // those instructions end blocks, and a block that ends with one does not chain
                last_fallback = idx + 1 == count;
                g.a.mov(FLAG, RAX); g.a.shift_imm(Shift::Shr, FLAG, 1); g.a.alu_imm(Alu::And, FLAG, 1);
                g.a.alu_mem_imm(Alu::Cmp, mem(CPU, OFF_PC), next as i32); g.a.jcc(Cond::Ne, g.exit_left);
                g.a.test(FLAG, FLAG); g.a.jcc(Cond::Ne, g.exit_left);
                if !last_fallback { g.own_code_check(next, pc); }
                fell_through = false;
            }
        }
        if fell_through && flag { let nx = g.left_stub(next, pc); g.a.test(FLAG, FLAG); g.a.jcc(Cond::Ne, nx); }
        prev = pc;
        pc = next;
    }
    // fell off the end of the block: on into the next one, unless the interpreter ran the last
    // instruction (its pc is stored already)
    if last_fallback { g.a.mov_imm(RAX, EXIT_END); g.a.jmp(exit); }
    else { g.a.store_imm(mem(CPU, OFF_LAST), prev); g.a.mov_imm(RAX, pc); g.a.jmp(chain_eax); }

    // entered from another block: this block's code must still be what is in memory
    g.a.bind(chain_prep);
    {
        let stale = g.a.label();
        let (v, w) = (g.link.vidx, g.link.ver);
        g.a.alu_mem_imm(Alu::Cmp, mem(PVER, 4 * v[0] as i32), w[0] as i32); g.a.jcc(Cond::Ne, stale);
        if v[1] != v[0] { g.a.alu_mem_imm(Alu::Cmp, mem(PVER, 4 * v[1] as i32), w[1] as i32); g.a.jcc(Cond::Ne, stale); }
        g.a.jmp(body);
        g.a.bind(stale); g.a.mov_imm(RAX, EXIT_LEFT); g.a.jmp(exit);        // the pc is already ours
    }

    // the next block, when the dispatch may go on into it: eax = its pc
    g.a.bind(chain_eax);
    {
        let out = g.a.label();
        g.a.store(mem(CPU, OFF_PC), RAX);
        g.a.alu_mem_imm(Alu::Cmp, mem(RSP, F_NOCHAIN), 0); g.a.jcc(Cond::Ne, out);
        g.a.load_x(RDX, mem(RSP, F_CTX));
        g.a.alu_mem_imm(Alu::Cmp, mem(RDX, CTX_OK), 0); g.a.jcc(Cond::E, out);
        g.a.test(LEFT, LEFT); g.a.jcc(Cond::E, out);
        // a stub or probe there: the machine looks at every block start
        g.a.mov(RCX, RAX); g.a.shift_imm(Shift::Shr, RCX, 2); g.a.load_x(R8, mem(CPU, OFF_BLOOM)); g.a.bt_x(R8, RCX); g.a.jcc(Cond::B, out);
        chain_lookup(&mut g.a, RDX, CTX_ENTRIES, CTX_CODE, emu_core::blocks::Hash::Mul(crate::block::ENTRY_BITS), out);
        g.a.bind(out); g.a.mov_imm(RAX, EXIT_LEFT); g.a.jmp(exit);
    }

    // shared exits
    g.a.bind(exit_trap); g.a.mov_imm(RAX, EXIT_TRAP); g.a.jmp(exit);
    g.a.bind(exit_left); g.a.mov_imm(RAX, EXIT_LEFT); g.a.jmp(exit);
    g.a.bind(left_eax); g.a.store(mem(CPU, OFF_PC), RAX); g.a.mov_imm(RAX, EXIT_LEFT); g.a.jmp(exit);
    g.a.bind(cut_eax); g.a.store(mem(CPU, OFF_PC), RAX); g.a.store_imm(mem(CPU, OFF_CUT_EI), g.link.ei); g.a.mov_imm(RAX, EXIT_CUT); g.a.jmp(exit);
    g.a.bind(exit);
    g.a.shift_imm(Shift::Shl, RAX, 16);
    g.a.load(RCX, mem(RSP, F_BUDGET)); g.a.alu(Alu::Sub, RCX, LEFT); g.a.alu(Alu::Or, RAX, RCX);
    g.a.alu_imm_x(Alu::Add, RSP, FRAME);
    for r in [R15, R14, R13, R12, RBX, RBP] { g.a.pop(r); }
    g.a.ret();
    for s in std::mem::take(&mut g.stubs) { s(&mut g.a); }
    let bytes = g.a.finish();
    debug_assert!(bytes.len() <= MAX_BLOCK_CODE);
    cc.write(&bytes).map(|off| off + CHAIN_ENTRY as u32)
}

/// Run compiled code. Returns `done | exit << 16` (`emu_core::blocks`).
///
/// # Safety
/// `code` must be an entry point of live code produced by `compile` in a cache that stays
/// alive and is not reset while the code runs, `entry` an instruction offset recorded by that
/// compilation, and the `BlockInsn` slice it was compiled from must stay alive and unmoved. `h`
/// must come from `Helpers::new::<B>()`. Code compiled with `fast` needs `Some(fm)` describing
/// `bus` for the duration of the call; `chain` must name this CPU's entry table and code cache.
pub unsafe fn run<B: Bus>(code: *const u8, cpu: &mut Cpu, bus: &mut B, h: &Helpers, budget: u32, entry: u32, fm: Option<FastMem>, chain: &ChainCtx) -> u32 {
    // SAFETY: the caller guarantees that `code` names a live compiled entry point with this ABI.
    let f: extern "C" fn(*mut Cpu, *mut B, *const Helpers, u32, u32, *const TlbEntry, *mut u32, *const ChainCtx) -> u32 = unsafe { std::mem::transmute(code) };
    let (tlb, pv) = match fm { Some(m) => (m.tlb, m.page_ver), None => (std::ptr::null(), std::ptr::null_mut()) };
    f(cpu, bus, h, budget, entry, tlb, pv, chain)
}
