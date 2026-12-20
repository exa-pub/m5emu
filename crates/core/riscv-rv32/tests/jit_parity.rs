//! Blocks and compiled code against the single-step interpreter: random programs from random
//! instruction words, half of them drawn from encodings of the instructions the x86-64 backend
//! emits, run from random register state through `Core::run` with blocks and with `--no-jit`.
//! After every dispatch both cores, their results and their memories must be identical.
//! `JIT_PARITY_TRIALS` sets the number of programs (default 20,000).
use emu_core::bus::{FastMem, TlbEntry};
use emu_core::pagemap::PageMap;
use emu_core::{Bus, Core, Fault};
use riscv_rv32::Cpu;

const BASE: u32 = 0x4080_0000;
const SIZE: usize = 0x2000;
/// a device window: reads return a pattern, writes break the block now and then
const DEV: u32 = 0x6000_0000;

struct TestBus {
    mem: Vec<u8>,
    pages: PageMap,
    fast: bool,
    irq_dirty: bool,
    dev_writes: Vec<(u32, u32)>,
    dev_reads: u32,
    /// the pc the core showed last (`Bus::note_pc`)
    noted: u32,
}

impl TestBus {
    fn new(fast: bool) -> Self {
        let mut b = TestBus { mem: vec![0; SIZE], pages: PageMap::new(&[SIZE]), fast, irq_dirty: false, dev_writes: Vec::new(), dev_reads: 0, noted: 0 };
        b.pages.resize(&[SIZE]);
        b
    }
    fn lookup(&mut self, addr: u32) -> Option<TlbEntry> {
        if let Some(e) = self.pages.get(addr) { return Some(e); }
        if !(BASE..BASE + SIZE as u32).contains(&addr) { return None; }
        let lo = addr & !0xfff;
        let base = self.mem.as_mut_ptr().wrapping_add((lo - BASE) as usize);
        Some(self.pages.insert(lo, lo + 0x1000, base, lo - BASE, 0, true))
    }
    fn rd(&mut self, addr: u32, n: u32) -> Result<u32, Fault> {
        if (DEV..DEV + 0x100).contains(&addr) { self.dev_reads += 1; return Ok(addr.wrapping_mul(0x9e37_79b9).rotate_left(self.dev_reads & 31) & (u32::MAX >> (32 - 8 * n))); }
        let e = self.lookup(addr).ok_or(Fault::Unmapped)?;
        if e.hi - addr < n { return Err(Fault::Unmapped); }
        let o = (addr - BASE) as usize;
        let mut v = 0u32;
        for i in 0..n as usize { v |= (self.mem[o + i] as u32) << (8 * i); }
        Ok(v)
    }
    fn wr(&mut self, addr: u32, v: u32, n: u32) -> Result<(), Fault> {
        if (DEV..DEV + 0x100).contains(&addr) { self.dev_writes.push((addr, v)); self.irq_dirty = addr & 4 != 0; return Ok(()); }
        let e = self.lookup(addr).ok_or(Fault::Prohibited)?;
        if e.hi - addr < n { return Err(Fault::Prohibited); }
        let o = (addr - BASE) as usize;
        for i in 0..n as usize { self.mem[o + i] = (v >> (8 * i)) as u8; }
        self.pages.bump(&e, addr, n);
        Ok(())
    }
}

impl Bus for TestBus {
    fn note_code_page(&mut self, _vidx: u32) {}
    fn read8(&mut self, a: u32) -> Result<u8, Fault> { self.rd(a, 1).map(|v| v as u8) }
    fn read16(&mut self, a: u32) -> Result<u16, Fault> { self.rd(a, 2).map(|v| v as u16) }
    fn read32(&mut self, a: u32) -> Result<u32, Fault> { self.rd(a, 4) }
    fn write8(&mut self, a: u32, v: u8) -> Result<(), Fault> { self.wr(a, v as u32, 1) }
    fn write16(&mut self, a: u32, v: u16) -> Result<(), Fault> { self.wr(a, v as u32, 2) }
    fn write32(&mut self, a: u32, v: u32) -> Result<(), Fault> { self.wr(a, v, 4) }
    fn fetch(&mut self, pc: u32) -> Result<[u8; 4], Fault> {
        if !(BASE..BASE + SIZE as u32).contains(&pc) { return Err(Fault::Unmapped); }
        let o = (pc - BASE) as usize;
        let mut b = [0u8; 4];
        for (i, x) in b.iter_mut().enumerate() { *x = self.mem.get(o + i).copied().unwrap_or(0); }
        Ok(b)
    }
    fn page_versions(&self) -> &[u32] { self.pages.versions() }
    fn code_page(&mut self, pc: u32) -> u32 { match self.lookup(pc) { Some(e) => PageMap::page_of(&e, pc), None => self.pages.unmapped() } }
    fn fast_mem(&mut self) -> Option<FastMem> { self.fast.then(|| self.pages.fast_mem()) }
    fn block_break(&self) -> bool { self.irq_dirty }
    fn note_pc(&mut self, pc: u32) { self.noted = pc; }
    fn chain_allowed(&self) -> bool { !self.irq_dirty }
}

