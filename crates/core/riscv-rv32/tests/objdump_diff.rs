//! Differential decoder test: every instruction in objdump's disassembly of the C3 and C6 mask
//! ROMs and of real firmware for each must decode to the same mnemonic and operands.
//! The checked-in corpus (`tests/corpus/*.dis`, sampled from a real app and the mask ROM) runs
//! every time; `RISCV_DIS_FILES=/path/rom.dis:/path/app.dis` runs the ignored full-size test.
use std::collections::BTreeMap;
use riscv_rv32::decode::decode;
use riscv_rv32::disasm;

fn norm_num(t: &str) -> Option<i64> {
    let t = t.trim();
    if let Some(h) = t.strip_prefix("0x") { return i64::from_str_radix(h, 16).ok(); }
    if let Some(h) = t.strip_prefix("-0x") { return i64::from_str_radix(h, 16).ok().map(|v| -v); }
    if let Ok(v) = t.parse::<i64>() { return Some(v); }
    i64::from_str_radix(t, 16).ok()
}

fn same_operand(mine: &str, theirs: &str) -> bool {
    if mine == theirs { return true; }
    // objdump writes a branch target as 0x... where it has no symbol; ours is bare hex
    if let Some(h) = theirs.strip_prefix("0x") { if h == mine { return true; } }
    match (norm_num(mine), norm_num(theirs)) {
        (Some(a), Some(b)) => a == b || (a as u32) == (b as u32),
        _ => false,
    }
}

/// Every instruction in the listings must decode to objdump's mnemonic and operands. Returns the case count.
fn check(files: &str) -> usize {
    let (mut total, mut bad) = (0usize, 0usize);
    let mut by_mnemonic: BTreeMap<String, (usize, usize, String)> = BTreeMap::new();
    for file in files.split(':') {
        let text = std::fs::read_to_string(file).unwrap_or_else(|e| panic!("{}: {}", file, e));
        for line in text.lines() {
            // "40000000:\t0000006f          \tj\t40000000 <_start>"
            let l = line.trim_start();
            let Some((addr_s, rest)) = l.split_once(":\t") else { continue };
            let Ok(addr) = u32::from_str_radix(addr_s.trim(), 16) else { continue };
            let Some((hex, text)) = rest.split_once('\t') else { continue };
            let hex = hex.trim();
            if hex.is_empty() || !hex.chars().all(|c| c.is_ascii_hexdigit()) { continue; }
            let Ok(word) = u32::from_str_radix(hex, 16) else { continue };
            let len = hex.len() / 2;
            if len != 2 && len != 4 { continue; }
            // objdump appends " <sym+0x..>" and "# 0x.. <sym>" comments — not part of the operands
            let mut t = text.trim();
            if let Some(p) = t.find(" <") { t = &t[..p]; }
            if let Some(p) = t.find(" #") { t = &t[..p]; }
            if let Some(p) = t.find("  ") { t = &t[..p]; }
            let theirs = t.trim();
            if theirs.is_empty() || theirs.starts_with('.') { continue; }

            let mut bytes = [0u8; 4];
            for (i, byte) in bytes.iter_mut().enumerate().take(len) { *byte = ((word >> (8 * i)) & 0xff) as u8; }
            let insn = decode(addr, bytes);
            // RISCV_PIE=2p1, 2p2 or 3p0 names the PIE table the listing was made with
            let pie = match std::env::var("RISCV_PIE").as_deref() { Ok("2p1") => Some(riscv_rv32::pie::PieVersion::V2p1), Ok("2p2") => Some(riscv_rv32::pie::PieVersion::V2p2), Ok("3p0") => Some(riscv_rv32::pie::PieVersion::V3p0), _ => None };
            let mine = match (insn.op, pie) {
                (riscv_rv32::Op::Pie, Some(v)) => riscv_rv32::pie::lookup(v, insn.raw).map_or("unimp".to_string(), |op| riscv_rv32::pie::format(op, insn.raw)),
                _ => disasm::format(&insn),
            };
            total += 1;

            let (tm, to) = theirs.split_once(char::is_whitespace).unwrap_or((theirs, ""));
            let (mm, mo) = mine.split_once('\t').unwrap_or((mine.as_str(), ""));
            let ok = tm == mm
                && insn.len as usize == len
                && to.split(',').zip(mo.split(',')).all(|(a, b)| same_operand(b.trim(), a.trim()))
                && to.split(',').count() == mo.split(',').count();
            let e = by_mnemonic.entry(tm.to_string()).or_insert((0, 0, String::new()));
            e.0 += 1;
            if !ok {
                bad += 1;
                e.1 += 1;
                if e.2.is_empty() { e.2 = format!("{:08x} {:>8}  objdump={:?}  ours={:?}", addr, hex, theirs, mine); }
            }
        }
    }
    assert!(total > 1000, "only {} instructions parsed — is the .dis file right?", total);
    if bad > 0 {
        let mut worst: Vec<_> = by_mnemonic.iter().filter(|(_, v)| v.1 > 0).collect();
        worst.sort_by_key(|(_, v)| std::cmp::Reverse(v.1));
        let mut msg = format!("{}/{} instructions mismatched\n", bad, total);
        for (m, (n, b, ex)) in worst.iter().take(15) {
            msg.push_str(&format!("  {:<12} {:>6}/{:<6}  {}\n", m, b, n, ex));
        }
        panic!("{}", msg);
    }
    eprintln!("decoder: {} instructions, 0 mismatches", total);
    total
}

