//! The interpreter and the blocks (compiled where the host has the JIT) against an independent
//! oracle: Espressif's QEMU (`qemu-system-riscv32 -M esp32c3|esp32p4`, and upstream's `-M virt`
//! with the P4's standard extensions, whose Zcmp, Zcmt and Zcb the P4 machine lacks) single-stepped
//! through its GDB stub. Random instruction streams from random register state; after every instruction the
//! pc and the x registers must agree with QEMU (and, after traps, CSR and FP instructions, the
//! trap CSRs, `fcsr` and the F register written), at the end of a stream every CSR this test
//! sets, every F register and every byte either side wrote. The same stream then runs through
//! `Core::run` with blocks, which must end where the interpreter did. A census compares, for every
//! CSR number, whether QEMU and this model accept a read.
//!
//! Ignored: it needs QEMU (`sh scripts/qemu-oracle.sh setup`, then `M5EMU_QEMU=<dir>`).
//! `QEMU_DIFF_INSNS` (per core, default 1,000,000), `QEMU_DIFF_CPUS` (`esp32c3,esp32p4,virt`),
//! `QEMU_DIFF_JOBS` (default 4), `QEMU_DIFF_SEED`. Every difference is triaged in `triage` (with
//! its source) or fails the test. The rules are as in
//! crates/core/xtensa-lx7/tests/qemu_diff.rs.
use emu_core::bus::{FastMem, TlbEntry};
use emu_core::oracle::Qemu;
use emu_core::pagemap::PageMap;
use emu_core::{Bus, Core, Fault};
use riscv_rv32::decode::{decode, Insn, Op};
use riscv_rv32::{disasm, exec, Cpu, Trap};
use std::collections::BTreeMap;
use std::io;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Cfg { C3, P4, Virt }

impl Cfg {
    fn name(self) -> &'static str { match self { Cfg::C3 => "esp32c3", Cfg::P4 => "esp32p4", Cfg::Virt => "virt" } }
    /// Internal SRAM QEMU's machine maps as RAM (hw/riscv/esp32c3.c IRAM 0x4037c000;
    /// hw/riscv/esp32p4.c IRAM, the HP L2 memory, 0x4ff00000).
    fn ram(self) -> u32 { match self { Cfg::C3 => 0x4038_0000, Cfg::P4 => 0x4ff0_0000, Cfg::Virt => 0x8000_0000 } }
    fn has_f(self) -> bool { self != Cfg::C3 }
    /// How much of that RAM the test uses: all of the P4's 768 KiB, the C3's 384 KiB from 0x4038_0000.
    fn ram_size(self) -> usize { match self { Cfg::C3 => 0x6_0000, Cfg::P4 | Cfg::Virt => 0xc_0000 } }
    fn cpu(self) -> Cpu {
        match self {
            Cfg::C3 => Cpu::new(),
            // the P4's HP core as crates/soc/esp32p4 builds it, without the PIE (QEMU raises
            // illegal for every Xesppie and Xesploop instruction: target/riscv/esp_cpu.h)
            Cfg::P4 => Cpu::new_rv32imafc_clic(),
            Cfg::Virt => { let mut c = Cpu::new_rv32imafc_clic(); c.clic = false; c }
        }
    }
}

/// The largest RAM of the configurations (`Cfg::ram_size`).
const RAM_SIZE: usize = 0xc_0000;
/// The generic CPU of upstream QEMU's `virt` machine, cut to the P4's standard extensions.
const VIRT_CPU: &str = "rv32,d=false,s=false,h=false,v=false,pmp=false,mmu=false,zca=true,zcb=true,zcmp=true,zcmt=true,\
    zba=true,zbb=true,zbs=true,zbc=false,zfa=false,zawrs=false,zicbom=false,zicboz=false,zicbop=false,zacas=false,zimop=false,zcmop=false,zicond=false";
const CODE: u32 = 0x1_0000;
const CODE_LEN: usize = 0x100;
const DATA: u32 = 0x2_0000;
const DATA_LEN: usize = 0x800;

/// GDB register numbers in QEMU's RISC-V description (target/riscv/gdbstub.c): x0..x31 and pc in
/// `g`, the F registers (64-bit, NaN-boxed) at 33, a CSR at 66 plus its number.
const F0: u32 = 33;
fn csr_reg(n: u32) -> u32 { 66 + n }

/// The CSRs every stream sets and compares (a census covers the rest).
const CSRS: &[(u32, &str)] = &[(0x300, "mstatus"), (0x304, "mie"), (0x305, "mtvec"), (0x341, "mepc"), (0x342, "mcause"), (0x343, "mtval"), (0x340, "mscratch")];

// ---------------------------------------------------------------- our side's memory

struct Ram { base: u32, mem: Vec<u8>, pages: PageMap, written: Vec<u32> }

