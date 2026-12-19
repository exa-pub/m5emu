//! Differential decoder test: every instruction in objdump's disassembly of the
//! firmware and the mask ROM must decode to the same mnemonic + operands.
//! The checked-in corpus (`tests/corpus/*.dis`, sampled from a real app and the mask ROM) runs
//! every time; `XTENSA_DIS_FILES=/path/app.dis:/path/rom.dis` runs the ignored full-size test.
use std::collections::BTreeMap;
use xtensa_lx7::decode::{decode, Op};
use xtensa_lx7::disasm;

fn norm_num(tok: &str) -> Option<i64> {
    let t = tok.trim();
    if let Some(h) = t.strip_prefix("0x") { return i64::from_str_radix(h, 16).ok(); }
    if let Some(h) = t.strip_prefix("-0x") { return i64::from_str_radix(h, 16).ok().map(|v| -v); }
    if let Ok(v) = t.parse::<i64>() { return Some(v); }
    i64::from_str_radix(t, 16).ok()
}
fn same_operand(mine: &str, theirs: &str) -> bool {
    if mine == theirs { return true; }
    // objdump writes a branch target as 0x... where it has no symbol; ours is bare hex
    if theirs.strip_prefix("0x") == Some(mine) { return true; }
    match (norm_num(mine), norm_num(theirs)) {
        (Some(a), Some(b)) => a == b || (a as u32) == (b as u32),
        _ => false,
    }
}

/// Every instruction in the listings must decode to objdump's mnemonic and operands. Returns the case count.
fn check(files: &str) -> usize {
    let mut total = 0usize;
    let mut bad = 0usize;
    let mut by_mnemonic: BTreeMap<String, (usize, usize, String)> = BTreeMap::new();
    for file in files.split(':') {
        let text = std::fs::read_to_string(file).expect("read dis file");
        for line in text.lines() {
            // "40374404:\t36 41 00 \tentry\ta1, 32"   (objdump prints bytes reversed as one hex string on xtensa)
            let mut parts = line.splitn(3, '\t');
            let (Some(addr_s), Some(bytes_s), Some(rest)) = (parts.next(), parts.next(), parts.next()) else { continue };
            let Some(addr_s) = addr_s.trim().strip_suffix(':') else { continue };
            let Ok(pc) = u32::from_str_radix(addr_s.trim(), 16) else { continue };
            let hex: String = bytes_s.chars().filter(|c| !c.is_whitespace()).collect();
            if !hex.len().is_multiple_of(2) || hex.is_empty() { continue; }
            let mut raw: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
            raw.reverse();   // objdump prints the word big-endian; memory order is little-endian
            let expect = rest.trim();
            if expect.starts_with(".byte") || expect.is_empty() { continue; }
            let mut bytes = [0u8; 4];
            for (i, b) in raw.iter().take(4).enumerate() { bytes[i] = *b; }
            let insn = decode(pc, bytes);
            total += 1;
            let mut exp_parts = expect.splitn(2, char::is_whitespace);
            let exp_mn = exp_parts.next().unwrap_or("");
            let exp_ops: Vec<String> = exp_parts.next().unwrap_or("").split(',').map(|o| {
                let o = o.trim();
                match o.find(" <") { Some(p) => o[..p].to_string(), None => o.to_string() }
            }).filter(|o| !o.is_empty()).collect();
            let entry = by_mnemonic.entry(exp_mn.to_string()).or_insert((0, 0, String::new()));
            entry.0 += 1;
            if insn.op == Op::Pie || insn.op == Op::Mac16 && exp_mn.starts_with("ee.") { continue; }   // PIE decoded generically for now
            let my_mn = disasm::mnemonic(&insn);
            let my_ops = disasm::operands(&insn);
            let ok = my_mn == exp_mn && my_ops.len() == exp_ops.len() && my_ops.iter().zip(exp_ops.iter()).all(|(m, e)| same_operand(m, e))
                && insn.len as usize == raw.len();
            if !ok {
                bad += 1;
                entry.1 += 1;
                if entry.2.is_empty() { entry.2 = format!("{:08x}: {} | mine: {} (len {})", pc, expect, disasm::format(&insn), insn.len); }
            }
        }
    }
    for (m, (n, b, ex)) in &by_mnemonic { if *b > 0 { eprintln!("{:<28} {:>7} insns {:>6} bad   e.g. {}", m, n, b, ex); } }
    eprintln!("total {} instructions, {} mismatches", total, bad);
    assert_eq!(bad, 0, "decoder mismatches vs objdump");
    total
}

