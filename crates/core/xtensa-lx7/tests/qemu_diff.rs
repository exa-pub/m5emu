//! The interpreter, the block interpreter and the JIT against an independent oracle: Espressif's
//! QEMU (`qemu-system-xtensa -M sim -cpu esp32|esp32s3`, the cores' Tensilica configurations),
//! single-stepped through its GDB stub. Random instruction streams from random architectural
//! state; after every instruction the registers QEMU and the interpreter hold must agree, and at
//! the end of a stream every byte either wrote. The same stream then runs through the block
//! interpreter and the JIT, which must end where the interpreter did.
//!
//! Ignored: it needs QEMU (`sh scripts/qemu-oracle.sh setup`, then `M5EMU_QEMU=<dir>`).
//! `QEMU_DIFF_INSNS` (per core, default 1,000,000), `QEMU_DIFF_CPUS` (`esp32,esp32s3`),
//! `QEMU_DIFF_JOBS` (QEMU instances, default 4), `QEMU_DIFF_SEED`. Every difference is either
//! triaged in `triage` below or fails the test: a rule matches a mnemonic and a kind and says
//! whose the difference is (`ours:`, `QEMU:`, `undocumented:`, `harness:`) and its source.
use emu_core::bus::{tlb_index, FastMem, TlbEntry, TLB_ENTRIES, VPAGE_SHIFT};
use emu_core::oracle::Qemu;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use xtensa_lx7::block::run_block;
use xtensa_lx7::{decode, disasm, step, Bus, Core, Cpu, Fault, Insn, Op, Trap};

/// QEMU's `sim` machine maps the configuration's local memories (core-isa.h): instruction RAM 0
/// at 0x4000_0000 (4 MiB on the ESP32, 64 MiB on the S3), and on the ESP32 data RAM 0 below it
/// at 0x3ff8_0000; this test's RAM is the first MiB of the instruction RAM. QEMU's memory
/// outside it reads as zeros; the harness's faults there are triaged (`OUTSIDE`).
const RAM: u32 = 0x4000_0000;
const RAM_SIZE: usize = 0x10_0000;
const VECBASE: u32 = 0x4000_0000;
/// Vectors at RAM (VECBASE), a prologue, the streams' code (l32r reaches 256 KiB back into the
/// RAM below it) and the data most base registers point into.
const PROLOGUE: u32 = 0x4004_0000;
const CODE: u32 = 0x4004_4000;
const CODE_LEN: usize = 0x200;
const DATA: u32 = 0x4004_8000;
const DATA_LEN: usize = 0x800;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Cfg { Esp32, Esp32s3 }

impl Cfg {
    fn name(self) -> &'static str { match self { Cfg::Esp32 => "esp32", Cfg::Esp32s3 => "esp32s3" } }
    /// GDB register numbers, from QEMU's `target/xtensa/core-<cpu>/gdb-config.inc.c`.
    fn reg(self, name: &str) -> u32 {
        let common = |n: &str| -> Option<u32> {
            Some(match n {
                "pc" => 0, "lbeg" => 65, "lend" => 66, "lcount" => 67, "sar" => 68, "windowbase" => 69, "windowstart" => 70,
                "ps" => 73, "threadptr" => 74, "br" => 75, "scompare1" => 76, "acclo" => 77, "acchi" => 78, "m0" => 79,
                _ => return None,
            })
        };
        if let Some(n) = common(name) { return n; }
        if let Some(i) = name.strip_prefix("ar") { return 1 + i.parse::<u32>().unwrap(); }
        match (self, name) {
            (Cfg::Esp32, n) => match n {
                "expstate" => 83, "f64r_lo" => 84, "f0" => 87, "fcr" => 103, "fsr" => 104, "memctl" => 107, "atomctl" => 108,
                "epc1" => 116, "depc" => 123, "eps2" => 124, "excsave1" => 130, "cpenable" => 137, "interrupt" => 138,
                "intenable" => 141, "vecbase" => 142, "exccause" => 143, "debugcause" => 144, "prid" => 146, "excvaddr" => 149,
                "ccompare0" => 150, "misc0" => 153, "ibreakenable" => 106, "icountlevel" => 148,
                _ => panic!("no {n} on the ESP32"),
            },
            (Cfg::Esp32s3, n) => match n {
                "gpio_out" => 83, "f0" => 84, "fcr" => 100, "fsr" => 101, "accx0" => 102, "qacc_h0" => 104, "qacc_l0" => 109,
                "sar_byte" => 114, "fft_bit_width" => 115, "ua_state0" => 116, "memctl" => 130, "atomctl" => 131,
                "epc1" => 139, "depc" => 146, "eps2" => 147, "excsave1" => 153, "cpenable" => 160, "interrupt" => 161,
                "intenable" => 164, "vecbase" => 165, "exccause" => 166, "debugcause" => 167, "prid" => 169, "excvaddr" => 172,
                "ccompare0" => 173, "misc0" => 176, "ibreakenable" => 129, "icountlevel" => 171,
                _ => panic!("no {n} on the S3"),
            },
        }
    }
    /// Byte offset of register `n` in the `g` block: every register is 4 bytes but the S3's
    /// eight 128-bit Q registers (120..=127).
    fn off(self, n: u32) -> usize {
        let n = n as usize;
        match self { Cfg::Esp32 => 4 * n, Cfg::Esp32s3 => if n < 120 { 4 * n } else if n < 128 { 480 + 16 * (n - 120) } else { 4 * n + 96 } }
    }
}

/// Architectural state both sides expose, by name, in a fixed order.
type State = Vec<(String, u32)>;