/// xorshift64*
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 >> 12; self.0 ^= self.0 << 25; self.0 ^= self.0 >> 27; self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) }
    fn below(&mut self, n: u64) -> u64 { self.next() % n }
    fn bits(&mut self, n: u32) -> u32 { (self.next() as u32) & ((1u64 << n) - 1) as u32 }
}

fn r(rng: &mut Rng) -> u32 { rng.bits(5) }
fn rtype(f7: u32, rs2: u32, rs1: u32, f3: u32, rd: u32, op: u32) -> u32 { f7 << 25 | rs2 << 20 | rs1 << 15 | f3 << 12 | rd << 7 | op }
fn itype(imm: u32, rs1: u32, f3: u32, rd: u32, op: u32) -> u32 { (imm & 0xfff) << 20 | rs1 << 15 | f3 << 12 | rd << 7 | op }

/// An encoding of an instruction the backend emits inline, with random operands.
fn emitted(rng: &mut Rng) -> u32 {
    let (rd, rs1, rs2) = (r(rng), r(rng), r(rng));
    match rng.below(21) {
        0 => rtype([0, 0x20][rng.below(2) as usize], rs2, rs1, rng.bits(3), rd, 0x33),                                       // RV32I register ops
        1 => rtype(1, rs2, rs1, rng.bits(3), rd, 0x33),                                                                        // M
        2 => itype(rng.bits(12), rs1, [0, 2, 3, 4, 6, 7][rng.below(6) as usize], rd, 0x13),                                   // immediates
        3 => itype(rng.bits(5) | ([0, 0x400][rng.below(2) as usize] * (rng.below(2) as u32)), rs1, [1, 5][rng.below(2) as usize], rd, 0x13),  // shifts
        4 => rng.bits(20) << 12 | rd << 7 | [0x37, 0x17][rng.below(2) as usize],                                              // lui, auipc
        5 | 6 => {
            // loads near a base register pointed into memory or the device window
            itype(rng.bits(7), rs1, [0, 1, 2, 4, 5][rng.below(5) as usize], rd, 0x03)
        }
        7 | 8 => { let imm = rng.bits(7); (imm >> 5) << 25 | rs2 << 20 | rs1 << 15 | [0, 1, 2][rng.below(3) as usize] << 12 | (imm & 31) << 7 | 0x23 }
        9 => {
            // a short branch, forward or back
            let off = (rng.below(32) as i32 - 12) * 2;
            let o = off as u32;
            (o >> 12 & 1) << 31 | (o >> 5 & 0x3f) << 25 | rs2 << 20 | rs1 << 15 | [0, 1, 4, 5, 6, 7][rng.below(6) as usize] << 12 | (o >> 1 & 0xf) << 8 | (o >> 11 & 1) << 7 | 0x63
        }
        10 => { let o = ((rng.below(32) as i32 - 8) * 2) as u32; (o >> 20 & 1) << 31 | (o >> 1 & 0x3ff) << 21 | (o >> 11 & 1) << 20 | (o >> 12 & 0xff) << 12 | rd << 7 | 0x6f }
        11 => itype(rng.bits(6), rs1, 0, rd, 0x67),                                                                           // jalr
        // Zba/Zbb/Zbs
        12 => rtype(0x10, rs2, rs1, [2, 4, 6][rng.below(3) as usize], rd, 0x33),
        13 => rtype(0x20, rs2, rs1, [7, 6, 4][rng.below(3) as usize], rd, 0x33),
        14 => rtype(0x05, rs2, rs1, [4, 5, 6, 7][rng.below(4) as usize], rd, 0x33),
        15 => rtype(0x30, rs2, rs1, [1, 5][rng.below(2) as usize], rd, 0x33),
        16 => rtype([0x24, 0x14, 0x34][rng.below(3) as usize], rs2, rs1, 1, rd, 0x33) ,
        17 => itype([0x600, 0x601, 0x604, 0x605, 0x698, 0x287][rng.below(6) as usize], rs1, if rng.below(2) == 0 { 1 } else { 5 }, rd, 0x13),
        18 => itype([0x480, 0x280, 0x680, 0x600][rng.below(4) as usize] | rng.bits(5), rs1, [1, 5][rng.below(2) as usize], rd, 0x13),
        // Zcmp push, pop, popret, popretz, then c.nop
        19 => { let c = 0xb802 | ([0x18u32, 0x1a, 0x1c, 0x1e][rng.below(4) as usize] << 8) | (4 + rng.bits(4) % 12) << 4 | rng.bits(2) << 2; 0x0001 << 16 | c }
        // a compressed pair: random 16-bit words in the compressed quadrants
        _ => { let lo = rng.bits(16) & !3 | rng.bits(2).min(2); let hi = rng.bits(16) & !3 | rng.bits(2).min(2); hi << 16 | lo }
    }
}

