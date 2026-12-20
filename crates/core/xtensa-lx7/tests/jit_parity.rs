//! Compiled blocks against the block interpreter: random instruction words (every encoding the
//! decoder accepts, so compiled ops, fallbacks and traps alike), random register state, with and
//! without pricing, through the inline TLB path and through the bus helpers. After every dispatch
//! the two cores and their memories must be identical.
//!
//! `JIT_PARITY_TRIALS=n` runs more trials; `JIT_PARITY_DUMP=t` prints trial `t` dispatch by dispatch.
//! x86-64 only for now: the AArch64 backend ends a block at a zero-overhead loop back-edge even
//! when LBEG is the next instruction, where the interpreter carries on (see docs/jit.md).
#![cfg(all(target_arch = "x86_64", target_os = "linux"))]

use emu_core::bus::{tlb_index, FastMem, TlbEntry, TLB_ENTRIES, VPAGE_SHIFT};
use xtensa_lx7::block::run_block;
use xtensa_lx7::{Bus, Core, Cpu, Fault, Trap};

const BASE: u32 = 0x4008_0000;
const SIZE: usize = 0x1_0000;
const DATA: u32 = BASE + 0x8000;

/// The memory is source 2 of its one TLB entry. When `priced` includes it, every access goes
/// through a two-way tag array of 16-byte lines, like the ESP32's external-memory cache.
#[derive(Clone)]
struct Ram { mem: Vec<u8>, ver: Vec<u32>, tlb: Box<[TlbEntry; TLB_ENTRIES]>, inline: bool, priced: Option<u32>, tags: Vec<[u32; 2]>, hits: u64, misses: u64 }

impl Ram {
    fn new(inline: bool, priced: Option<u32>) -> Ram {
        let mut r = Ram { mem: vec![0; SIZE], ver: vec![0; SIZE >> VPAGE_SHIFT], tlb: Box::new([TlbEntry::EMPTY; TLB_ENTRIES]), inline, priced, tags: vec![[0; 2]; 64], hits: 0, misses: 0 };
        let base = r.mem.as_mut_ptr();
        r.tlb[tlb_index(BASE)] = TlbEntry { lo: BASE, hi: BASE + SIZE as u32, base, vbase: 0, writable: 1, code: 1, off: 0, src: 2 }.with_span();
        r
    }
    fn off(&self, a: u32, n: u32) -> Result<usize, Fault> {
        let o = a.wrapping_sub(BASE);
        if (o as u64) + n as u64 <= SIZE as u64 { Ok(o as usize) } else { Err(Fault::Unmapped) }
    }
    fn bump(&mut self, o: usize, n: usize) {
        // what the generated fast path does: the page of the first byte, the next when crossed,
        // the previous when an instruction there could straddle into this one
        let p = o >> VPAGE_SHIFT;
        self.ver[p] = self.ver[p].wrapping_add(1);
        let last = (o + n - 1) >> VPAGE_SHIFT;
        if last != p { self.ver[last] = self.ver[last].wrapping_add(1); }
        if o & ((1 << VPAGE_SHIFT) - 1) < 3 && p > 0 { self.ver[p - 1] = self.ver[p - 1].wrapping_add(1); }
    }
    /// The tag array, as the bus that prices this memory keeps it (PSRAM: source 2, tag bit 30).
    fn price(&mut self, o: usize, write: bool) {
        if self.priced.is_none_or(|p| p & 4 == 0) { return; }
        let line = (o >> 4) as u32;
        let (tag, set) = ((line + 1) | 1 << 30, &mut self.tags[line as usize & 63]);
        let dirty = if write { 1 << 31 } else { 0 };
        if set[0] & !(1 << 31) == tag { set[0] |= dirty; self.hits += 1; return; }
        if set[1] & !(1 << 31) == tag { set.swap(0, 1); set[0] |= dirty; self.hits += 1; return; }
        self.misses += 1;
        set[1] = set[0]; set[0] = tag | dirty;
    }
    fn rd(&mut self, a: u32, n: u32) -> Result<u32, Fault> {
        let o = self.off(a, n)?;
        self.price(o, false);
        Ok((0..n as usize).fold(0, |v, i| v | (self.mem[o + i] as u32) << (8 * i)))
    }
    fn wr(&mut self, a: u32, n: u32, v: u32) -> Result<(), Fault> {
        let o = self.off(a, n)?;
        self.price(o, true);
        for i in 0..n as usize { self.mem[o + i] = (v >> (8 * i)) as u8; }
        self.bump(o, n as usize);
        Ok(())
    }
}