impl Ram {
    fn new(base: u32, mem: Vec<u8>) -> Ram {
        let n = mem.len();
        let mut r = Ram { base, mem, pages: PageMap::new(&[n]), written: Vec::new() };
        r.pages.resize(&[n]);
        r
    }
    fn lookup(&mut self, addr: u32) -> Option<TlbEntry> {
        if let Some(e) = self.pages.get(addr) { return Some(e); }
        if addr.wrapping_sub(self.base) as usize >= self.mem.len() { return None; }
        let lo = addr & !0xfff;
        let host = self.mem.as_mut_ptr().wrapping_add((lo - self.base) as usize);
        Some(self.pages.insert(lo, lo + 0x1000, host, lo - self.base, 0, true))
    }
    fn off(&self, a: u32, n: u32) -> Option<usize> {
        let o = a.wrapping_sub(self.base) as usize;
        (o + n as usize <= self.mem.len()).then_some(o)
    }
    fn rd(&mut self, a: u32, n: u32) -> Result<u32, Fault> {
        let o = self.off(a, n).ok_or(Fault::Unmapped)?;
        Ok((0..n as usize).fold(0, |v, i| v | (self.mem[o + i] as u32) << (8 * i)))
    }
    fn wr(&mut self, a: u32, v: u32, n: u32) -> Result<(), Fault> {
        let o = self.off(a, n).ok_or(Fault::Prohibited)?;
        for i in 0..n as usize { self.mem[o + i] = (v >> (8 * i)) as u8; self.written.push(a + i as u32); }
        // every page the access touches gets a new version
        for p in [a, a + n - 1] { if let Some(e) = self.lookup(p) { self.pages.bump(&e, p, 1); } }
        Ok(())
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
        let o = self.off(pc, 1).ok_or(Fault::Unmapped)?;
        let mut b = [0u8; 4];
        for (i, x) in b.iter_mut().enumerate() { *x = self.mem.get(o + i).copied().unwrap_or(0); }
        Ok(b)
    }
    fn page_versions(&self) -> &[u32] { self.pages.versions() }
    fn code_page(&mut self, pc: u32) -> u32 { match self.lookup(pc) { Some(e) => PageMap::page_of(&e, pc), None => self.pages.unmapped() } }
    fn fast_mem(&mut self) -> Option<FastMem> { Some(self.pages.fast_mem()) }
    fn chain_allowed(&self) -> bool { true }
}

// ---------------------------------------------------------------- random streams

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 16) as u32 }
    fn below(&mut self, n: u32) -> u32 { self.next() % n }
    fn chance(&mut self, n: u32) -> bool { self.below(n) == 0 }
}

/// CSRs the streams may name: those both sides model as plain state (time and counters left out:
/// QEMU derives mcycle from host time; mtvec left out: a stream that moved the trap vector would
/// only compare QEMU's and this model's handling of reserved mtvec modes). The census below
/// covers every number.
fn csr_allowed(n: u32, cfg: Cfg) -> bool {
    matches!(n, 0x300 | 0x301 | 0x304 | 0x340..=0x343 | 0xf11..=0xf14) || cfg.has_f() && matches!(n, 1..=3 | 0x17)
}

/// Instructions the streams leave out, and why.
fn excluded(i: &Insn, cfg: Cfg) -> bool {
    use Op::*;
    match i.op {
        // WFI waits for an interrupt that never comes; EBREAK is the debugger's breakpoint
        Wfi | Ebreak => true,
        // QEMU models neither the PIE nor the hardware loops (they raise illegal instruction,
        // target/riscv/esp_cpu.h); the C3 has neither
        Pie | LpStarti | LpEndi | LpCount | LpCounti | LpSetup | LpSetupi => true,
        Csrrw | Csrrs | Csrrc | Csrrwi | Csrrsi | Csrrci => !csr_allowed(i.imm as u32, cfg),
        _ => false,
    }
}

/// Sampled encodings of every op the decoder knows, compressed and full, so rare ones come up.
fn pool(rng: &mut Rng, cfg: Cfg) -> Vec<u32> {
    let mut by_op: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    for k in 0..6_000_000u32 {
        // a third compressed (low bits other than 11), the rest 32-bit
        let w = if k % 3 == 0 { rng.next() & 0xffff } else { rng.next() | 3 };
        let i = decode(0x1000, w.to_le_bytes());
        if i.op == Op::Illegal || excluded(&i, cfg) { continue; }
        // the C3 has none of the later cores' extensions: a few of each, to see that they trap
        let foreign = cfg == Cfg::C3 && (f_op(&i) || exec::decode_core(true, 0x1000, w.to_le_bytes()).op == Op::Illegal);
        let v = by_op.entry(format!("{:?}{}", i.op, i.len)).or_default();
        if v.len() < if foreign { 2 } else { 48 } { v.push(w); }
    }
    by_op.into_values().flatten().collect()
}

struct Stream { code: Vec<u8>, data: Vec<u8>, insns: Vec<(u32, Insn)> }