fn state(c: &Cpu) -> Vec<u64> {
    let mut v = vec![c.pc as u64, c.mstatus as u64, c.mepc as u64, c.mcause as u64, c.mtval as u64, c.insn_count, c.retired_count, c.cycle_count, c.waiting as u64, c.fcsr as u64,
                     c.reservation.map_or(u64::MAX, |(a, x)| (a as u64) << 32 | x as u64), c.hwlp_state as u64];
    v.extend(c.x.iter().map(|&x| x as u64));
    v.extend(c.f.iter().map(|&x| x as u64));
    v.extend(c.hwlp.iter().flatten().map(|&x| x as u64));
    v
}

fn trial(seed: u64, fast: bool) -> (u64, u64) {
    let mut rng = Rng(seed | 1);
    let mut bus = TestBus::new(fast);
    // the program fills the first half; data and stack the rest
    for i in 0..SIZE / 8 {
        let w = if rng.below(2) == 0 { emitted(&mut rng) } else { rng.next() as u32 };
        bus.mem[4 * i..4 * i + 4].copy_from_slice(&w.to_le_bytes());
    }
    for b in bus.mem[SIZE / 2..].iter_mut() { *b = rng.next() as u8; }
    let mut cpu = if rng.below(2) == 0 { Cpu::new_rv32imac() } else { Cpu::new_rv32imafc_clic() };
    cpu.pc = BASE + 2 * rng.below(64) as u32;
    cpu.mtvec = BASE + 0x40;
    for (i, x) in cpu.x.iter_mut().enumerate().skip(1) {
        *x = match if i == 2 { 0 } else { rng.below(4) } {
            0 => BASE + SIZE as u32 / 2 + rng.bits(11),
            1 => DEV + (rng.bits(6) & !3),
            2 => rng.bits(5),
            _ => rng.next() as u32,
        };
    }
    for f in cpu.f.iter_mut() { *f = rng.next() as u32; }
    if rng.below(2) == 0 { cpu.mstatus |= riscv_rv32::state::mstatus::FS; }
    if rng.below(8) == 0 { cpu.hwlp_state = 3; cpu.hwlp[0] = [cpu.pc + 8, cpu.pc + 4 * rng.bits(4), rng.bits(3)]; }
    // two identical cores: `a` interprets, `cpu` runs blocks
    let mut a = cpu.clone_state();
    a.blocks.set_enabled(false);
    cpu.blocks.set_enabled(true);
    let mut bus_a = TestBus { mem: bus.mem.clone(), pages: PageMap::new(&[SIZE]), fast, irq_dirty: false, dev_writes: Vec::new(), dev_reads: 0, noted: 0 };
    for round in 0..12 {
        let budget = 1 + rng.below(80) as u32;
        let start_pc = cpu.pc;
        let rb = cpu.run(&mut bus, budget);
        let ra = a.run(&mut bus_a, budget);
        let ctx = || format!("seed {seed:#x} fast {fast} round {round} budget {budget}");
        assert_eq!(rb, ra, "result: {}", ctx());
        if state(&cpu) != state(&a) {
            let names: Vec<String> = ["pc", "mstatus", "mepc", "mcause", "mtval", "insns", "retired", "cycles", "waiting", "fcsr", "reservation", "hwlp_state"].iter().map(|s| s.to_string())
                .chain((0..32).map(|i| format!("x{i}"))).chain((0..32).map(|i| format!("f{i}"))).chain((0..6).map(|i| format!("hwlp{i}"))).collect();
            for (n, (x, y)) in names.iter().zip(state(&cpu).into_iter().zip(state(&a))) { if x != y { eprintln!("{n}: {x:#x} (blocks) != {y:#x} (interpreter)"); } }
            let mut pc = start_pc;
            for _ in 0..40 {
                let Ok(b) = bus_a.fetch(pc) else { break };
                eprintln!("{pc:#010x}: {}", cpu.disasm(pc, b));
                pc += <Cpu as Core>::insn_len(b);
            }
            panic!("state: {}", ctx());
        }
        assert!(bus.mem == bus_a.mem, "memory: {}", ctx());
        assert_eq!(bus.dev_writes, bus_a.dev_writes, "device writes: {}", ctx());
        assert_eq!(bus.dev_reads, bus_a.dev_reads, "device reads: {}", ctx());
        assert_eq!(bus.noted, bus_a.noted, "the last pc shown to the bus: {}", ctx());
        // the machine re-derives interrupts between dispatches
        bus.irq_dirty = false; bus_a.irq_dirty = false;
        if rb.1.is_some() && cpu.pc == cpu.mtvec & !3 { cpu.pc = BASE + 2 * rng.below(64) as u32; a.pc = cpu.pc; }
    }
    (cpu.blocks.jit_instructions, cpu.insn_count)
}

