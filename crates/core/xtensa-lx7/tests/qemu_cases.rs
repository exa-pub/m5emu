//! The FPU, the S3's PIE and interrupts against an independent oracle: Espressif's QEMU
//! (`qemu-system-xtensa -M esp32s3`, whose `target/xtensa/translate_tie_esp32s3.c` models the `ee.*`
//! instructions and `fpu_helper.c` the FPU). Its PIE arithmetic departs from the TRM
//! (`QEMU_DEPARTS`), which `pie_trm.rs` has for all of it; the rest is compared here. QEMU's GDB stub cannot reach the Q registers, so
//! nothing is stepped: a batch of cases is one guest program in the S3's SRAM. For each case it
//! loads the coprocessors' state and a4..a15 from the case's block, runs one instruction, and
//! writes everything back; an exception ends the case with its cause. The same bytes run in QEMU
//! up to a breakpoint, in this crate's interpreter, its blocks and its JIT, and the memory all
//! four leave must be the same.
//!
//! Ignored: it needs QEMU (`sh scripts/qemu-oracle.sh setup`, then `M5EMU_QEMU=<dir>`).
//! `QEMU_CASES` (default 400,000), `QEMU_DIFF_SEED`. Triage: `triage` below, as in `qemu_diff`.
use emu_core::oracle::Qemu;
use std::collections::BTreeMap;
use xtensa_lx7::block::run_block;
use xtensa_lx7::pie::{self, Kind, Role, OPS};
use xtensa_lx7::{decode, disasm, step, Core, Cpu, FlatRam, Insn, Op, Trap};

/// In the S3's data SRAM (QEMU hw/xtensa/esp32s3.c: RAM from 0x3fc8_0000, 0x17_0000 bytes, executable).
const BASE: u32 = 0x3fc9_0000;
const SIZE: usize = 0x14_0000;
const ROUTINES: u32 = BASE + 0x400;
const CODE: u32 = BASE + 0x1000;
const CASES: usize = 1200;
const BLOCKS: u32 = BASE + 0x1_0000;
/// A case's block: the state before, the state after, and the memory its pointers reach.
const STRIDE: usize = 832;
const STATE: usize = 352;
const WINDOW: usize = 2 * STATE;

/// The state, by offset (words but for the Q registers).
const Q: usize = 0;
const FR: usize = 128;
const AR: usize = 192;             // a4..a15
const UR: usize = 240;             // user registers 0..=11 and 13..=18
const SAR: usize = 312;
const BR: usize = 316;
const FCR: usize = 320;
const FSR: usize = 324;
const CPENABLE: usize = 328;       // before only
const CAUSE: usize = 332;          // after only: EXCCAUSE, EXCVADDR, EPC1, PS
const URS: [u32; 18] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 14, 15, 16, 17, 18];

fn field_name(off: usize) -> String {
    match off {
        Q..FR => format!("q{}", off / 16),
        FR..AR => format!("f{}", (off - FR) / 4),
        AR..UR => format!("a{}", (off - AR) / 4 + 4),
        UR..SAR => match URS[(off - UR) / 4] { n @ 0..=1 => format!("accx{n}"), n @ 2..=6 => format!("qacc_h{}", n - 2), n @ 7..=11 => format!("qacc_l{}", n - 7),
            13 => "sar_byte".into(), 14 => "fft_bit_width".into(), n => format!("ua_state{}", n - 15) },
        SAR => "sar".into(), BR => "br".into(), FCR => "fcr".into(), FSR => "fsr".into(),
        332 => "exccause".into(), 336 => "excvaddr".into(), 340 => "epc1".into(), 344 => "ps".into(),
        _ => "?".into(),
    }
}

// ---------------------------------------------------------------- the guest program