/// A random stream and its start state, written into `c` (reset from `fresh` first: a new
/// `Cpu` maps a code cache, too slow for every stream).
fn stream(rng: &mut Rng, pool: &[u32], cfg: Cfg, c: &mut Cpu, fresh: &Cpu) -> Stream {
    let ram = cfg.ram();
    let mut code = vec![0u8; CODE_LEN];
    for b in code.iter_mut() { *b = rng.next() as u8; }
    let mut insns = Vec::new();
    let mut o = 0usize;
    while o + 4 < CODE_LEN / 2 {
        let w = loop {
            let w = if rng.chance(10) { rng.next() } else { pool[rng.below(pool.len() as u32) as usize] };
            let i = decode(ram + CODE + o as u32, w.to_le_bytes());
            if !excluded(&i, cfg) { break w; }
        };
        let i = decode(ram + CODE + o as u32, w.to_le_bytes());
        code[o..o + i.len as usize].copy_from_slice(&w.to_le_bytes()[..i.len as usize]);
        insns.push((ram + CODE + o as u32, i));
        o += i.len as usize;
    }
    let mut data = vec![0u8; DATA_LEN];
    for b in data.iter_mut() { *b = rng.next() as u8; }
    c.copy_arch(fresh);
    c.pc = ram + CODE;
    let ptr = ram + DATA + 0x400;
    for (k, x) in c.x.iter_mut().enumerate().skip(1) {
        *x = match rng.below(6) {
            // sp (x2) and the pointers mostly aligned into the data, for loads, stores, cm.push/pop
            0 | 1 => ptr + (rng.below(0x200) & !3) - 0x100,
            2 => ptr + rng.below(0x200) - 0x100,
            3 => rng.below(64),
            4 => [0, 1, 0x7fff_ffff, 0x8000_0000, 0xffff_ffff, 0x8000, 0xffff, 0x1_0000][rng.below(8) as usize],
            _ => rng.next(),
        };
        if k == 2 && rng.chance(2) { *x = ptr & !15; }
    }
    if cfg.has_f() {
        for f in c.f.iter_mut() {
            *f = match rng.below(10) {
                0 => 0x7f80_0000 | rng.next() & 0x807f_ffff,
                1 => rng.next() & 0x807f_ffff,
                2 => rng.next(),
                3 => [0x3f80_0000, 0xbf80_0000, 0x4f00_0000, 0xcf00_0000, 0x4f80_0000, 0x7f7f_ffff, 0x0080_0000, 0x3f00_0000][rng.below(8) as usize],
                _ => ((rng.below(20000) as f32 - 10000.0) / [1.0, 3.0, 256.0, 0.001][rng.below(4) as usize]).to_bits(),
            };
        }
        // frm 0..=4 are rounding modes, 5..=7 make a dynamic-rounding instruction illegal
        c.fcsr = rng.below(256);
        c.jvt = ram + DATA;
    }
    // machine mode, interrupts off (nothing could take one), the FPU on or off
    c.mstatus = 0x1800 | if rng.chance(2) { 0x80 } else { 0 } | if cfg.has_f() { rng.below(4) << 13 } else { 0 };
    c.mtvec = ram;
    c.mepc = (ram + CODE + rng.below(CODE_LEN as u32)) & !1;
    c.mcause = rng.below(16);
    c.mtval = rng.next();
    c.mscratch = rng.next();
    Stream { code, data, insns }
}

/// F and D mnemonics (`f*` but the fences), and their compressed loads and stores.
fn f_like(m: &str) -> bool { m.starts_with('f') && !m.starts_with("fence") || m.starts_with("c.f") }

fn f_op(i: &Insn) -> bool {
    use Op::*;
    matches!(i.op, Flw | Fsw | FmaddS | FmsubS | FnmsubS | FnmaddS | FaddS | FsubS | FmulS | FdivS | FsqrtS | FsgnjS | FsgnjnS | FsgnjxS
        | FminS | FmaxS | FcvtWS | FcvtWuS | FmvXW | FeqS | FltS | FleS | FclassS | FcvtSW | FcvtSWu | FmvWX)
}

/// Whether the instruction may change CSRs (so they are compared after it).
fn csr_effect(i: &Insn) -> bool {
    use Op::*;
    f_op(i) || matches!(i.op, Csrrw | Csrrs | Csrrc | Csrrwi | Csrrsi | Csrrci | Mret | Ecall)
}

// ---------------------------------------------------------------- the two sides' state

type State = Vec<(String, u32)>;

fn ours_state(c: &mut Cpu, cfg: Cfg, full: bool) -> State {
    let mut s: State = vec![("pc".into(), c.pc)];
    for i in 1..32 { s.push((format!("x{i}"), c.x[i])); }
    if full {
        for &(n, name) in CSRS { s.push((name.into(), c.read_csr(n))); }
        if cfg.has_f() {
            s.push(("fcsr".into(), c.fcsr));
            for i in 0..32 { s.push((format!("f{i}"), c.f[i])); }
        }
    }
    s
}

/// QEMU's side of `ours_state`.
fn qemu_state(q: &mut Qemu, cfg: Cfg, full: bool) -> io::Result<State> {
    let g = q.rsp.read_all()?;
    let w = |k: usize| u32::from_le_bytes([g[4 * k], g[4 * k + 1], g[4 * k + 2], g[4 * k + 3]]);
    // a trap QEMU took shows in the CSRs: read them then too
    let full = full || w(32) == cfg.ram();
    let mut s: State = vec![("pc".into(), w(32))];
    for i in 1..32 { s.push((format!("x{i}"), w(i))); }
    if full {
        for &(n, name) in CSRS {
            let v = q.rsp.read_reg(csr_reg(n))?.unwrap_or(0xdead_beef);
            // the P4's mtvec.mode is wired to 3 (state.rs `write_csr`); QEMU keeps the mode written
            s.push((name.into(), if n == 0x305 && matches!(cfg, Cfg::P4) { v | 3 } else { v }));
        }
        if cfg.has_f() {
            s.push(("fcsr".into(), q.rsp.read_reg(csr_reg(3))?.unwrap_or(0xdead_beef)));
            for i in 0..32 { s.push((format!("f{i}"), q.rsp.read_reg(F0 + i)?.unwrap_or(0xdead_beef))); }
        }
    }
    Ok(s)
}

