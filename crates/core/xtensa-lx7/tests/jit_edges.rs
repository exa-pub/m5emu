//! The edges of the block cache and the JIT (risk R10 of docs/audit/risks.md), each run three
//! ways, one instruction at a time (`step`), through blocks interpreted and through compiled
//! blocks, which must leave identical cores and memories after every dispatch: a store into the
//! running block, code changed between dispatches (another core, DMA), an instruction straddling
//! two version pages, zero-overhead loops whose LCOUNT changes in the body or which run with
//! PS.EXCM set, exceptions in the middle of a block, and a timer interrupt arriving inside a
//! loop that compiled blocks chain through.
use emu_core::bus::{tlb_index, FastMem, TlbEntry, TLB_ENTRIES, VPAGE_SHIFT};
use xtensa_lx7::block::run_block;
use xtensa_lx7::state::{ps, sr, TIMER_INTERRUPT};
use xtensa_lx7::{step, Bus, Core, Cpu, Fault, Trap};

const BASE: u32 = 0x4008_0000;
const SIZE: usize = 0x2000;
const VECBASE: u32 = BASE + 0x1000;

/// RAM with page versions and an inline TLB entry, as the SoC buses give the JIT.
#[derive(Clone)]
struct Ram { mem: Vec<u8>, ver: Vec<u32>, tlb: Box<[TlbEntry; TLB_ENTRIES]> }

impl Ram {
    fn new() -> Ram {
        let mut r = Ram { mem: vec![0; SIZE], ver: vec![0; SIZE >> VPAGE_SHIFT], tlb: Box::new([TlbEntry::EMPTY; TLB_ENTRIES]) };
        r.map();
        r
    }
    fn map(&mut self) {
        let base = self.mem.as_mut_ptr();
        let mut a = BASE;
        while a < BASE + SIZE as u32 {
            self.tlb[tlb_index(a)] = TlbEntry { lo: BASE, hi: BASE + SIZE as u32, base, vbase: 0, writable: 1, code: 1, off: 0, src: 0 }.with_span();
            a += 1 << VPAGE_SHIFT;
        }
    }
    fn off(&self, a: u32, n: u32) -> Result<usize, Fault> {
        let o = a.wrapping_sub(BASE);
        if (o as u64) + n as u64 <= SIZE as u64 { Ok(o as usize) } else { Err(Fault::Unmapped) }
    }
    fn wr(&mut self, a: u32, n: u32, v: u32) -> Result<(), Fault> {
        let o = self.off(a, n)?;
        for i in 0..n as usize { self.mem[o + i] = (v >> (8 * i)) as u8; }
        // what the generated store does: the page of the first byte, the next when crossed, the
        // previous when an instruction there could straddle into this one
        let p = o >> VPAGE_SHIFT;
        self.ver[p] = self.ver[p].wrapping_add(1);
        let last = (o + n as usize - 1) >> VPAGE_SHIFT;
        if last != p { self.ver[last] = self.ver[last].wrapping_add(1); }
        if o & ((1 << VPAGE_SHIFT) - 1) < 3 && p > 0 { self.ver[p - 1] = self.ver[p - 1].wrapping_add(1); }
        Ok(())
    }
    /// Another core or a DMA engine writes code: bytes and the versions of their pages.
    fn poke(&mut self, a: u32, bytes: &[u8]) { for (k, &b) in bytes.iter().enumerate() { self.wr(a + k as u32, 1, b as u32).unwrap(); } }
    fn load(&mut self, a: u32, bytes: &[u8]) { let o = (a - BASE) as usize; self.mem[o..o + bytes.len()].copy_from_slice(bytes); }
}

