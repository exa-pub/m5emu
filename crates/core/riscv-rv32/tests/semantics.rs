//! Hermetic tests of the RV32IMC core on a flat RAM: arithmetic and memory through a loop,
//! `step` against `Core::run`, vectored interrupts through the C3's `mtvec` mode, `ecall`,
//! `ebreak`, `mret`. Programs assembled with `riscv32-esp-elf-as -march=rv32imc_zicsr`.
use emu_core::Core;
use riscv_rv32::state::csr;
use riscv_rv32::{decode, disasm, step, Cpu, FlatRam, Trap};

const BASE: u32 = 0x4038_0000;

/// objdump prints each RISC-V instruction as one little-endian word (or half-word) in hex.
fn asm(listing: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for g in listing.split_whitespace() { let w = u32::from_str_radix(g, 16).unwrap(); out.extend_from_slice(&w.to_le_bytes()[..g.len() / 2]); }
    out
}

fn machine(prog: &[u8], first: &str) -> (Cpu, FlatRam) {
    let mut ram = FlatRam::new(BASE, 64 * 1024);
    ram.mem[..prog.len()].copy_from_slice(prog);
    let mut cpu = Cpu::new(); cpu.pc = BASE;
    let mut b = [0u8; 4]; b.copy_from_slice(&ram.mem[..4]);
    assert_eq!(disasm::format(&decode(BASE, b)).replace('\t', " "), first, "the pasted program does not start with the expected instruction");
    (cpu, ram)
}

const MIX: &str = "40380537 10050513 4581 2bc00613 c10c 4114 059d 068a 00b6c733 00e51223 00455783 00f50423 00854803 98c2 fec591e3 006000ef a019 02a5 8082 a001";

#[test]
fn step_and_run_agree_and_the_loop_computes() {
    let (mut a, mut ra) = machine(&asm(MIX), "lui a0,0x40380");
    for _ in 0..1500 { step(&mut a, &mut ra).unwrap(); }
    let (mut b, mut rb) = machine(&asm(MIX), "lui a0,0x40380");
    let mut left = 1500;
    while left > 0 { let (used, t) = b.run(&mut rb, left); assert_eq!(t, None); left -= used; }
    assert_eq!(a.x, b.x); assert_eq!(a.pc, b.pc); assert_eq!(a.insn_count, b.insn_count); assert_eq!(a.retired_count, b.retired_count); assert_eq!(ra.mem[0x100..0x110], rb.mem[0x100..0x110]);
    assert_eq!(a.x[5], 9, "the call after the loop ran (t0 += 9)");
    assert_eq!(a.x[11], 700, "a1 counted 100 iterations of 7");
    assert_eq!(a.pc, BASE + asm(MIX).len() as u32 - 2, "parked on the final j");
}

/// A pending line the SoC hands over is taken through `mtvec` vectored mode at `base + 4*line`,
/// with mcause/mepc/mstatus as the handler expects; `mret` returns with MIE restored.
#[test]
fn vectored_interrupt_and_mret() {
    let (mut cpu, mut ram) = machine(&asm("403802b7 20028293 0012e293 30529073 4321 30431073 30046073 4501 0505 bffd"), "lui t0,0x40380");
    let handler = asm("342023f3 34102e73 0e11 341e1073 30200073");   // csrr t2,mcause; csrr t3,mepc; addi t3,t3,4; csrw mepc,t3; mret
    let vector = 0x200 + 4 * 3;
    ram.mem[vector..vector + handler.len()].copy_from_slice(&handler);
    for _ in 0..9 { step(&mut cpu, &mut ram).unwrap(); }
    assert!(cpu.mie_enabled());
    assert!(!cpu.irq_pending());
    cpu.set_irq(Some(3));
    assert!(cpu.irq_pending());
    let pc_before = cpu.pc;
    assert_eq!(step(&mut cpu, &mut ram), Err(Trap::Interrupt(3)));
    assert_eq!(cpu.pc, BASE + vector as u32);
    assert_eq!(cpu.mcause, 0x8000_0003); assert_eq!(cpu.mepc, pc_before);
    assert!(!cpu.mie_enabled(), "MIE cleared on entry");
    cpu.set_irq(None);                                     // the handler acknowledged the source
    for _ in 0..5 { step(&mut cpu, &mut ram).unwrap(); }   // ... mret
    assert_eq!(cpu.x[7], 0x8000_0003, "the handler read mcause");
    assert_eq!(cpu.pc, pc_before + 4);
    assert!(cpu.mie_enabled(), "MIE restored by mret");
    assert_eq!(cpu.read_csr(csr::MSTATUS) & (1 << 7), 1 << 7, "MPIE set");
}