fn state_of_cpu(c: &Cpu, cfg: Cfg) -> State {
    let mut s: State = vec![("pc".into(), c.pc)];
    for i in 0..64 { s.push((format!("ar{i}"), c.ar[i])); }
    for (n, v) in [("lbeg", c.lbeg), ("lend", c.lend), ("lcount", c.lcount), ("sar", c.sar), ("windowbase", c.windowbase),
        ("windowstart", c.windowstart), ("ps", c.ps), ("threadptr", c.threadptr), ("br", c.br), ("scompare1", c.scompare1),
        ("acclo", c.acclo), ("acchi", c.acchi), ("fcr", c.fcr), ("cpenable", c.cpenable), ("vecbase", c.vecbase),
        ("exccause", c.exccause), ("excvaddr", c.excvaddr), ("depc", c.depc), ("intenable", c.intenable)] { s.push((n.into(), v)); }
    for i in 0..4 { s.push((format!("m{i}"), c.m[i])); s.push((format!("misc{i}"), c.misc[i])); }
    if cfg == Cfg::Esp32 { for i in 0..16 { s.push((format!("f{i}"), c.fr[i])); } }
    for l in 1..=7 { s.push((format!("epc{l}"), c.epc[l])); s.push((format!("excsave{l}"), c.excsave[l])); }
    for l in 2..=7 { s.push((format!("eps{l}"), c.eps[l])); }
    match cfg {
        Cfg::Esp32 => { for i in 0..3 { s.push((format!("f64_{i}"), c.f64[i])); } }
        Cfg::Esp32s3 => {
            s.push(("accx0".into(), c.accx[0])); s.push(("accx1".into(), c.accx[1]));
            for i in 0..5 { s.push((format!("qacc_h{i}"), c.qacc_h[i])); s.push((format!("qacc_l{i}"), c.qacc_l[i])); }
            for i in 0..4 { s.push((format!("ua_state{i}"), c.ua_state[i])); }
            s.push(("sar_byte".into(), c.sar_byte)); s.push(("fft_bit_width".into(), c.fft_bit_width)); s.push(("gpio_out".into(), c.gpio_out));
        }
    }
    s
}

fn word(g: &[u8], off: usize) -> u32 { u32::from_le_bytes([g[off], g[off + 1], g[off + 2], g[off + 3]]) }

/// The same names from QEMU's `g` block.
fn state_of_qemu(g: &[u8], cfg: Cfg) -> State {
    let r = |n: &str| word(g, cfg.off(cfg.reg(n)));
    let at = |base: &str, i: u32| word(g, cfg.off(cfg.reg(base) + i));
    let mut s: State = vec![("pc".into(), r("pc"))];
    for i in 0..64 { s.push((format!("ar{i}"), r(&format!("ar{i}")))); }
    for n in ["lbeg", "lend", "lcount", "sar", "windowbase", "windowstart", "ps", "threadptr", "br", "scompare1", "acclo", "acchi",
        "fcr", "cpenable", "vecbase", "exccause", "excvaddr", "depc", "intenable"] { s.push((n.into(), r(n))); }
    for i in 0..4 { s.push((format!("m{i}"), at("m0", i))); s.push((format!("misc{i}"), at("misc0", i))); }
    if cfg == Cfg::Esp32 { for i in 0..16 { s.push((format!("f{i}"), at("f0", i))); } }
    for l in 1..=7 { s.push((format!("epc{l}"), at("epc1", l - 1))); s.push((format!("excsave{l}"), at("excsave1", l - 1))); }
    for l in 2..=7 { s.push((format!("eps{l}"), at("eps2", l - 2))); }
    match cfg {
        Cfg::Esp32 => { for i in 0..3 { s.push((format!("f64_{i}"), at("f64r_lo", i))); } }
        Cfg::Esp32s3 => {
            s.push(("accx0".into(), at("accx0", 0))); s.push(("accx1".into(), at("accx0", 1)));
            for i in 0..5 { s.push((format!("qacc_h{i}"), at("qacc_h0", i))); s.push((format!("qacc_l{i}"), at("qacc_l0", i))); }
            for i in 0..4 { s.push((format!("ua_state{i}"), at("ua_state0", i))); }
            for n in ["sar_byte", "fft_bit_width", "gpio_out"] { s.push((n.into(), r(n))); }
        }
    }
    s
}

/// Write the CPU's state into a `g` block (the rest of the block is left as QEMU had it).
fn put_state(g: &mut [u8], c: &Cpu, cfg: Cfg) {
    let mut set = |n: u32, v: u32| { let o = cfg.off(n); g[o..o + 4].copy_from_slice(&v.to_le_bytes()); };
    for (name, v) in state_of_cpu(c, cfg) {
        let n = match name.as_str() {
            n if n.starts_with("ar") || n == "pc" => cfg.reg(n),
            n if n.starts_with("m") && n.len() == 2 => cfg.reg("m0") + n[1..].parse::<u32>().unwrap(),
            n if n.starts_with("misc") => cfg.reg("misc0") + n[4..].parse::<u32>().unwrap(),
            n if n.starts_with("f64_") => cfg.reg("f64r_lo") + n[4..].parse::<u32>().unwrap(),
            n if n.starts_with('f') && n[1..].parse::<u32>().is_ok() => cfg.reg("f0") + n[1..].parse::<u32>().unwrap(),
            n if n.starts_with("epc") => cfg.reg("epc1") + n[3..].parse::<u32>().unwrap() - 1,
            n if n.starts_with("excsave") => cfg.reg("excsave1") + n[7..].parse::<u32>().unwrap() - 1,
            n if n.starts_with("eps") => cfg.reg("eps2") + n[3..].parse::<u32>().unwrap() - 2,
            n if n.starts_with("accx") => cfg.reg("accx0") + n[4..].parse::<u32>().unwrap(),
            n if n.starts_with("qacc_h") => cfg.reg("qacc_h0") + n[6..].parse::<u32>().unwrap(),
            n if n.starts_with("qacc_l") => cfg.reg("qacc_l0") + n[6..].parse::<u32>().unwrap(),
            n if n.starts_with("ua_state") => cfg.reg("ua_state0") + n[8..].parse::<u32>().unwrap(),
            n => cfg.reg(n),
        };
        set(n, v);
    }
    set(cfg.reg("fsr"), c.fsr);
    set(cfg.reg("interrupt"), 0);
}

// ---------------------------------------------------------------- our side: memory with page versions

/// RAM with page versions and one inline TLB entry (what the JIT needs), recording every byte written.
#[derive(Clone)]
struct Ram { mem: Vec<u8>, ver: Vec<u32>, tlb: Box<[TlbEntry; TLB_ENTRIES]>, written: Vec<u32> }

