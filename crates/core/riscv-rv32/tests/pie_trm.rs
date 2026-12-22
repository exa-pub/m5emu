//! The P4's PIE against the TRM: `scripts/pietrm.py` runs the "Operation" pseudocode of each
//! instruction (ESP32-P4 TRM v1.0 § 4.7.2) on random states and writes a digest of what it leaves to
//! `fixtures/pie_trm.txt`; `pie::execute` must leave the same. Nothing in the expected values comes
//! from this crate but the operand fields (`pie_table.rs`, from Espressif's LLVM). What the text
//! leaves open, and so stays a reading of it, is listed in the script (`fix`) and the crate's
//! README.
use riscv_rv32::pie::{execute, lookup, Outcome, PieState, PieVersion, Regs};
use riscv_rv32::FlatRam;
use std::collections::BTreeMap;

const RAM: u32 = 0x4ff6_0000;
const RAM_LEN: usize = 512;

/// `Rng`, `State.random` and `State.digest` of the script.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ z >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ z >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ z >> 31
    }
    fn lanes(&mut self) -> [u8; 16] {
        let k = self.next() % 6;
        let v = u128::from(self.next()) | u128::from(self.next()) << 64;
        let pick = |i: usize| (v >> (4 * i)) as usize & 7;
        let mut out = [0u8; 16];
        match k {
            0 => for (i, b) in out.iter_mut().enumerate() { *b = [0x80, 0x7f, 0xff, 0, 1, 0x81, 0x7e, 0xfe][pick(i)]; },
            1 => for (i, b) in out.as_chunks_mut::<2>().0.iter_mut().enumerate() { *b = [0x8000u16, 0x7fff, 0xffff, 0, 1, 0x8001, 0x7ffe, 0xfffe][pick(i)].to_le_bytes(); },
            2 => for (i, b) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() { *b = [0x8000_0000u32, 0x7fff_ffff, 0xffff_ffff, 0, 1, 0x8000_0001, 0x7fff_fffe, 0xffff_fffe][pick(i)].to_le_bytes(); },
            3 => for (i, b) in out.as_chunks_mut::<2>().0.iter_mut().enumerate() { *b = (((v >> (6 * i)) as i16 & 63) - 32).to_le_bytes(); },
            _ => out = v.to_le_bytes(),
        }
        out
    }
}

fn state(seed: u64, pointer: usize) -> ([u32; 32], PieState, FlatRam) {
    let mut r = Rng(seed);
    let mut p = PieState::default();
    for q in p.q.iter_mut() { *q = r.lanes(); }
    let mut x = [0u32; 32];
    for x in &mut x[1..] { *x = if r.next() & 1 != 0 { r.next() as u32 } else { r.next() as u32 & 63 }; }
    for k in 0..4 { p.qacc[16 * k..16 * k + 16].copy_from_slice(&r.lanes()); }
    let mut xacc = r.next() & 0xff_ffff_ffff;
    p.sar = r.next() as u32 & 63;
    p.sar_byte = r.next() as u32 & 15;
    p.fft_bit_width = 3 + (r.next() % 8) as u32;
    p.ua_state = r.lanes();
    if r.next() & 1 != 0 { xacc = [0x7f_ffff_ffff, 0x80_0000_0000, 0xff_ffff_ffff, 0][r.next() as usize & 3]; }
    p.xacc = (xacc << 24) as i64 >> 24;
    let mut ram = FlatRam::new(RAM, RAM_LEN);
    for b in ram.mem.iter_mut() { *b = r.next() as u8; }
    if pointer != 0 { x[pointer] = RAM + 192 + (r.next() % 64) as u32; }
    (x, p, ram)
}

/// The state in the order both sides write it.
fn bytes(x: &[u32; 32], p: &PieState, ram: &FlatRam) -> Vec<u8> {
    let mut out = p.q.concat();
    for x in x { out.extend(x.to_le_bytes()); }
    out.extend(p.qacc);
    out.extend(&p.xacc.to_le_bytes()[..5]);
    out.extend([p.sar as u8, p.sar_byte as u8, p.fft_bit_width as u8]);
    out.extend(p.ua_state);
    out.extend(p.cfg.to_le_bytes());
    out.extend(&ram.mem);
    out
}