/// A small assembler for the harness's own code (24-bit forms; ISA RM, chapter 6).
struct Asm { at: u32, out: Vec<u8> }
impl Asm {
    fn pc(&self) -> u32 { self.at + self.out.len() as u32 }
    fn w(&mut self, w: u32) { self.out.extend(&w.to_le_bytes()[..3]); }
    fn l32i(&mut self, t: u32, s: u32, off: usize) { self.w((off as u32 / 4) << 16 | 2 << 12 | s << 8 | t << 4 | 2); }
    fn s32i(&mut self, t: u32, s: u32, off: usize) { self.w((off as u32 / 4) << 16 | 6 << 12 | s << 8 | t << 4 | 2); }
    fn lsi(&mut self, f: u32, s: u32, off: usize) { self.w((off as u32 / 4) << 16 | s << 8 | f << 4 | 3); }
    fn ssi(&mut self, f: u32, s: u32, off: usize) { self.w((off as u32 / 4) << 16 | 4 << 12 | s << 8 | f << 4 | 3); }
    fn movi(&mut self, t: u32, v: i32) { let v = v as u32; self.w((v & 0xff) << 16 | 0xa << 12 | (v >> 8 & 15) << 8 | t << 4 | 2); }
    fn addi(&mut self, t: u32, s: u32, v: i32) { self.w((v as u32 & 0xff) << 16 | 0xc << 12 | s << 8 | t << 4 | 2); }
    fn addmi(&mut self, t: u32, s: u32, v: i32) { self.w(((v >> 8) as u32 & 0xff) << 16 | 0xd << 12 | s << 8 | t << 4 | 2); }
    fn rsr(&mut self, t: u32, sr: u32) { self.w(0x03_0000 | sr << 8 | t << 4); }
    fn wsr(&mut self, t: u32, sr: u32) { self.w(0x13_0000 | sr << 8 | t << 4); }
    fn rur(&mut self, r: u32, ur: u32) { self.w(0xe3_0000 | r << 12 | ur << 4); }
    fn wur(&mut self, t: u32, ur: u32) { self.w(0xf3_0000 | ur << 8 | t << 4); }
    fn rsync(&mut self) { self.w(0x00_2010); }
    fn ret(&mut self) { self.w(0x00_0080); }
    fn j(&mut self, to: u32) { let o = to.wrapping_sub(self.pc() + 4); self.w((o & 0x3_ffff) << 6 | 6); }
    fn call0(&mut self, to: u32) { let o = (to.wrapping_sub(self.pc() & !3).wrapping_sub(4) as i32 >> 2) as u32; self.w((o & 0x3_ffff) << 6 | 5); }
    fn pie(&mut self, name: &str, q: u32, a: u32, imm: i32) {
        let p = OPS.iter().find(|p| p.name == name).unwrap();
        let mut w = p.value;
        for f in p.fields {
            let v = match f.role { Role::Qu | Role::Qv => q as i32, Role::As => a as i32, _ => imm / f.scale as i32 } as u32;
            for &(hi, lo, wp) in f.pieces { w |= ((v >> lo) & ((1 << (hi - lo + 1)) - 1)) << wp; }
        }
        self.w(w);
    }
}

const SR: [(u32, usize); 4] = [(232, CAUSE), (238, CAUSE + 4), (177, CAUSE + 8), (230, CAUSE + 12)];

/// Vectors and the two routines. a0 is the return address, a1 and a3 scratch, a2 the case's block:
/// no case's instruction names them. Returns the image and the routines' addresses.
fn routines() -> (Vec<u8>, u32, u32) {
    let mut a = Asm { at: ROUTINES, out: Vec::new() };
    let load = a.pc();
    a.movi(1, 0xff); a.wsr(1, 224); a.rsync();
    for (k, &ur) in URS.iter().enumerate() { a.l32i(1, 2, UR + 4 * k); a.wur(1, ur); }
    a.l32i(1, 2, FCR); a.wur(1, 232);
    a.l32i(1, 2, FSR); a.wur(1, 233);
    a.l32i(1, 2, SAR); a.wsr(1, 3);
    a.l32i(1, 2, BR); a.wsr(1, 4);
    for f in 0..16 { a.lsi(f, 2, FR + 4 * f as usize); }
    a.addi(3, 2, 0);
    for q in 0..8 { a.pie("ee.vld.128.ip", q, 3, 16); }
    a.movi(1, 0);
    for (sr, _) in &SR[..3] { a.wsr(1, *sr); }
    for r in 4..16 { a.l32i(r, 2, AR + 4 * (r as usize - 4)); }
    a.l32i(1, 2, CPENABLE); a.wsr(1, 224); a.rsync();
    a.ret();
    while !a.pc().is_multiple_of(4) { a.out.push(0); }
    let dump = a.pc();
    for (sr, off) in SR { a.rsr(1, sr); a.s32i(1, 2, STATE + off); }
    a.movi(1, 0); a.wsr(1, 230);
    a.movi(1, 0xff); a.wsr(1, 224); a.rsync();
    for r in 4..16 { a.s32i(r, 2, STATE + AR + 4 * (r as usize - 4)); }
    a.rsr(1, 3); a.s32i(1, 2, STATE + SAR);
    a.rsr(1, 4); a.s32i(1, 2, STATE + BR);
    a.rur(1, 232); a.s32i(1, 2, STATE + FCR);
    a.rur(1, 233); a.s32i(1, 2, STATE + FSR);
    for (k, &ur) in URS.iter().enumerate() { a.rur(1, ur); a.s32i(1, 2, STATE + UR + 4 * k); }
    for f in 0..16 { a.ssi(f, 2, STATE + FR + 4 * f as usize); }
    a.addmi(3, 2, 256); a.addi(3, 3, STATE as i32 - 256);
    for q in 0..8 { a.pie("ee.vst.128.ip", q, 3, 16); }
    a.addmi(2, 2, 768); a.addi(2, 2, STRIDE as i32 - 768);
    a.ret();
    // an exception in a case: a0 still is the case's address + 3 (the load routine returned there)
    let handler = a.pc();
    a.addi(0, 0, CASE_LEN as i32 - 3);
    a.j(dump);
    let mut image = vec![0u8; (CODE - BASE) as usize];
    for v in [0x300, 0x340, 0x3c0] { let mut j = Asm { at: BASE + v, out: Vec::new() }; j.j(handler); image[v as usize..v as usize + 3].copy_from_slice(&j.out); }
    let o = (ROUTINES - BASE) as usize;
    assert!(o + a.out.len() <= image.len());
    image[o..o + a.out.len()].copy_from_slice(&a.out);
    (image, load, dump)
}