impl Ram {
    fn new(mem: Vec<u8>) -> Ram {
        let mut r = Ram { mem, ver: vec![0; RAM_SIZE >> VPAGE_SHIFT], tlb: Box::new([TlbEntry::EMPTY; TLB_ENTRIES]), written: Vec::new() };
        r.map();
        r
    }
    fn map(&mut self) {
        let base = self.mem.as_mut_ptr();
        self.tlb = Box::new([TlbEntry::EMPTY; TLB_ENTRIES]);
        let mut a = RAM;
        while a < RAM + RAM_SIZE as u32 {
            let hi = (a | ((1 << VPAGE_SHIFT) - 1)).wrapping_add(1).min(RAM + RAM_SIZE as u32);
            self.tlb[tlb_index(a)] = TlbEntry { lo: RAM, hi: RAM + RAM_SIZE as u32, base, vbase: 0, writable: 1, code: 1, off: 0, src: 0 }.with_span();
            a = hi;
        }
    }
    fn off(&self, a: u32, n: u32) -> Result<usize, Fault> {
        let o = a.wrapping_sub(RAM);
        if (o as u64) + n as u64 <= RAM_SIZE as u64 { Ok(o as usize) } else { Err(Fault::Unmapped) }
    }
    fn rd(&mut self, a: u32, n: u32) -> Result<u32, Fault> { let o = self.off(a, n)?; Ok((0..n as usize).fold(0, |v, i| v | (self.mem[o + i] as u32) << (8 * i))) }
    fn wr(&mut self, a: u32, n: u32, v: u32) -> Result<(), Fault> {
        let o = self.off(a, n)?;
        for i in 0..n as usize { self.mem[o + i] = (v >> (8 * i)) as u8; self.written.push(a + i as u32); }
        let (p, last) = (o >> VPAGE_SHIFT, (o + n as usize - 1) >> VPAGE_SHIFT);
        self.ver[p] = self.ver[p].wrapping_add(1);
        if last != p { self.ver[last] = self.ver[last].wrapping_add(1); }
        if o & ((1 << VPAGE_SHIFT) - 1) < 3 && p > 0 { self.ver[p - 1] = self.ver[p - 1].wrapping_add(1); }
        Ok(())
    }
}

impl Bus for Ram {
    fn note_code_page(&mut self, _vidx: u32) {}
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
    fn code_page(&mut self, pc: u32) -> u32 { (pc.wrapping_sub(RAM) >> VPAGE_SHIFT).min(self.ver.len() as u32 - 1) }
    fn fast_mem(&mut self) -> Option<FastMem> { Some(FastMem { tlb: self.tlb.as_ptr(), page_ver: self.ver.as_mut_ptr() }) }
    fn chain_allowed(&self) -> bool { true }
}

// ---------------------------------------------------------------- random streams

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 16) as u32 }
    fn below(&mut self, n: u32) -> u32 { self.next() % n }
    fn chance(&mut self, n: u32) -> bool { self.below(n) == 0 }
}

/// Special registers whose value is time (CCOUNT, CCOMPARE, the timer bits of INTERRUPT) or that
/// arm debug and interrupt machinery the single-stepping GDB stub owns, so neither side can be
/// compared with the other: no instruction reads or writes them.
const SR_SKIP: &[u32] = &[226, 227, 228, 234, 240, 241, 242, 236, 237, 96, 128, 129, 144, 145, 160, 161, 233, 104, 89];

/// Instructions the streams leave out, and why.
fn excluded(i: &Insn, cfg: Cfg) -> bool {
    use Op::*;
    match i.op {
        // stop the core or enter the debugger: WAITI waits for an interrupt that never comes,
        // BREAK and SIMCALL are QEMU's debug and semihosting hooks
        Waiti | Break | BreakN | Simcall => true,
        // the region-protection TLB and its attributes: QEMU keeps them across streams and
        // this core does not model them (the reads stay in)
        Witlb | Wdtlb | Iitlb | Idtlb => true,
        Rsr | Wsr | Xsr => SR_SKIP.contains(&(i.imm as u32)),
        // the flags are not in the registers compared here, and FCR.RM would outlive the stream in
        // QEMU's `fp_status`: `qemu_cases.rs` has the rounding modes and FSR
        Wur => matches!(i.imm, 232 | 233) || cfg == Cfg::Esp32s3 && i.imm <= 18,
        Rur => i.imm == 233 || cfg == Cfg::Esp32s3 && i.imm <= 18,
        // On the S3, QEMU's GDB stub reads the FP registers as zero and cannot reach the PIE's Q
        // registers (no 128-bit TIE registers in target/xtensa/gdbstub.c), and the `sim` machine
        // has no PIE state (hw/xtensa/esp32s3.c allocates it): `qemu_cases.rs` has both
        Pie => cfg == Cfg::Esp32s3,
        _ if cfg == Cfg::Esp32s3 && touches_fp(i) => true,
        // QEMU aborts on an RFI of a level outside 2..=7 (an assertion in its exception
        // dispatch); both cores raise illegal instruction
        Rfi => !(2..=7).contains(&i.imm),
        _ => false,
    }
}

/// Sampled encodings of every op the decoder knows, so that rare ones appear as often as common ones.
fn pool(rng: &mut Rng, cfg: Cfg) -> Vec<u32> {
    let mut by_op: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    for _ in 0..6_000_000 {
        let w = rng.next() & 0xff_ffff;
        let i = decode(CODE, w.to_le_bytes());
        if matches!(i.op, Op::Ill | Op::IllN) || excluded(&i, cfg) { continue; }
        let key = format!("{:?}", i.op);
        let v = by_op.entry(key).or_default();
        if v.len() < 64 { v.push(w); }
    }
    by_op.into_values().flatten().collect()
}

struct Stream { code: Vec<u8>, data: Vec<u8>, insns: Vec<(u32, Insn)> }