impl Bus for Ram {
    fn note_code_page(&mut self, _vidx: u32) {} // every write bumps its page
    fn read8(&mut self, a: u32) -> Result<u8, Fault> { self.rd(a, 1).map(|v| v as u8) }
    fn read16(&mut self, a: u32) -> Result<u16, Fault> { self.rd(a, 2).map(|v| v as u16) }
    fn read32(&mut self, a: u32) -> Result<u32, Fault> { self.rd(a, 4) }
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
    fn fast_mem(&mut self) -> Option<FastMem> {
        let fm = FastMem { tlb: self.tlb.as_ptr(), page_ver: self.ver.as_mut_ptr() };
        self.inline.then_some(fm)
    }
    fn priced_sources(&self) -> Option<u32> { self.priced }
    fn chain_allowed(&self) -> bool { true }
    fn mru_tags(&mut self) -> Option<emu_core::bus::MruTags> {
        self.priced.is_some_and(|p| p & 4 != 0).then(|| emu_core::bus::MruTags { sets: self.tags.as_mut_ptr() as *mut u32, hits: &mut self.hits, set_mask: 63, line_shift: 4, psram_src: 2, psram_bit: 1 << 30 })
    }
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 16) as u32 }
    fn below(&mut self, n: u32) -> u32 { self.next() % n }
}

fn state(c: &Cpu) -> String {
    format!("pc={:08x} ps={:x} wb={} ws={:04x} sar={} lbeg={:08x} lend={:08x} lcount={} br={:x} ccount={} insns={} extra={} exccause={} excvaddr={:08x} epc={:x?} eps={:x?} depc={:x} acc={:x}/{:x} m={:x?} fr={:x?} fcr={:x} fsr={:x} scompare1={:x} waiting={} ar={:x?}",
        c.pc, c.ps, c.windowbase, c.windowstart, c.sar, c.lbeg, c.lend, c.lcount, c.br, c.ccount, c.insn_count, c.timing_extra,
        c.exccause, c.excvaddr, c.epc, c.eps, c.depc, c.acclo, c.acchi, c.m, c.fr, c.fcr, c.fsr, c.scompare1, c.waiting, c.ar)
}