/// Write our state into QEMU, then take back what QEMU's CSRs kept (their WARL fields), so both
/// start from the same legal state.
fn load_state(q: &mut Qemu, c: &mut Cpu, cfg: Cfg) -> io::Result<()> {
    let mut g = q.rsp.read_all()?;
    for i in 0..32 { g[4 * i..4 * i + 4].copy_from_slice(&c.x[i].to_le_bytes()); }
    g[128..132].copy_from_slice(&c.pc.to_le_bytes());
    q.rsp.write_all(&g)?;
    let mut values: Vec<(u32, u32)> = CSRS.iter().map(|&(n, _)| (n, c.read_csr(n))).collect();
    if cfg.has_f() {
        values.push((3, c.fcsr));
        values.push((0x17, c.jvt));
        for i in 0..32u32 {
            let v = (0xffff_ffffu64 << 32) | c.f[i as usize] as u64;
            q.rsp.cmd(&format!("P{:x}={}", F0 + i, v.to_le_bytes().iter().map(|b| format!("{b:02x}")).collect::<String>()))?;
        }
    }
    for &(n, v) in &values { q.rsp.write_reg(csr_reg(n), v)?; }
    for &(n, _) in &values {
        let back = q.rsp.read_reg(csr_reg(n))?.unwrap_or(0);
        match n { 3 => c.fcsr = back, 0x17 => c.jvt = back, _ => c.write_csr(n, back) }
    }
    Ok(())
}

// ---------------------------------------------------------------- triage

/// The cause of the trap a state shows: its pc is the trap vector (mtvec's base; the streams
/// may have moved it). The cause alone: the P4's CLIC fields of mcause are compared apart.
fn trap_of(s: &State, ram: u32) -> Option<u32> {
    let get = |n: &str| s.iter().find(|x| x.0 == n).map(|x| x.1);
    let vector = get("mtvec").map_or(ram, |v| if v & 3 == 3 { v & !0x3f } else { v & !3 });
    (get("pc")? == vector).then(|| get("mcause").map_or(u32::MAX, |c| c & 0x8000_0fff))
}

const OUTSIDE: &str = " (address outside the harness RAM)";

fn classify(r: &Result<(), Trap>, ours: &State, theirs: &State, cfg: Cfg) -> String {
    let ram = cfg.ram();
    let mine = if r.is_err() { trap_of(ours, ram) } else { None };
    let qemu = trap_of(theirs, ram);
    // an access fault of ours at an address QEMU's machine may map
    let mtval = ours.iter().find(|x| x.0 == "mtval").map(|x| x.1);
    let outside = if matches!(mine, Some(1 | 5 | 7)) && mtval.is_some_and(|a| a.wrapping_sub(ram) as usize >= cfg.ram_size()) { OUTSIDE } else { "" };
    match (mine, qemu) {
        (Some(a), Some(b)) if a != b => format!("ours cause {a}, QEMU cause {b}{outside}"),
        (Some(a), None) => format!("ours cause {a}, QEMU runs it{outside}"),
        (None, Some(b)) => format!("QEMU cause {b}, ours runs it"),
        _ => {
            let mut f: Vec<String> = ours.iter().zip(theirs).filter(|(x, y)| x.1 != y.1)
                .map(|(x, _)| { let n = x.0.trim_end_matches(|c: char| c.is_ascii_digit()); if n == "x" || n == "f" { n.to_string() } else { x.0.clone() } }).collect();
            f.dedup();
            format!("differ: {}", f.join(","))
        }
    }
}