impl Bus for Ram {
    fn note_code_page(&mut self, _vidx: u32) {}
    fn read8(&mut self, a: u32) -> Result<u8, Fault> { let o = self.off(a, 1)?; Ok(self.mem[o]) }
    fn read16(&mut self, a: u32) -> Result<u16, Fault> { let o = self.off(a, 2)?; Ok(u16::from_le_bytes([self.mem[o], self.mem[o + 1]])) }
    fn read32(&mut self, a: u32) -> Result<u32, Fault> { let o = self.off(a, 4)?; Ok(u32::from_le_bytes(self.mem[o..o + 4].try_into().unwrap())) }
    fn write8(&mut self, a: u32, v: u8) -> Result<(), Fault> { self.wr(a, 1, v as u32) }
    fn write16(&mut self, a: u32, v: u16) -> Result<(), Fault> { self.wr(a, 2, v as u32) }
    fn write32(&mut self, a: u32, v: u32) -> Result<(), Fault> { self.wr(a, 4, v) }
    fn fetch(&mut self, pc: u32) -> Result<[u8; 4], Fault> {
        let o = self.off(pc, 1)?;
        let mut b = [0; 4];
        for (i, x) in b.iter_mut().enumerate() { *x = self.mem.get(o + i).copied().unwrap_or(0); }
        Ok(b)
    }
    fn page_versions(&self) -> &[u32] { &self.ver }
    fn code_page(&mut self, pc: u32) -> u32 { (pc.wrapping_sub(BASE) >> VPAGE_SHIFT).min(self.ver.len() as u32 - 1) }
    fn fast_mem(&mut self) -> Option<FastMem> { Some(FastMem { tlb: self.tlb.as_ptr(), page_ver: self.ver.as_mut_ptr() }) }
    fn chain_allowed(&self) -> bool { true }
}

// ---------------------------------------------------------------- encodings (Xtensa ISA RM formats)

/// RRI8, op0 = 2 (LSAI): `r` selects the op.
fn rri8(r: u32, t: u32, s: u32, imm8: u32) -> [u8; 3] { [(t << 4 | 2) as u8, (r << 4 | s) as u8, imm8 as u8] }
fn movi(t: u32, imm: i32) -> [u8; 3] { let i = imm as u32 & 0xfff; [(t << 4 | 2) as u8, (0xa << 4 | i >> 8) as u8, i as u8] }
fn addi(t: u32, s: u32, imm: i8) -> [u8; 3] { rri8(0xc, t, s, imm as u8 as u32) }
fn l32i(t: u32, s: u32, off: u32) -> [u8; 3] { rri8(2, t, s, off / 4) }
fn s32i(t: u32, s: u32, off: u32) -> [u8; 3] { rri8(6, t, s, off / 4) }
const NOP: [u8; 3] = [0xf0, 0x20, 0x00];
const ILL: [u8; 3] = [0x00, 0x00, 0x00];
/// J to `delta` bytes after the instruction's address plus 4.
fn j(delta: i32) -> [u8; 3] { let o = (delta as u32) & 0x3_ffff; [(o << 6 | 6) as u8, (o >> 2) as u8, (o >> 10) as u8] }
/// LOOP as, target: LBEG = next, LEND = pc + 4 + imm8.
fn loop_(s: u32, imm8: u32) -> [u8; 3] { [0x76, (8 << 4 | s) as u8, imm8 as u8] }
/// WSR at, sr.
fn wsr(t: u32, sr: u32) -> [u8; 3] { let w = 0x13_0000 | sr << 8 | t << 4; [w as u8, (w >> 8) as u8, (w >> 16) as u8] }

fn program(parts: &[[u8; 3]]) -> Vec<u8> { parts.iter().flatten().copied().collect() }

// ---------------------------------------------------------------- running three ways

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode { Step, Blocks, Jit }

fn machine(prog: &[u8], at: u32) -> (Cpu, Ram) {
    let mut ram = Ram::new();
    ram.load(at, prog);
    let mut cpu = Cpu::new(0);
    cpu.pc = at; cpu.vecbase = VECBASE; cpu.ps = ps::WOE; cpu.windowstart = 1; cpu.cpenable = 0xff;
    cpu.ccompare = [u32::MAX; 3];
    // the kernel and double-exception vectors spin, so a trap ends where it was taken
    ram.load(VECBASE + 0x300, &j(-4));
    ram.load(VECBASE + 0x3c0, &j(-4));
    (cpu, ram)
}