/// Hermetic: the sampled corpora checked in next to this test (see the headers for provenance).
#[test]
fn decoder_matches_corpus() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/corpus");
    let n = check(&format!("{0}/rom.dis:{0}/hello_world.dis:{0}/c6-rom.dis:{0}/c6-hello_world.dis", dir));
    assert!(n >= 14000, "only {} corpus cases — the corpus files are incomplete", n);
}

/// The full listings of whatever `RISCV_DIS_FILES` points at.
#[test]
#[ignore = "set RISCV_DIS_FILES=/path/rom.dis:/path/app.dis (riscv32-esp-elf-objdump -d)"]
fn external_decoder_matches_objdump() {
    let files = std::env::var("RISCV_DIS_FILES").expect("RISCV_DIS_FILES=/path/rom.dis:/path/app.dis is required for this test");
    check(&files);
}

/// Random instruction words, 32-bit and compressed, through objdump and through our decoder:
/// every instruction objdump decodes must decode the same here (`check`), and every word it
/// prints as `.insn`/`unimp` must be illegal here. The words are written as `.insn` directives,
/// assembled by `riscv32-esp-elf-as -march=rv32imafc_zicsr_zifencei_zca_zcb_zcmp_zcf_zba_zbb_zbs`
/// (the P4's extensions; binutils 2.43 of esp-14.2.0 has no Zcmt and no cm.mva01s/cm.mvsa01, so
/// they are left out of the second check, as is the PIE, a separate opcode table) and listed by `riscv32-esp-elf-objdump -d`, from the launchers
/// `scripts/qemu-oracle.sh` writes. `DECODER_FUZZ_WORDS` (default 1,000,000), `DECODER_FUZZ_SEED`.
#[test]
#[ignore = "needs objdump: sh scripts/qemu-oracle.sh setup, then M5EMU_QEMU=<dir>"]
fn fuzz_decoder_matches_objdump() {
    let tools = std::env::var("M5EMU_QEMU").expect("M5EMU_QEMU=<dir> (sh scripts/qemu-oracle.sh setup)");
    let words: usize = std::env::var("DECODER_FUZZ_WORDS").ok().and_then(|v| v.parse().ok()).unwrap_or(1_000_000);
    let mut seed: u64 = std::env::var("DECODER_FUZZ_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(0x0bad_5eed);
    let dir = std::env::temp_dir().join(format!("m5emu-riscv-fuzz-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (mut total, mut accepted) = (0usize, 0usize);
    let mut examples: BTreeMap<String, (usize, String)> = BTreeMap::new();
    let chunk = 100_000;
    for part in 0..words.div_ceil(chunk) {
        let n = chunk.min(words - part * chunk);
        let mut src = String::from(".text\n");
        for _ in 0..n {
            seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17;
            let w = (seed >> 16) as u32;
            if w & 3 == 3 { src += &format!(".insn 4, {w:#x}\n"); } else { src += &format!(".insn 2, {:#x}\n", w & 0xffff); }
        }
        let (s, o, d) = (dir.join("fuzz.S"), dir.join("fuzz.o"), dir.join("fuzz.dis"));
        std::fs::write(&s, src).unwrap();
        let run = |tool: &str, args: &[&std::ffi::OsStr]| {
            let out = std::process::Command::new(format!("{tools}/{tool}")).args(args).output().expect(tool);
            assert!(out.status.success(), "{tool}: {}", String::from_utf8_lossy(&out.stderr));
            String::from_utf8(out.stdout).unwrap()
        };
        run("riscv32-esp-elf-as", &["-march=rv32imafc_zicsr_zifencei_zca_zcb_zcmp_zcf_zba_zbb_zbs".as_ref(), s.as_os_str(), "-o".as_ref(), o.as_os_str()]);
        let listing = run("riscv32-esp-elf-objdump", &["-d".as_ref(), o.as_os_str()]);
        // objdump's own laxness, left out: the RV64 compressed shifts (shamt[5] = 1, reserved on
        // RV32: Unprivileged ISA 20191213 § 16.5) and cm.* with rlist 0..=3 (reserved: Zc 1.0.4)
        let kept: String = listing.lines().filter(|l| {
            let Some((_, rest)) = l.trim_start().split_once(":\t") else { return true };
            let Some((hex, text)) = rest.split_once('\t') else { return true };
            let hex = hex.trim();
            let Ok(w) = u32::from_str_radix(hex, 16) else { return true };
            let shift = ["slli\t", "srli\t", "srai\t", "c.slli\t", "c.srli\t", "c.srai\t", "bclri\t", "bseti\t", "binvi\t", "bexti\t", "rori\t"].iter().any(|m| text.starts_with(m));
            let rv64_shift = shift && if hex.len() == 4 { w & 1 << 12 != 0 } else { w & 1 << 25 != 0 };
            let reserved_rlist = text.starts_with("cm.p") && (w >> 4) & 0xf < 4;
            // c.addi16sp with no immediate is reserved (§ 16.5); objdump prints addi sp,sp,0
            let addi16sp0 = hex.len() == 4 && w & 0xef83 == 0x6101;
            // CSRs this disassembler prints by number (the decoding is the same)
            let csr = text.starts_with("csr") && {
                let n = if hex.len() == 8 { w >> 20 } else { 0 };
                text.contains(&format!("{n:#x}")) || disasm::format(&decode(0, w.to_le_bytes())).contains(&format!("{n:#x}"))
            };
            // supervisor and hypervisor instructions: these cores have machine mode (and the C6
            // user mode) only, so they are illegal here
            let smode = ["sfence.", "sret", "hfence.", "hinval.", "sinval.", "hlv", "hsv", "wrs."].iter().any(|m| text.starts_with(m));
            !(rv64_shift || reserved_rlist || addi16sp0 || csr || smode)
        }).map(|l| format!("{l}\n")).collect();
        std::fs::write(&d, &kept).unwrap();
        total += check(d.to_str().unwrap());
        // the words objdump does not decode
        for line in listing.lines() {
            let l = line.trim_start();
            let Some((addr_s, rest)) = l.split_once(":\t") else { continue };
            let Ok(addr) = u32::from_str_radix(addr_s.trim(), 16) else { continue };
            let Some((hex, text)) = rest.split_once('\t') else { continue };
            let text = text.trim();
            if !(text.starts_with(".insn") || text == "unimp") { continue; }
            let Ok(word) = u32::from_str_radix(hex.trim(), 16) else { continue };
            let insn = decode(addr, word.to_le_bytes());
            // binutils 2.43 has neither Zcmt nor cm.mva01s/cm.mvsa01; the PIE and the hardware
            // loops are decoded here for any core and refused when they run on one without them
            // (exec.rs); FENCE and FENCE.I with non-zero unused fields are what base
            // implementations "shall ignore" (Unprivileged ISA 20191213 § 2.7, § 3.1), which
            // objdump refuses
            use riscv_rv32::Op::*;
            if matches!(insn.op, Illegal | CmJt | CmJalt | CmMva01s | CmMvsa01 | Pie | LpStarti | LpEndi | LpCount | LpCounti | LpSetup | LpSetupi | Fence | FenceI) { continue; }
            accepted += 1;
            let e = examples.entry(disasm::format(&insn).split_whitespace().next().unwrap_or("").to_string()).or_insert((0, String::new()));
            e.0 += 1;
            if e.1.is_empty() { e.1 = format!("{word:08x}: objdump {text} | ours {}", disasm::format(&insn)); }
        }
    }
    for (k, (n, ex)) in &examples { eprintln!("{n:>7} accepted {k:<20} e.g. {ex}"); }
    eprintln!("{total} instructions from {words} random words decoded as objdump does; {accepted} accepted where objdump finds no instruction");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(accepted, 0, "decoder accepts what objdump does not");
}

/// The hardware loops as `riscv32-esp-elf-as` (esp-15.2.0_20251204, `-march=..._xesploop`) encodes
/// them; the binutils the other tests use have none. Words at their addresses, with the loop, the
/// register or count, and the address the assembler was given.
#[test]
fn hardware_loops_decode_as_assembled() {
    use riscv_rv32::Op::*;
    let cases = [
        (0x00u32, 0x0680002bu32, LpStarti, 0u8, 0u32, 0xd0u32), (0x04, 0x726000ab, LpStarti, 1, 0, 0xe50),
        (0x08, 0x0640102b, LpEndi, 0, 0, 0xd0), (0x0c, 0x722010ab, LpEndi, 1, 0, 0xe50),
        (0x10, 0x0005202b, LpCount, 0, 10, 0), (0x14, 0x000fa0ab, LpCount, 1, 31, 0),
        (0x18, 0x0010302b, LpCounti, 0, 1, 0), (0x1c, 0xfff030ab, LpCounti, 1, 4095, 0),
        (0x20, 0x0587c02b, LpSetup, 0, 15, 0xd0), (0x24, 0x716e40ab, LpSetup, 1, 28, 0xe50),
        (0x28, 0x064a522b, LpSetupi, 0, 100, 0xd0), (0x2c, 0xfff656ab, LpSetupi, 1, 4095, 0x1c4), (0x1c8, 0x00795cab, LpSetupi, 1, 7, 0x4ec),
    ];
    for (pc, word, op, id, operand, target) in cases {
        let i = riscv_rv32::decode(pc, word.to_le_bytes());
        assert_eq!((i.op, i.rd), (op, id), "{word:08x}");
        match op {
            LpCount => assert_eq!(u32::from(i.rs1), operand),
            LpCounti => assert_eq!(i.imm as u32, operand),
            _ => {
                assert_eq!(i.imm as u32, target, "{word:08x}");
                if op == LpSetup { assert_eq!(u32::from(i.rs1), operand); }
                if op == LpSetupi { assert_eq!(i.raw >> 20, operand); }
            }
        }
    }
}