/// A case's code: call0 load, the instruction, call0 dump, a no-op up to this length.
const CASE_LEN: usize = 12;

// ---------------------------------------------------------------- the cases

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 16) as u32 }
    fn below(&mut self, n: u32) -> u32 { self.next() % n }
    fn chance(&mut self, n: u32) -> bool { self.below(n) == 0 }
    fn of(&mut self, v: &[u32]) -> u32 { v[self.below(v.len() as u32) as usize] }
}

/// (RECIP0.S and RSQRT0.S are illegal in QEMU and MADDN.S does nothing, although libgcc's
/// `__recipsf2` and `__rsqrtsf2` need all three: `fp.rs` tests those sequences.)
const FP_OPS: &[Op] = { use Op::*; &[AddS, SubS, MulS, MaddS, MsubS, RoundS, TruncS, FloorS, CeilS, FloatS, UfloatS, UtruncS, MovS, AbsS, NegS,
    Rfr, Wfr, ConstS, UnS, OeqS, UeqS, OltS, UltS, OleS, UleS, MoveqzS, MovnezS, MovltzS, MovgezS, MovfS, MovtS,
    Div0S, Nexp01S, Sqrt0S, MksadjS, MkdadjS, AddexpS, AddexpmS, DivnS, Lsi, Lsip, Lsx, Lsxp, Ssi, Ssip, Ssx, Ssxp] };

/// Sampled encodings of every FP op.
fn fp_pool(rng: &mut Rng) -> Vec<Vec<u32>> {
    let mut by_op: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    for _ in 0..8_000_000 {
        let w = rng.next() & 0xff_ffff;
        let i = decode(CODE, w.to_le_bytes());
        if !FP_OPS.contains(&i.op) { continue; }
        let v = by_op.entry(format!("{:?}", i.op)).or_default();
        if v.len() < 256 { v.push(w); }
    }
    assert_eq!(by_op.len(), FP_OPS.len(), "every FP op sampled");
    by_op.into_values().collect()
}

fn fp_value(rng: &mut Rng) -> u32 {
    match rng.below(12) {
        0 => 0x7f80_0000 | rng.next() & 0x807f_ffff,
        1 => rng.next() & 0x807f_ffff,
        2 | 3 => rng.next(),
        4 => rng.of(&[0, 0x8000_0000, 0x3f80_0000, 0xbf80_0000, 0x4f00_0000, 0xcf00_0000, 0x4f80_0000, 0x7f7f_ffff, 0x0080_0000, 0x3f00_0000, 0x7f80_0000, 0xff80_0000]),
        // halves and quarters, where the rounding modes differ
        5 | 6 => ((rng.below(4096) as f32 - 2048.0) / 4.0).to_bits(),
        7 => rng.of(&[1, 2, 3, 0x007f_ffff, 0x0080_0001, 0x3380_0000, 0x3380_0001, 0x3f7f_ffff, 0x3f80_0001]) | rng.next() & 0x8000_0000,
        _ => ((rng.below(20000) as f32 - 10000.0) / [1.0, 3.0, 256.0, 0.001][rng.below(4) as usize]).to_bits(),
    }
}

/// Lanes at random, at the extremes of a width, or small.
fn q_value(rng: &mut Rng) -> [u8; 16] {
    let mut b = [0u8; 16];
    match rng.below(8) {
        0 => for x in b.iter_mut() { *x = [0x80, 0x7f, 0xff, 0, 1][rng.below(5) as usize]; },
        1 => for x in b.as_chunks_mut::<2>().0 { *x = ([0x8000u16, 0x7fff, 0xffff, 0, 1][rng.below(5) as usize]).to_le_bytes(); },
        2 => for x in b.as_chunks_mut::<4>().0 { *x = rng.of(&[0x8000_0000, 0x7fff_ffff, 0xffff_ffff, 0, 1]).to_le_bytes(); },
        3 => for x in b.as_chunks_mut::<2>().0 { *x = ((rng.below(64) as i32 - 32) as i16).to_le_bytes(); },
        _ => for x in b.iter_mut() { *x = rng.next() as u8; },
    }
    b
}

/// Accumulators near saturation, small, or random: ACCX 40 bits, QACC lanes of 20 or 40.
fn acc_value(rng: &mut Rng, bits: u32) -> u64 {
    let near = rng.below(1 << (bits - 5).min(24)) as u64;
    let v = match rng.below(5) { 0 => (1u64 << (bits - 1)) - 1 - near, 1 => (1u64 << (bits - 1)) + near, 2 => near, 3 => near.wrapping_neg(), _ => (rng.next() as u64) << 32 | rng.next() as u64 };
    v & ((1 << bits) - 1)
}