/// Dispatches of `budget` instructions (one at a time for `Step`), as the machine makes them,
/// with what each returned.
fn dispatch(cpu: &mut Cpu, ram: &mut Ram, mode: Mode, budget: u32) -> (u32, Option<Trap>) {
    match mode {
        Mode::Step => {
            for k in 0..budget {
                if let Err(t) = step(cpu, ram) { return (k + 1, Some(t)); }
                if cpu.waiting { return (k + 1, None); }
            }
            (budget, None)
        }
        Mode::Blocks | Mode::Jit => {
            cpu.set_jit(mode == Mode::Jit);
            let mut left = budget;
            let mut done = 0;
            while left > 0 {
                let (n, t) = run_block(cpu, ram, left);
                done += n; left -= n.min(left);
                if t.is_some() { return (done, t); }
                if n == 0 || cpu.waiting { break; }
            }
            (done, None)
        }
    }
}

fn state(c: &Cpu) -> String {
    format!("pc={:08x} ps={:x} wb={} ws={:x} lbeg={:08x} lend={:08x} lcount={} insns={} ccount={} exccause={} excvaddr={:08x} epc1={:08x} interrupt={:x} ar={:x?}",
        c.pc, c.ps, c.windowbase, c.windowstart, c.lbeg, c.lend, c.lcount, c.insn_count, c.ccount, c.exccause, c.excvaddr, c.epc[1], c.interrupt, c.ar)
}

/// Run the same machine three ways with the same dispatches; `between` may change the cores
/// or memory between dispatches. Returns the step-by-step core.
fn three_ways(cpu: Cpu, ram: Ram, budgets: &[u32], between: impl Fn(usize, &mut Cpu, &mut Ram)) -> (Cpu, Ram) {
    let mut runs: Vec<(Cpu, Ram, Vec<(u32, Option<Trap>)>)> = Vec::new();
    for mode in [Mode::Step, Mode::Blocks, Mode::Jit] {
        let (mut c, mut r) = (cpu.clone(), ram.clone());
        r.map();
        let mut results = Vec::new();
        for (k, &b) in budgets.iter().enumerate() {
            results.push(dispatch(&mut c, &mut r, mode, b));
            between(k, &mut c, &mut r);
        }
        runs.push((c, r, results));
    }
    let (s, rest) = runs.split_first().unwrap();
    for (mode, (c, r, results)) in [Mode::Blocks, Mode::Jit].iter().zip(rest) {
        assert_eq!(state(c), state(&s.0), "{mode:?} differs from step");
        assert!(r.mem == s.1.mem, "{mode:?}: memory differs from step");
        // a dispatch of blocks may run several of the interpreter's steps in one: compare totals
        let total = |v: &Vec<(u32, Option<Trap>)>| v.iter().map(|x| x.0).sum::<u32>();
        assert_eq!(total(results), total(&s.2), "{mode:?}: instructions run");
    }
    if xtensa_lx7::jit::AVAILABLE { assert!(runs[2].0.blocks.jit_instructions > 0, "nothing ran compiled"); }
    let (c, r, _) = runs.swap_remove(0);
    (c, r)
}

#[test]
fn a_store_into_the_running_block_changes_the_next_instruction() {
    // s32i a3, a2, 0 overwrites the movi two instructions on (and the first byte of the j)
    let prog = program(&[s32i(3, 2, 0), NOP, NOP, movi(5, 1), j(-4)]);
    let (mut cpu, ram) = machine(&prog, BASE);
    let new = movi(5, 42);
    cpu.set_ar(2, BASE + 9);
    cpu.set_ar(3, u32::from_le_bytes([new[0], new[1], new[2], prog[12]]));
    // the block is compiled at its first entry, then its first instruction rewrites it
    let (c, _) = three_ways(cpu, ram, &[5, 3], |_, _, _| {});
    assert_eq!(c.get_ar(5), 42);
}

#[test]
fn code_changed_between_dispatches_is_fetched_again() {
    // another core or DMA rewrites an instruction of a block that already ran compiled
    let prog = program(&[addi(5, 5, 1), j(-7)]);
    let (cpu, ram) = machine(&prog, BASE);
    let (c, _) = three_ways(cpu, ram, &[10, 10, 10], |k, _, r| { if k == 0 { r.poke(BASE, &addi(5, 5, 7)); } });
    assert_eq!(c.get_ar(5), 5 + 35 + 35);
}

