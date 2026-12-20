use emu_core::Core;
use xtensa_lx7::{state::sr, Bus, Cpu, FlatRam};
const BASE: u32 = 0x4037_0000;

fn setup(program: &[u8]) -> (Cpu, FlatRam) {
    let mut cpu = Cpu::new(0);
    cpu.pc = BASE;
    cpu.ps = 0;
    cpu.price_control = true;
    cpu.approximate_cpi = 3;
    cpu.cpenable = 9;
    cpu.scompare1 = 0; // Match zero-filled RAM: the conditional store must succeed.
    for i in 0..3 { cpu.write_sr(sr::CCOMPARE0 + i, u32::MAX); }
    cpu.set_ar(4, BASE + 0x180);   // data away from the code page and the bytes an instruction there could straddle into
    cpu.set_ar(5, 0x1234_5678);
    let mut ram = FlatRam::new(BASE, 4096);
    ram.mem[..program.len()].copy_from_slice(program);
    (cpu, ram)
}

#[test]
fn step_block_and_mixed_prefixes_share_prices() {
    // Load-use, FP scoreboard, control transfer and faulting execution.
    for (program, n, extra) in [
        (vec![0x52, 0xb4, 0, 0x30, 0x65, 0x80, 0x86, 0, 0], 3, 3),
        (vec![0x52, 0xe4, 0, 0x30, 0x65, 0x80, 0x86, 0, 0], 3, 3),
        (vec![0x50, 0x04, 0x09, 0x30, 0x65, 0x80, 0x86, 0, 0], 3, 3),
        (vec![0x20, 0x01, 0x0a, 0x20, 0x30, 0x0a, 0x86, 0, 0], 3, 5),
        (vec![0x44, 0x00, 0x83, 0x04, 0x30, 0xcd, 0x86, 0, 0], 3, 3),
        (vec![0x22, 0xa0, 1, 0, 0, 0], 2, 6),
    ] {
        let mut reference = None;
        for mode in 0..5 {
            let (mut cpu, mut ram) = setup(&program);
            cpu.blocks.jit_enabled = mode != 0;
            if mode < 2 {
                assert_eq!(cpu.run(&mut ram, n).0, n);
            } else {
                for index in 0..n {
                    if mode == 2 || (index % 2 == 0) == (mode == 3) {
                        let _ = xtensa_lx7::step(&mut cpu, &mut ram);
                    } else {
                        assert_eq!(cpu.run(&mut ram, 1).0, 1);
                    }
                }
            }
            assert_eq!(cpu.timing_extra, extra, "mode={mode}, program={program:x?}");
            let result = (cpu.pc, cpu.ccount, cpu.insn_count, cpu.timing_extra, cpu.get_ar(6), cpu.fr);
            if let Some(expected) = reference { assert_eq!(result, expected); } else { reference = Some(result); }
            assert_eq!(cpu.ccount, n * 3);
            if program[1] == 0xe4 { assert_eq!(ram.read32(BASE + 0x180).unwrap(), 0x1234_5678); }
        }
    }
}

#[test]
fn idle_and_fetch_fault_match_step() {
    for idle in [false, true] {
        let mut reference = None;
        for step in [false, true] {
            let (mut cpu, mut ram) = setup(&[]);
            cpu.waiting = idle;
            cpu.pc = BASE + 0x10000;
            let trap = if step { xtensa_lx7::step(&mut cpu, &mut ram).err() } else { cpu.run(&mut ram, 1).1 };
            let result = (cpu.pc, cpu.ccount, cpu.insn_count, cpu.timing_extra, trap);
            if let Some(expected) = reference { assert_eq!(result, expected); } else { reference = Some(result); }
            assert_eq!(cpu.timing_extra, if idle { 0 } else { 6 });
            assert_eq!(cpu.ccount, if idle { 3 } else { 0 });
        }
    }
}

#[test]
fn interrupt_entry_matches_step_without_retirement() {
    let mut reference = None;
    for step in [false, true] {
        let (mut cpu, mut ram) = setup(&[0x22, 0xa0, 1]);
        cpu.interrupt = 1;
        cpu.intenable = 1;
        let trap = if step { xtensa_lx7::step(&mut cpu, &mut ram).err() } else { cpu.run(&mut ram, 1).1 };
        assert!(matches!(trap, Some(xtensa_lx7::Trap::Interrupt(_))));
        assert_eq!((cpu.insn_count, cpu.ccount, cpu.timing_extra), (0, 0, 6));
        let result = (cpu.pc, trap);
        if let Some(expected) = reference { assert_eq!(result, expected); } else { reference = Some(result); }
    }
}