#[test]
fn ecall_and_ebreak_trap() {
    let (mut cpu, mut ram) = machine(&asm("00000073 00100073"), "ecall");
    let mut mt = FlatRam::new(0, 16); let _ = &mut mt;
    cpu.write_csr(csr::MTVEC, BASE + 0x100);
    assert_eq!(step(&mut cpu, &mut ram), Err(Trap::Exception(11)));
    assert_eq!(cpu.mcause, 11); assert_eq!(cpu.mepc, BASE); assert_eq!(cpu.pc, BASE + 0x100);
    cpu.pc = BASE + 4;
    assert_eq!(step(&mut cpu, &mut ram), Err(Trap::Ebreak(BASE + 4)));
    assert_eq!(cpu.mcause, 3);
}

#[test]
fn compressed_and_full_lengths() {
    assert_eq!(Cpu::insn_len([0x21, 0x43, 0, 0]), 2);          // c.li
    assert_eq!(Cpu::insn_len([0xb7, 0x02, 0x38, 0x40]), 4);    // lui
}

/// RV32A (the C6 core): lr/sc with a matching and a stale reservation, the read-modify-write
/// AMOs including the signed/unsigned min-max pair, and the aq/rl suffixes in the disassembly.
/// Assembled with `-march=rv32imac_zicsr`.
const ATOMICS: &str = "40380537 10050513 4595 c10c 1005262f 061d 18c526af 18c5272f 478d 00f5282f 57fd a0f528af e0f522af 0eb5232f 00052383 64f52e2f a001";

#[test]
fn atomics_reserve_swap_and_combine() {
    let (mut cpu, mut ram) = machine(&asm(ATOMICS), "lui a0,0x40380");
    cpu.misa = riscv_rv32::state::MISA_RV32IMAC;
    for _ in 0..16 { step(&mut cpu, &mut ram).unwrap(); }
    let word = |ram: &FlatRam| u32::from_le_bytes(ram.mem[0x100..0x104].try_into().unwrap());
    assert_eq!(cpu.x[12], 12, "lr.w read the stored 5, then +7");
    assert_eq!(cpu.x[13], 0, "sc.w with a live reservation succeeds");
    assert_eq!(cpu.x[14], 1, "a second sc.w finds no reservation and fails");
    assert_eq!(cpu.x[16], 12, "amoadd.w returns the old value");
    assert_eq!(cpu.x[17], 15, "amomax.w keeps 15 over -1");
    assert_eq!(cpu.x[5], 15, "amomaxu.w returns the old 15");
    assert_eq!(cpu.x[6], 0xffff_ffff, "amomaxu.w stored 0xffffffff, which amoswap.w read back");
    assert_eq!(cpu.x[7], 5, "the swap stored a1 = 5");
    assert_eq!(cpu.x[28], 5, "amoand.w returns the old value");
    assert_eq!(word(&ram), 5, "5 & -1 = 5 stays in memory");
    assert_eq!(cpu.pc, BASE + asm(ATOMICS).len() as u32 - 2, "parked on the final j");
    let d = |w: u32| disasm::format(&decode(0, w.to_le_bytes())).replace('\t', " ");
    assert_eq!(d(0x0eb5232f), "amoswap.w.aqrl t1,a1,(a0)");
    assert_eq!(d(0x64f52e2f), "amoand.w.aq t3,a5,(a0)");
    assert_eq!(d(0x1005262f), "lr.w a2,(a0)");
    assert_eq!(d(0x18c526af), "sc.w a3,a2,(a0)");
    assert_eq!(riscv_rv32::Cpu::new().read_csr(csr::MISA), 0x4000_1104, "the default (C3) core reports RV32IMC");
    let mut c3 = riscv_rv32::Cpu::new();
    c3.pc = BASE + 12;
    c3.x[10] = BASE + 0x100;
    step(&mut c3, &mut ram).ok();
    assert_eq!((c3.mcause, c3.mepc), (2, BASE + 12), "and refuses lr.w (no A extension)");
    assert_eq!(riscv_rv32::Cpu::new_rv32imac().read_csr(csr::MISA), 0x4000_1105, "the C6 core reports RV32IMAC");
}