/// A difference already explained: the instruction (its disassembly and word) and the kind of
/// difference (`classify`) to the reason with its source.
fn triage(cfg: Cfg, text: &str, raw: u32, p4_only: bool, edge: bool, kind: &str) -> Option<&'static str> {
    let mnemonic = text.split_whitespace().next().unwrap_or("");
    let amo = mnemonic.starts_with("amo") || mnemonic.starts_with("sc.w");
    let csr = mnemonic.starts_with("csr");
    if kind.ends_with(OUTSIDE) {
        return Some("harness: QEMU's machine maps memory around the harness RAM (ROM, other SRAM, device registers) where an access of this model, which has only the RAM, faults");
    }
    match (cfg, mnemonic, kind) {
        (_, _, "differ: x") if csr && text.contains("misa") =>
            Some("QEMU: misa reads with the extensions of QEMU's generic CPU (0x401411ad: A, C, D, F, H, I, M, S, U), not the core's (RV32IMC on the C3, RV32IMAFC on the P4; state.rs MISA_*)"),
        (_, _, "differ: mtvec") if csr && text.contains("mtvec") =>
            Some("undocumented: a write of mtvec with the reserved mode 2: QEMU ignores the whole write (target/riscv/csr.c `write_mtvec`), this model stores it"),
        (_, _, "differ: mie") if csr =>
            Some("undocumented: this model keeps every bit written to mie; QEMU drops the user-mode interrupt enables (bits 0, 4, 8) of the N extension, which these cores do not implement"),
        (Cfg::P4, _, k) if csr && text.contains("mcause") && k.starts_with("differ") =>
            Some("QEMU: in CLIC mode mcause.mpp and mcause.mpie are mstatus.MPP and MPIE (RISC-V smclic, as state.rs `write_csr` has them); QEMU's CLIC CSRs only round-trip (target/riscv/esp_cpu.h)"),
        (_, _, "ours cause 6, QEMU runs it") if mnemonic.starts_with("sc.w") =>
            Some("QEMU: an SC whose reservation does not match fails (rd = 1) before the alignment check (target/riscv/insn_trans/trans_rva.c.inc `gen_sc`); a misaligned SC raises the store/AMO address-misaligned exception (Unprivileged ISA 20191213 § 8.2)"),
        (_, _, "differ: mstatus") if csr && text.contains("mstatus") =>
            Some("QEMU: misa claims supervisor mode, so QEMU keeps MPP = 1 (S); these cores have no S mode and MPP keeps its value (state.rs `mstatus_write`, QEMU target/riscv/csr.c `legalize_mpp`)"),
        (Cfg::C3, _, "ours cause 2, QEMU runs it") if f_like(mnemonic) =>
            Some("QEMU: its esp32c3 machine runs F and D instructions (misa 0x401411ad); the C3 has no FPU (RV32IMC), so they are illegal here"),
        (Cfg::C3, "unimp", "ours cause 2, QEMU runs it") =>
            Some("QEMU: its esp32c3 machine accepts encodings of extensions of QEMU's generic RISC-V CPU (vector, custom, Zicond, ...) the C3 (RV32IMC) does not have"),
        (Cfg::P4 | Cfg::Virt, _, "differ: x") if csr && text.contains("jvt") =>
            Some("undocumented: jvt.mode is WARL and only mode 0 is defined (Zc 1.0.4); this model keeps it 0, QEMU stores the bits written (and refuses cm.jt/cm.jalt then)"),
        (Cfg::Virt, "cm.jt" | "cm.jalt", "QEMU cause 2, ours runs it") =>
            Some("undocumented: after a write of jvt with a reserved mode (its low 6 bits) QEMU refuses the table jumps; this model keeps the mode 0"),
        (Cfg::Virt, "cm.popret" | "cm.popretz", "differ: pc") =>
            Some("QEMU: it jumps to ra as loaded (target/riscv/insn_trans/trans_rvzce.c.inc `gen_pop`); the instruction ends in `ret`, a jalr, which clears bit 0 (Zc 1.0.4, Unprivileged ISA 20191213 § 2.5)"),
        (_, _, "differ: mtval") if edge =>
            Some("harness: a misaligned access across the end of the RAM's last page or a mapped one: QEMU reports the address of the part that faulted, this bus the whole access's"),
        (Cfg::P4, m, _) if m.starts_with("cm.") =>
            Some("QEMU: its esp32p4 machine runs C.FSDSP for the Zcmp/Zcmt encodings (they share its space) although it turns Zcd off, so cm.push/pop/popret(z)/mva01s/mvsa01/jt/jalt store a double instead; Zcmp and Zcmt are checked against binutils (decoding) and tests/semantics.rs, tests/jit_parity.rs (behaviour) only"),
        // (QEMU runs them, or raises what running them raises: a misaligned or unmapped AMO)
        (Cfg::C3, _, k) if p4_only && k.starts_with("ours cause 2, QEMU") =>
            Some("QEMU: its esp32c3 machine keeps the A/Zba/Zbb/Zbs/Zcb/Zcmp defaults of QEMU's generic RISC-V CPU; the C3 is RV32IMC (ESP-IDF tools/cmake/toolchain-esp32c3.cmake: -march=rv32imc_zicsr_zifencei), so they are illegal here (exec.rs `decode_for`)"),
        (Cfg::P4, "unimp", k) if !k.starts_with("differ") && (raw & 0x6003 == 0x2002 || raw & 0x2003 == 0x2000) =>
            Some("QEMU: c.fld/c.fsd/c.fldsp/c.fsdsp (Zcd) run on its esp32p4 machine although it turns Zcd off; the P4 has no D extension, so they are illegal here"),
        (_, "unimp", k) if !k.starts_with("differ") && raw & 0xe003 == 0xa002 && (raw >> 4) & 0xf < 4 =>
            Some("QEMU: cm.push/cm.pop with rlist 0..=3, which Zc 1.0.4 reserves, run there; they are illegal here"),
        (_, _, "ours cause 6, QEMU cause 4") if amo =>
            Some("QEMU: a misaligned SC/AMO is reported as a load-address-misaligned exception (4); they are store/AMO accesses, cause 6 (Unprivileged ISA 20191213 § 8.4, Privileged ISA table 3.6)"),
        (_, _, k) if k.starts_with("differ: mepc") && csr =>
            Some("QEMU: mepc keeps bit 0 as written (target/riscv/csr.c `write_mepc`); mepc[0] is always zero (Privileged ISA 20211203 § 3.1.14)"),
        (Cfg::P4, _, k) if k.contains("mcause") =>
            Some("QEMU: its CLIC CSRs only round-trip (target/riscv/esp_cpu.h) and mcause has no CLIC fields; in CLIC mode mcause also shows mpp, mpie, mpil and minhv (RISC-V smclic, as state.rs `read_csr` has them)"),
        _ => None,
    }
}