/// The PIE instructions (by the start of their names) QEMU does otherwise than the TRM (v1.8
/// § 1.8), in translate_tie_esp32s3.c: signed sums and accumulators stop at -(2^(n-1) - 1) and
/// unsigned ones wrap (`vadds_s3`, `vsubs_s3`, `vmulas_*`, `vsmulas_s3`, `srcmb_qacc_s3`); lanes are
/// written one after another over registers still to be read (`vmul_s3`, `cmul_s3`, `srcq_*`, the
/// `.qup` forms, `fft_*`); shifts by SAR are C's of the lane's own type, or of a word for two lanes
/// (`fft_vst_64_s3`); BITREV keeps the index's high bits; LDXQ and STXQ take the selectors in the
/// other order. GPIO_IN is what this crate has not.
const QEMU_DEPARTS: &[&str] = &["ee.bitrev", "ee.cmul.", "ee.fft.", "ee.get_gpio_in", "ee.ldxq", "ee.stxq", "ee.src.q.ld", "ee.src.q.qup", "ee.srcmb", "ee.srs",
    "ee.vadds", "ee.vsubs", "ee.vmul.", "ee.vmulas.s", "ee.vmulas.u8.qacc", "ee.vmulas.u16.qacc", "ee.vmulas.u8.accx.ld.ip.qup", "ee.vmulas.u8.accx.ld.xp.qup",
    "ee.vmulas.u16.accx.ld.ip.qup", "ee.vmulas.u16.accx.ld.xp.qup", "ee.vsmulas", "ee.vprelu", "ee.vrelu"];

struct Case { word: u32, text: String }

/// One case at `k`: its code and its block, written into `mem`.
fn case(rng: &mut Rng, fp: &[Vec<u32>], for_qemu: bool, k: usize, load: u32, dump: u32, mem: &mut [u8]) -> Case {
    let at = BLOCKS as usize - BASE as usize + k * STRIDE;
    let window = BASE + at as u32 + WINDOW as u32;
    let mut st = [0u8; STATE];
    let put = |st: &mut [u8; STATE], off: usize, v: u32| st[off..off + 4].copy_from_slice(&v.to_le_bytes());
    for q in 0..8 { st[Q + 16 * q..][..16].copy_from_slice(&q_value(rng)); }
    for f in 0..16 { let v = fp_value(rng); put(&mut st, FR + 4 * f, v); }
    let accx = acc_value(rng, 40);
    put(&mut st, UR, accx as u32); put(&mut st, UR + 4, (accx >> 32) as u32);
    for half in 0..2 {
        let w = if rng.chance(2) { 20 } else { 40 };
        let mut v = [0u8; 20];
        for i in 0..160 / w { let a = acc_value(rng, w as u32); for b in 0..w { if a >> b & 1 != 0 { v[(i * w + b) / 8] |= 1 << ((i * w + b) % 8); } } }
        st[UR + 8 + 20 * half..][..20].copy_from_slice(&v);
    }
    let sar_byte = rng.below(16);
    put(&mut st, UR + 48, sar_byte);
    let fft = rng.below(8) + 3;
    put(&mut st, UR + 52, fft);
    for i in 0..4 { let v = rng.next(); put(&mut st, UR + 56 + 4 * i, v); }
    let sar = if rng.chance(3) { rng.below(64) } else { rng.below(33) };
    put(&mut st, SAR, sar);
    let v = rng.next() & 0xffff; put(&mut st, BR, v);
    let v = rng.below(4) | if rng.chance(4) { rng.next() & 0x7c } else { 0 }; put(&mut st, FCR, v);
    let v = if rng.chance(4) { rng.next() & 0xf80 } else { 0 }; put(&mut st, FSR, v);
    let v = if rng.chance(40) { rng.next() & 0xff } else { 0xff }; put(&mut st, CPENABLE, v);
    for r in 0..12 {
        let v = match rng.below(4) { 0 => rng.below(64), 1 => rng.of(&[0, 1, 0x7fff_ffff, 0x8000_0000, 0xffff_ffff, 0x80, 0xff, 0x8000]), _ => rng.next() };
        put(&mut st, AR + 4 * r, v);
    }
    // the instruction: any PIE entry or FP op as likely as another, its ARs a4..a15
    let (w, i) = loop {
        let w = if rng.below(3) > 0 {
            let p = &OPS[rng.below(OPS.len() as u32) as usize];
            if for_qemu && QEMU_DEPARTS.iter().any(|q| p.name.starts_with(q)) { continue; }
            rng.next() & !p.mask & (if p.len == 3 { 0xff_ffff } else { u32::MAX }) | p.value
        } else { let v = &fp[rng.below(fp.len() as u32) as usize]; v[rng.below(v.len() as u32) as usize] };
        let i = decode(CODE, w.to_le_bytes());
        let g = i.gpr_effects();
        if matches!(i.op, Op::Ill) || (g.reads | g.writes | g.unclassified) & 0xf != 0 { continue; }
        break (w, i);
    };
    let pointer = window + 32 + rng.below(48);
    if i.op == Op::Pie {
        // QEMU does not test CPENABLE for the PIE (pie.rs's tests do)
        put(&mut st, CPENABLE, 0xff);
        let p = &OPS[i.imm as usize];
        let o = pie::extract(w, p);
        let not_memory = matches!(p.kind, Kind::MoviQ | Kind::Slcxxp | Kind::Srcxxp | Kind::Srcmb { .. } | Kind::SrsAccx | Kind::Bitrev) || p.name.ends_with("gpio_out");
        // QEMU takes these amounts whole, where the TRM takes as[3:0], and runs past its own arrays
        // (translate_tie_esp32s3.c `sxci_2q_s3`)
        if matches!(p.kind, Kind::Slcxxp | Kind::Srcxxp) { let n = rng.below(16); put(&mut st, AR + 4 * (o.get(Role::As) as usize - 4), n); }
        if o.has(Role::As) && !not_memory {
            let mut v = pointer;
            if matches!(p.kind, Kind::LdQr | Kind::StQr) { v = v.wrapping_sub(o.get(Role::Imm) as u32); }
            if matches!(p.kind, Kind::Xq { .. }) { for l in 0..8 { let x = rng.below(10) as u16; st[Q + 16 * o.get(Role::Qs) as usize + 2 * l..][..2].copy_from_slice(&x.to_le_bytes()); } }
            put(&mut st, AR + 4 * (o.get(Role::As) as usize - 4), v);
        }
    } else if matches!(i.op, Op::Lsi | Op::Ssi) {
        put(&mut st, AR + 4 * (i.s as usize - 4), pointer.wrapping_sub(i.imm as u32));
    } else if matches!(i.op, Op::Lsip | Op::Ssip | Op::Lsxp | Op::Ssxp) {
        put(&mut st, AR + 4 * (i.s as usize - 4), pointer);
    } else if matches!(i.op, Op::Lsx | Op::Ssx) {
        put(&mut st, AR + 4 * (i.s as usize - 4), pointer);
        if i.s != i.t { put(&mut st, AR + 4 * (i.t as usize - 4), rng.below(16)); } else { put(&mut st, AR + 4 * (i.s as usize - 4), pointer / 2); }
    }
    mem[at..at + STATE].copy_from_slice(&st);
    mem[at + STATE..at + WINDOW].fill(0);
    for b in mem[at + WINDOW..at + STRIDE].iter_mut() { *b = rng.next() as u8; }
    let pc = CODE + (k * CASE_LEN) as u32;
    let mut a = Asm { at: pc, out: Vec::new() };
    a.call0(load);
    a.out.extend(&w.to_le_bytes()[..i.len as usize]);
    a.call0(dump);
    if i.len == 3 { a.w(0x00_20f0); } else { a.out.extend([0x3d, 0xf0]); }
    assert_eq!(a.out.len(), CASE_LEN);
    let c = (pc - BASE) as usize;
    mem[c..c + CASE_LEN].copy_from_slice(&a.out);
    Case { word: w, text: disasm::format(&Insn { ..i }) }
}