/// The C5's CLIC: an interrupt arrives with a level and hardware vectoring (`clic_irq`). It is
/// taken only above `mintthresh` and the current level, enters through the word at
/// `mtvt + 4 * id`, raises `mintstatus.mil` to its level and saves the old one in `mcause.mpil`,
/// which `mret` restores. (riscv32-esp-elf-as: `addi a0,a0,1; j loop` at 0, the handler
/// `csrr t2,mcause; csrr t3,0xfb1; csrr t4,0x347; mret` at 0x200.)
#[test]
fn clic_levels_vectors_and_mret() {
    use riscv_rv32::state::clic_irq;
    let mut prog = asm("0505 bffd");
    prog.resize(0x200, 0);
    prog.extend(asm("342023f3 fb102e73 34702ef3 30200073"));
    let (mut cpu, mut ram) = machine(&prog, "addi a0,a0,1");
    cpu.clic = true;
    cpu.mtvec = BASE | 3;                                          // CLIC mode
    cpu.write_csr(csr::MTVT, BASE + 0x100);
    ram.mem[0x100 + 4 * 20..0x100 + 4 * 21].copy_from_slice(&(BASE + 0x200).to_le_bytes());
    cpu.mstatus |= 1 << 3;
    cpu.write_csr(csr::MINTTHRESH, 0x5f);                          // NLBITS 3: level 2 and below masked
    cpu.set_irq(Some(clic_irq(20, 0x5f, true)));
    assert!(!cpu.irq_pending(), "a level at the threshold is masked");
    step(&mut cpu, &mut ram).unwrap();
    cpu.set_irq(Some(clic_irq(20, 0x7f, true)));
    assert!(cpu.irq_pending());
    let pc_before = cpu.pc;
    assert_eq!(step(&mut cpu, &mut ram), Err(Trap::Interrupt(20)));
    assert_eq!(cpu.pc, BASE + 0x200, "entered through mtvt[20]");
    assert_eq!(cpu.read_csr(csr::MINTSTATUS) >> 24, 0x7f);
    cpu.set_irq(Some(clic_irq(21, 0x7f, true)));
    assert!(!cpu.irq_pending(), "an equal level does not preempt");
    cpu.set_irq(None);
    for _ in 0..4 { step(&mut cpu, &mut ram).unwrap(); }
    assert_eq!(cpu.x[7], 0x8000_0014 | 3 << 28 | 1 << 27, "mcause: interrupt 20, mpp M, mpie, mpil 0");
    assert_eq!(cpu.x[28], 0x7f << 24, "mintstatus.mil while handling");
    assert_eq!(cpu.x[29], 0x5f, "mintthresh");
    assert_eq!(cpu.pc, pc_before, "mret returns to the interrupted instruction");
    assert_eq!(cpu.read_csr(csr::MINTSTATUS), 0, "mret restored the level from mpil");
    assert!(cpu.mie_enabled());
}

/// In CLIC mode an exception enters at the 64-byte aligned `mtvec` base, and a non-vectored
/// interrupt (shv clear) too; writing `mcause` sets mpil, mpp and mpie.
#[test]
fn clic_non_vectored_entry_and_mcause_fields() {
    use riscv_rv32::state::clic_irq;
    let (mut cpu, mut ram) = machine(&asm("0505 bffd"), "addi a0,a0,1");
    cpu.clic = true;
    cpu.mtvec = (BASE + 0x40) | 3;
    cpu.mstatus |= 1 << 3;
    cpu.set_irq(Some(clic_irq(17, 0x3f, false)));
    assert_eq!(step(&mut cpu, &mut ram), Err(Trap::Interrupt(17)));
    assert_eq!(cpu.pc, BASE + 0x40);
    cpu.write_csr(csr::MCAUSE, 0x8000_0011 | 0x20 << 16 | 1 << 27);
    assert_eq!(cpu.mpil, 0x20);
    assert_eq!(cpu.mstatus & (1 << 7), 1 << 7);
    assert_eq!(cpu.mstatus & (3 << 11), 0, "mpp follows mcause");
    assert_eq!(cpu.read_csr(csr::MCAUSE), 0x8000_0011 | 0x20 << 16 | 1 << 27);
}