#[test]
fn fetch_requires_pricing_and_counts_instruction_end() {
    for enabled in [false, true] { for step in [false, true] {
        let base = 0x4200_0000;
        let mut ram = FlatRam::new(base, 4096);
        // A 3-byte instruction at offset 30 straddles two 32-byte lines.
        ram.mem[30..33].copy_from_slice(&[0x22, 0xa0, 1]);
        let (mut cpu, _) = setup(&[]);
        cpu.pc = base + 30;
        cpu.price_control = enabled;
        cpu.icache_fill = 5;
        if step { xtensa_lx7::step(&mut cpu, &mut ram).unwrap(); }
        else { assert_eq!(cpu.run(&mut ram, 1), (1, None)); }
        assert_eq!(cpu.timing_extra, if enabled { 10 } else { 0 });
        assert_eq!(cpu.icache_misses, if enabled { 2 } else { 0 });
    } }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn default_native_execution_keeps_jit_enabled() {
    let (mut cpu, mut ram) = setup(&[0x22, 0xa0, 1, 0x86, 0, 0]);
    cpu.price_control = false;
    assert_eq!(cpu.run(&mut ram, 2), (2, None));
    if xtensa_lx7::jit::DEFAULT_ON {
        assert_eq!(cpu.blocks.jit_instructions, 2);
    }
    assert_eq!(cpu.timing_extra, 0);
}

/// Compiled code fetches through the shared ICache exactly as the interpreter does: the same
/// misses, hits, memo and cycles, also when a second core sharing the cache evicts lines, bumps
/// its version and changes its geometry between dispatches, and when budgets cut blocks anywhere.
#[test]
fn compiled_fetch_pricing_matches_the_interpreter() {
    const CODE: u32 = 0x4200_0000;
    let mut ram = FlatRam::new(CODE, 0x4_0000);
    // `addi a2, a2, 1` × 100 then `j` back to the start; the 3-byte instructions straddle lines
    let program = |ram: &mut FlatRam, at: u32| {
        let o = (at - CODE) as usize;
        for k in 0..100 { ram.mem[o + 3 * k..o + 3 * k + 3].copy_from_slice(&[0x22, 0xc2, 0x01]); }
        let pc = at + 300;
        let offset = at.wrapping_sub(pc + 4) & 0x3_ffff;
        ram.mem[o + 300..o + 303].copy_from_slice(&(0x06 | offset << 6).to_le_bytes()[..3]);
    };
    // the main program and nine more 16 KiB apart: the same sets, more lines than ways
    for k in 0..10 { program(&mut ram, CODE + k * 0x4000); }
    let core = |jit: bool| {
        let mut c = Cpu::new(0);
        c.pc = CODE; c.ps = 0; c.price_control = true; c.icache_fill = 5;
        for i in 0..3 { c.write_sr(sr::CCOMPARE0 + i, u32::MAX); }
        c.set_jit(jit);
        c
    };
    let mut results = Vec::new();
    for jit in [true, false] {
        let (mut a, mut b) = (core(jit), core(false));
        b.fetch_cache = a.fetch_cache.clone();
        let mut rng = 0x1234_5678u32;
        let mut trace = Vec::new();
        for round in 0..400u32 {
            rng ^= rng << 13; rng ^= rng >> 17; rng ^= rng << 5;
            let (used, trap) = a.run(&mut ram, 1 + rng % 90);
            assert!(trap.is_none());
            trace.push((used, a.pc, a.timing_extra, a.icache_misses, a.fetch_memo.0, a.fetch_cache.stats()));
            // the other core runs one of the conflicting copies
            if round % 3 == 0 { b.pc = CODE + (1 + rng % 9) * 0x4000; let _ = b.run(&mut ram, 40); }
            if round % 97 == 50 { a.fetch_cache.configure(if round % 2 == 0 { 32 << 10 } else { 16 << 10 }, 8, 32); }
        }
        if jit && xtensa_lx7::jit::AVAILABLE && xtensa_lx7::jit::PRICES_FETCH { assert!(a.blocks.jit_instructions > 5_000, "ran compiled: {}", a.blocks.jit_instructions); }
        results.push(trace);
    }
    assert_eq!(results[0], results[1]);
}