#[test]
fn an_instruction_straddling_two_version_pages_follows_both() {
    // the movi starts two bytes before a page boundary; DMA rewrites only its last byte
    let at = BASE + (1 << VPAGE_SHIFT) - 2;
    let prog = program(&[movi(5, 0x123), j(-7)]);
    let (cpu, ram) = machine(&prog, at);
    let (c, _) = three_ways(cpu, ram, &[4, 4], |k, _, r| { if k == 0 { r.poke(at + 2, &[0x45]); } });
    assert_eq!(c.get_ar(5), 0x145);
}

#[test]
fn zero_overhead_loops_at_their_edges() {
    // loop a2 times over three instructions; the body sets LCOUNT from a6, which it counts down
    let body = program(&[loop_(2, 8), addi(5, 5, 1), wsr(6, sr::LCOUNT), addi(6, 6, -1), NOP, j(-4)]);
    let (mut cpu, ram) = machine(&body, BASE);
    cpu.set_ar(2, 10); cpu.set_ar(6, 2);
    let (c, _) = three_ways(cpu.clone(), ram.clone(), &[7, 5, 9, 40], |_, _, _| {});
    assert_eq!(c.get_ar(5), 3, "the write of LCOUNT in the body bounds the passes");
    // the same loop while PS.EXCM is set: no loop-back (QEMU target/xtensa/cpu.h)
    cpu.ps |= ps::EXCM;
    let (c, _) = three_ways(cpu.clone(), ram.clone(), &[7, 5, 30], |_, _, _| {});
    assert_eq!(c.get_ar(5), 1);
    // a one-instruction body whose LEND is the next block's start
    let tight = program(&[loop_(2, 2), addi(5, 5, 2), j(-4)]);
    let (mut cpu, ram) = machine(&tight, BASE);
    cpu.set_ar(2, 6);
    let (c, _) = three_ways(cpu, ram, &[3, 1, 2, 20], |_, _, _| {});
    assert_eq!(c.get_ar(5), 12);
}

#[test]
fn exceptions_in_the_middle_of_a_block() {
    // a load fault, an illegal instruction and a window overflow, each after two instructions
    for (third, set) in [
        (l32i(4, 3, 0), (|c: &mut Cpu| c.set_ar(3, 0x1000)) as fn(&mut Cpu)),
        (ILL, |_| {}),
        (movi(12, 7), |c: &mut Cpu| c.windowstart = 1 | 1 << 2),
    ] {
        let prog = program(&[addi(5, 5, 1), addi(5, 5, 1), third, addi(5, 5, 1), j(-4)]);
        let (mut cpu, ram) = machine(&prog, BASE);
        set(&mut cpu);
        let (c, _) = three_ways(cpu, ram, &[8], |_, _, _| {});
        assert_eq!((c.ar[5], c.epc[1]), (2, BASE + 6), "{}: two instructions, then the fault at EPC1", state(&c));
    }
}

#[test]
fn a_timer_interrupt_inside_a_chained_loop() {
    // a loop of linked blocks; CCOMPARE0 matches part-way through a dispatch
    let prog = program(&[addi(5, 5, 1), NOP, j(-10)]);
    for at in [5u32, 17, 64, 65, 200] {
        let (mut cpu, ram) = machine(&prog, BASE);
        cpu.ps = ps::WOE; cpu.intenable = 1 << TIMER_INTERRUPT[0];
        cpu.ccompare[0] = at;
        let (c, _) = three_ways(cpu, ram, &[64, 64, 64, 64], |_, _, _| {});
        assert_eq!(c.pc, VECBASE + 0x300, "the level-1 interrupt was taken (at {at})");
        assert_eq!(c.exccause, 4);
    }
}

#[test]
fn a_dispatch_of_one_instruction_at_a_time_matches_long_ones() {
    // the machine cuts dispatches anywhere: a budget of 1 resumes inside compiled blocks
    let prog = program(&[movi(5, 0), loop_(2, 5), addi(5, 5, 3), addi(5, 5, -1), NOP, j(-19)]);
    let (mut cpu, ram) = machine(&prog, BASE);
    cpu.set_ar(2, 4);
    let budgets: Vec<u32> = (0..60).map(|k| 1 + k % 3).collect();
    let (c, _) = three_ways(cpu, ram, &budgets, |_, _, _| {});
    assert!(c.get_ar(5) > 0);
}