trait CloneState { fn clone_state(&self) -> Cpu; }
impl CloneState for Cpu {
    fn clone_state(&self) -> Cpu {
        let mut c = Cpu::new();
        c.pc = self.pc; c.x = self.x; c.mstatus = self.mstatus; c.mtvec = self.mtvec; c.misa = self.misa; c.clic = self.clic;
        c.f = self.f; c.fcsr = self.fcsr; c.hwlp = self.hwlp; c.hwlp_state = self.hwlp_state;
        c
    }
}

#[test]
fn blocks_and_compiled_code_match_the_interpreter() {
    let trials: u64 = std::env::var("JIT_PARITY_TRIALS").ok().and_then(|v| v.parse().ok()).unwrap_or(20_000);
    let first: u64 = std::env::var("JIT_PARITY_FIRST").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let (mut compiled, mut all) = (0, 0);
    for t in first..trials {
        let seed = 0x5eed_0000_0000u64 ^ t.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let (c, n) = trial(seed, t % 4 != 3);
        compiled += c; all += n;
    }
    eprintln!("{compiled} of {all} instructions in compiled code");
    // the trials must reach the backend, where there is one (x86-64 Linux); elsewhere blocks are
    // interpreted and the trials compare the block interpreter with the plain one
    if riscv_rv32::jit::AVAILABLE {
        assert!(trials - first < 100 || compiled * 4 > all, "too little compiled code: {compiled} of {all}");
    } else {
        assert_eq!(compiled, 0, "compiled code without a backend");
    }
}

/// A store into the next instructions of its own block takes effect at once, as in the
/// interpreter, which fetches every instruction: compiled, interpreted from the arena, and
/// through the store helper.
#[test]
fn a_store_into_its_own_block_is_seen_by_the_next_instruction() {
    for (fast, warm) in [(true, true), (true, false), (false, true)] {
        let mut results = Vec::new();
        for jit in [true, false] {
            let mut bus = TestBus::new(fast);
            let prog: [u32; 5] = [
                0x0062_a023,      // sw t1, 0(t0)
                0x0000_0013,      // nop
                0x0000_0013,      // nop
                0x0010_0513,      // addi a0, zero, 1   (replaced by the store)
                0x0000_006f,      // j .
            ];
            for (k, w) in prog.iter().enumerate() { bus.mem[4 * k..4 * k + 4].copy_from_slice(&w.to_le_bytes()); }
            let mut cpu = Cpu::new_rv32imac();
            cpu.blocks.set_enabled(jit);
            if warm {
                // compile the block first, with a store that leaves it as it is
                cpu.pc = BASE; cpu.x[5] = BASE + 12; cpu.x[6] = 0x0010_0513;
                cpu.run(&mut bus, 5);
            }
            cpu.pc = BASE; cpu.x[5] = BASE + 12; cpu.x[6] = 0x02a0_0513;          // addi a0, zero, 42
            cpu.x[10] = 0;
            let r = cpu.run(&mut bus, 5);
            results.push((r, cpu.x[10], cpu.pc, cpu.insn_count));
        }
        assert_eq!(results[0], results[1], "fast {fast} warm {warm}");
        assert_eq!(results[0].1, 42);
    }
}