/// One random program and state, run for a few dispatches on a compiling and an interpreting core.
fn trial(rng: &mut Rng, pool: &[u32], inline: bool, price: bool) -> Result<u64, String> {
    let priced = match rng.below(4) { 0 => None, 1 => Some(0), _ => Some(4) };
    let mut ram = Ram::new(inline, priced);
    // a straight-line program of random words; zero-overhead loops may close on any of them
    let n = 1 + rng.below(12) as usize;
    let mut pc = BASE;
    let mut words = Vec::new();
    for _ in 0..n {
        // half of the words from the pool of the ops the backend emits itself
        let w = if rng.below(2) == 0 { pool[rng.below(pool.len() as u32) as usize] } else { rng.next() };
        let o = (pc - BASE) as usize;
        ram.mem[o..o + 3].copy_from_slice(&w.to_le_bytes()[..3]);
        let len = xtensa_lx7::decode(pc, w.to_le_bytes()).len.max(2) as u32;
        words.push(pc);
        pc += len;
    }
    let o = (pc - BASE) as usize;
    ram.mem[o..o + 3].copy_from_slice(&[0x06, 0xff, 0xff]);             // j self
    for i in 0..256 { ram.mem[0x8000 + i * 4..0x8000 + i * 4 + 4].copy_from_slice(&rng.next().to_le_bytes()); }

    let mut a = Cpu::new(0);
    a.pc = BASE;
    for r in a.ar.iter_mut() {
        *r = match rng.below(4) { 0 => DATA + (rng.below(0x400) & !3), 1 => DATA + rng.below(0x400), 2 => rng.below(64), _ => rng.next() };
    }
    for f in a.fr.iter_mut() {
        // ordinary values, and now and then infinities and NaNs with payloads
        *f = match rng.below(8) { 0 => 0x7f80_0000 | rng.next() & 0x807f_ffff, 1 => rng.next(), _ => (rng.below(2000) as f32 - 1000.0).to_bits() ^ (rng.below(2) << 31) };
    }
    a.windowbase = rng.below(16);
    a.windowstart = rng.next() & 0xffff | 1 << a.windowbase;
    a.ps = 0x40000 | if rng.below(4) == 0 { 0x10 } else { 0 } | (rng.below(4) << 16);   // WOE, sometimes EXCM, CALLINC
    a.sar = rng.below(33);
    a.br = rng.next() & 0xffff;
    a.lbeg = BASE + rng.below(8);
    a.lend = *words.get(rng.below(words.len() as u32 + 2) as usize).unwrap_or(&0);
    a.lcount = rng.below(3);
    a.vecbase = BASE + 0x4000;
    a.ccompare = [u32::MAX; 3];
    a.cpenable = if rng.below(8) == 0 { 0 } else { 0xff };
    a.scompare1 = a.ar[rng.below(64) as usize];
    a.price_control = price;
    let mut b = a.clone();
    a.set_jit(true);
    b.set_jit(false);
    let mut ram_b = ram.clone();
    ram_b.tlb[tlb_index(BASE)].base = ram_b.mem.as_mut_ptr();
    let mut compiled = 0;
    if std::env::var("JIT_PARITY_DUMP_NOW").is_ok() { eprintln!("A0 {}", state(&a)); eprintln!("mem {:02x?}", &ram.mem[..(pc - BASE + 3) as usize]); }
    for step in 0..4 {
        let budget = 1 + rng.below(40);
        let before = a.blocks.jit_instructions;
        // pc 1 is the block cache's empty-slot marker, which both sides then run as a phantom block
        if a.pc == 1 { break; }
        let dump = std::env::var("JIT_PARITY_DUMP_NOW").is_ok();
        if dump { eprintln!("dispatch {step} at {:08x}/{:08x} wb {}/{} budget {budget}", a.pc, b.pc, a.windowbase, b.windowbase); }
        let ra: (u32, Option<Trap>) = run_block(&mut a, &mut ram, budget);
        // Linked code may run several blocks in one dispatch: the interpreter takes as many
        // dispatches as that needs (nothing happens between them here).
        let mut rb: (u32, Option<Trap>) = (0, None);
        while rb.0 < ra.0 && rb.1.is_none() {
            let r = run_block(&mut b, &mut ram_b, budget - rb.0);
            rb = (rb.0 + r.0, r.1);
            if b.waiting || r.0 == 0 { break; }
        }
        if dump { eprintln!("  -> {ra:?} {rb:?} pc {:08x}/{:08x} a8 {:x}/{:x}", a.pc, b.pc, a.get_ar(8), b.get_ar(8)); }
        compiled += a.blocks.jit_instructions - before;
        let (sa, sb) = (state(&a), state(&b));
        if ra != rb || sa != sb || ram.mem != ram_b.mem || (ram.hits, ram.misses, &ram.tags) != (ram_b.hits, ram_b.misses, &ram_b.tags) {
            let listing: Vec<String> = words.iter().map(|&p| { let i = xtensa_lx7::decode(p, ram_b.fetch(p).unwrap()); format!("{:08x} {:?}", p, i) }).collect();
            let diff: Vec<String> = sa.split(' ').zip(sb.split(' ')).filter(|(x, y)| x != y).map(|(x, y)| format!("{x} / {y}")).collect();
            let ar: Vec<String> = (0..64).filter(|&r| a.ar[r] != b.ar[r]).map(|r| format!("ar[{r}] {:x} / {:x}", a.ar[r], b.ar[r])).collect();
            return Err(format!("dispatch {step} (budget {budget}, price {price}, inline {inline}, priced {priced:?}): jit {ra:?}, interp {rb:?}\n  differ: {diff:?} {ar:?}\n  memory equal: {}\n  program:\n    {}", ram.mem == ram_b.mem, listing.join("\n    ")));
        }
        if a.waiting { break; }
    }
    Ok(compiled)
}