/// Copy the architectural state of `src` into `dst`, keeping `dst`'s decode and block caches
/// (a new `Cpu` maps a code cache: too slow for every stream).
fn copy_arch(dst: &mut Cpu, src: &Cpu) {
    dst.pc = src.pc; dst.ar = src.ar; dst.windowbase = src.windowbase; dst.windowstart = src.windowstart; dst.ps = src.ps;
    dst.sar = src.sar; dst.lbeg = src.lbeg; dst.lend = src.lend; dst.lcount = src.lcount; dst.br = src.br;
    dst.scompare1 = src.scompare1; dst.acclo = src.acclo; dst.acchi = src.acchi; dst.m = src.m; dst.epc = src.epc;
    dst.eps = src.eps; dst.excsave = src.excsave; dst.depc = src.depc; dst.vecbase = src.vecbase; dst.exccause = src.exccause;
    dst.excvaddr = src.excvaddr; dst.debugcause = src.debugcause; dst.interrupt = src.interrupt; dst.intenable = src.intenable;
    dst.ccount = src.ccount; dst.ccompare = src.ccompare; dst.cpenable = src.cpenable; dst.prid = src.prid;
    dst.threadptr = src.threadptr; dst.f64 = src.f64; dst.lx6 = src.lx6; dst.misc = src.misc; dst.icount = src.icount;
    dst.icountlevel = src.icountlevel; dst.ibreakenable = src.ibreakenable; dst.ibreaka = src.ibreaka; dst.dbreaka = src.dbreaka;
    dst.dbreakc = src.dbreakc; dst.memctl = src.memctl; dst.atomctl = src.atomctl; dst.ddr = src.ddr; dst.configid = src.configid;
    dst.fr = src.fr; dst.fcr = src.fcr; dst.fsr = src.fsr; dst.qr = src.qr; dst.accx = src.accx; dst.qacc_h = src.qacc_h;
    dst.qacc_l = src.qacc_l; dst.sar_byte = src.sar_byte; dst.fft_bit_width = src.fft_bit_width; dst.ua_state = src.ua_state;
    dst.gpio_out = src.gpio_out; dst.waiting = src.waiting; dst.ext_irq_lines = src.ext_irq_lines; dst.insn_count = src.insn_count;
    dst.timing_extra = src.timing_extra; dst.price_control = src.price_control; dst.jit_trap = None;
    dst.blocks.flush();
}

/// A random stream and its start state, written into `c` (reset from `fresh` first).
fn stream(rng: &mut Rng, pool: &[u32], cfg: Cfg, c: &mut Cpu, fresh: &Cpu) -> Stream {
    let mut code = vec![0u8; CODE_LEN];
    for b in code.iter_mut() { *b = rng.next() as u8; }
    let mut insns = Vec::new();
    let mut o = 0usize;
    while o + 4 < CODE_LEN / 2 {
        let w = loop {
            // mostly sampled encodings (one op as likely as another), some random words
            let w = if rng.chance(10) { rng.next() & 0xff_ffff } else { pool[rng.below(pool.len() as u32) as usize] };
            let i = decode(CODE + o as u32, w.to_le_bytes());
            if !excluded(&i, cfg) { break w; }
        };
        code[o..o + 3].copy_from_slice(&w.to_le_bytes()[..3]);
        let i = decode(CODE + o as u32, w.to_le_bytes());
        insns.push((CODE + o as u32, i));
        o += i.len.max(2) as usize;
    }
    let mut data = vec![0u8; DATA_LEN];
    for b in data.iter_mut() { *b = rng.next() as u8; }

    copy_arch(c, fresh);
    c.lx6 = cfg == Cfg::Esp32;
    c.pc = CODE;
    for r in c.ar.iter_mut() {
        *r = match rng.below(6) {
            0 | 1 => DATA + 0x400 + (rng.below(0x200) & !3) - 0x100,
            2 => DATA + 0x400 + rng.below(0x200) - 0x100,
            3 => rng.below(64),
            4 => [0, 1, 0x7fff_ffff, 0x8000_0000, 0xffff_ffff, 0x8000, 0xffff, 0x1_0000][rng.below(8) as usize],
            _ => rng.next(),
        };
    }
    for f in c.fr.iter_mut() {
        *f = match rng.below(10) {
            0 => 0x7f80_0000 | rng.next() & 0x807f_ffff,           // infinities and NaNs with payloads
            1 => rng.next() & 0x807f_ffff,                           // zeros and denormals
            2 => rng.next(),
            3 => [0x3f80_0000, 0xbf80_0000, 0x4f00_0000, 0xcf00_0000, 0x4f80_0000, 0x7f7f_ffff, 0x0080_0000, 0x3f00_0000][rng.below(8) as usize],
            _ => ((rng.below(20000) as f32 - 10000.0) / [1.0, 3.0, 256.0, 0.001][rng.below(4) as usize]).to_bits(),
        };
    }
    c.windowbase = rng.below(16);
    c.windowstart = if rng.chance(4) { 1 << c.windowbase } else { rng.next() & 0xffff | 1 << c.windowbase };
    // INTLEVEL, EXCM, UM, OWB, CALLINC, WOE: no RING (no MMU in either configuration)
    c.ps = rng.below(16) | if rng.chance(4) { 0x10 } else { 0 } | if rng.chance(4) { 0x20 } else { 0 }
        | rng.below(16) << 8 | rng.below(4) << 16 | if rng.chance(8) { 0 } else { 0x40000 };
    c.sar = rng.below(33);
    c.br = rng.next() & 0xffff;
    c.lbeg = insns[rng.below(insns.len() as u32) as usize].0;
    c.lend = if rng.chance(3) { rng.next() } else { insns[rng.below(insns.len() as u32) as usize].0 };
    c.lcount = if rng.chance(2) { 0 } else { rng.below(4) };
    c.vecbase = VECBASE;
    c.cpenable = if rng.chance(8) { 0 } else { 0xff };
    c.scompare1 = if rng.chance(2) { c.ar[rng.below(64) as usize] } else { u32::from_le_bytes(data[0x400..0x404].try_into().unwrap()) };
    c.acclo = rng.next(); c.acchi = rng.next() & 0xff;
    for m in c.m.iter_mut() { *m = rng.next(); }
    for v in c.epc.iter_mut().chain(c.excsave.iter_mut()) { *v = rng.next(); }
    for v in c.eps.iter_mut() { *v = rng.next() & 0x7_0f3f; }
    c.epc[0] = 0; c.excsave[0] = 0; c.eps[0] = 0; c.eps[1] = 0;
    c.depc = rng.next(); c.exccause = rng.below(64); c.excvaddr = rng.next();
    c.threadptr = rng.next();
    for m in c.misc.iter_mut() { *m = rng.next(); }
    if cfg == Cfg::Esp32 { for v in c.f64.iter_mut() { *v = rng.next(); } }
    else {
        c.accx = [rng.next(), rng.next() & 0xff];
        for v in c.qacc_h.iter_mut().chain(c.qacc_l.iter_mut()) { *v = rng.next(); }
        for v in c.ua_state.iter_mut() { *v = rng.next(); }
        c.sar_byte = rng.below(16); c.fft_bit_width = rng.below(16);
    }
    Stream { code, data, insns }
}

