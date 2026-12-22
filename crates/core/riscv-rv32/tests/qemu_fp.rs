//! Every RV32F operation in every rounding mode against QEMU (`-M virt`), by the hundred thousand:
//! where `qemu_diff` steps single instructions through the GDB stub, here one guest program holds
//! a batch of cases. Each loads three operands and `fcsr`, runs one instruction and stores the
//! result and `fcsr`; QEMU runs it to a breakpoint, this crate's interpreter and its blocks (compiled
//! where the host has the JIT) run the same bytes, and the memory all leave must be the same.
//!
//! Ignored: it needs QEMU (`sh scripts/qemu-oracle.sh setup`, then `M5EMU_QEMU=<dir>`).
//! `QEMU_FP_CASES` (default 2,000,000), `QEMU_DIFF_SEED`.
use emu_core::oracle::Qemu;
use emu_core::Core;
use riscv_rv32::{Cpu, FlatRam};
use std::collections::BTreeMap;

const RAM: u32 = 0x8000_0000;
const CASES: usize = 20_000;
const CASE_DATA: usize = 24;
const DATA: usize = 0x10_0000;
const SIZE: usize = DATA + CASES * CASE_DATA;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 16) as u32 }
    fn below(&mut self, n: u32) -> u32 { self.next() % n }
}

/// Operands where rounding, overflow, underflow and the special cases are: exponents at the ends
/// and near each other, significands of few set bits, all ones, or random.
fn operand(rng: &mut Rng, near: u32) -> u32 {
    let sign = rng.next() & 0x8000_0000;
    let exponent = match rng.below(8) {
        0 => rng.below(3), 1 => 255 - rng.below(3), 2 | 3 => ((near >> 23 & 0xff) + 26 - rng.below(52)).min(255) & 0xff, 4 => 127 + rng.below(32), _ => rng.below(256),
    };
    let fraction = match rng.below(6) {
        0 => 0, 1 => 0x7f_ffff, 2 => 1 << rng.below(23), 3 => 0x7f_ffff ^ 1 << rng.below(23), _ => rng.next() & 0x7f_ffff,
    };
    sign | exponent << 23 | fraction
}

/// name, the word with f4/x5 as destination and f1, f2, f3 (x5 for an integer source), whether it
/// takes a rounding mode, whether the result is an integer register, whether the source is
const OPS: &[(&str, u32, bool, bool, bool)] = &{
    const fn r(f7: u32, rs2: u32, f3: u32, rd: u32, rs1: u32) -> u32 { f7 << 25 | rs2 << 20 | rs1 << 15 | f3 << 12 | rd << 7 | 0x53 }
    const fn r4(op: u32) -> u32 { 3 << 27 | 2 << 20 | 1 << 15 | 4 << 7 | op }
    [("fadd.s", r(0, 2, 0, 4, 1), true, false, false), ("fsub.s", r(4, 2, 0, 4, 1), true, false, false), ("fmul.s", r(8, 2, 0, 4, 1), true, false, false),
     ("fdiv.s", r(0xc, 2, 0, 4, 1), true, false, false), ("fsqrt.s", r(0x2c, 0, 0, 4, 1), true, false, false),
     ("fmadd.s", r4(0x43), true, false, false), ("fmsub.s", r4(0x47), true, false, false), ("fnmsub.s", r4(0x4b), true, false, false), ("fnmadd.s", r4(0x4f), true, false, false),
     ("fsgnj.s", r(0x10, 2, 0, 4, 1), false, false, false), ("fsgnjn.s", r(0x10, 2, 1, 4, 1), false, false, false), ("fsgnjx.s", r(0x10, 2, 2, 4, 1), false, false, false),
     ("fmin.s", r(0x14, 2, 0, 4, 1), false, false, false), ("fmax.s", r(0x14, 2, 1, 4, 1), false, false, false),
     ("fcvt.w.s", r(0x60, 0, 0, 5, 1), true, true, false), ("fcvt.wu.s", r(0x60, 1, 0, 5, 1), true, true, false),
     ("feq.s", r(0x50, 2, 2, 5, 1), false, true, false), ("flt.s", r(0x50, 2, 1, 5, 1), false, true, false), ("fle.s", r(0x50, 2, 0, 5, 1), false, true, false),
     ("fclass.s", r(0x70, 0, 1, 5, 1), false, true, false), ("fcvt.s.w", r(0x68, 0, 0, 4, 5), true, false, true), ("fcvt.s.wu", r(0x68, 1, 0, 4, 5), true, false, true)]
};

fn word(m: &[u8], o: usize) -> u32 { u32::from_le_bytes(m[o..o + 4].try_into().unwrap()) }