// ---------------------------------------------------------------- the runs

/// `(mnemonic, fields that differ)` already explained, with the source; anything else fails.
fn triage(mnemonic: &str, fields: &str) -> Option<&'static str> {
    match (mnemonic, fields) {
        ("round.s" | "trunc.s" | "floor.s" | "ceil.s" | "utrunc.s", "fsr") =>
            Some("QEMU: it scales first and rounds the scaled value to single precision, so a large one also overflows (fpu_helper.c `ftoi_s`: `float32_scalbn`), and UTRUNC.S of a negative value clears the other sticky flags (`ftoui_s`); \
                these instructions raise Invalid and Inexact only (Xtensa ISA RM), and FSR's flags are sticky"),
        _ => None,
    }
}

/// Run the program in this crate: 0 single steps, 1 blocks, 2 the JIT.
fn run_ours(image: &[u8], end: u32, mode: u32, cpu: &mut Cpu, ram: &mut FlatRam) {
    ram.mem.copy_from_slice(image);
    ram.touch_all();
    cpu.blocks.flush();
    cpu.pc = CODE; cpu.ps = 0; cpu.vecbase = BASE; cpu.windowbase = 0; cpu.windowstart = 1; cpu.lcount = 0; cpu.lend = 0; cpu.intenable = 0;
    cpu.set_ar(2, BLOCKS);
    cpu.set_jit(mode == 2);
    let mut n = 0u64;
    while cpu.pc != end {
        let trap = if mode == 0 { n += 1; step(cpu, ram).err() } else { let (used, t) = run_block(cpu, ram, 1000); n += u64::from(used.max(1)); t };
        // not modelled: the next case, leaving this one's state after empty
        if let Some(Trap::Unimplemented(pc, _)) = trap {
            let k = (pc - CODE) / CASE_LEN as u32;
            cpu.pc = CODE + (k + 1) * CASE_LEN as u32;
            cpu.set_ar(2, BLOCKS + (k + 1) * STRIDE as u32);
        }
        assert!(n < 1_000_000_000, "mode {mode}: the program does not end (pc {:#x})", cpu.pc);
    }
}