/// Instructions that read or write an FP register (or FCR/FSR).
fn touches_fp(i: &Insn) -> bool {
    use Op::*;
    fp_op(i) || matches!(i.op, Lsi | Lsip | Lsx | Lsxp | Ssi | Ssip | Ssx | Ssxp | MovS | AbsS | NegS | Rfr | Wfr
        | MoveqzS | MovnezS | MovltzS | MovgezS | MovfS | MovtS)
}

/// The registers an op touches, for the per-op tally (the floating-point ones run in QEMU's
/// `fp_status`, which the prologue resets).
fn fp_op(i: &Insn) -> bool {
    use Op::*;
    matches!(i.op, AddS | SubS | MulS | MaddS | MsubS | MaddnS | DivnS | RoundS | TruncS | FloorS | CeilS | FloatS | UfloatS | UtruncS
        | Div0S | Nexp01S | ConstS | Recip0S | Rsqrt0S | Sqrt0S | MksadjS | MkdadjS | AddexpS | AddexpmS
        | UnS | OeqS | UeqS | OltS | UltS | OleS | UleS | Wur | Rur)
}

// ---------------------------------------------------------------- triage

/// The exception vectors (offsets from VECBASE) a single step can land on.
const VECTORS: &[(u32, &str)] = &[(0x000, "overflow4"), (0x040, "underflow4"), (0x080, "overflow8"), (0x0c0, "underflow8"),
    (0x100, "overflow12"), (0x140, "underflow12"), (0x300, "kernel"), (0x340, "user"), (0x3c0, "double")];

/// What kind of difference a step shows: which side trapped (and why), or which fields differ
/// (register files collapsed to their names).
fn classify(r: &Result<(), Trap>, ours: &State, theirs: &State) -> String {
    let get = |s: &State, n: &str| s.iter().find(|x| x.0 == n).map(|x| x.1).unwrap();
    let vector = |s: &State| {
        let off = get(s, "pc").wrapping_sub(get(s, "vecbase"));
        VECTORS.iter().find(|v| v.0 == off).map(|v| match v.1 { "kernel" | "user" | "double" => format!("{} cause {}", v.1, get(s, "exccause")), w => w.to_string() })
    };
    let (mine, qemu) = (if r.is_err() { vector(ours) } else { None }, vector(theirs));
    // where our access faulted, when that is outside the harness's RAM
    let outside = if get(ours, "excvaddr").wrapping_sub(RAM) as usize >= RAM_SIZE { OUTSIDE } else { "" };
    match (mine, qemu) {
        (Some(a), Some(b)) if a != b => format!("ours {a}, QEMU {b}{outside}"),
        (Some(a), None) => format!("ours {a}, QEMU runs it{outside}"),
        (None, Some(b)) => format!("QEMU {b}, ours runs it"),
        _ => {
            let mut f: Vec<String> = ours.iter().zip(theirs).filter(|(x, y)| x.1 != y.1).map(|(x, _)| {
                let n = x.0.trim_end_matches(|c: char| c.is_ascii_digit());
                if matches!(n, "ar" | "f" | "epc" | "eps" | "excsave" | "m" | "misc" | "qacc_h" | "qacc_l" | "ua_state" | "accx" | "f64_") { n.to_string() } else { x.0.clone() }
            }).collect();
            f.dedup();
            format!("differ: {}", f.join(","))
        }
    }
}

const OUTSIDE: &str = " (address outside the harness RAM)";

/// QEMU target/xtensa/cpu.h: EXCCAUSE 15 is LoadStorePIFAddrError, 28 LoadProhibited, 29
/// StoreProhibited (state.rs `exc`).
const PIF_ADDR: &str = "ours: an access with no memory behind it raises LoadProhibited/StoreProhibited \
    (exec.rs `ld!`/`st!`), as ESP-IDF's region protection makes it for the regions it marks \
    illegal (components/esp_hw_support/port/esp32*/cpu_region_protect.c); QEMU's sim machine has \
    no region attributes set and its bus answers LoadStorePIFAddrError (15)";