/// The program: x10 walks the data. Returns the operation of each case and the end address.
fn program(rng: &mut Rng, mem: &mut [u8]) -> (Vec<usize>, u32) {
    let i = |imm: u32, rs1: u32, f3: u32, rd: u32, op: u32| imm << 20 | rs1 << 15 | f3 << 12 | rd << 7 | op;
    let s = |imm: u32, rs2: u32, rs1: u32, op: u32| (imm >> 5) << 25 | rs2 << 20 | rs1 << 15 | 2 << 12 | (imm & 31) << 7 | op;
    let mut ops = Vec::new();
    let mut code = Vec::new();
    for k in 0..CASES {
        let op = rng.below(OPS.len() as u32) as usize;
        let (_, w, rounds, to_x, from_x) = OPS[op];
        let a = operand(rng, 127 << 23);
        let b = operand(rng, a);
        // a fused addend near the product
        let c = operand(rng, ((a >> 23 & 0xff) + (b >> 23 & 0xff)).saturating_sub(127).min(255) << 23);
        let frm = rng.below(5);
        let fcsr = frm << 5 | if rng.below(4) == 0 { rng.below(32) } else { 0 };
        let at = DATA + k * CASE_DATA;
        for (j, v) in [a, b, c, fcsr, 0, 0].into_iter().enumerate() { mem[at + 4 * j..][..4].copy_from_slice(&v.to_le_bytes()); }
        // the mode in the instruction or, dynamic, in fcsr
        let w = if rounds { w & !(7 << 12) | if rng.below(2) == 0 { 7 } else { rng.below(5) } << 12 } else { w };
        code.extend([
            if from_x { i(0, 10, 2, 5, 0x03) } else { i(0, 10, 2, 1, 0x07) },       // lw x5 / flw f1, 0(x10)
            i(4, 10, 2, 2, 0x07), i(8, 10, 2, 3, 0x07),                             // flw f2, f3
            i(12, 10, 2, 6, 0x03), i(3, 6, 1, 0, 0x73),                             // lw x6; csrw fcsr, x6
            w,
            if to_x { s(16, 5, 10, 0x23) } else { s(16, 4, 10, 0x27) },               // sw x5 / fsw f4, 16(x10)
            i(3, 0, 2, 6, 0x73), s(20, 6, 10, 0x23),                                // csrr x6, fcsr; sw x6
        ]);
        ops.push(op);
        code.push(i(CASE_DATA as u32, 10, 0, 10, 0x13));                          // addi x10, x10, CASE_DATA
    }
    let end = RAM + 4 * code.len() as u32;
    code.push(0x6f);                                                              // j .
    assert!(4 * code.len() <= DATA);
    for (k, w) in code.iter().enumerate() { mem[4 * k..4 * k + 4].copy_from_slice(&w.to_le_bytes()); }
    (ops, end)
}

fn ours(mem: &[u8], end: u32, jit: Option<bool>) -> Vec<u8> {
    let mut ram = FlatRam::new(RAM, SIZE);
    ram.mem.copy_from_slice(mem);
    let mut cpu = Cpu::new_rv32imafc_clic();
    cpu.pc = RAM; cpu.x[10] = RAM + DATA as u32; cpu.mstatus |= 1 << 13; cpu.mtvec = end;
    if let Some(on) = jit { cpu.blocks.set_enabled(on); }
    while cpu.pc != end {
        let trap = match jit { None => riscv_rv32::step(&mut cpu, &mut ram).err(), Some(_) => { let left = end.wrapping_sub(cpu.pc) / 4; cpu.run(&mut ram, left.min(1000)).1 } };
        assert!(trap.is_none(), "{trap:?}");
    }
    ram.mem
}

#[test]
#[ignore = "needs Espressif's QEMU: sh scripts/qemu-oracle.sh setup, then M5EMU_QEMU=<dir>"]
fn float_operations_match_qemu() {
    let env = |k: &str, d: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let total = env("QEMU_FP_CASES", 2_000_000) as usize;
    let mut rng = Rng(env("QEMU_DIFF_SEED", 0x5eed_0006) | 1);
    let mut q = Qemu::launch("qemu-system-riscv32", &["-M", "virt", "-bios", "none", "-cpu", "rv32,d=false"]).expect("QEMU");
    let mut mem = vec![0u8; SIZE];
    let (mut done, mut wrong) = (0, BTreeMap::<&str, (u32, String)>::new());
    while done < total {
        let (ops, end) = program(&mut rng, &mut mem);
        let r = &mut q.rsp;
        r.write_mem(RAM, &mem).unwrap();
        // GDB numbers: x10, pc, and mstatus with the FPU on (66 + the CSR's number)
        for (n, v) in [(10, RAM + DATA as u32), (32, RAM), (66 + 0x300, 0x3800), (66 + 0x305, end)] { r.write_reg(n, v).unwrap(); }
        assert_eq!(r.cmd(&format!("Z1,{end:x},4")).unwrap(), "OK");
        r.cmd("c").unwrap();
        assert_eq!(r.read_reg(32).unwrap(), Some(end));
        r.cmd(&format!("z1,{end:x},4")).unwrap();
        let theirs = r.read_mem(RAM + DATA as u32, SIZE - DATA).unwrap();
        for (mode, jit) in [("the interpreter", None), ("blocks", Some(false)), ("the JIT", Some(true))] {
            let mine = ours(&mem, end, jit);
            for (k, &op) in ops.iter().enumerate() {
                let o = k * CASE_DATA;
                if mine[DATA + o..DATA + o + CASE_DATA] == theirs[o..o + CASE_DATA] { continue; }
                let e = wrong.entry(OPS[op].0).or_insert((0, String::new()));
                e.0 += 1;
                if e.1.is_empty() {
                    let v = |m: &[u8], b: usize, j: usize| word(m, b + 4 * j);
                    e.1 = format!("{mode}: {:08x} of {:08x} {:08x} {:08x} fcsr {:02x}: {:08x} fcsr {:02x}, QEMU {:08x} fcsr {:02x}", word(&mem, 4 * (10 * k + 5)), v(&theirs, o, 0), v(&theirs, o, 1),
                        v(&theirs, o, 2), v(&theirs, o, 3), v(&mine, DATA + o, 4), v(&mine, DATA + o, 5), v(&theirs, o, 4), v(&theirs, o, 5));
                }
            }
        }
        done += CASES;
    }
    for (op, (n, e)) in &wrong { eprintln!("{n:>7} {op:<10} {e}"); }
    assert!(wrong.is_empty(), "{} operations differ from QEMU in {done} cases", wrong.len());
}
