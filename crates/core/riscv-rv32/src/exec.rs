//! The interpreter. One instruction per `step()`; 1 instruction = 1 cycle, as in the Xtensa core.

use crate::bus::{Bus, Fault};
use crate::decode::{decode, zcmp_regs, Insn, Op};
use crate::fpu;
use crate::state::{exc, Cpu};
use emu_core::{CacheOperation, ControlEvent, ControlEventKind, StepKind, StepOutcome};

pub use emu_core::Trap;

macro_rules! ld {
    ($cpu:expr, $bus:expr, $f:ident, $addr:expr, $pc:expr) => {
        match $bus.$f($addr) {
            Ok(v) => v,
            Err(_) => { $cpu.trap(exc::LOAD_ACCESS_FAULT, $addr, $pc); return Err(Trap::Exception(exc::LOAD_ACCESS_FAULT)); }
        }
    };
}
macro_rules! st {
    ($cpu:expr, $bus:expr, $f:ident, $addr:expr, $v:expr, $pc:expr) => {
        if $bus.$f($addr, $v).is_err() {
            $cpu.trap(exc::STORE_ACCESS_FAULT, $addr, $pc);
            return Err(Trap::Exception(exc::STORE_ACCESS_FAULT));
        }
    };
}

/// Execute one instruction.
/// Why an instruction was illegal, in Espressif's `EXT_ILL` CSR (0x7F0; the bits of ESP-IDF
/// `riscv/vectors.S`): the FPU, a hardware loop or the PIE was off. FP loads and stores count as
/// FPU instructions, as on v3 silicon (v1 leaves them out, a bug ESP-IDF works around by decoding
/// `mtval`; not modelled).
pub const EXT_ILL_FPU: u32 = 1;
pub const EXT_ILL_HWLP: u32 = 2;
pub const EXT_ILL_PIE: u32 = 4;

pub fn step<B: Bus>(cpu: &mut Cpu, bus: &mut B) -> Result<(), Trap> { step_outcome(cpu, bus).result() }

/// The single-step interpreter's `Core::run`: one instruction at a time, but like a block: stop
/// when the bus reports that an interrupt line may have moved, so the machine re-derives the
/// core's input before the next instruction, and at a pc the machine wants to see first (a stub
/// or a probe), so it is exact there too. The oracle `block::run` must agree with.
pub fn run_steps<B: Bus>(cpu: &mut Cpu, bus: &mut B, budget: u32) -> (u32, Option<Trap>) {
    for i in 0..budget {
        if let Err(t) = step(cpu, bus) { return (i + 1, Some(t)); }
        if bus.block_break() || (cpu.boundary_bloom != 0 && cpu.boundary_bloom & emu_core::core::pc_bit(cpu.pc) != 0) { return (i + 1, None); }
    }
    (budget, None)
}