/// With a CLIC `mtvec.mode` is wired to 3, whatever is written: esptool's stub writes a bare address
/// and its exceptions and interrupts still go the CLIC's way. Without one the mode is kept.
#[test]
fn clic_mtvec_mode_is_hardwired() {
    let (mut cpu, _) = machine(&asm("0505"), "addi a0,a0,1");
    cpu.write_csr(csr::MTVEC, BASE + 0x40);
    assert_eq!(cpu.read_csr(csr::MTVEC), BASE + 0x40);
    cpu.clic = true;
    cpu.write_csr(csr::MTVEC, BASE + 0x40);
    assert_eq!(cpu.read_csr(csr::MTVEC), (BASE + 0x40) | 3);
}

/// `rdcycle` and `rdinstret` read the machine counters (Zicntr), as `esp_random` needs on the C5.
#[test]
fn unprivileged_counters_shadow_the_machine_ones() {
    let (mut cpu, mut ram) = machine(&asm("c00027f3 c0202873"), "rdcycle a5");
    step(&mut cpu, &mut ram).unwrap();
    step(&mut cpu, &mut ram).unwrap();
    assert_eq!(cpu.x[15], 1, "one cycle had passed before the first read");
    assert_eq!(cpu.x[16], 1, "one instruction had retired before the second read");
}

/// The P4's F extension: compressed loads and stores, a fused multiply-add, a conversion with a
/// static rounding mode, and the trap while `mstatus.FS` is off that FreeRTOS uses to switch FPU
/// context lazily. (riscv32-esp-elf-as -march=rv32imafc_zcb_zcmp.)
#[test]
fn single_precision_needs_fs_and_computes() {
    let prog = asm("6108 614c 50b57643 c00615d3 e510 e0060653 a0a526d3 5805f6d3");
    let (mut cpu, mut ram) = machine(&prog, "flw fa0,0(a0)");
    cpu.misa = riscv_rv32::state::MISA_RV32IMAFC;
    cpu.mtvec = BASE + 0x400;
    cpu.x[10] = BASE + 0x200;
    ram.mem[0x200..0x204].copy_from_slice(&1.5f32.to_bits().to_le_bytes());
    ram.mem[0x204..0x208].copy_from_slice(&4.0f32.to_bits().to_le_bytes());
    assert_eq!(step(&mut cpu, &mut ram), Err(Trap::Exception(2)), "FS off: illegal");
    cpu.pc = BASE;
    cpu.mstatus |= 1 << 13;                                           // FS initial
    for _ in 0..8 { step(&mut cpu, &mut ram).unwrap(); }
    assert_eq!(f32::from_bits(cpu.f[12]), 7.5, "fmadd.s: 1.5 × 4 + 1.5");
    assert_eq!(cpu.x[11], 7, "fcvt.w.s rtz");
    assert_eq!(&ram.mem[0x208..0x20c], &7.5f32.to_bits().to_le_bytes());
    assert_eq!(cpu.x[12], 7.5f32.to_bits());
    assert_eq!(cpu.x[13], 1, "feq.s");
    assert_eq!(f32::from_bits(cpu.f[13]), 2.0, "fsqrt.s");
    assert_eq!(cpu.read_csr(csr::MSTATUS) & (3 << 13 | 1 << 31), 3 << 13 | 1 << 31, "FS dirty, SD set");
    assert_eq!(cpu.read_csr(csr::FFLAGS), 0x01, "rtz conversion of 7.5 is inexact");
}