/// Software interrupts taken in the middle of straight code: level 1 (interrupt 7) and level 3 (29),
/// alone or together, under every PS.INTLEVEL up to 3, with PS.UM and PS.EXCM, unmasked by
/// INTENABLE or by the write of PS. Handlers log what they find (EXCCAUSE, EPCn, PS, EPSn,
/// INTERRUPT and how far the code had come) and return. The log and the program are the memory
/// QEMU and this crate must leave the same.
fn interrupt_program(rng: &mut Rng) -> (Vec<u8>, u32, Vec<String>) {
    const LOG: u32 = BLOCKS;
    let mut image = vec![0u8; SIZE];
    let mut put = |at: u32, a: &Asm| { let o = (at - BASE) as usize; image[o..o + a.out.len()].copy_from_slice(&a.out); };
    // a2: the log; a3 scratch of the handlers; a7 counts the instructions of a case
    let handler = |epc: u32, ps: Option<u32>, bit: u32, ret: u32| {
        let mut a = Asm { at: 0, out: Vec::new() };
        for (k, sr) in [232, epc, 230, ps.unwrap_or(230), 226].into_iter().enumerate() { a.rsr(3, sr); a.s32i(3, 2, 4 * k); }
        a.s32i(7, 2, 20);
        a.addi(2, 2, 32);
        a.movi(3, 1);
        a.w(slli(3, 3, bit)); a.wsr(3, 227);
        a.w(ret);
        a
    };
    put(BASE + 0x1c0, &handler(179, Some(195), 29, 0x00_3310));                      // level 3: EPC3, EPS3, RFI 3
    put(BASE + 0x300, &handler(177, None, 7, 0x00_3000));                            // kernel and user: EPC1, RFE
    put(BASE + 0x340, &handler(177, None, 7, 0x00_3000));
    let mut a = Asm { at: CODE, out: Vec::new() };
    let mut text = Vec::new();
    for k in 0..200 {
        let (level, um, excm) = (rng.below(4), rng.below(2), u32::from(rng.chance(6)));
        let (raise, enable) = (1 + rng.below(3), 1 + rng.below(3));
        let late = rng.chance(2);                                                    // raised while masked by PS, or while open
        text.push(format!("case {k}: raise {raise} enable {enable} INTLEVEL {level} UM {um} EXCM {excm} late {late}"));
        let bits = |a: &mut Asm, r: u32, which: u32| {                               // r = 1 << 7 and 1 << 29 as asked
            a.movi(r, 0);
            if which & 1 != 0 { a.movi(3, 1); a.w(slli(3, 3, 7)); a.w(or(r, r, 3)); }
            if which & 2 != 0 { a.movi(3, 1); a.w(slli(3, 3, 29)); a.w(or(r, r, 3)); }
        };
        a.movi(7, 0);
        bits(&mut a, 5, raise); bits(&mut a, 6, enable);
        a.movi(4, 15); a.wsr(4, 230); a.rsync();
        a.wsr(6, 228);
        a.movi(4, (level | excm << 4 | um << 5) as i32);
        if late { a.wsr(5, 226); a.rsync(); a.wsr(4, 230); a.rsync(); } else { a.wsr(4, 230); a.rsync(); a.wsr(5, 226); a.rsync(); }
        for _ in 0..4 { a.addi(7, 7, 1); }
        // what stayed masked is taken now or cleared
        a.movi(4, 0); if rng.chance(2) { a.wsr(4, 230); a.rsync(); a.addi(7, 7, 16); }
        a.movi(4, 0); a.wsr(4, 228); a.rsync();
        bits(&mut a, 5, 3); a.wsr(5, 227); a.wsr(4, 230); a.rsync();
        a.s32i(7, 2, 0); a.addi(2, 2, 32);
    }
    let end = a.pc();
    a.j(end);
    put(CODE, &a);
    assert!(end < LOG);
    (image, end, text)
}
fn slli(r: u32, s: u32, n: u32) -> u32 { let k = 32 - n; 0x01_0000 | (k >> 4) << 20 | r << 12 | s << 8 | (k & 15) << 4 }
fn or(r: u32, s: u32, t: u32) -> u32 { 0x20_0000 | r << 12 | s << 8 | t << 4 }

#[test]
#[ignore = "needs Espressif's QEMU: sh scripts/qemu-oracle.sh setup, then M5EMU_QEMU=<dir>"]
fn interrupts_match_qemu() {
    assert_eq!(disasm::format(&decode(CODE, slli(3, 3, 29).to_le_bytes())), "slli a3, a3, 29");
    let mut rng = Rng(0x5eed_0007);
    let mut q = start_qemu();
    let (mut cpu, mut ram) = (Cpu::new(0), FlatRam::new(BASE, SIZE));
    let len = (BLOCKS - BASE) as usize + 0x1_0000;
    for round in 0..20 {
        let (image, end, text) = interrupt_program(&mut rng);
        let theirs = run_qemu(&mut q, &image, len, end).unwrap();
        for (mode, name) in ["the interpreter", "blocks", "the JIT"].into_iter().enumerate() {
            run_ours(&image, end, mode as u32, &mut cpu, &mut ram);
            let at = (BLOCKS - BASE) as usize;
            // records of 32 bytes: a handler's, or the end of a case (its other words stay zero)
            // (INTERRUPT also shows the timers and the chip's own lines: only the two software bits)
            let word = |m: &[u8], k: usize, j: usize| u32::from_le_bytes(m[at + 32 * k + 4 * j..][..4].try_into().unwrap());
            let row = |m: &[u8], k: usize| -> [u32; 6] { std::array::from_fn(|j| word(m, k, j) & if j == 4 { 1 << 7 | 1 << 29 } else { u32::MAX }) };
            let mut case = 0;
            for k in 0..2048 {
                let (a, b) = (row(&ram.mem, k), row(&theirs, k));
                assert_eq!(a, b, "round {round}, {name}, {}: EXCCAUSE, EPC, PS, EPS, INTERRUPT, progress: ours, QEMU", text.get(case).map_or("after the last", |t| t));
                if a[1] == 0 { case += 1; }
            }
        }
    }
}

