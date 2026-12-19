//! Edges of the block cache and the JIT (risk R10 of docs/audit/risks.md) that the random parity
//! test does not reach, each run through `Core::run` with blocks (compiled where the host has the
//! JIT) and with the single-step interpreter, which must leave identical cores and memories after
//! every dispatch: an interrupt line raised between dispatches of a loop of linked blocks, code
//! rewritten between dispatches (another core, DMA), and an instruction straddling two version
//! pages of which only the second changes.
use emu_core::bus::{FastMem, TlbEntry};
use emu_core::pagemap::PageMap;
use emu_core::{Bus, Core, Fault};
use riscv_rv32::Cpu;

const BASE: u32 = 0x4080_0000;
const SIZE: usize = 0x2000;

struct Ram { mem: Vec<u8>, pages: PageMap }

impl Ram {
    fn new() -> Ram {
        let mut r = Ram { mem: vec![0; SIZE], pages: PageMap::new(&[SIZE]) };
        r.pages.resize(&[SIZE]);
        r
    }
    fn lookup(&mut self, addr: u32) -> Option<TlbEntry> {
        if let Some(e) = self.pages.get(addr) { return Some(e); }
        if !(BASE..BASE + SIZE as u32).contains(&addr) { return None; }
        let lo = addr & !0xfff;
        let base = self.mem.as_mut_ptr().wrapping_add((lo - BASE) as usize);
        Some(self.pages.insert(lo, lo + 0x1000, base, lo - BASE, 0, true))
    }
    fn rd(&mut self, addr: u32, n: u32) -> Result<u32, Fault> {
        let e = self.lookup(addr).ok_or(Fault::Unmapped)?;
        if e.hi - addr < n { return Err(Fault::Unmapped); }
        let o = (addr - BASE) as usize;
        Ok((0..n as usize).fold(0, |v, i| v | (self.mem[o + i] as u32) << (8 * i)))
    }
    fn wr(&mut self, addr: u32, v: u32, n: u32) -> Result<(), Fault> {
        let e = self.lookup(addr).ok_or(Fault::Prohibited)?;
        if e.hi - addr < n { return Err(Fault::Prohibited); }
        let o = (addr - BASE) as usize;
        for i in 0..n as usize { self.mem[o + i] = (v >> (8 * i)) as u8; }
        self.pages.bump(&e, addr, n);
        Ok(())
    }
    /// Another core or a DMA engine writes code: the bytes and their pages' versions.
    fn poke(&mut self, addr: u32, bytes: &[u8]) {
        let o = (addr - BASE) as usize;
        self.mem[o..o + bytes.len()].copy_from_slice(bytes);
        self.pages.written(0, o, bytes.len());
    }
}

impl Bus for Ram {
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
    fn fast_mem(&mut self) -> Option<FastMem> { Some(self.pages.fast_mem()) }
    fn chain_allowed(&self) -> bool { true }
}

fn addi(rd: u32, rs1: u32, imm: i32) -> u32 { ((imm as u32) & 0xfff) << 20 | rs1 << 15 | rd << 7 | 0x13 }
/// jal x0 back by `back` bytes
fn j_back(back: u32) -> u32 { let o = (back as i32).wrapping_neg() as u32; (o >> 20 & 1) << 31 | (o >> 1 & 0x3ff) << 21 | (o >> 11 & 1) << 20 | (o >> 12 & 0xff) << 12 | 0x6f }
const MRET: u32 = 0x3020_0073;

fn load(ram: &mut Ram, at: u32, words: &[u32]) { for (k, w) in words.iter().enumerate() { ram.poke(at + 4 * k as u32, &w.to_le_bytes()); } }

fn state(c: &Cpu) -> String {
    format!("pc={:08x} mstatus={:x} mepc={:08x} mcause={:x} insns={} retired={} x={:x?}", c.pc, c.mstatus, c.mepc, c.mcause, c.insn_count, c.retired_count, c.x)
}

/// The same machine with blocks and with the single-step interpreter, dispatch by dispatch;
/// `between` may change the core or memory between dispatches.
fn both_ways(make: impl Fn() -> (Cpu, Ram), budgets: &[u32], between: impl Fn(usize, &mut Cpu, &mut Ram)) -> Cpu {
    let mut out = Vec::new();
    for blocks in [true, false] {
        let (mut c, mut r) = make();
        c.blocks.set_enabled(blocks);
        let mut results = Vec::new();
        for (k, &b) in budgets.iter().enumerate() {
            results.push(c.run(&mut r, b));
            between(k, &mut c, &mut r);
        }
        out.push((c, r.mem, results));
    }
    let (b, s) = (&out[0], &out[1]);
    assert_eq!(state(&b.0), state(&s.0), "blocks differ from the interpreter");
    assert!(b.1 == s.1, "memory differs");
    assert_eq!(b.2, s.2, "dispatch results differ");
    out.swap_remove(1).0
}

#[test]
fn an_interrupt_raised_between_dispatches_of_a_linked_loop() {
    // a loop of two blocks; the handler at mtvec counts in x6 and returns
    for when in [0usize, 2, 4] {
        let make = || {
            let mut r = Ram::new();
            load(&mut r, BASE, &[addi(5, 5, 1), j_back(4)]);
            load(&mut r, BASE + 0x100, &[addi(6, 6, 1), MRET]);
            let mut c = Cpu::new_rv32imac();
            c.pc = BASE; c.mtvec = BASE + 0x100; c.mstatus |= riscv_rv32::state::mstatus::MIE;
            (c, r)
        };
        let c = both_ways(make, &[7, 9, 13, 64, 5, 30, 20], |k, c, _| { c.irq = if k == when { Some(3) } else { None }; });
        assert!(c.x[6] > 0, "the handler ran (the line raised after dispatch {when})");
    }
}

#[test]
fn code_rewritten_between_dispatches_is_fetched_again() {
    let make = || {
        let mut r = Ram::new();
        load(&mut r, BASE, &[addi(5, 5, 1), j_back(4)]);
        let mut c = Cpu::new_rv32imac();
        c.pc = BASE;
        (c, r)
    };
    let c = both_ways(make, &[10, 10, 10], |k, _, r| { if k == 0 { r.poke(BASE, &addi(5, 5, 7).to_le_bytes()); } });
    assert_eq!(c.x[5], 5 + 35 + 35);
}

#[test]
fn an_instruction_across_two_version_pages_follows_the_second() {
    // a 32-bit addi from two bytes before a 256-byte version page; DMA rewrites its upper half
    let at = BASE + 0xfe;
    let make = move || {
        let mut r = Ram::new();
        load(&mut r, BASE + 0xfc, &[0x0001_0001]);          // c.nop, c.nop: the loop starts after them
        r.poke(at, &addi(5, 5, 1).to_le_bytes());
        r.poke(at + 4, &j_back(4).to_le_bytes());
        let mut c = Cpu::new_rv32imac();
        c.pc = at;
        (c, r)
    };
    let c = both_ways(make, &[6, 6], move |k, _, r| { if k == 0 { r.poke(at + 2, &((addi(5, 5, 3) >> 16) as u16).to_le_bytes()); } });
    assert_eq!(c.x[5], 3 + 3 * 3);
}