/// Zcmp: cm.push stores ra, s0, s1 below sp and drops it by 32; cm.popret restores them and returns.
#[test]
fn zcmp_push_and_popret_round_trip() {
    let (mut cpu, mut ram) = machine(&asm("441d 44a5 11100093 b866 4401 4481 be66"), "li s0,7");
    cpu.misa = riscv_rv32::state::MISA_RV32IMAFC;   // the P4's extensions: illegal on the C3 (Cpu::new)
    cpu.x[2] = BASE + 0x1000;
    for _ in 0..4 { step(&mut cpu, &mut ram).unwrap(); }
    assert_eq!(cpu.x[2], BASE + 0x1000 - 32);
    let word = |ram: &FlatRam, off: usize| u32::from_le_bytes(ram.mem[off..off + 4].try_into().unwrap());
    assert_eq!((word(&ram, 0x1000 - 4), word(&ram, 0x1000 - 8), word(&ram, 0x1000 - 12)), (9, 7, 0x111), "s1, s0, ra from the top down");
    for _ in 0..3 { step(&mut cpu, &mut ram).unwrap(); }
    assert_eq!((cpu.x[8], cpu.x[9], cpu.x[2], cpu.pc), (7, 9, BASE + 0x1000, 0x110), "returned to ra with bit 0 cleared");
}

/// Xesploop: `esp.lp.setupi 0,5,end` runs the two-instruction body five times.
#[test]
fn hardware_loop_repeats_its_body() {
    let (mut cpu, mut ram) = machine(&asm("4501 0051d02b 0505 0509 85aa"), "li a0,0");
    assert_eq!(cpu.step(&mut ram).kind, emu_core::StepKind::Retired);
    assert!(matches!(step(&mut cpu, &mut ram), Err(Trap::Exception(2))), "the unit is off");
    cpu.pc = BASE + 2;
    cpu.write_csr(csr::MHWLOOP_STATE, 1);
    for _ in 0..12 { step(&mut cpu, &mut ram).unwrap(); }
    assert_eq!(cpu.x[10], 15, "five iterations of +3");
    assert_eq!(cpu.x[11], 15);
    assert_eq!(cpu.read_csr(csr::MHWLOOP_STATE) & 3, 3, "dirty");
}

/// Zba/Zbb/Zbs on the P4 v3.
#[test]
fn bit_manipulation() {
    let (mut cpu, mut ram) = machine(&asm("20c5c533 60059693 6985d713 4835d793 40c5f833 60261893"), "sh2add a0,a1,a2");
    cpu.misa = riscv_rv32::state::MISA_RV32IMAFC;   // the P4's extensions: illegal on the C3 (Cpu::new)
    cpu.x[11] = 0x0012_3408; cpu.x[12] = 0xf0;
    for _ in 0..6 { step(&mut cpu, &mut ram).unwrap(); }
    assert_eq!(cpu.x[10], 0x0012_3408 * 4 + 0xf0);
    assert_eq!(cpu.x[13], 11, "clz");
    assert_eq!(cpu.x[14], 0x0834_1200, "rev8");
    assert_eq!(cpu.x[15], 1, "bexti bit 3");
    assert_eq!(cpu.x[16], 0x0012_3408 & !0xf0, "andn");
    assert_eq!(cpu.x[17], 4, "cpop");
}