/// QEMU's GDB register numbers on the S3 (`qemu_diff::Cfg::reg`).
fn start_qemu() -> Qemu {
    let mut q = Qemu::launch("qemu-system-xtensa", &["-M", "esp32s3"]).expect("QEMU");
    q.rsp.set_timeout(std::time::Duration::from_secs(10)).unwrap();
    q
}

fn run_qemu(q: &mut Qemu, image: &[u8], len: usize, end: u32) -> std::io::Result<Vec<u8>> {
    let r = &mut q.rsp;
    r.write_mem(BASE, &image[..len])?;
    for (n, v) in [(73, 0), (69, 0), (70, 1), (67, 0), (66, 0), (165, BASE), (164, 0), (1 + 2, BLOCKS), (0, CODE)] { r.write_reg(n, v)?; }
    assert_eq!(r.cmd(&format!("Z1,{end:x},1"))?, "OK", "a breakpoint");
    let stop = r.cmd("c")?;
    let pc = r.read_reg(0)?;
    if pc != Some(end) { return Err(std::io::Error::other(format!("QEMU ended at {pc:x?}: {stop}, exccause {:?} epc1 {:x?}", r.read_reg(166)?, r.read_reg(139)?))); }
    r.cmd(&format!("z1,{end:x},1"))?;
    r.read_mem(BASE, len)
}

/// The batch in QEMU. A case that ends QEMU itself is found by bisection, reported, and replaced
/// by a no-op in `image`; returns the cases so replaced with QEMU's result for the rest.
fn run_qemu_or_drop(q: &mut Qemu, image: &mut [u8], len: usize) -> (Vec<usize>, Vec<u8>) {
    let at = |k: usize| CODE + (k * CASE_LEN) as u32;
    let mut dropped = Vec::new();
    loop {
        if let Ok(m) = run_qemu(q, image, len, at(CASES)) { return (dropped, m); }
        let (mut good, mut bad) = (0, CASES);
        while bad - good > 1 {
            let mid = (good + bad) / 2;
            *q = start_qemu();
            if run_qemu(q, image, len, at(mid)).is_ok() { good = mid; } else { bad = mid; }
        }
        *q = start_qemu();
        dropped.push(good);
        let w = &image[(at(good) - BASE) as usize + 3..][..4];
        eprintln!("QEMU fails on {}", disasm::format(&decode(CODE, w.try_into().unwrap())));
        let o = (at(good) - BASE) as usize + 3;
        // three or four bytes: NOP, or two NOP.N (the length is op0's: 0xe and 0xf are 32-bit forms)
        if image[o] & 0xe == 0xe { image[o..o + 4].copy_from_slice(&[0x3d, 0xf0, 0x3d, 0xf0]); } else { image[o..o + 3].copy_from_slice(&[0xf0, 0x20, 0x00]); }
        assert!(dropped.len() < 20, "QEMU fails too often");
    }
}

/// `S3_CASES_OUT=<file>` with `S3_CASES=<n>`: cases for another judge than QEMU (a board, another
/// emulator), each the instruction word, the state before and the window at `BLOCKS + WINDOW`, and
/// what this crate's interpreter leaves of both; little-endian, `4 + 2 * (STATE + STRIDE - WINDOW)`
/// bytes. Cases that raise an exception are left out.
#[test]
#[ignore = "writes S3_CASES_OUT"]
fn write_cases() {
    let Ok(path) = std::env::var("S3_CASES_OUT") else { return };
    let env = |k: &str, d: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let mut rng = Rng(env("QEMU_DIFF_SEED", 0x5eed_0005) | 1);
    let fp = fp_pool(&mut rng);
    let (routines, load, dump) = routines();
    let mut image = vec![0u8; SIZE];
    image[..routines.len()].copy_from_slice(&routines);
    let (mut cpu, mut ram) = (Cpu::new(0), FlatRam::new(BASE, SIZE));
    let (mut out, mut n) = (Vec::new(), 0);
    let at = (BLOCKS - BASE) as usize;
    while n < env("S3_CASES", 4000) {
        let c = case(&mut rng, &fp, false, 0, load, dump, &mut image);
        if image[at + CPENABLE] != 0xff { continue; }
        run_ours(&image, CODE + CASE_LEN as u32, 0, &mut cpu, &mut ram);
        if ram.mem[at + STATE + CAUSE] != 0 { continue; }
        out.extend(c.word.to_le_bytes());
        for (m, s) in [(&image, 0), (&ram.mem, STATE)] { out.extend(&m[at + s..at + s + STATE]); out.extend(&m[at + WINDOW..at + STRIDE]); }
        n += 1;
    }
    std::fs::write(path, out).unwrap();
}