/// A difference already explained: the op's mnemonic and the kind of difference (`classify`),
/// and the reason with its source. A difference not matched here fails the test.
fn triage(cfg: Cfg, mnemonic: &str, kind: &str) -> Option<&'static str> {
    let _ = cfg;
    // both sides trap on an unmapped access, with different causes
    if kind.ends_with(OUTSIDE) && (kind.contains("cause 28, QEMU") || kind.contains("cause 29, QEMU")) && (kind.contains("cause 15") || kind.contains("runs it")) {
        return Some(if kind.contains("runs it") { "harness: QEMU maps more memory than the harness RAM (sim machine: data RAM, the rest of the instruction RAM)" } else { PIF_ADDR });
    }
    match (mnemonic, kind) {
        ("recip0.s" | "rsqrt0.s", k) if k.contains("cause 0") =>
            Some("QEMU: target/xtensa/translate.c has no recip0.s/rsqrt0.s, so they raise illegal instruction; the cores have them (core-isa.h XCHAL_HAVE_FP_RECIP/RSQRT 1)"),
        ("maddn.s", "differ: f") =>
            Some("QEMU: MADDN.S is a no-op (target/xtensa/translate.c); libgcc's __recipsf2 and __rsqrtsf2 end in it, so here it is the fused multiply-add rounded to nearest"),
        ("rur.f64r_lo" | "rur.f64r_hi" | "rur.f64s" | "wur.f64r_lo" | "wur.f64r_hi" | "wur.f64s", k) if k.starts_with("differ") =>
            Some("QEMU: translate.c `translate_xur_f64` is a no-op (RUR writes no register, WUR stores nothing); this model keeps the ESP32's DFP accelerator registers as plain state"),
        ("s32c1i", k) if k.contains("cause 3") =>
            Some("ours: ATOMCTL and the memory's cache attribute are not modelled, S32C1I always does its compare-and-swap; QEMU's sim machine has no region attributes set, and its reset ATOMCTL 0x28 makes S32C1I to such (bypass) memory raise LoadStoreError (translate.c `gen_check_atomctl`)"),
        ("ret" | "ret.n" | "retw" | "retw.n", k) if k.contains("overflow") =>
            Some("undocumented: RET/RET.N/RETW.N with a non-zero s field, which binutils decodes as the plain instruction; QEMU checks a window overflow for the register the s field names, this model ignores the field"),
        ("wsr.vecbase" | "xsr.vecbase", "differ: vecbase") =>
            Some("undocumented: this model keeps VECBASE's low 10 bits zero (state.rs `write_sr`: the vectors sit at 1 KiB-aligned offsets up to 0x3c0, ESP-IDF aligns the table to 1 KiB); QEMU stores all 32 bits"),
        ("wsr.exccause" | "xsr.exccause", "differ: exccause") =>
            Some("undocumented: this model keeps EXCCAUSE to its 6-bit cause field (causes 0..=39 in core-isa.h); QEMU stores all 32 bits"),
        ("ill", k) if cfg == Cfg::Esp32 && k.contains("QEMU") =>
            Some("ours: the ESP32's EXPSTATE TIE instructions (clrb/setb/wrmsk_expstate, read_impwire, op0 0 op1 14: QEMU target/xtensa/core-esp32/xtensa-modules.inc.c) are not modelled and raise illegal instruction; ESP-IDF does not use them; QEMU runs them"),
        ("ill.eraccess", k) if cfg == Cfg::Esp32s3 && k.contains("QEMU runs it") =>
            Some("ours: the S3's ERACCESS (special register 95, external-register access control for the debug module) is not modelled and RSR/WSR/XSR of it raise illegal instruction; ESP-IDF does not use it; QEMU keeps 16 bits (translate.c `wsr.eraccess`)"),
        ("wsr.ps" | "xsr.ps", k) if k.starts_with("differ: pc") =>
            Some("undocumented: a write of PS.EXCM as the last instruction of a loop body: QEMU decides the loop-back with the EXCM its block was translated with (the old one), this model with the new one; the ISA wants an RSYNC after a write of PS"),
        ("xsr.lend" | "wsr.lend", k) if k.starts_with("differ: pc") =>
            Some("undocumented: an instruction that writes LEND and ends at the old or the new LEND: QEMU compares with the LEND its block was translated with (the old one, target/xtensa/cpu.h `cpu_get_tb_cpu_state`), this model with the new one; the ISA wants an ISYNC between a write of LEND and the loop it changes"),
        ("ritlb0" | "ritlb1" | "rdtlb0" | "rdtlb1" | "pitlb" | "pdtlb", k) if k.starts_with("differ: ar") =>
            Some("ours: the region-protection TLB is not modelled, its reads give 0 (ESP-IDF only writes it, cpu_region_protect.c)"),
        _ => None,
    }
}

// ---------------------------------------------------------------- the run