fn digest(state: &[u8]) -> u64 { state.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)) }

/// Where a state differs from the script's, register by register.
fn differences(ours: &[u8], want: &str) -> String {
    let want: Vec<u8> = (0..want.len() / 2).map(|k| u8::from_str_radix(&want[2 * k..2 * k + 2], 16).unwrap()).collect();
    let mut fields: Vec<(String, usize, usize)> = (0..8).map(|k| (format!("q{k}"), 16 * k, 16)).collect();
    fields.extend((0..32).map(|k| (format!("x{k}"), 128 + 4 * k, 4)));
    fields.extend((0..4).map(|k| (format!("qacc[{k}]"), 256 + 16 * k, 16)));
    fields.extend([("xacc".into(), 320, 5), ("sar".into(), 325, 3), ("ua".into(), 328, 16), ("cfg".into(), 344, 4), ("mem".into(), 348, RAM_LEN)]);
    let hex = |b: &[u8]| b.iter().rev().map(|b| format!("{b:02x}")).collect::<String>();
    fields.into_iter().filter(|(_, o, n)| ours[*o..o + n] != want[*o..o + n]).map(|(f, o, n)| {
        let (a, b) = (&ours[o..o + n], &want[o..o + n]);
        if n > 16 { let k = (0..n).find(|&k| a[k] != b[k]).unwrap() & !15; format!("{f}+{k:#x} {}/{} ", hex(&a[k..k + 16]), hex(&b[k..k + 16])) } else { format!("{f} {}/{} ", hex(a), hex(b)) }
    }).collect()
}

#[test]
fn every_instruction_does_what_the_trm_says() {
    let mut wrong: BTreeMap<&str, (u32, String)> = BTreeMap::new();
    let mut names = BTreeMap::new();
    let other = std::env::var("PIE_TRM").ok().map(|f| std::fs::read_to_string(f).unwrap());
    for line in other.as_deref().unwrap_or(include_str!("fixtures/pie_trm.txt")).lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = line.split(' ').collect();
        let (name, word) = (f[0], u32::from_str_radix(f[1], 16).unwrap());
        let (pointer, cfg, seed, want) = (f[2].parse().unwrap(), f[3].parse().unwrap(), u64::from_str_radix(f[4], 16).unwrap(), f[5]);
        *names.entry(name).or_insert(0) += 1;
        assert_eq!(lookup(PieVersion::V2p2, word).unwrap().name, name);
        assert_eq!(riscv_rv32::decode(0, word.to_le_bytes()).op, riscv_rv32::Op::Pie, "{name} reaches the unit");
        let (mut x, mut p, mut ram) = state(seed, pointer);
        p.cfg = cfg;
        // indices into the memory there is
        if name.contains("xq.32") { for q in p.q.iter_mut() { for l in q.as_chunks_mut::<2>().0 { *l = [l[0] & 15, 0]; } } }
        let outcome = execute(PieVersion::V2p2, word, Regs { x: &mut x, pie: &mut p }, &mut ram);
        let after = bytes(&x, &p, &ram);
        let what = match outcome {
            Outcome::Done if want.len() > 16 => { let d = differences(&after, want); if d.is_empty() { continue; } d }
            Outcome::Done if format!("{:016x}", digest(&after)) == want => continue,
            Outcome::Done => "another result".into(), Outcome::Illegal => "illegal".into(), Outcome::IllegalOperand => "illegal operand".into(),
            Outcome::Unimplemented => "not implemented".into(), Outcome::Fault(..) => "a fault".into(),
        };
        let e = wrong.entry(name).or_insert((0, format!("{what}, e.g. {word:08x} {pointer} {seed:016x}")));
        e.0 += 1;
    }
    assert_eq!(names.len(), 353, "every instruction but the two of PERF");
    for (n, (k, e)) in &wrong { eprintln!("{n}: {k} of {}: {e}", names[n]); }
    assert!(wrong.is_empty(), "{} instructions differ from the TRM", wrong.len());
}