#[test]
#[ignore = "needs Espressif's QEMU: sh scripts/qemu-oracle.sh setup, then M5EMU_QEMU=<dir>"]
fn fpu_and_pie_match_qemu() {
    let env = |k: &str, d: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let total = env("QEMU_CASES", 400_000) as usize;
    let mut rng = Rng(env("QEMU_DIFF_SEED", 0x5eed_0004) | 1);
    let fp = fp_pool(&mut rng);
    let (routines, load, dump) = routines();
    let end = CODE + (CASES * CASE_LEN) as u32;
    let len = (BLOCKS - BASE) as usize + CASES * STRIDE;
    assert!(len <= SIZE && end < BLOCKS);
    let mut image = vec![0u8; SIZE];
    image[..routines.len()].copy_from_slice(&routines);
    let mut stop = Asm { at: end, out: Vec::new() };
    stop.j(end);
    image[(end - BASE) as usize..][..3].copy_from_slice(&stop.out);
    let mut q = start_qemu();
    let (mut cpu, mut ram) = (Cpu::new(0), FlatRam::new(BASE, SIZE));
    let mut ours = vec![vec![0u8; len]; 3];
    let mut runs: BTreeMap<String, u64> = BTreeMap::new();
    let mut diffs: BTreeMap<(String, String), (u64, Option<&str>, String)> = BTreeMap::new();
    let mut done = 0;
    // the other core runs the mask ROM from reset as soon as this one runs, and its data
    // (pointers into the ROM) land among the blocks once: a first batch for nothing
    for k in 0..CASES { case(&mut rng, &fp, true, k, load, dump, &mut image); }
    run_qemu_or_drop(&mut q, &mut image, len);
    while done < total {
        let cases: Vec<Case> = (0..CASES).map(|k| case(&mut rng, &fp, true, k, load, dump, &mut image)).collect();
        let (dropped, theirs) = run_qemu_or_drop(&mut q, &mut image, len);
        for (mode, out) in ours.iter_mut().enumerate() { run_ours(&image, end, mode as u32, &mut cpu, &mut ram); out.copy_from_slice(&ram.mem[..len]); }
        for (k, c) in cases.iter().enumerate() {
            let at = (BLOCKS - BASE) as usize + k * STRIDE;
            let name = c.text.split_whitespace().next().unwrap().to_string();
            *runs.entry(name.clone()).or_default() += 1;
            if dropped.contains(&k) { diffs.entry((name.clone(), "QEMU failed".into())).or_insert((0, triage(&name, "QEMU failed"), c.text.clone())).0 += 1; }
            let block = |m: &[u8]| -> Vec<u8> { m[at + STATE..at + STRIDE].to_vec() };
            let (mine, qemu) = (block(&ours[0]), block(&theirs));
            for (mode, m) in [("blocks", &ours[1]), ("the JIT", &ours[2])] {
                if block(m) != mine { let e = diffs.entry((name.clone(), format!("{mode} differ from the interpreter"))).or_insert((0, None, c.text.clone())); e.0 += 1; }
            }
            if mine == qemu { continue; }
            let word = |m: &[u8], o: usize| u32::from_le_bytes(m[o..o + 4].try_into().unwrap());
            if mine[..STATE].iter().all(|&b| b == 0) {
                let e = diffs.entry((name.clone(), "not modelled".into())).or_insert((0, triage(&name, "not modelled"), c.text.clone()));
                e.0 += 1;
                continue;
            }
            let (mut fields, mut detail) = (Vec::new(), Vec::new());
            for o in (0..STRIDE - STATE).step_by(4) {
                let (a, b) = (word(&mine, o), word(&qemu, o));
                if a == b { continue; }
                let n = if o < STATE { field_name(o) } else { format!("[{:#x}]", o - STATE) };
                detail.push(format!("{n} {a:08x}/{b:08x}"));
                fields.push(if o >= STATE { "memory".to_string() } else { n.trim_end_matches(|c: char| c.is_ascii_digit()).to_string() });
            }
            fields.dedup();
            let fields = fields.join(",");
            let e = diffs.entry((name.clone(), fields.clone())).or_insert((0, triage(&name, &fields), String::new()));
            e.0 += 1;
            if e.2.is_empty() {
                let st = &image[at..at + STATE];
                let before: Vec<String> = (0..STATE - 24).step_by(4).filter(|&o| !(FR..AR).contains(&o) || !name.starts_with("ee.")).map(|o| format!("{}={:08x}", field_name(o), word(st, o))).collect();
                e.2 = format!("{} ({:08x}): ours/qemu {}\n        before: {} cpenable={:02x}", c.text, c.word, detail.join(" "), before.join(" "), word(st, CPENABLE));
            }
        }
        done += CASES;
    }
    eprintln!("== {done} cases, {} mnemonics", runs.len());
    let mut untriaged = 0;
    for ((op, kind), (n, reason, ex)) in &diffs {
        eprintln!("{n:>7} of {:<6} {op:<28} {kind}: {}\n        e.g. {ex}", runs[op], reason.unwrap_or("UNTRIAGED"));
        untriaged += usize::from(reason.is_none());
    }
    let rare: Vec<String> = runs.iter().filter(|(_, &n)| n < 50).map(|(k, n)| format!("{k}:{n}")).collect();
    eprintln!("run fewer than 50 times: {}", rare.join(" "));
    assert_eq!(untriaged, 0, "untriaged differences (see above)");
}