#[test]
fn compiled_blocks_match_the_interpreter_on_random_programs() {
    let trials: u32 = std::env::var("JIT_PARITY_TRIALS").ok().and_then(|v| v.parse().ok()).unwrap_or(20_000);
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    // encodings of every op with inline code, found by sampling the decoder
    use xtensa_lx7::Op::*;
    let wanted = [Movi, MoviN, MovN, Add, AddN, Sub, And, Or, Xor, Addi, AddiN, Addmi, Addx2, Addx4, Addx8, Subx2, Subx4, Subx8,
        Neg, Abs, Extui, Sext, Slli, Srai, Srli, Ssr, Ssl, Ssa8l, Ssa8b, Ssai, Sll, Srl, Sra, Src, Nsau, Min, Max, Minu, Maxu,
        Moveqz, Movnez, Movltz, Movgez, Movf, Movt, Mull, Muluh, Mulsh, Mul16u, Mul16s, Salt, Saltu,
        L8ui, L16ui, L16si, L32i, L32iN, L32ai, L32r, S8i, S16i, S32i, S32iN, S32ri, Lsi, Ssi,
        J, Beqz, BeqzN, Bnez, BnezN, Bltz, Bgez, Beqi, Bnei, Blti, Bgei, Bltui, Bgeui, Bnone, Bany, Ball, Bnall, Beq, Bne, Blt, Bge, Bltu, Bgeu, Bbc, Bbs, Bbci, Bbsi, Bf, Bt,
        Wfr, Rfr, MovS, AddS, SubS, MulS, Call4, Call8, Call12, Callx4, Callx12, Ret, RetN, Jx, Entry, Retw, RetwN];
    let mut pool = Vec::new();
    let mut found = std::collections::HashMap::new();
    for _ in 0..4_000_000 {
        let w = rng.next() & 0xff_ffff;
        let op = xtensa_lx7::decode(BASE, w.to_le_bytes()).op;
        if wanted.contains(&op) { let c = found.entry(op).or_insert(0); if *c < 16 { *c += 1; pool.push(w); } }
    }
    // callx8 is one fixed pattern: op0 0, m 3, n 2, any s
    for s in 0..16 { pool.push(0xe0 | s << 8); }
    let missing: Vec<_> = wanted.iter().filter(|o| !found.contains_key(o)).collect();
    assert!(missing.is_empty(), "no encoding sampled for {missing:?}");
    let mut compiled = 0;
    for t in 0..trials {
        let (inline, price) = (t % 2 == 0, t % 4 >= 2);
        if std::env::var("JIT_PARITY_DUMP").is_ok_and(|v| v == t.to_string()) { std::env::set_var("JIT_PARITY_DUMP_NOW", "1"); }
        match trial(&mut rng, &pool, inline, price) {
            Ok(c) => compiled += c,
            Err(e) => panic!("trial {t}: {e}"),
        }
    }
    if xtensa_lx7::jit::AVAILABLE { assert!(compiled > trials as u64, "too few instructions ran compiled: {compiled}"); }
}