/// Execute one slow-path event and retain its exact fetch window and trap timing.
pub fn step_outcome<B: Bus>(cpu: &mut Cpu, bus: &mut B) -> StepOutcome {
    let pc = cpu.pc;
    // The SoC's INTC decides enable/priority and hands us the line (`Core::set_irq`); the CPU
    // only gates on mstatus.MIE.
    if cpu.waiting || cpu.mie_enabled() {
        if let Some(line) = cpu.irq.filter(|&l| cpu.level_admits(l)) {
            cpu.waiting = false;
            if cpu.mie_enabled() {
                cpu.insn_count += 1; cpu.cycle_count += 1;
                let id = line & if cpu.clic { 0xfff } else { 31 };
                cpu.trap(0x8000_0000 | id, 0, pc);
                if cpu.clic {
                    cpu.mil = (line >> 16) as u8;
                    // selective hardware vectoring: the handler's address is the word at
                    // mtvt + 4 * id, fetched with mcause.minhv set until it arrives
                    if line & (1 << 12) != 0 {
                        cpu.minhv = true;
                        match bus.read32(cpu.mtvt.wrapping_add(4 * id)) {
                            Ok(target) => { cpu.minhv = false; cpu.pc = target & !1; }
                            Err(_) => {
                                let epc = cpu.mepc;
                                cpu.trap(exc::INSN_ACCESS_FAULT, cpu.mtvt.wrapping_add(4 * id), epc);
                            }
                        }
                    }
                }
                return StepOutcome { pc, next_pc: cpu.pc, bytes: None, length: 0, kind: StepKind::TrapBefore(Trap::Interrupt(id)), control: None };
            }
        }
    }
    if cpu.waiting {
        cpu.insn_count += 1; cpu.cycle_count += 1;
        return StepOutcome { pc, next_pc: pc, bytes: None, length: 0, kind: StepKind::Idle, control: None };
    }

    bus.note_pc(pc);
    let bytes = match bus.fetch(pc) {
        Ok(b) => b,
        Err(_) => {
            cpu.insn_count += 1; cpu.cycle_count += 1;
            cpu.trap(exc::INSN_ACCESS_FAULT, pc, pc);
            return StepOutcome { pc, next_pc: cpu.pc, bytes: None, length: 0, kind: StepKind::TrapBefore(Trap::Exception(exc::INSN_ACCESS_FAULT)), control: None };
        }
    };
    let i = decode_for(cpu, pc, bytes);
    cpu.insn_count += 1; cpu.cycle_count += 1;
    let control = if i.op == Op::FenceI {
        Some(ControlEvent { kind: ControlEventKind::Cache(CacheOperation::FenceInstruction), address: 0 })
    } else { None };
    let result = exec_insn(cpu, bus, &i, pc);
    let kind = match result {
        Ok(()) => { cpu.retired_count += 1; StepKind::Retired }
        Err(trap) => StepKind::TrapDuring(trap),
    };
    StepOutcome { pc, next_pc: cpu.pc, bytes: Some(bytes), length: i.len, kind, control }
}