/// Xesppie (xespv2p1), the TRM's operations for loads, a saturating add, a MAC into QACC, the
/// shift out of it, a store, a lane move, and the unaligned-load pair LD.128.USAR + SRC.Q.
/// (riscv32-esp-elf-as-xespv2p1.) The unit traps while CSR_PIE_STATE is off.
#[test]
fn pie_loads_adds_macs_and_unaligned_pairs() {
    let prog = asm("0201223b 0201263b 06a4065f 0000025b 06c7005f d801ac3b 82022a3b 8c8402df 0803323b 0203363b 942c035b 988003df");
    let mut ram = FlatRam::new(BASE, 64 * 1024);
    ram.mem[..prog.len()].copy_from_slice(&prog);
    let mut cpu = Cpu::new(); cpu.pc = BASE;
    cpu.pie = Some((riscv_rv32::pie::PieVersion::V2p1, Box::default()));
    assert_eq!(emu_core::Core::disasm(&cpu, BASE, [0x3b, 0x22, 0x01, 0x02]), "esp.vld.128.ip q0,a0,16", "the core's own table names it");
    cpu.mtvec = BASE + 0x800;
    for k in 0..8u16 {
        ram.mem[0x200 + 2 * k as usize..0x202 + 2 * k as usize].copy_from_slice(&(k + 1).to_le_bytes());
        ram.mem[0x210 + 2 * k as usize..0x212 + 2 * k as usize].copy_from_slice(&(10 * (k + 1)).to_le_bytes());
    }
    for k in 0..32u8 { ram.mem[0x400 + k as usize] = k; }
    cpu.x[10] = BASE + 0x200; cpu.x[11] = 0; cpu.x[12] = BASE + 0x300; cpu.x[14] = BASE + 0x404;
    assert_eq!(step(&mut cpu, &mut ram), Err(Trap::Exception(2)), "PIE off: illegal");
    cpu.pc = BASE;
    cpu.write_csr(csr::PIE_STATE, 1);
    for _ in 0..12 { step(&mut cpu, &mut ram).unwrap(); }
    let half = |off: usize| u16::from_le_bytes([ram.mem[off], ram.mem[off + 1]]);
    assert_eq!((0..8).map(|k| half(0x300 + 2 * k)).collect::<Vec<_>>(), vec![11, 22, 33, 44, 55, 66, 77, 88], "vadd.s16 stored by vst.128.ip");
    assert_eq!(cpu.x[13], 90 | 160 << 16, "srcmb.s16.qacc then movi.32.a lane 1: products 3×30 and 4×40");
    assert_eq!(cpu.x[15], u32::from_le_bytes([4, 5, 6, 7]), "src.q realigned the data at +4");
    assert_eq!((cpu.x[10], cpu.x[14]), (BASE + 0x220, BASE + 0x424), "pointers advanced by 16");
    assert_eq!(cpu.read_csr(csr::PIE_STATE), 3, "dirty after use");
}

/// An FP instruction with the FPU off names its reason in EXT_ILL (0x7F0), which ESP-IDF's trap
/// handler reads to enable the FPU lazily; SC fails when the other core changed the word since LR.
#[test]
fn ext_ill_names_the_fpu_and_sc_sees_the_other_core() {
    let prog = asm("6108 100625af 18e626af 100625af 18e626af");
    let mut ram = FlatRam::new(BASE, 64 * 1024);
    ram.mem[..prog.len()].copy_from_slice(&prog);
    let mut cpu = Cpu::new_rv32imafc_clic(); cpu.pc = BASE; cpu.mtvec = BASE + 0x800;
    cpu.pie = Some((riscv_rv32::pie::PieVersion::V2p2, Box::default()));
    cpu.x[10] = BASE + 0x100; cpu.x[12] = BASE + 0x200; cpu.x[14] = 7;
    assert_eq!(step(&mut cpu, &mut ram), Err(Trap::Exception(2)));
    assert_eq!(cpu.read_csr(csr::EXT_ILL), riscv_rv32::exec::EXT_ILL_FPU);
    cpu.pc = BASE + 2;
    step(&mut cpu, &mut ram).unwrap();
    ram.mem[0x200] = 9; // the other core stores in between
    step(&mut cpu, &mut ram).unwrap();
    assert_eq!((cpu.x[13], ram.mem[0x200]), (1, 9), "SC failed");
    step(&mut cpu, &mut ram).unwrap();
    step(&mut cpu, &mut ram).unwrap();
    assert_eq!((cpu.x[13], ram.mem[0x200]), (0, 7), "SC succeeded");
}