#[derive(Default)]
struct Tally {
    insns: u64,
    streams: u64,
    by_op: BTreeMap<String, u64>,
    /// (op, fields) -> (count, reason or "UNTRIAGED", first example)
    diffs: BTreeMap<(String, String), (u64, &'static str, String)>,
    jit_diffs: Vec<String>,
}

/// The mnemonic alone (PIE's disassembly carries its operands); an illegal RSR/WSR/XSR names its
/// special register, so that triage can tell which one this model does not have.
fn mn(i: &Insn) -> String {
    let raw = i.raw & 0xff_ffff;
    let (op0, op1, op2) = (raw & 15, raw >> 16 & 15, raw >> 20 & 15);
    if matches!(i.op, Op::Ill) && op0 == 0 && ((op1 == 3 && op2 <= 1) || (op1 == 1 && op2 == 6)) && raw >> 8 & 0xff == 95 {
        return "ill.eraccess".into();
    }
    disasm::mnemonic(i).split_whitespace().next().unwrap_or("").to_string()
}

/// Whether a difference kind has both sides taking an exception (no memory written by either).
fn kind_traps_both(kind: &str) -> bool { kind.starts_with("ours ") && !kind.contains("runs it") }

fn diff(a: &State, b: &State) -> Vec<String> {
    a.iter().zip(b).filter(|(x, y)| x.1 != y.1).map(|(x, y)| format!("{} {:08x}/{:08x}", x.0, x.1, y.1)).collect()
}

/// Run `cpu` through blocks (compiled or interpreted) for `n` instructions or to the first trap.
fn run_blocks(cpu: &mut Cpu, ram: &mut Ram, n: u32, jit: bool) {
    cpu.set_jit(jit);
    let mut left = n;
    while left > 0 {
        let (used, t) = run_block(cpu, ram, left);
        left -= used.min(left);
        if t.is_some() || used == 0 || cpu.waiting { break; }
    }
}

/// Write a whole register block. QEMU writes the AR file register by register, each time
/// refreshing its copy of the current window from the window base it then has, and WINDOWBASE
/// comes after them; writing one AR again afterwards brings the window copy to the new base
/// (`xtensa_sync_window_from_phys`, target/xtensa/gdbstub.c).
fn write_regs(q: &mut Qemu, g: &[u8], cfg: Cfg) -> std::io::Result<()> {
    q.rsp.write_all(g)?;
    let ar0 = cfg.reg("ar0");
    q.rsp.write_reg(ar0, word(g, cfg.off(ar0)))
}

/// A QEMU instance with this worker's RAM image, the `g` block it was reset with, and the state
/// that runs the floating-point prologue.
struct Session { q: Qemu, g0: Vec<u8>, prologue: Cpu }

impl Session {
    fn start(cfg: Cfg, mem: &[u8]) -> std::io::Result<Session> {
        let mut q = Qemu::launch("qemu-system-xtensa", &["-M", "sim", "-cpu", cfg.name()])?;
        let g0 = q.rsp.read_all()?;
        q.rsp.write_mem(RAM, mem)?;
        let mut prologue = Cpu::new(0);
        prologue.pc = PROLOGUE; prologue.cpenable = 0xff; prologue.ps = 0x40010; prologue.windowstart = 1; prologue.lend = 0;
        Ok(Session { q, g0, prologue })
    }
}

/// What one stream showed.
struct Outcome { steps: u32, had_diff: bool }

/// Run one stream on both sides, comparing after every instruction; `current` names the
/// instruction QEMU was given last, for the report when QEMU fails.
#[allow(clippy::too_many_arguments, reason = "the state of one worker, spelled out")]
fn run_stream(cfg: Cfg, sess: &mut Session, ours: &mut Ram, s: &Stream, cpu: &mut Cpu, fp_dirty: &mut bool, local: &mut Tally, current: &mut Option<(u32, Insn)>) -> std::io::Result<Outcome> {
    let q = &mut sess.q;
    q.rsp.write_mem(CODE, &s.code)?;
    q.rsp.write_mem(DATA, &s.data)?;
    if *fp_dirty {
        // reset QEMU's floating-point status (rounding mode and sticky flags), which only
        // WUR.FCR/WUR.FSR reach, by running the prologue with a2 = 0
        let mut g = sess.g0.clone();
        put_state(&mut g, &sess.prologue, cfg);
        write_regs(q, &g, cfg)?;
        q.rsp.step()?; q.rsp.step()?;
        *fp_dirty = false;
    }
    let mut g = sess.g0.clone();
    put_state(&mut g, cpu, cfg);
    write_regs(q, &g, cfg)?;
    let mut steps = 0u32;
    let mut had_diff = false;
    while steps < MAX_STEPS {
        let pc = cpu.pc;
        let i = xtensa_lx7::decode::decode_for(cpu.lx6, pc, ours.fetch(pc).unwrap_or([0; 4]));
        if excluded(&i, cfg) || ours.off(pc, 4).is_err() { break; }
        *current = Some((pc, i));
        let r = step(cpu, ours);
        if matches!(r, Err(Trap::Simcall | Trap::Unimplemented(..))) { break; }
        *fp_dirty |= fp_op(&i);
        q.rsp.step()?;
        let g = q.rsp.read_all()?;
        steps += 1;
        local.insns += 1;
        *local.by_op.entry(mn(&i)).or_default() += 1;
        let (mine, theirs) = (state_of_cpu(cpu, cfg), state_of_qemu(&g, cfg));
        let d = diff(&mine, &theirs);
        if !d.is_empty() {
            let kind = classify(&r, &mine, &theirs);
            let both = kind_traps_both(&kind);
            let reason = triage(cfg, &mn(&i), &kind).unwrap_or("UNTRIAGED");
            let key = (mn(&i), kind);
            let e = local.diffs.entry(key).or_insert((0, reason, String::new()));
            e.0 += 1;
            if e.2.is_empty() {
                e.2 = format!("{} at {pc:08x} ({:06x}) step {steps}: ours/qemu {}", disasm::format(&i), i.raw & 0xff_ffff, d.join(" "));
            }
            // QEMU may have stored where we did not unless both sides trapped
            had_diff = !both;
            break;
        }
        // only the RAM that is made the same again after a difference runs (outside it QEMU may
        // hold what an earlier difference stored there)
        if r.is_err() || !(CODE - 0x4_0000..DATA + 0x1000 - 4).contains(&cpu.pc) { break; }
    }
    *current = None;
    // memory: every byte our side wrote, as QEMU has it, unless the registers differed already
    // (after which the two sides no longer run the same stores)
    let mut written = std::mem::take(&mut ours.written);
    if had_diff { written.clear(); }
    written.sort_unstable();
    written.dedup();
    let mut bad = Vec::new();
    let mut k = 0;
    while k < written.len() {
        // one read per run of consecutive bytes
        let mut n = 1;
        while k + n < written.len() && written[k + n] == written[k] + n as u32 { n += 1; }
        let theirs = q.rsp.read_mem(written[k], n)?;
        for (j, &t) in theirs.iter().enumerate() {
            let a = written[k] + j as u32;
            let mine = ours.mem[(a - RAM) as usize];
            if t != mine { bad.push(format!("{a:08x} {mine:02x}/{t:02x}")); }
        }
        k += n;
    }
    if !bad.is_empty() {
        let first = s.insns.first().map(|x| disasm::mnemonic(&x.1)).unwrap_or_default();
        let e = local.diffs.entry((format!("stream from {first}"), "memory".into())).or_insert((0, "UNTRIAGED", String::new()));
        e.0 += 1;
        if e.2.is_empty() { e.2 = bad.join(" "); }
        had_diff = true;
    }
    // after a difference QEMU may have stored where we did not: the RAM the streams reach
    // (literals, code, data) becomes ours again
    if had_diff { let lo = (CODE - 0x4_0000 - RAM) as usize; q.rsp.write_mem(RAM + lo as u32, &ours.mem[lo..(DATA - RAM) as usize + 0x1000])?; }
    Ok(Outcome { steps, had_diff })
}

const MAX_STEPS: u32 = 24;

fn worker(cfg: Cfg, seed: u64, insns: u64, tally: Arc<Mutex<Tally>>) {
    let mut rng = Rng(seed | 1);
    let pool = pool(&mut rng, cfg);
    // RAM: random everywhere, the same on both sides; the prologue at PROLOGUE:
    // wur.fcr a2; wur.fsr a2 (RRR, op2 15, op1 3, ur 232/233, t 2)
    let mut mem = vec![0u8; RAM_SIZE];
    for b in mem.iter_mut() { *b = rng.next() as u8; }
    let prologue = [0x20, 0xe8, 0xf3, 0x20, 0xe9, 0xf3];
    mem[(PROLOGUE - RAM) as usize..][..6].copy_from_slice(&prologue);
    assert_eq!(disasm::format(&decode(PROLOGUE, [0x20, 0xe8, 0xf3, 0])), "wur.fcr a2");
    let mut sess = Session::start(cfg, &mem).expect("QEMU");
    // the registers the streams do not set keep QEMU's reset values on both sides
    let reset = |n: &str, g: &[u8]| word(g, cfg.off(cfg.reg(n)));
    let (memctl, atomctl, prid) = (reset("memctl", &sess.g0), reset("atomctl", &sess.g0), reset("prid", &sess.g0));
    let configid = [word(&sess.g0, cfg.off(71)), word(&sess.g0, cfg.off(72))];
    let mut ours = Ram::new(mem);
    let mut fp_dirty = true;
    let mut local = Tally::default();
    let mut next_report = insns / 10;

    // the cores and memories every stream reuses (a new Cpu maps a code cache)
    let (fresh, mut start_cpu, mut cpu) = (Cpu::new(0), Cpu::new(0), Cpu::new(0));
    let mut runs = [Cpu::new(0), Cpu::new(0)];
    let mut start_mem = ours.mem.clone();
    let mut mems = [Ram::new(ours.mem.clone()), Ram::new(ours.mem.clone())];
    while local.insns < insns {
        let s = stream(&mut rng, &pool, cfg, &mut start_cpu, &fresh);
        start_cpu.memctl = memctl; start_cpu.atomctl = atomctl; start_cpu.prid = prid; start_cpu.configid = configid;
        ours.mem[(CODE - RAM) as usize..][..CODE_LEN].copy_from_slice(&s.code);
        ours.mem[(DATA - RAM) as usize..][..DATA_LEN].copy_from_slice(&s.data);
        for v in ours.ver.iter_mut() { *v = v.wrapping_add(1); }
        start_mem.copy_from_slice(&ours.mem);
        ours.written.clear();
        copy_arch(&mut cpu, &start_cpu);
        let mut current = None;
        let steps = match run_stream(cfg, &mut sess, &mut ours, &s, &mut cpu, &mut fp_dirty, &mut local, &mut current) {
            Ok(o) => { let _ = o.had_diff; o.steps }
            Err(e) => {
                // QEMU died or stopped answering: note the instruction, start a fresh one
                let what = current.map(|(pc, i)| format!("{} ({:06x}) at {pc:08x}", disasm::format(&i), i.raw & 0xff_ffff)).unwrap_or_default();
                let key = (current.map(|(_, i)| disasm::mnemonic(&i)).unwrap_or_default(), "QEMU failed".to_string());
                let entry = local.diffs.entry(key).or_insert((0, "UNTRIAGED", String::new()));
                entry.0 += 1;
                if entry.2.is_empty() { entry.2 = format!("{what}: {e}"); }
                drop(std::mem::replace(&mut sess, Session::start(cfg, &ours.mem).expect("QEMU restart")));
                fp_dirty = true;
                continue;
            }
        };
        // the block interpreter and the JIT from the same start, for as many instructions
        for (k, jit) in [false, true].into_iter().enumerate() {
            let (c, m) = (&mut runs[k], &mut mems[k]);
            copy_arch(c, &start_cpu);
            m.mem.copy_from_slice(&start_mem);
            for v in m.ver.iter_mut() { *v = v.wrapping_add(1); }
            m.written.clear();
            run_blocks(c, m, steps, jit);
            let d = diff(&state_of_cpu(&cpu, cfg), &state_of_cpu(c, cfg));
            if (!d.is_empty() || m.mem != ours.mem) && local.jit_diffs.len() < 20 {
                let listing: Vec<String> = s.insns.iter().take(12).map(|(p, i)| format!("{p:08x} {}", disasm::format(i))).collect();
                local.jit_diffs.push(format!("{} (jit {jit}, {steps} steps): step/blocks {} memory equal {}\n    {}", cfg.name(), d.join(" "), m.mem == ours.mem, listing.join("\n    ")));
            }
        }
        local.streams += 1;
        if local.insns >= next_report { eprintln!("  {} worker {seed:x}: {} instructions", cfg.name(), local.insns); next_report += insns / 10; }
    }
    let mut t = tally.lock().unwrap();
    t.insns += local.insns; t.streams += local.streams;
    for (k, v) in local.by_op { *t.by_op.entry(k).or_default() += v; }
    for (k, v) in local.diffs { let e = t.diffs.entry(k).or_insert((0, v.1, v.2.clone())); e.0 += v.0; }
    t.jit_diffs.extend(local.jit_diffs);
}

#[test]
#[ignore = "needs Espressif's QEMU: sh scripts/qemu-oracle.sh setup, then M5EMU_QEMU=<dir>"]
fn interpreter_and_jit_match_qemu() {
    assert!(Qemu::dir().is_some(), "M5EMU_QEMU is not set (sh scripts/qemu-oracle.sh setup)");
    let env = |k: &str, d: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let total = env("QEMU_DIFF_INSNS", 1_000_000);
    let jobs = env("QEMU_DIFF_JOBS", 4);
    let seed = env("QEMU_DIFF_SEED", 0x5eed_0002);
    let cpus = std::env::var("QEMU_DIFF_CPUS").unwrap_or_else(|_| "esp32,esp32s3".into());
    let mut untriaged = 0;
    for name in cpus.split(',') {
        let cfg = match name { "esp32" => Cfg::Esp32, "esp32s3" => Cfg::Esp32s3, n => panic!("unknown core {n}") };
        let tally = Arc::new(Mutex::new(Tally::default()));
        let handles: Vec<_> = (0..jobs).map(|j| {
            let t = tally.clone();
            std::thread::spawn(move || worker(cfg, seed.wrapping_mul(j + 1).wrapping_add(j), total.div_ceil(jobs), t))
        }).collect();
        for h in handles { if h.join().is_err() { untriaged += 1; } }
        let t = tally.lock().unwrap();
        eprintln!("== {}: {} instructions in {} streams, {} distinct mnemonics", cfg.name(), t.insns, t.streams, t.by_op.len());
        for ((op, fields), (n, reason, ex)) in &t.diffs {
            eprintln!("{:>7} {op:<14} {fields}: {reason}\n        e.g. {ex}", n);
            if *reason == "UNTRIAGED" { untriaged += 1; }
        }
        for j in &t.jit_diffs { eprintln!("block/JIT differs from the interpreter: {j}"); }
        untriaged += t.jit_diffs.len();
        let rare: Vec<String> = t.by_op.iter().filter(|(_, &n)| n < 50).map(|(k, n)| format!("{k}:{n}")).collect();
        eprintln!("ops run fewer than 50 times: {}", rare.join(" "));
    }
    assert_eq!(untriaged, 0, "untriaged differences (see above)");
}