#[inline]
pub fn exec_insn<B: Bus>(cpu: &mut Cpu, bus: &mut B, i: &Insn, pc: u32) -> Result<(), Trap> {
    use Op::*;
    let next = pc.wrapping_add(i.len as u32);
    let a = cpu.get(i.rs1);
    let b = cpu.get(i.rs2);
    let imm = i.imm;
    let immu = imm as u32;
    let mut new_pc = next;

    match i.op {
        Illegal => { cpu.trap(exc::ILLEGAL_INSN, i.raw, pc); return Err(Trap::Exception(exc::ILLEGAL_INSN)); }

        Lui => cpu.set(i.rd, immu),
        Auipc => cpu.set(i.rd, pc.wrapping_add(immu)),
        Jal => { cpu.set(i.rd, next); new_pc = immu; }
        Jalr => { let t = a.wrapping_add(immu) & !1; cpu.set(i.rd, next); new_pc = t; }

        Beq => if a == b { new_pc = immu },
        Bne => if a != b { new_pc = immu },
        Blt => if (a as i32) < (b as i32) { new_pc = immu },
        Bge => if (a as i32) >= (b as i32) { new_pc = immu },
        Bltu => if a < b { new_pc = immu },
        Bgeu => if a >= b { new_pc = immu },

        Lb => { let ad = a.wrapping_add(immu); let v = ld!(cpu, bus, read8, ad, pc); cpu.set(i.rd, v as i8 as i32 as u32); }
        Lh => { let ad = a.wrapping_add(immu); let v = ld!(cpu, bus, read16, ad, pc); cpu.set(i.rd, v as i16 as i32 as u32); }
        Lw => { let ad = a.wrapping_add(immu); let v = ld!(cpu, bus, read32, ad, pc); cpu.set(i.rd, v); }
        Lbu => { let ad = a.wrapping_add(immu); let v = ld!(cpu, bus, read8, ad, pc); cpu.set(i.rd, v as u32); }
        Lhu => { let ad = a.wrapping_add(immu); let v = ld!(cpu, bus, read16, ad, pc); cpu.set(i.rd, v as u32); }
        Sb => { let ad = a.wrapping_add(immu); st!(cpu, bus, write8, ad, b as u8, pc); }
        Sh => { let ad = a.wrapping_add(immu); st!(cpu, bus, write16, ad, b as u16, pc); }
        Sw => { let ad = a.wrapping_add(immu); st!(cpu, bus, write32, ad, b, pc); }

        Addi => cpu.set(i.rd, a.wrapping_add(immu)),
        Slti => cpu.set(i.rd, ((a as i32) < imm) as u32),
        Sltiu => cpu.set(i.rd, (a < immu) as u32),
        Xori => cpu.set(i.rd, a ^ immu),
        Ori => cpu.set(i.rd, a | immu),
        Andi => cpu.set(i.rd, a & immu),
        Slli => cpu.set(i.rd, a << (immu & 31)),
        Srli => cpu.set(i.rd, a >> (immu & 31)),
        Srai => cpu.set(i.rd, ((a as i32) >> (immu & 31)) as u32),

        Add => cpu.set(i.rd, a.wrapping_add(b)),
        Sub => cpu.set(i.rd, a.wrapping_sub(b)),
        Sll => cpu.set(i.rd, a << (b & 31)),
        Slt => cpu.set(i.rd, ((a as i32) < (b as i32)) as u32),
        Sltu => cpu.set(i.rd, (a < b) as u32),
        Xor => cpu.set(i.rd, a ^ b),
        Srl => cpu.set(i.rd, a >> (b & 31)),
        Sra => cpu.set(i.rd, ((a as i32) >> (b & 31)) as u32),
        Or => cpu.set(i.rd, a | b),
        And => cpu.set(i.rd, a & b),

        Mul => cpu.set(i.rd, a.wrapping_mul(b)),
        Mulh => cpu.set(i.rd, (((a as i32 as i64) * (b as i32 as i64)) >> 32) as u32),
        Mulhsu => cpu.set(i.rd, (((a as i32 as i64) * (b as u64 as i64)) >> 32) as u32),
        Mulhu => cpu.set(i.rd, (((a as u64) * (b as u64)) >> 32) as u32),
        // RISC-V defines division by zero and the signed overflow case, rather than trapping
        Div => cpu.set(i.rd, if b == 0 { u32::MAX } else if a == 0x8000_0000 && b == u32::MAX { a } else { ((a as i32).wrapping_div(b as i32)) as u32 }),
        Divu => { #[allow(clippy::manual_checked_ops, reason = "RISC-V defines division by zero as an architectural result")] let v = if b == 0 { u32::MAX } else { a / b }; cpu.set(i.rd, v); }
        Rem => cpu.set(i.rd, if b == 0 { a } else if a == 0x8000_0000 && b == u32::MAX { 0 } else { ((a as i32).wrapping_rem(b as i32)) as u32 }),
        Remu => cpu.set(i.rd, if b == 0 { a } else { a % b }),

        Fence | FenceI => {}

        // RV32A. The reservation remembers the loaded value too, and SC succeeds only while memory
        // still holds it: on a chip with two cores the other one may have stored there in between
        // (the cores run in turns). This is how QEMU implements SC (a compare-and-swap against the
        // LR value); it lets an A-B-A change through, which no lock built on LR/SC can observe.
        // An LR/SC or AMO address must be aligned: else the address-misaligned exception, which
        // for SC and the AMOs is the store/AMO one (6), as are their access faults (7)
        // (Unprivileged ISA 20191213 § 8.2, 8.4; Privileged ISA table 3.6).
        LrW | ScW | AmoSwapW | AmoAddW | AmoXorW | AmoAndW | AmoOrW | AmoMinW | AmoMaxW | AmoMinuW | AmoMaxuW if a & 3 != 0 => {
            let cause = if i.op == LrW { exc::LOAD_MISALIGNED } else { exc::STORE_MISALIGNED };
            cpu.trap(cause, a, pc); return Err(Trap::Exception(cause));
        }
        LrW => { let v = ld!(cpu, bus, read32, a, pc); cpu.reservation = Some((a, v)); cpu.set(i.rd, v); }
        ScW => {
            let held = match cpu.reservation { Some((ra, v)) if ra == a => bus.read32(a).ok() == Some(v), _ => false };
            if held { st!(cpu, bus, write32, a, b, pc); cpu.set(i.rd, 0); } else { cpu.set(i.rd, 1); }
            cpu.reservation = None;
        }
        AmoSwapW | AmoAddW | AmoXorW | AmoAndW | AmoOrW | AmoMinW | AmoMaxW | AmoMinuW | AmoMaxuW => {
            let old = match bus.read32(a) {
                Ok(v) => v,
                Err(_) => { cpu.trap(exc::STORE_ACCESS_FAULT, a, pc); return Err(Trap::Exception(exc::STORE_ACCESS_FAULT)); }
            };
            let new = match i.op {
                AmoSwapW => b, AmoAddW => old.wrapping_add(b), AmoXorW => old ^ b, AmoAndW => old & b, AmoOrW => old | b,
                AmoMinW => if (old as i32) < (b as i32) { old } else { b },
                AmoMaxW => if (old as i32) > (b as i32) { old } else { b },
                AmoMinuW => old.min(b), _ => old.max(b),
            };
            st!(cpu, bus, write32, a, new, pc);
            cpu.set(i.rd, old);
        }

        // ---- RV32F: illegal while mstatus.FS is off (FreeRTOS saves the FPU lazily on that trap)
        Flw | Fsw | FmaddS | FmsubS | FnmsubS | FnmaddS | FaddS | FsubS | FmulS | FdivS | FsqrtS | FsgnjS | FsgnjnS | FsgnjxS
        | FminS | FmaxS | FcvtWS | FcvtWuS | FmvXW | FeqS | FltS | FleS | FclassS | FcvtSW | FcvtSWu | FmvWX if !cpu.fpu_on() => {
            cpu.ext_ill |= EXT_ILL_FPU;
            cpu.trap(exc::ILLEGAL_INSN, i.raw, pc); return Err(Trap::Exception(exc::ILLEGAL_INSN));
        }
        Flw => { let ad = a.wrapping_add(immu); let v = ld!(cpu, bus, read32, ad, pc); cpu.f[i.rd as usize] = v; cpu.fpu_dirty(); }
        Fsw => { let ad = a.wrapping_add(immu); st!(cpu, bus, write32, ad, cpu.f[i.rs2 as usize], pc); }
        FmaddS | FmsubS | FnmsubS | FnmaddS | FaddS | FsubS | FmulS | FdivS | FsqrtS | FsgnjS | FsgnjnS | FsgnjxS | FminS | FmaxS
        | FcvtSW | FcvtSWu | FmvWX => {
            let (fa, fb, fc) = (cpu.f[i.rs1 as usize], cpu.f[i.rs2 as usize], cpu.f[((immu >> 8) & 31) as usize]);
            // the rounding mode: the instruction's, or frm for DYN (7); 5 and 6, and DYN with an
            // frm above 4, are reserved: illegal (Unprivileged ISA 20191213 § 11.2)
            let rm = match immu & 7 { 7 => (cpu.fcsr >> 5) & 7, rm => rm };
            let rounds = !matches!(i.op, FsgnjS | FsgnjnS | FsgnjxS | FminS | FmaxS | FmvWX);
            if rounds && rm > 4 { cpu.trap(exc::ILLEGAL_INSN, i.raw, pc); return Err(Trap::Exception(exc::ILLEGAL_INSN)); }
            let (r, flags) = match i.op {
                FmaddS => fpu::fma(fa, fb, fc, false, false, rm),
                FmsubS => fpu::fma(fa, fb, fc, false, true, rm),
                FnmsubS => fpu::fma(fa, fb, fc, true, false, rm),
                FnmaddS => fpu::fma(fa, fb, fc, true, true, rm),
                FaddS => fpu::add(fa, fb, rm), FsubS => fpu::sub(fa, fb, rm), FmulS => fpu::mul(fa, fb, rm), FdivS => fpu::div(fa, fb, rm),
                FsqrtS => fpu::sqrt(fa, rm),
                FsgnjS => ((fa & 0x7fff_ffff) | (fb & 0x8000_0000), 0),
                FsgnjnS => ((fa & 0x7fff_ffff) | (!fb & 0x8000_0000), 0),
                FsgnjxS => (fa ^ (fb & 0x8000_0000), 0),
                FminS => fpu::min(fa, fb, false), FmaxS => fpu::min(fa, fb, true),
                FcvtSW => fpu::from_int(a, true, rm), FcvtSWu => fpu::from_int(a, false, rm),
                _ => (a, 0),                                         // fmv.w.x
            };
            cpu.f[i.rd as usize] = r; cpu.fpu_dirty(); cpu.fflags(flags);
        }
        FcvtWS | FcvtWuS | FmvXW | FeqS | FltS | FleS | FclassS => {
            let (fa, fb) = (cpu.f[i.rs1 as usize], cpu.f[i.rs2 as usize]);
            let rm = match immu & 7 { 7 => (cpu.fcsr >> 5) & 7, rm => rm };
            if matches!(i.op, FcvtWS | FcvtWuS) && rm > 4 { cpu.trap(exc::ILLEGAL_INSN, i.raw, pc); return Err(Trap::Exception(exc::ILLEGAL_INSN)); }
            let (r, flags) = match i.op {
                FcvtWS => fpu::to_int(fa, rm, true), FcvtWuS => fpu::to_int(fa, rm, false),
                FeqS => fpu::compare(fa, fb, fpu::Compare::Eq), FltS => fpu::compare(fa, fb, fpu::Compare::Lt), FleS => fpu::compare(fa, fb, fpu::Compare::Le),
                FclassS => (fpu::class(fa), 0),
                _ => (fa, 0),                                        // fmv.x.w
            };
            cpu.set(i.rd, r); cpu.fflags(flags);
        }

        // ---- Zba / Zbb / Zbs
        Sh1add => cpu.set(i.rd, (a << 1).wrapping_add(b)),
        Sh2add => cpu.set(i.rd, (a << 2).wrapping_add(b)),
        Sh3add => cpu.set(i.rd, (a << 3).wrapping_add(b)),
        Andn => cpu.set(i.rd, a & !b), Orn => cpu.set(i.rd, a | !b), Xnor => cpu.set(i.rd, !(a ^ b)),
        Clz => cpu.set(i.rd, a.leading_zeros()), Ctz => cpu.set(i.rd, a.trailing_zeros()), Cpop => cpu.set(i.rd, a.count_ones()),
        Max => cpu.set(i.rd, (a as i32).max(b as i32) as u32), Maxu => cpu.set(i.rd, a.max(b)),
        Min => cpu.set(i.rd, (a as i32).min(b as i32) as u32), Minu => cpu.set(i.rd, a.min(b)),
        SextB => cpu.set(i.rd, a as i8 as i32 as u32), SextH => cpu.set(i.rd, a as i16 as i32 as u32), ZextH => cpu.set(i.rd, a & 0xffff),
        Rol => cpu.set(i.rd, a.rotate_left(b & 31)), Ror => cpu.set(i.rd, a.rotate_right(b & 31)), Rori => cpu.set(i.rd, a.rotate_right(immu & 31)),
        OrcB => cpu.set(i.rd, (0..4).fold(0, |r, k| if (a >> (8 * k)) & 0xff != 0 { r | 0xff << (8 * k) } else { r })),
        Rev8 => cpu.set(i.rd, a.swap_bytes()),
        Bclr => cpu.set(i.rd, a & !(1 << (b & 31))), Bclri => cpu.set(i.rd, a & !(1 << (immu & 31))),
        Bext => cpu.set(i.rd, (a >> (b & 31)) & 1), Bexti => cpu.set(i.rd, (a >> (immu & 31)) & 1),
        Binv => cpu.set(i.rd, a ^ (1 << (b & 31))), Binvi => cpu.set(i.rd, a ^ (1 << (immu & 31))),
        Bset => cpu.set(i.rd, a | (1 << (b & 31))), Bseti => cpu.set(i.rd, a | (1 << (immu & 31))),

        // ---- Zcmp: registers go below sp from the highest-numbered down (Zc 1.0, cm.push), so
        // ra is the lowest word; pop reads them back from the top of the adjusted frame.
        CmPush => {
            let (regs, adj) = (zcmp_regs(immu & 0xf), immu >> 8);
            let sp = cpu.get(2);
            let mut addr = sp.wrapping_sub(4);
            for &r in regs.iter().rev() { let v = cpu.get(r); st!(cpu, bus, write32, addr, v, pc); addr = addr.wrapping_sub(4); }
            cpu.set(2, sp.wrapping_sub(adj));
        }
        CmPop | CmPopret | CmPopretz => {
            let (regs, adj) = (zcmp_regs(immu & 0xf), immu >> 8);
            let sp = cpu.get(2).wrapping_add(adj);
            let mut addr = sp.wrapping_sub(4);
            for &r in regs.iter().rev() { let v = ld!(cpu, bus, read32, addr, pc); cpu.set(r, v); addr = addr.wrapping_sub(4); }
            cpu.set(2, sp);
            if i.op == CmPopretz { cpu.set(10, 0); }
            if i.op != CmPop { new_pc = cpu.get(1) & !1; }
        }
        CmMvsa01 => { let (x, y) = (cpu.get(10), cpu.get(11)); cpu.set(i.rs1, x); cpu.set(i.rs2, y); }
        CmMva01s => { let (x, y) = (a, b); cpu.set(10, x); cpu.set(11, y); }
        // ---- Zcmt: the target is the word at jvt + 4 × index; cm.jalt links ra. The table is
        // instruction memory, so a fault on it is an instruction access fault (Zc 1.0.4, jvt;
        // QEMU target/riscv/zce_helper.c `cm_jalt`)
        CmJt | CmJalt => {
            let entry = cpu.jvt.wrapping_add(4 * immu);
            let Ok(target) = bus.read32(entry) else {
                cpu.trap(exc::INSN_ACCESS_FAULT, entry, pc);
                return Err(Trap::Exception(exc::INSN_ACCESS_FAULT));
            };
            if i.op == CmJalt { cpu.set(1, next); }
            new_pc = target & !1;
        }

        // ---- Xesploop: illegal while mhwloop_state_reg.STATE is off; any use makes it dirty
        LpStarti | LpEndi | LpCount | LpCounti | LpSetup | LpSetupi if cpu.hwlp_state & 3 == 0 => {
            cpu.ext_ill |= EXT_ILL_HWLP;
            cpu.trap(exc::ILLEGAL_INSN, i.raw, pc); return Err(Trap::Exception(exc::ILLEGAL_INSN));
        }
        LpStarti | LpEndi | LpCount | LpCounti | LpSetup | LpSetupi => {
            let l = &mut cpu.hwlp[(i.rd & 1) as usize];
            match i.op {
                LpStarti => l[0] = immu,
                LpEndi => l[1] = immu,
                LpCount => l[2] = a & 0xff_ffff,
                LpCounti => l[2] = immu,
                LpSetup => { l[0] = next; l[1] = immu; l[2] = a & 0xff_ffff; }
                _ => { l[0] = next; l[1] = immu; l[2] = i.raw >> 20; }
            }
            cpu.hwlp_state |= 3;
        }

        // ---- Xesppie: illegal without the unit or while it is off (lazy context switch)
        Pie => {
            let Some((version, _)) = cpu.pie.as_ref().map(|(v, s)| (*v, s)) else { cpu.trap(exc::ILLEGAL_INSN, i.raw, pc); return Err(Trap::Exception(exc::ILLEGAL_INSN)) };
            if cpu.pie_state & 3 == 0 { cpu.ext_ill |= EXT_ILL_PIE; cpu.trap(exc::ILLEGAL_INSN, i.raw, pc); return Err(Trap::Exception(exc::ILLEGAL_INSN)); }
            let state = &mut cpu.pie.as_mut().unwrap().1;
            match crate::pie::execute(version, i.raw, crate::pie::Regs { x: &mut cpu.x, pie: state }, bus) {
                crate::pie::Outcome::Done => { cpu.pie_state = 3; }
                crate::pie::Outcome::Illegal => { cpu.trap(exc::ILLEGAL_INSN, i.raw, pc); return Err(Trap::Exception(exc::ILLEGAL_INSN)); }
                crate::pie::Outcome::IllegalOperand => { cpu.trap(exc::PIE_ILLEGAL_OPERAND, i.raw, pc); return Err(Trap::Exception(exc::PIE_ILLEGAL_OPERAND)); }
                crate::pie::Outcome::Unimplemented => return Err(Trap::Unimplemented(pc, i.raw)),
                crate::pie::Outcome::Fault(addr, store) => {
                    let cause = if store { exc::STORE_ACCESS_FAULT } else { exc::LOAD_ACCESS_FAULT };
                    cpu.trap(cause, addr, pc); return Err(Trap::Exception(cause));
                }
            }
        }

        Ecall => { cpu.trap(exc::ECALL_M, 0, pc); return Err(Trap::Exception(exc::ECALL_M)); }
        Ebreak if cpu.debugger => { cpu.pc = pc; return Err(Trap::Debug(pc)); }
        Ebreak => { cpu.trap(exc::BREAKPOINT, pc, pc); return Err(Trap::Ebreak(pc)); }
        Mret => { cpu.mret(); return Ok(()); }
        Wfi => { cpu.waiting = true; }

        // the FP CSRs are part of the FPU: off with it
        Csrrw | Csrrs | Csrrc | Csrrwi | Csrrsi | Csrrci if (1..=3).contains(&immu) && cpu.has_f() && !cpu.fpu_on() => {
            cpu.ext_ill |= EXT_ILL_FPU;
            cpu.trap(exc::ILLEGAL_INSN, i.raw, pc); return Err(Trap::Exception(exc::ILLEGAL_INSN));
        }
        // the hardware loops' CSRs likewise: "accessing HWLP configuration CSRs will cause an illegal
        // instruction exception" while the unit's STATE is off (ESP32-P4 TRM v1.0 § 2.7.1.3)
        Csrrw | Csrrs | Csrrc | Csrrwi | Csrrsi | Csrrci
            if cpu.hwlp_state & 3 == 0 && cpu.has_hwlp() && matches!(immu, 0x7c6..=0x7cb | 0x8c0..=0x8c5) => {
            cpu.ext_ill |= EXT_ILL_HWLP;
            cpu.trap(exc::ILLEGAL_INSN, i.raw, pc); return Err(Trap::Exception(exc::ILLEGAL_INSN));
        }
        // a write to a read-only CSR (number bits 11:10 = 3) is an illegal instruction, also
        // csrrs/csrrc with a non-zero source (Privileged ISA 20211203 § 2.1, 2.2)
        Csrrw | Csrrs | Csrrc | Csrrwi | Csrrsi | Csrrci if immu >> 10 == 3 && (matches!(i.op, Csrrw | Csrrwi) || i.rs1 != 0) => {
            cpu.trap(exc::ILLEGAL_INSN, i.raw, pc); return Err(Trap::Exception(exc::ILLEGAL_INSN));
        }
        Csrrw | Csrrs | Csrrc | Csrrwi | Csrrsi | Csrrci => {
            let n = immu;
            let src = if matches!(i.op, Csrrwi | Csrrsi | Csrrci) { i.rs1 as u32 } else { a };
            // A read is only skipped for csrrw with rd = x0; a write only for set/clear with a
            // zero source operand — which is how firmware reads a CSR without disturbing it.
            let old = if matches!(i.op, Csrrw | Csrrwi) && i.rd == 0 { 0 } else { cpu.read_csr(n) };
            let write = match i.op {
                Csrrw | Csrrwi => Some(src),
                Csrrs | Csrrsi => if i.rs1 != 0 { Some(old | src) } else { None },
                _ => if i.rs1 != 0 { Some(old & !src) } else { None },
            };
            if let Some(v) = write { cpu.write_csr(n, v); }
            cpu.set(i.rd, old);
        }
    }
    cpu.pc = new_pc;
    // A hardware loop's last instruction, falling through: back to the start while iterations
    // remain (loop 0, the inner one, first when both end here), unless the unit is off, when what
    // its CSRs hold is not valid (another task's loop, say). TRM v1.0 § 2.7.1.
    if new_pc == next && (cpu.hwlp[0][2] | cpu.hwlp[1][2]) != 0 && cpu.hwlp_state & 3 != 0 {
        for l in 0..2 {
            let [start, end, count] = cpu.hwlp[l];
            if count != 0 && end == pc {
                cpu.hwlp[l][2] = count - 1;
                if count > 1 { cpu.pc = start; }
                break;
            }
        }
    }
    Ok(())
}

/// `decode` for a core: the C3 is RV32IMC (its TRM's CPU chapter; ESP-IDF v5.5, 8489484d,
/// tools/cmake/toolchain-esp32c3.cmake builds it with -march=rv32imc_zicsr_zifencei, and
/// components/riscv/include/riscv/rv_utils.h falls back from LR/SC when `__riscv_atomic` is
/// unset), so the A extension and the Zcb, Zcmp, Zcmt and Zb* encodings of the later cores are
/// illegal there, which QEMU's esp32c3 machine runs (blocks decode through this too, so compiled
/// code agrees).
#[inline]
pub fn decode_for(cpu: &Cpu, pc: u32, bytes: [u8; 4]) -> Insn { decode_core(cpu.misa == crate::state::MISA_RV32IMC, pc, bytes) }

/// `decode_for` with the core named: `c3` for the RV32IMC core.
#[inline]
pub fn decode_core(c3: bool, pc: u32, bytes: [u8; 4]) -> Insn {
    let i = decode(pc, bytes);
    if c3 && p4_only(&i) { Insn { op: Op::Illegal, comp: crate::decode::Comp::None, ..i } } else { i }
}

/// The A, Zcb, Zcmp, Zcmt, Zba, Zbb and Zbs instructions.
#[inline]
fn p4_only(i: &Insn) -> bool {
    use crate::decode::Comp;
    use Op::*;
    matches!(i.comp, Comp::Lbu | Comp::Lhu | Comp::Lh | Comp::Sb | Comp::Sh | Comp::ZextB | Comp::SextB | Comp::ZextH | Comp::SextH | Comp::Not | Comp::Mul)
        || matches!(i.op, LrW | ScW | AmoSwapW | AmoAddW | AmoXorW | AmoAndW | AmoOrW | AmoMinW | AmoMaxW | AmoMinuW | AmoMaxuW
            | CmPush | CmPop | CmPopret | CmPopretz | CmMvsa01 | CmMva01s | CmJt | CmJalt
            | Sh1add | Sh2add | Sh3add | Andn | Orn | Xnor | Clz | Ctz | Cpop | Max | Maxu | Min | Minu | SextB | SextH | ZextH
            | Rol | Ror | Rori | OrcB | Rev8 | Bclr | Bclri | Bext | Bexti | Binv | Binvi | Bset | Bseti)
}

/// So the SoC can report a bus error without knowing the trap encoding.
pub fn fault_cause(f: Fault, store: bool) -> u32 {
    match f {
        Fault::Misaligned => if store { exc::STORE_MISALIGNED } else { exc::LOAD_MISALIGNED },
        _ => if store { exc::STORE_ACCESS_FAULT } else { exc::LOAD_ACCESS_FAULT },
    }
}