// ---------------------------------------------------------------- the run

#[derive(Default)]
struct Tally {
    insns: u64,
    streams: u64,
    by_op: BTreeMap<String, u64>,
    diffs: BTreeMap<(String, String), (u64, &'static str, String)>,
    jit_diffs: Vec<String>,
    census: Vec<String>,
}

fn diff(a: &State, b: &State) -> Vec<String> {
    a.iter().zip(b).filter(|(x, y)| x.1 != y.1).map(|(x, y)| format!("{} {:08x}/{:08x}", x.0, x.1, y.1)).collect()
}

fn mn(i: &Insn) -> String { disasm::format(i).split_whitespace().next().unwrap_or("").to_string() }

struct Session { q: Qemu }

impl Session {
    fn start(cfg: Cfg, mem: &[u8]) -> io::Result<Session> {
        let args: &[&str] = &["-M", cfg.name(), "-bios", "none", "-cpu", VIRT_CPU];
        let mut q = Qemu::launch("qemu-system-riscv32", if cfg == Cfg::Virt { args } else { &args[..2] })?;
        q.rsp.write_mem(cfg.ram(), mem)?;
        Ok(Session { q })
    }
}

/// One stream on both sides; returns the steps taken, and leaves the state both started from
/// (after QEMU's CSRs took what they keep) in `start`.
#[allow(clippy::too_many_arguments, reason = "the state of one worker, spelled out")]
fn run_stream(cfg: Cfg, sess: &mut Session, ours: &mut Ram, s: &Stream, cpu: &mut Cpu, start: &mut Cpu, local: &mut Tally, current: &mut Option<(u32, Insn)>) -> io::Result<u32> {
    let ram = cfg.ram();
    let q = &mut sess.q;
    q.rsp.write_mem(ram + CODE, &s.code)?;
    q.rsp.write_mem(ram + DATA, &s.data)?;
    load_state(q, cpu, cfg)?;
    start.copy_arch(cpu);
    let mut steps = 0u32;
    let mut had_diff = false;
    let mut reg_diff = false;
    while steps < 24 {
        let pc = cpu.pc;
        let i = decode(pc, ours.fetch(pc).unwrap_or([0; 4]));
        if excluded(&i, cfg) || ours.off(pc, 4).is_none() { break; }
        *current = Some((pc, i));
        // an FP instruction's operands, for the example of a difference
        let operands = if f_op(&i) { format!(" (fs1 {:08x} fs2 {:08x} fs3 {:08x} fcsr {:02x})", cpu.f[i.rs1 as usize], cpu.f[i.rs2 as usize], cpu.f[(i.raw >> 27) as usize], cpu.fcsr) } else { String::new() };
        let r = exec::step(cpu, ours);
        if matches!(r, Err(Trap::Unimplemented(..))) { break; }
        q.rsp.step()?;
        steps += 1;
        local.insns += 1;
        *local.by_op.entry(mn(&i)).or_default() += 1;
        let full = r.is_err() || csr_effect(&i) || steps == 24;
        let theirs = qemu_state(q, cfg, full)?;
        let mine = ours_state(cpu, cfg, theirs.len() > 32);
        let d = diff(&mine, &theirs);
        if !d.is_empty() {
            let kind = classify(&r, &mine, &theirs, cfg);
            // what the C3's decoder refuses of what the generic one takes: the P4's extensions
            let p4_only = i.op != Op::Illegal && exec::decode_core(true, pc, ours.fetch(pc).unwrap_or([0; 4])).op == Op::Illegal;
            let mtval = |s: &State| s.iter().find(|x| x.0 == "mtval").map_or(0, |x| x.1);
            let edge = mtval(&theirs) & 0xfff == 0 && (1..4).contains(&mtval(&theirs).wrapping_sub(mtval(&mine)));
            let reason = triage(cfg, &disasm::format(&i), i.raw, p4_only, edge, &kind).unwrap_or("UNTRIAGED");
            let both = kind.starts_with("ours cause") && !kind.contains("runs it");
            let e = local.diffs.entry((mn(&i), kind)).or_insert((0, reason, String::new()));
            e.0 += 1;
            if e.1.is_empty() || e.2.is_empty() { e.2 = format!("{} at {pc:08x} ({:08x}) step {steps}{operands}: ours/qemu {}", disasm::format(&i), i.raw, d.join(" ")); }
            had_diff = !both;
            reg_diff = true;
            break;
        }
        // only the RAM that is made the same again after a difference runs (outside it QEMU may
        // hold what an earlier difference stored there)
        if r.is_err() || !(ram + CODE..ram + DATA + 0x1000 - 4).contains(&cpu.pc) { break; }
    }
    *current = None;
    let mut written = std::mem::take(&mut ours.written);
    // after a register difference the memory differs as a consequence: not counted again
    if reg_diff { written.clear(); }
    written.sort_unstable();
    written.dedup();
    let mut bad = Vec::new();
    let mut k = 0;
    while k < written.len() {
        let mut n = 1;
        while k + n < written.len() && written[k + n] == written[k] + n as u32 { n += 1; }
        let theirs = q.rsp.read_mem(written[k], n)?;
        for (j, &t) in theirs.iter().enumerate() {
            let a = written[k] + j as u32;
            let mine = ours.mem[(a - ram) as usize];
            if t != mine { bad.push(format!("{a:08x} {mine:02x}/{t:02x}")); }
        }
        k += n;
    }
    if !bad.is_empty() {
        let first = s.insns.first().map(|x| mn(&x.1)).unwrap_or_default();
        let e = local.diffs.entry((format!("stream from {first}"), "memory".into())).or_insert((0, "UNTRIAGED", String::new()));
        e.0 += 1;
        if e.2.is_empty() { e.2 = bad.join(" "); }
        had_diff = true;
    }
    // after a difference QEMU may have stored where we did not: the code and data become ours again
    // (and the RAM's first bytes, which on the virt machine sit at the pool's 0x8000_0000)
    if had_diff {
        q.rsp.write_mem(ram, &ours.mem[..0x1000])?;
        q.rsp.write_mem(ram + CODE, &ours.mem[CODE as usize..DATA as usize + 0x1000])?;
    }
    Ok(steps)
}

/// Every CSR number read with `csrrs x5, csr, x0` on both sides: whether each accepts it.
fn census(cfg: Cfg, sess: &mut Session, ours: &mut Ram, local: &mut Tally) -> io::Result<()> {
    let ram = cfg.ram();
    let (mut qemu_only, mut ours_only) = (Vec::new(), Vec::new());
    let (fresh, mut c) = (cfg.cpu(), cfg.cpu());
    for n in 0..4096u32 {
        let w = n << 20 | 2 << 12 | 5 << 7 | 0x73;
        let at = ram + CODE;
        sess.q.rsp.write_mem(at, &w.to_le_bytes())?;
        ours.mem[CODE as usize..CODE as usize + 4].copy_from_slice(&w.to_le_bytes());
        c.copy_arch(&fresh);
        c.pc = at; c.mtvec = ram; c.mstatus = 0x1800 | if cfg.has_f() { 1 << 13 } else { 0 };
        load_state(&mut sess.q, &mut c, cfg)?;
        let ok_ours = exec::step(&mut c, ours).is_ok();
        sess.q.rsp.step()?;
        let pc = qemu_state(&mut sess.q, cfg, false)?[0].1;
        let ok_qemu = pc == at + 4;
        if ok_qemu && !ok_ours { qemu_only.push(format!("{n:#x}")); }
        if ok_ours && !ok_qemu { ours_only.push(format!("{n:#x}")); }
    }
    local.census.push(format!("{}: CSRs QEMU reads and this model refuses: [{}]; CSRs this model reads and QEMU refuses: {} ({}...)",
        cfg.name(), qemu_only.join(" "), ours_only.len(), ours_only.iter().take(24).cloned().collect::<Vec<_>>().join(" ")));
    Ok(())
}

fn worker(cfg: Cfg, seed: u64, insns: u64, first: bool, tally: Arc<Mutex<Tally>>) {
    let mut rng = Rng(seed | 1);
    let pool = pool(&mut rng, cfg);
    let ram = cfg.ram();
    let _ = RAM_SIZE;
    let mut mem = vec![0u8; cfg.ram_size()];
    for b in mem.iter_mut() { *b = rng.next() as u8; }
    let mut sess = Session::start(cfg, &mem).expect("QEMU");
    let mut ours = Ram::new(ram, mem);
    let mut local = Tally::default();
    if first { census(cfg, &mut sess, &mut ours, &mut local).expect("census"); }
    let mut next_report = insns / 10;
    // the cores and memories every stream reuses
    let (fresh, mut tmpl, mut cpu, mut c) = (cfg.cpu(), cfg.cpu(), cfg.cpu(), cfg.cpu());
    let mut start_mem = ours.mem.clone();
    let mut m = Ram::new(ram, ours.mem.clone());
    while local.insns < insns {
        let s = stream(&mut rng, &pool, cfg, &mut tmpl, &fresh);
        ours.mem[CODE as usize..][..CODE_LEN].copy_from_slice(&s.code);
        ours.mem[DATA as usize..][..DATA_LEN].copy_from_slice(&s.data);
        ours.pages.resize(&[cfg.ram_size()]);
        ours.written.clear();
        cpu.copy_arch(&tmpl);
        let mut current = None;
        start_mem.copy_from_slice(&ours.mem);
        let steps = match run_stream(cfg, &mut sess, &mut ours, &s, &mut cpu, &mut tmpl, &mut local, &mut current) {
            Ok(r) => r,
            Err(e) => {
                let what = current.map(|(pc, i)| format!("{} ({:08x}) at {pc:08x}", disasm::format(&i), i.raw)).unwrap_or_default();
                let entry = local.diffs.entry((current.map(|(_, i)| mn(&i)).unwrap_or_default(), "QEMU failed".into())).or_insert((0, "UNTRIAGED", String::new()));
                entry.0 += 1;
                if entry.2.is_empty() { entry.2 = format!("{what}: {e}"); }
                drop(std::mem::replace(&mut sess, Session::start(cfg, &ours.mem).expect("QEMU restart")));
                continue;
            }
        };
        // the same start through Core::run: blocks, compiled where the host has the JIT
        c.copy_arch(&tmpl);
        c.blocks.set_enabled(true);
        m.mem.copy_from_slice(&start_mem);
        m.pages.resize(&[cfg.ram_size()]);
        m.written.clear();
        let mut left = steps;
        while left > 0 {
            let (n, t) = c.run(&mut m, left);
            left -= n.min(left);
            if t.is_some() || n == 0 || c.waiting { break; }
        }
        let d = diff(&ours_state(&mut cpu, cfg, true), &ours_state(&mut c, cfg, true));
        if (!d.is_empty() || m.mem != ours.mem) && local.jit_diffs.len() < 20 {
            let listing: Vec<String> = s.insns.iter().take(12).map(|(p, i)| format!("{p:08x} {}", disasm::format(i))).collect();
            local.jit_diffs.push(format!("{} ({steps} steps): step/blocks {} memory equal {}\n    {}", cfg.name(), d.join(" "), m.mem == ours.mem, listing.join("\n    ")));
        }
        local.streams += 1;
        if local.insns >= next_report { eprintln!("  {} worker {seed:x}: {} instructions", cfg.name(), local.insns); next_report += insns / 10; }
    }
    let mut t = tally.lock().unwrap();
    t.insns += local.insns; t.streams += local.streams;
    for (k, v) in local.by_op { *t.by_op.entry(k).or_default() += v; }
    for (k, v) in local.diffs { let e = t.diffs.entry(k).or_insert((0, v.1, v.2.clone())); e.0 += v.0; }
    t.jit_diffs.extend(local.jit_diffs);
    t.census.extend(local.census);
}

trait CopyArch { fn copy_arch(&mut self, src: &Cpu); }
impl CopyArch for Cpu {
    /// The architectural state of `src`, keeping this core's block cache (flushed).
    fn copy_arch(&mut self, src: &Cpu) {
        self.pc = src.pc; self.x = src.x; self.mstatus = src.mstatus; self.mtvec = src.mtvec; self.misa = src.misa; self.clic = src.clic;
        self.mepc = src.mepc; self.mcause = src.mcause; self.mtval = src.mtval; self.mscratch = src.mscratch; self.mie = src.mie;
        self.f = src.f; self.fcsr = src.fcsr; self.jvt = src.jvt; self.hwlp = src.hwlp; self.hwlp_state = src.hwlp_state;
        self.mpil = src.mpil; self.minhv = src.minhv; self.mil = src.mil; self.mtvt = src.mtvt; self.mintthresh = src.mintthresh;
        self.insn_count = src.insn_count; self.retired_count = src.retired_count; self.cycle_count = src.cycle_count;
        self.cycle_base = src.cycle_base; self.instret_base = src.instret_base; self.waiting = src.waiting; self.irq = src.irq;
        self.reservation = src.reservation; self.csr_other = src.csr_other.clone(); self.pie = src.pie.clone();
        self.pie_state = src.pie_state; self.ext_ill = src.ext_ill; self.hartid = src.hartid;
        self.blocks.flush();
    }
}

#[test]
#[ignore = "needs Espressif's QEMU: sh scripts/qemu-oracle.sh setup, then M5EMU_QEMU=<dir>"]
fn interpreter_and_blocks_match_qemu() {
    assert!(Qemu::dir().is_some(), "M5EMU_QEMU is not set (sh scripts/qemu-oracle.sh setup)");
    let env = |k: &str, d: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let total = env("QEMU_DIFF_INSNS", 1_000_000);
    let jobs = env("QEMU_DIFF_JOBS", 4);
    let seed = env("QEMU_DIFF_SEED", 0x5eed_0003);
    let cpus = std::env::var("QEMU_DIFF_CPUS").unwrap_or_else(|_| "esp32c3,esp32p4,virt".into());
    let mut untriaged = 0;
    for name in cpus.split(',') {
        let cfg = match name { "esp32c3" => Cfg::C3, "esp32p4" => Cfg::P4, "virt" => Cfg::Virt, n => panic!("unknown core {n}") };
        let tally = Arc::new(Mutex::new(Tally::default()));
        let handles: Vec<_> = (0..jobs).map(|j| {
            let t = tally.clone();
            std::thread::spawn(move || worker(cfg, seed.wrapping_mul(j + 1).wrapping_add(j), total.div_ceil(jobs), j == 0, t))
        }).collect();
        for h in handles { if h.join().is_err() { untriaged += 1; } }
        let t = tally.lock().unwrap();
        eprintln!("== {}: {} instructions in {} streams, {} distinct mnemonics", cfg.name(), t.insns, t.streams, t.by_op.len());
        for c in &t.census { eprintln!("census {c}"); }
        for ((op, kind), (n, reason, ex)) in &t.diffs {
            eprintln!("{n:>7} {op:<14} {kind}: {reason}\n        e.g. {ex}");
            if *reason == "UNTRIAGED" { untriaged += 1; }
        }
        for j in &t.jit_diffs { eprintln!("blocks differ from the interpreter: {j}"); }
        untriaged += t.jit_diffs.len();
        let rare: Vec<String> = t.by_op.iter().filter(|(_, &n)| n < 50).map(|(k, n)| format!("{k}:{n}")).collect();
        eprintln!("ops run fewer than 50 times: {}", rare.join(" "));
    }
    assert_eq!(untriaged, 0, "untriaged differences (see above)");
}
