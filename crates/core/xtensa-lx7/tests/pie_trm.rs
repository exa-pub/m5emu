//! The S3's PIE against the TRM: `scripts/pietrm.py` runs the "Operation" pseudocode of each
//! instruction (ESP32-S3 TRM v1.8 § 1.8) on random states and writes a digest of what it leaves to
//! `fixtures/pie_trm.txt`; the interpreter must leave the same. Nothing in the expected values comes
//! from this crate but the operand fields (`pie_table.rs`, from Espressif's LLVM). What the text
//! leaves open, and so stays a reading of it, is listed in the script (`fix_s3`) and the crate's
//! README.
use std::collections::BTreeMap;
use xtensa_lx7::{step, Cpu, FlatRam};

const RAM: u32 = 0x4ff6_0000;
const RAM_LEN: usize = 512;
/// The instruction, clear of the data.
const CODE: u32 = RAM + 0x1000;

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

fn state(seed: u64, pointer: u8) -> (Cpu, FlatRam) {
    let mut r = Rng(seed);
    let mut c = Cpu::new(0);
    c.cpenable = 0xff; c.ps = 0; c.pc = CODE;
    for q in c.qr.iter_mut() { *q = u128::from_le_bytes(r.lanes()); }
    c.set_ar(0, 0);
    for n in 1..16 { let v = if r.next() & 1 != 0 { r.next() as u32 } else { r.next() as u32 & 63 }; c.set_ar(n, v); }
    for half in [&mut c.qacc_l, &mut c.qacc_h] {
        let (low, high) = (r.lanes(), r.lanes());
        for (w, b) in half.iter_mut().zip([&low[..4], &low[4..8], &low[8..12], &low[12..], &high[..4]]) { *w = u32::from_le_bytes(b.try_into().unwrap()); }
    }
    let mut accx = r.next() & 0xff_ffff_ffff;
    c.sar = r.next() as u32 & 63;
    c.sar_byte = r.next() as u32 & 15;
    c.fft_bit_width = 3 + (r.next() % 8) as u32;
    for (w, b) in c.ua_state.iter_mut().zip(r.lanes().as_chunks::<4>().0) { *w = u32::from_le_bytes(*b); }
    if r.next() & 1 != 0 { accx = [0x7f_ffff_ffff, 0x80_0000_0000, 0xff_ffff_ffff, 0][r.next() as usize & 3]; }
    c.accx = [accx as u32, (accx >> 32) as u32];
    for f in c.fr.iter_mut() { *f = r.next() as u32; }
    c.gpio_out = r.next() as u32 & 255;
    let mut ram = FlatRam::new(RAM, 0x2000);
    for b in ram.mem[..RAM_LEN].iter_mut() { *b = r.next() as u8; }
    if pointer != 0 { c.set_ar(pointer, RAM + 192 + (r.next() % 64) as u32); }
    (c, ram)
}

/// The state in the order both sides write it.
fn bytes(c: &Cpu, ram: &FlatRam) -> Vec<u8> {
    let mut out: Vec<u8> = c.qr.iter().flat_map(|q| q.to_le_bytes()).collect();
    for n in 0..16 { out.extend(c.get_ar(n).to_le_bytes()); }
    for w in c.fr.iter().chain(&c.qacc_l).chain(&c.qacc_h) { out.extend(w.to_le_bytes()); }
    out.extend(c.accx[0].to_le_bytes());
    out.extend([c.accx[1] as u8, c.sar as u8, c.sar_byte as u8, c.fft_bit_width as u8]);
    for w in &c.ua_state { out.extend(w.to_le_bytes()); }
    out.push(c.gpio_out as u8);
    out.extend(&ram.mem[..RAM_LEN]);
    out
}

fn digest(state: &[u8]) -> u64 { state.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)) }

/// Where a state differs from the script's, register by register.
fn differences(ours: &[u8], want: &str) -> String {
    let want: Vec<u8> = (0..want.len() / 2).map(|k| u8::from_str_radix(&want[2 * k..2 * k + 2], 16).unwrap()).collect();
    let mut fields: Vec<(String, usize, usize)> = (0..8).map(|k| (format!("q{k}"), 16 * k, 16)).collect();
    fields.extend((0..16).map(|k| (format!("a{k}"), 128 + 4 * k, 4)));
    fields.extend((0..16).map(|k| (format!("f{k}"), 192 + 4 * k, 4)));
    fields.extend([("qacc_l".into(), 256, 20), ("qacc_h".into(), 276, 20), ("accx".into(), 296, 5), ("sar".into(), 301, 3), ("ua".into(), 304, 16), ("gpio".into(), 320, 1)]);
    fields.extend((0..RAM_LEN / 16).map(|k| (format!("mem+{:#x}", 16 * k), 321 + 16 * k, 16)));
    let hex = |b: &[u8]| b.iter().rev().map(|b| format!("{b:02x}")).collect::<String>();
    fields.into_iter().filter(|(_, o, n)| ours[*o..o + n] != want[*o..o + n]).map(|(f, o, n)| format!("{f} {}/{} ", hex(&ours[o..o + n]), hex(&want[o..o + n]))).collect()
}

#[test]
fn every_instruction_does_what_the_trm_says() {
    let mut wrong: BTreeMap<&str, (u32, String)> = BTreeMap::new();
    let mut names = BTreeMap::new();
    let other = std::env::var("PIE_TRM").ok().map(|f| std::fs::read_to_string(f).unwrap());
    for line in other.as_deref().unwrap_or(include_str!("fixtures/pie_trm.txt")).lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = line.split(' ').collect();
        let (name, word) = (f[0], u32::from_str_radix(f[1], 16).unwrap());
        let (pointer, seed, want) = (f[2].parse().unwrap(), u64::from_str_radix(f[3], 16).unwrap(), f[4]);
        *names.entry(name).or_insert(0) += 1;
        let (mut c, mut ram) = state(seed, pointer);
        ram.mem[(CODE - RAM) as usize..][..4].copy_from_slice(&word.to_le_bytes());
        let i = xtensa_lx7::decode(CODE, word.to_le_bytes());
        let text = xtensa_lx7::disasm::format(&i);
        assert_eq!(text.split_whitespace().next(), Some(name));
        // LD.QR and ST.QR reach their pointer by an offset
        if name.ends_with(".qr") { let at = text.rsplit(", ").next().unwrap().split(' ').next().unwrap().parse::<i32>().unwrap(); c.set_ar(pointer, c.get_ar(pointer).wrapping_sub(at as u32)); }
        // indices into the memory there is
        if name.contains("xq.32") { for q in c.qr.iter_mut() { *q &= 0x000f_000f_000f_000f_000f_000f_000f_000f; } }
        let trap = step(&mut c, &mut ram).err();
        let after = bytes(&c, &ram);
        let what = match trap {
            Some(t) => format!("{t:?}"),
            None if want.len() > 16 => { let d = differences(&after, want); if d.is_empty() { continue; } d }
            None if format!("{:016x}", digest(&after)) == want => continue,
            None => "another result".into(),
        };
        let e = wrong.entry(name).or_insert((0, format!("{what}, e.g. {word:08x} {pointer} {seed:016x} {text}")));
        e.0 += 1;
    }
    assert_eq!(names.len(), 219, "every instruction but MV.QR, which has no pseudocode");
    for (n, (k, e)) in &wrong { eprintln!("{n}: {k} of {}: {e}", names[n]); }
    assert!(wrong.is_empty(), "{} instructions differ from the TRM", wrong.len());
}