/// ESP32-P4 TRM v1.0 § 2.7.1.3 and the register descriptions: while the unit is off its CSRs are
/// illegal and what they hold is not valid, so another task's loop does not catch this one; the
/// user-mode registers are the machine-mode ones.
#[test]
fn hardware_loops_are_off_with_their_state() {
    // csrw mhwloop0_count, a0 (0x7C8); csrr a1, uhwloop0_count (0x8C2); nop
    let (mut cpu, mut ram) = machine(&asm("7c851073 8c2025f3 0001 0001"), "csrw 0x7c8,a0");
    cpu.misa = riscv_rv32::state::MISA_RV32IMAFC;
    cpu.x[10] = 3;
    assert!(matches!(step(&mut cpu, &mut ram), Err(Trap::Exception(2))));
    assert_eq!((cpu.hwlp[0][2], cpu.ext_ill), (0, riscv_rv32::exec::EXT_ILL_HWLP));
    cpu.write_csr(csr::MHWLOOP_STATE, 1);
    cpu.pc = BASE;
    for _ in 0..2 { step(&mut cpu, &mut ram).unwrap(); }
    assert_eq!(cpu.x[11], 3);
    cpu.hwlp[0] = [BASE, BASE + 8, 3];
    cpu.write_csr(csr::MHWLOOP_STATE, 0);
    step(&mut cpu, &mut ram).unwrap();
    assert_eq!((cpu.pc, cpu.hwlp[0][2]), (BASE + 10, 3), "off: straight on");
    cpu.write_csr(csr::MHWLOOP_STATE, 1);
    cpu.pc = BASE + 8;
    step(&mut cpu, &mut ram).unwrap();
    assert_eq!((cpu.pc, cpu.hwlp[0][2]), (BASE, 2), "on: back to the start");
}

/// Expected values from QEMU's `virt` machine (`qemu_diff.rs`) and Zc 1.0.4: the jump table is
/// instruction memory, and `cm.mvsa01` of one register twice is reserved.
#[test]
fn table_jump_faults_and_reserved_moves() {
    let (mut cpu, mut ram) = machine(&asm("a00a ac22"), "cm.jt 2");
    cpu.misa = riscv_rv32::state::MISA_RV32IMAFC;
    cpu.write_csr(csr::JVT, 0x1000);
    assert!(matches!(step(&mut cpu, &mut ram), Err(Trap::Exception(1))));
    assert_eq!((cpu.mcause, cpu.mtval, cpu.mepc), (1, 0x1008, BASE));
    cpu.pc = BASE + 2;
    assert!(matches!(step(&mut cpu, &mut ram), Err(Trap::Exception(2))), "cm.mvsa01 s0,s0");
}

/// Two results in one Q register raise Espressif's cause 0x1f (release notes of its emulator,
/// v0.49.0: measured on the P4 and the S31).
#[test]
fn pie_results_in_one_register_are_illegal() {
    let (mut cpu, mut ram) = machine(&asm("8013091f"), "esp.vldhbc.16.incp q2,q2,a4");
    cpu.pie = Some((riscv_rv32::pie::PieVersion::V2p2, Box::default()));
    cpu.pie_state = 1;
    assert!(matches!(step(&mut cpu, &mut ram), Err(Trap::Exception(0x1f))));
    assert_eq!((cpu.mcause, cpu.mepc), (0x1f, BASE));
}

/// At reset the unit stores to an unaligned address and rounds a load's address down: what
/// esp-dsp's 16-bit FFT needs of a P4 to pass its own test (`PieState::default`). With `mis_st`
/// clear the store's address is rounded down too (esp-nn 8303c3b9, a bug it had on the chip).
#[test]
fn unaligned_stores_follow_cfg_and_work_at_reset() {
    for (clear, lands) in [(false, 0x202), (true, 0x200)] {
        let (mut cpu, mut ram) = machine(&asm("8310001f"), "esp.vst.128.ip q0,s0,0");
        cpu.pie = Some((riscv_rv32::pie::PieVersion::V2p2, Box::default()));
        cpu.pie_state = 1;
        let pie = &mut cpu.pie.as_mut().unwrap().1;
        assert_eq!(pie.cfg & 2, 0, "mis_ld is off at reset (esp-nn 538d7221)");
        if clear { pie.cfg = 0; }
        pie.q = [[0xaa; 16]; 8];
        cpu.x[8] = BASE + 0x202;
        step(&mut cpu, &mut ram).unwrap();
        assert_eq!(ram.mem.iter().position(|&b| b == 0xaa), Some(lands), "mis_st {}", !clear);
    }
}