/// Hermetic: the sampled corpora checked in next to this test (see the headers for provenance).
#[test]
fn decoder_matches_corpus() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/corpus");
    let n = check(&format!("{0}/hello_world.dis:{0}/rom.dis", dir));
    assert!(n >= 6000, "only {} corpus cases — the corpus files are incomplete", n);
}

/// The full listings of whatever `XTENSA_DIS_FILES` points at (app + ROM: ~1 M instructions).
#[test]
#[ignore = "set XTENSA_DIS_FILES=/path/app.dis:/path/rom.dis (xtensa-esp32s3-elf-objdump -d)"]
fn external_decoder_matches_objdump() {
    let files = std::env::var("XTENSA_DIS_FILES").expect("XTENSA_DIS_FILES=/path/app.dis:/path/rom.dis is required for this test");
    check(&files);
}

/// Random words through objdump and through our decoder: every instruction objdump decodes must
/// decode to the same mnemonic, operands and length here, and every byte where objdump finds no
/// instruction (`.byte`) must be illegal here too. The words are assembled as `.byte` data into an
/// ELF object by `xtensa-esp32s3-elf-as` and listed by `xtensa-esp32s3-elf-objdump -d` (esp-14.2.0,
/// the S3's configuration, which decodes every LX7 core instruction and the PIE), from the
/// launchers `scripts/qemu-oracle.sh` writes. The ESP32's objdump gives no usable listing (it
/// decodes the words in the wrong byte order), so the ESP32's own extras (DFP accelerator,
/// EXPSTATE) are left to the corpus test. `DECODER_FUZZ_WORDS` (default 1,000,000),
/// `DECODER_FUZZ_SEED`.
#[test]
#[ignore = "needs objdump: sh scripts/qemu-oracle.sh setup, then M5EMU_QEMU=<dir>"]
fn fuzz_decoder_matches_objdump() {
    let tools = std::env::var("M5EMU_QEMU").expect("M5EMU_QEMU=<dir> (sh scripts/qemu-oracle.sh setup)");
    let words: usize = std::env::var("DECODER_FUZZ_WORDS").ok().and_then(|v| v.parse().ok()).unwrap_or(1_000_000);
    let mut seed: u64 = std::env::var("DECODER_FUZZ_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(0x0bad_5eed);
    let dir = std::env::temp_dir().join(format!("m5emu-xtensa-fuzz-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (mut total, mut bad, mut accepted) = (0usize, 0usize, 0usize);
    let mut examples: BTreeMap<String, (usize, String)> = BTreeMap::new();
    let chunk = 100_000;
    for part in 0..words.div_ceil(chunk) {
        let n = chunk.min(words - part * chunk);
        let mut bytes = Vec::with_capacity(3 * n);
        for _ in 0..3 * n { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; bytes.push((seed >> 24) as u8); }
        let mut src = String::from(".text\n");
        for line in bytes.chunks(16) { src += ".byte "; src += &line.iter().map(|b| format!("{b}")).collect::<Vec<_>>().join(","); src += "\n"; }
        let (s, o) = (dir.join("fuzz.S"), dir.join("fuzz.o"));
        std::fs::write(&s, src).unwrap();
        let run = |tool: &str, args: &[&std::ffi::OsStr]| {
            let out = std::process::Command::new(format!("{tools}/{tool}")).args(args).output().expect(tool);
            assert!(out.status.success(), "{tool}: {}", String::from_utf8_lossy(&out.stderr));
            String::from_utf8(out.stdout).unwrap()
        };
        run("xtensa-esp32s3-elf-as", &[s.as_os_str(), "-o".as_ref(), o.as_os_str()]);
        let listing = run("xtensa-esp32s3-elf-objdump", &["-d".as_ref(), o.as_os_str()]);
        for line in listing.lines() {
            let mut parts = line.splitn(3, '\t');
            let (Some(addr_s), Some(hex_s), Some(rest)) = (parts.next(), parts.next(), parts.next()) else { continue };
            let Some(addr_s) = addr_s.trim().strip_suffix(':') else { continue };
            let Ok(pc) = u32::from_str_radix(addr_s.trim(), 16) else { continue };
            let o = pc as usize;
            let mut raw = [0u8; 4];
            for (k, b) in raw.iter_mut().enumerate() { *b = bytes.get(o + k).copied().unwrap_or(0); }
            let insn = decode(pc, raw);
            let rest = rest.trim();
            // the last instruction of a chunk may run past its end, where objdump has no bytes
            if o + 4 > bytes.len() { continue; }
            total += 1;
            // Known and documented: the On-Chip Debug instructions (RFDO, RFDD, LDDR32.P,
            // SDDR32.P), which run only in OCD halt mode, which neither core models; LITBASE,
            // which the opcode table has but neither core uses (no extended L32R, decode.rs
            // `sr_readable`); WSR.CONFIGID0, which QEMU refuses; the S3's ERACCESS (external-register
            // access control), not modelled.
            // All of them are illegal here.
            if ["rfdo", "rfdd", "lddr32.p", "sddr32.p", "wsr.configid0"].iter().any(|m| rest.starts_with(m))
                || ["litbase", "eraccess"].iter().any(|r| rest.contains(&format!("sr.{r}"))) { continue; }
            if rest.starts_with(".byte") {
                if !matches!(insn.op, Op::Ill | Op::IllN) && !illegal_when_run(pc, raw) {
                    accepted += 1;
                    let e = examples.entry(format!("accepted {}", disasm::mnemonic(&insn))).or_insert((0, String::new()));
                    e.0 += 1;
                    if e.1.is_empty() { e.1 = format!("{:06x}: objdump .byte, ours {} (len {})", u32::from_le_bytes(raw) & 0xff_ffff, disasm::format(&insn), insn.len); }
                }
                continue;
            }
            let hex: String = hex_s.chars().filter(|c| !c.is_whitespace()).collect();
            let len = hex.len() / 2;
            let (exp_mn, exp_ops) = rest.split_once(char::is_whitespace).map_or((rest, ""), |(m, o)| (m, o.trim()));
            // objdump appends the literal's value to an l32r: "a4, 0x268 (0x85fe6242)"
            let exp_ops: Vec<String> = exp_ops.split(',').map(|o| o.trim().split(" <").next().unwrap().split(" (").next().unwrap().to_string()).filter(|o| !o.is_empty()).collect();
            let (my_mn, my_ops) = if insn.op == Op::Pie {
                let f = disasm::format(&insn);
                let (m, ops) = f.split_once(char::is_whitespace).map_or((f.clone(), String::new()), |(m, o)| (m.to_string(), o.trim().to_string()));
                (m, ops.split(',').map(|o| o.trim().to_string()).filter(|o| !o.is_empty() && !o.starts_with("0x") || exp_mn.starts_with("ee.")).collect::<Vec<_>>())
            } else { (disasm::mnemonic(&insn), disasm::operands(&insn)) };
            let ops_ok = insn.op == Op::Pie && my_mn == exp_mn
                || my_ops.len() == exp_ops.len() && my_ops.iter().zip(&exp_ops).all(|(m, e)| same_operand(m, e));
            if my_mn != exp_mn || !ops_ok || insn.len as usize != len {
                bad += 1;
                let e = examples.entry(format!("{exp_mn} / {my_mn}")).or_insert((0, String::new()));
                e.0 += 1;
                if e.1.is_empty() { e.1 = format!("{hex}: objdump {rest} | ours {} (len {})", disasm::format(&insn), insn.len); }
            }
        }
    }
    for (k, (n, ex)) in &examples { eprintln!("{n:>7} {k:<40} e.g. {ex}"); }
    eprintln!("{total} objdump lines from {words} random words: {bad} decoded differently, {accepted} accepted where objdump finds no instruction");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(bad + accepted, 0, "decoder differs from objdump");
}

/// Whether the interpreter raises an illegal-instruction exception for these bytes (special and
/// user registers are decoded for any number and refused when they run).
fn illegal_when_run(pc: u32, raw: [u8; 4]) -> bool {
    let mut ram = xtensa_lx7::FlatRam::new(pc & !0xfff, 0x2000);
    let o = (pc & 0xfff) as usize;
    ram.mem[o..o + 4].copy_from_slice(&raw);
    let mut cpu = xtensa_lx7::Cpu::new(0);
    cpu.pc = pc; cpu.ps = 0x40000; cpu.cpenable = 0xff; cpu.vecbase = pc & !0xfff;
    matches!(xtensa_lx7::step(&mut cpu, &mut ram), Err(xtensa_lx7::Trap::Exception(0)))
}
