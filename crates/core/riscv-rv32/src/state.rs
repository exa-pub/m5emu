//! Machine-mode CPU state. Only M-mode exists on the C3, so there is no privilege stack beyond
//! `mstatus.MPP` and no address translation.

use std::collections::HashMap;

pub mod csr {
    pub const MSTATUS: u32 = 0x300; pub const MISA: u32 = 0x301; pub const MIE: u32 = 0x304;
    pub const MTVEC: u32 = 0x305; pub const MSCRATCH: u32 = 0x340; pub const MEPC: u32 = 0x341;
    pub const MCAUSE: u32 = 0x342; pub const MTVAL: u32 = 0x343; pub const MIP: u32 = 0x344;
    pub const MCYCLE: u32 = 0xB00; pub const MINSTRET: u32 = 0xB02;
    pub const MCYCLEH: u32 = 0xB80; pub const MINSTRETH: u32 = 0xB82;
    /// The unprivileged read-only shadows (Zicntr): `rdcycle`, `rdinstret`, and their high halves.
    /// ESP-IDF's `esp_random` on the C5 busy-waits on `rdcycle`.
    pub const CYCLE: u32 = 0xC00; pub const INSTRET: u32 = 0xC02; pub const CYCLEH: u32 = 0xC80; pub const INSTRETH: u32 = 0xC82;
    pub const MVENDORID: u32 = 0xF11; pub const MARCHID: u32 = 0xF12; pub const MIMPID: u32 = 0xF13;
    pub const MHARTID: u32 = 0xF14;
    /// Espressif performance counters. The machine-mode set is what `esp_cpu_get_cycle_count`
    /// uses; the user-mode alias at 0x802 is what the ROM's `ets_delay_us` busy-waits on.
    pub const MPCER: u32 = 0x7E0; pub const MPCMR: u32 = 0x7E1; pub const MPCCR: u32 = 0x7E2;
    pub const PCER_U: u32 = 0x800; pub const PCMR_U: u32 = 0x801; pub const PCCR_U: u32 = 0x802;
    /// CLIC (RISC-V "smclic", the C5 and P4): the vector table base, the interrupt level the
    /// hart runs at, and the threshold below which interrupts are masked. Numbers as in ESP-IDF
    /// `components/riscv/include/riscv/csr_clic.h` (`MTVT_CSR`, `MINTSTATUS_CSR`, `MINTTHRESH_CSR`).
    pub const MTVT: u32 = 0x307; pub const MNXTI: u32 = 0x345; pub const MINTTHRESH: u32 = 0x347;
    pub const MSCRATCHCSW: u32 = 0x348; pub const MINTSTATUS: u32 = 0xFB1;
    /// mintstatus where the ESP32-P4 before v3 has it (not the CLIC specification's 0xFB1)
    pub const MINTSTATUS_P4V1: u32 = 0x346;
    /// The F extension's flags, rounding mode and both together.
    pub const FFLAGS: u32 = 0x001; pub const FRM: u32 = 0x002; pub const FCSR: u32 = 0x003;
    /// Zcmt's jump-table base (`cm.jt`, `cm.jalt`).
    pub const JVT: u32 = 0x017;
    /// The P4's hardware loops (TRM v1.0 § 2.7.1.6): start, end and count of loop 0 and loop 1,
    /// and the state register whose STATE field 0 turns the unit off.
    /// The PIE unit's state (0 off, 1 initial, 2 clean, 3 dirty), ESP-IDF `csr_pie.h`.
    pub const PIE_STATE: u32 = 0x7F2;
    /// Why an instruction was illegal (`EXT_ILL_CSR` of ESP-IDF `riscv/vectors.S`).
    pub const EXT_ILL: u32 = 0x7F0;
    pub const MHWLOOP0_START: u32 = 0x7C6; pub const MHWLOOP1_COUNT: u32 = 0x7CB; pub const MHWLOOP_STATE: u32 = 0x7F1;
    /// The same seven registers in user mode (TRM v1.0 § 2.7.1.6).
    pub const UHWLOOP0_START: u32 = 0x8C0; pub const UHWLOOP_STATE: u32 = 0x8C6;
}

pub mod exc {
    pub const INSN_MISALIGNED: u32 = 0; pub const INSN_ACCESS_FAULT: u32 = 1;
    pub const ILLEGAL_INSN: u32 = 2; pub const BREAKPOINT: u32 = 3;
    pub const LOAD_MISALIGNED: u32 = 4; pub const LOAD_ACCESS_FAULT: u32 = 5;
    pub const STORE_MISALIGNED: u32 = 6; pub const STORE_ACCESS_FAULT: u32 = 7;
    pub const ECALL_M: u32 = 11;
    /// Espressif's: a PIE instruction with two results in one Q register or an undefined selector
    /// (measured on the P4 and the S31: release notes of espressif/esp-emulator v0.49.0)
    pub const PIE_ILLEGAL_OPERAND: u32 = 0x1f;
}

pub mod mstatus {
    pub const MIE: u32 = 1 << 3;
    pub const MPIE: u32 = 1 << 7;
    pub const MPP: u32 = 3 << 11;
    /// The FPU's state: 0 off (its instructions are illegal), 1 initial, 2 clean, 3 dirty.
    pub const FS: u32 = 3 << 13;
    pub const FS_DIRTY: u32 = 3 << 13;
    /// FS dirty, summarised in the sign bit
    pub const SD: u32 = 1 << 31;
}

/// Reset vector: the C3 and the C6 start executing in the mask ROM.
pub const RESET_VECTOR: u32 = 0x4000_0000;
/// `misa` for the two cores: RV32IMC (bits I|M|C, MXL=1) and RV32IMAC.
pub const MISA_RV32IMC: u32 = 0x4000_1104;
pub const MISA_RV32IMAC: u32 = 0x4000_1105;
/// RV32IMAFC (the P4's HP cores): I, M, A, F (bit 5) and C.
pub const MISA_RV32IMAFC: u32 = 0x4000_1125;

/// The interrupt a CLIC presents to the hart (`Cpu::irq` when `Cpu::clic` is on): the interrupt
/// id in bits 11:0, selective hardware vectoring (`clicintattr.shv`) in bit 12, and the
/// interrupt's level, as the 8-bit value the CLIC compares (`clicintctl` with the bits below
/// NLBITS read as ones), in bits 23:16.
pub fn clic_irq(id: u32, level: u8, shv: bool) -> u32 { (id & 0xfff) | (shv as u32) << 12 | (level as u32) << 16 }
/// A core-local interrupt (the CLINT's) presented to a hart without a CLIC: the hart takes it when
/// its bit in `mie` is set, where the interrupt controller has gated the others already.
pub fn local_irq(id: u32) -> u32 { LOCAL_IRQ | id }
const LOCAL_IRQ: u32 = 1 << 31;

#[derive(emu_snap::Snap)]
#[snap(after_load = "Cpu::forget_code")]
pub struct Cpu {
    pub pc: u32,
    pub x: [u32; 32],
    pub mstatus: u32,
    pub mtvec: u32,
    pub mepc: u32,
    pub mcause: u32,
    pub mtval: u32,
    pub mie: u32,
    pub mscratch: u32,
    /// Host-facing scheduling work. This remains monotonic across reset and includes skipped idle
    /// cycles so existing run statistics keep their meaning.
    pub insn_count: u64,
    /// Architecturally retired instructions. Traps accepted between instructions and trapping
    /// instructions do not increment this counter.
    pub retired_count: u64,
    /// Architectural cycles, including timing-only advancement while no instruction retires.
    pub cycle_count: u64,
    /// Counter bases at the last reset. Guest counters restart at zero while the host-facing
    /// monotonic counters do not.
    pub cycle_base: u64,
    pub instret_base: u64,
    /// halted by WFI until the SoC raises a line
    pub waiting: bool,
    /// the line the SoC's interrupt controller wants taken, if any (`Core::set_irq`)
    pub irq: Option<u32>,
    /// which ISA `misa` reports: IMC on the C3, IMAC on the C6 (execution accepts A on both)
    pub misa: u32,
    /// the address an `lr.w` reserved and the value it loaded, until the next `sc.w`
    pub reservation: Option<(u32, u32)>,
    /// pcs the machine intercepts (stubs, probes), as a bloom over `emu_core::pc_bit`: `run` stops there
    pub boundary_bloom: u64,
    /// CSRs we do not model: read back what was written, like the SoC's unknown registers
    pub csr_other: HashMap<u32, u32>,
    /// CLIC mode (the C5 and P4 cores): interrupts arrive with a level and an optional hardware
    /// vector (`clic_irq`), are taken when the level is above both the current one and
    /// `mintthresh`, and `mret` restores the level saved in `mcause.mpil`.
    pub clic: bool,
    /// `mtvt`: the hardware vector table (`mtvt + 4 * id` holds the handler's address)
    pub mtvt: u32,
    /// `mintthresh.th`
    pub mintthresh: u8,
    /// `mintstatus.mil`: the level of the interrupt being handled, 0 outside any
    pub mil: u8,
    /// `mcause.mpil`, `mcause.minhv`: the level before the trap, and a vector-table fetch in progress
    pub mpil: u8,
    pub minhv: bool,
    /// The F registers (single precision, as bits) and `fcsr` (frm in bits 7:5, fflags 4:0).
    pub f: [u32; 32],
    pub fcsr: u32,
    /// Zcmt's `jvt`
    pub jvt: u32,
    /// Hardware loops 0 and 1: start, end (the last instruction), remaining iterations
    pub hwlp: [[u32; 3]; 2],
    /// `mhwloop_state_reg` (STATE in bits 1:0, URW bit 2)
    pub hwlp_state: u32,
    /// `mhartid`, and where the core starts after a reset (the mask ROM's first word)
    pub hartid: u32,
    pub reset_pc: u32,
    /// the PIE unit, on cores that have one (`pie.rs`); `CSR_PIE_STATE_REG` (0x7F2) bits 1:0
    /// turn it off (0) as FreeRTOS does per task, and any use makes it dirty
    pub pie: Option<(crate::pie::PieVersion, Box<crate::pie::PieState>)>,
    pub pie_state: u32,
    /// `EXT_ILL` (0x7F0): why the last illegal instruction trapped (`exec::EXT_ILL_*`), on cores
    /// with coprocessors (those with a PIE, or `ext_ill_csr`)
    pub ext_ill: u32,
    /// the core has `EXT_ILL` without a PIE (the S31's core 0: its FPU and hardware loops trap
    /// lazily through it)
    pub ext_ill_csr: bool,
    /// mintstatus also at 0x346 (`csr::MINTSTATUS_P4V1`)
    pub mintstatus_p4v1: bool,
    /// a debugger is attached with `dcsr.ebreakm` set: `ebreak` halts the core
    #[snap(skip)]
    pub debugger: bool,
    /// decoded and compiled blocks (`block.rs`); not architectural, kept across a reset; a
    /// cache, which a snapshot does not hold (the machine flushes it after a load)
    #[snap(skip)]
    pub blocks: crate::block::BlockCache,
    /// the trap a helper of compiled code took, for `block::run` to return
    pub jit_trap: Option<emu_core::Trap>,
    /// the pc of the last instruction compiled code ran, which the interpreter would have shown
    /// the bus last (`Bus::note_pc`)
    pub last_pc: u32,
}

impl Default for Cpu {
    fn default() -> Self { Self::new() }
}

impl Cpu {
    /// After a snapshot is loaded: decoded and compiled code is a cache of memory the snapshot
    /// replaced, so it goes (the JIT rebuilds it as the code runs again).
    fn forget_code(&mut self) { self.blocks.flush(); }
}

impl Cpu {
    pub fn new() -> Self {
        Cpu {
            pc: RESET_VECTOR, x: [0; 32],
            mstatus: 0x1800,          // MPP = machine
            mtvec: 0, mepc: 0, mcause: 0, mtval: 0, mie: 0, mscratch: 0,
            insn_count: 0, retired_count: 0, cycle_count: 0, cycle_base: 0, instret_base: 0, waiting: false, irq: None, misa: MISA_RV32IMC, reservation: None, boundary_bloom: 0, csr_other: HashMap::new(),
            clic: false, mtvt: 0, mintthresh: 0, mil: 0, mpil: 0, minhv: false, f: [0; 32], fcsr: 0, jvt: 0, hwlp: [[0; 3]; 2], hwlp_state: 0, hartid: 0, reset_pc: RESET_VECTOR, pie: None, pie_state: 0, ext_ill: 0, ext_ill_csr: false, mintstatus_p4v1: false,
            debugger: false, blocks: crate::block::BlockCache::new(), jit_trap: None, last_pc: 0,
        }
    }
    pub fn new_rv32imac() -> Self { let mut c = Cpu::new(); c.misa = MISA_RV32IMAC; c }
    /// An RV32IMAC core whose interrupts come from a CLIC (the C5's).
    pub fn new_rv32imac_clic() -> Self { let mut c = Cpu::new_rv32imac(); c.clic = true; c }
    /// An RV32IMAFC core with a CLIC (the P4's HP cores).
    pub fn new_rv32imafc_clic() -> Self { let mut c = Cpu::new_rv32imac_clic(); c.misa = MISA_RV32IMAFC; c }
    /// Whether the core has the F extension (`misa.F`).
    #[inline]
    pub fn has_f(&self) -> bool { self.misa & (1 << 5) != 0 }
    /// Whether the core has the hardware loops: those with the FPU do (the P4's, the S31's).
    #[inline]
    pub fn has_hwlp(&self) -> bool { self.has_f() }
    /// Whether F instructions may run: the core has the FPU and `mstatus.FS` is not off.
    #[inline]
    pub fn fpu_on(&self) -> bool { self.has_f() && self.mstatus & mstatus::FS != 0 }
    /// An F register was written: the FPU state is dirty.
    #[inline]
    pub fn fpu_dirty(&mut self) { self.mstatus |= mstatus::FS_DIRTY; }
    /// Raise exception flags in `fcsr`.
    #[inline]
    pub fn fflags(&mut self, flags: u32) { if flags != 0 { self.fcsr |= flags & 0x1f; self.fpu_dirty(); } }

    /// Whether a CLIC interrupt `irq` (`clic_irq`) may be taken now, `mstatus.MIE` aside: its
    /// level is above the hart's current level and the threshold. Without a CLIC any line may, and
    /// a `local_irq` when `mie` has it.
    #[inline]
    pub fn level_admits(&self, irq: u32) -> bool {
        if !self.clic { return irq & LOCAL_IRQ == 0 || self.mie & 1 << (irq & 31) != 0; }
        let level = (irq >> 16) as u8;
        level > self.mil && level > self.mintthresh
    }

    pub fn reset(&mut self) {
        // `insn_count` is the emulator's own monotonic counter — it drives the run statistics and
        // the trace, so a chip reset must not rewind it (a reset that did made the browser UI
        // report a negative instruction rate). The architectural cycle counter is separately
        // monotonic and firmware reads its reset-relative value.
        let (insns, retired, cycles, misa, bloom, clic) = (self.insn_count, self.retired_count, self.cycle_count, self.misa, self.boundary_bloom, self.clic);
        let (hartid, reset_pc) = (self.hartid, self.reset_pc);
        let pie = self.pie.as_ref().map(|(v, _)| (*v, Box::default()));
        let (p4v1, ext_ill_csr, debugger) = (self.mintstatus_p4v1, self.ext_ill_csr, self.debugger);
        let mut blocks = std::mem::take(&mut self.blocks);
        blocks.forget_resume();
        // (the F registers come out of reset undefined; zero is as good as any)
        *self = Cpu::new();
        self.blocks = blocks;
        self.insn_count = insns; self.retired_count = retired; self.cycle_count = cycles;
        self.cycle_base = cycles; self.instret_base = retired;
        self.misa = misa; self.boundary_bloom = bloom; self.clic = clic;
        self.hartid = hartid; self.reset_pc = reset_pc; self.pc = reset_pc; self.pie = pie;
        self.mintstatus_p4v1 = p4v1; self.ext_ill_csr = ext_ill_csr; self.debugger = debugger;
    }

    #[inline(always)]
    pub fn get(&self, r: u8) -> u32 { self.x[r as usize] }
    #[inline(always)]
    pub fn set(&mut self, r: u8, v: u32) { if r != 0 { self.x[r as usize] = v; } }

    #[inline(always)]
    pub fn mie_enabled(&self) -> bool { self.mstatus & mstatus::MIE != 0 }

    /// The hardware loops' machine-mode CSR a user-mode one is, or the number itself.
    fn hwlp_alias(&self, n: u32) -> u32 {
        match n { csr::UHWLOOP_STATE if self.has_hwlp() => csr::MHWLOOP_STATE, csr::UHWLOOP0_START..csr::UHWLOOP_STATE if self.has_hwlp() => n - csr::UHWLOOP0_START + csr::MHWLOOP0_START, _ => n }
    }

    pub fn read_csr(&mut self, n: u32) -> u32 {
        use csr::*;
        match self.hwlp_alias(n) {
            MSTATUS => if self.mstatus & mstatus::FS == mstatus::FS_DIRTY { self.mstatus | mstatus::SD } else { self.mstatus & !mstatus::SD },
            MISA => self.misa,
            FFLAGS if self.has_f() => self.fcsr & 0x1f,
            FRM if self.has_f() => (self.fcsr >> 5) & 7,
            FCSR if self.has_f() => self.fcsr & 0xff,
            JVT => self.jvt,
            m @ MHWLOOP0_START..=MHWLOOP1_COUNT => { let k = (m - MHWLOOP0_START) as usize; self.hwlp[k / 3][k % 3] }
            MHWLOOP_STATE => self.hwlp_state,
            PIE_STATE if self.pie.is_some() => self.pie_state,
            EXT_ILL if self.pie.is_some() || self.ext_ill_csr => self.ext_ill,
            MIE => self.mie,
            MTVEC => self.mtvec,
            MSCRATCH => self.mscratch,
            MEPC => self.mepc,
            // in CLIC mode mcause also shows mpil, and mpp/mpie, which mirror mstatus
            MCAUSE if self.clic => self.mcause & 0x8000_0fff | (self.minhv as u32) << 30 | ((self.mstatus >> 11) & 3) << 28
                                   | ((self.mstatus >> 7) & 1) << 27 | (self.mpil as u32) << 16,
            MCAUSE => self.mcause,
            MTVAL => self.mtval,
            MTVT if self.clic => self.mtvt,
            MINTSTATUS if self.clic => (self.mil as u32) << 24,
            // the ESP32-P4 before v3 has mintstatus here (ESP-IDF `soc/esp32p4/include/soc/interrupt_reg.h`)
            MINTSTATUS_P4V1 if self.clic && self.mintstatus_p4v1 => (self.mil as u32) << 24,
            MINTTHRESH if self.clic => self.mintthresh as u32,
            MIP => 0,                               // the SoC's INTC holds pending state, not `mip`
            MCYCLE | MPCCR | PCCR_U | CYCLE => self.cycle_count.wrapping_sub(self.cycle_base) as u32,
            MCYCLEH | CYCLEH => (self.cycle_count.wrapping_sub(self.cycle_base) >> 32) as u32,
            MINSTRET | INSTRET => self.retired_count.wrapping_sub(self.instret_base) as u32,
            MINSTRETH | INSTRETH => (self.retired_count.wrapping_sub(self.instret_base) >> 32) as u32,
            MVENDORID => 0, MARCHID => 0, MIMPID => 0, MHARTID => self.hartid,
            _ => self.csr_other.get(&n).copied().unwrap_or(0),
        }
    }

    pub fn write_csr(&mut self, n: u32, v: u32) {
        use csr::*;
        let n = self.hwlp_alias(n);
        match n {
            MSTATUS => self.mstatus = self.mstatus_write(v),
            MIE => self.mie = v,
            FFLAGS if self.has_f() => { self.fcsr = (self.fcsr & !0x1f) | (v & 0x1f); self.fpu_dirty(); }
            FRM if self.has_f() => { self.fcsr = (self.fcsr & !0xe0) | (v & 7) << 5; self.fpu_dirty(); }
            FCSR if self.has_f() => { self.fcsr = v & 0xff; self.fpu_dirty(); }
            JVT => self.jvt = v & !0x3f,
            MHWLOOP0_START..=MHWLOOP1_COUNT => {
                let k = (n - MHWLOOP0_START) as usize;
                self.hwlp[k / 3][k % 3] = if k % 3 == 2 { v & 0xff_ffff } else { v };
                if self.hwlp_state & 3 != 0 { self.hwlp_state |= 3; }
            }
            MHWLOOP_STATE => self.hwlp_state = v & 7,
            PIE_STATE if self.pie.is_some() => self.pie_state = v & 3,
            EXT_ILL if self.pie.is_some() || self.ext_ill_csr => self.ext_ill = v & 0xf,
            // "Only the CLIC mode of operation is supported by the HP core, i.e. mtvec.MODE is hardwired
            // to 0x3" (ESP32-C5 and -P4 TRM, CPU Interrupt Controller): their ROMs write mode 1
            MTVEC => self.mtvec = if self.clic { v | 3 } else { v },
            MSCRATCH => self.mscratch = v,
            MEPC => self.mepc = v & !1,
            MCAUSE if self.clic => {
                self.mcause = v & 0x8000_0fff;
                self.mpil = (v >> 16) as u8;
                self.minhv = v & (1 << 30) != 0;
                self.mstatus = (self.mstatus & !(mstatus::MPP | mstatus::MPIE)) | ((v >> 28) & 3) << 11 | ((v >> 27) & 1) << 7;
            }
            MCAUSE => self.mcause = v,
            MTVAL => self.mtval = v,
            MTVT if self.clic => self.mtvt = v & !0x3f,
            MINTTHRESH if self.clic => self.mintthresh = v as u8,
            MINTSTATUS if self.clic => {}
            // a write moves the guest-visible counter; the emulator's own count stays monotonic
            MCYCLE | MPCCR | PCCR_U => { let c = self.cycle_count.wrapping_sub(self.cycle_base) & !0xffff_ffff | v as u64; self.cycle_base = self.cycle_count.wrapping_sub(c); }
            MCYCLEH => { let c = self.cycle_count.wrapping_sub(self.cycle_base) & 0xffff_ffff | ((v as u64) << 32); self.cycle_base = self.cycle_count.wrapping_sub(c); }
            MINSTRET => { let c = self.retired_count.wrapping_sub(self.instret_base) & !0xffff_ffff | v as u64; self.instret_base = self.retired_count.wrapping_sub(c); }
            MINSTRETH => { let c = self.retired_count.wrapping_sub(self.instret_base) & 0xffff_ffff | ((v as u64) << 32); self.instret_base = self.retired_count.wrapping_sub(c); }
            MISA | MIP | MVENDORID | MARCHID | MIMPID | MHARTID | CYCLE | CYCLEH | INSTRET | INSTRETH => {}   // read-only
            _ => { self.csr_other.insert(n, v); }
        }
    }

    /// The bits of `mstatus` a write keeps (WARL): on the C3 MIE, MPIE, MPP and TW; on the C6 also
    /// UIE and UPIE; the rest is hardwired 0 on silicon
    /// (espressif/qemu esp-develop-9.2.2-20261109, target/riscv/esp_cpu.h
    /// `ESP32C3_MSTATUS_WARL_MASK`, `ESP32C6_MSTATUS_WARL_MASK`). The C5 and P4 keep every bit
    /// but SD (a guess: QEMU models them as generic RISC-V cores); without F, FS is zero.
    pub fn mstatus_write(&self, v: u32) -> u32 {
        const TW: u32 = 1 << 21;
        // MPP is WARL: machine (3) and user (0) mode exist, the others keep the old value
        // (QEMU target/riscv/csr.c `legalize_mpp`; these cores have no supervisor mode)
        let v = if matches!((v & mstatus::MPP) >> 11, 1 | 2) { v & !mstatus::MPP | self.mstatus & mstatus::MPP } else { v };
        if self.misa == MISA_RV32IMC { v & (mstatus::MIE | mstatus::MPIE | mstatus::MPP | TW) }
        else if self.misa == MISA_RV32IMAC && !self.clic { v & (mstatus::MIE | mstatus::MPIE | mstatus::MPP | TW | 1 | 1 << 4) }
        else if self.has_f() { v & !mstatus::SD } else { v & !(mstatus::FS | mstatus::SD) }
    }

    /// Enter the trap handler. `cause` has bit 31 set for interrupts; `tval` goes to `mtval`.
    /// `mtvec` mode 1 vectors interrupts to `base + 4*line` — how the C3 dispatches its 31 lines —
    /// while exceptions always enter at the base. Mode 3 is the CLIC's: everything enters at the
    /// 64-byte aligned base, and the caller redirects a hardware-vectored interrupt through `mtvt`.
    pub fn trap(&mut self, cause: u32, tval: u32, epc: u32) {
        self.mepc = epc;
        self.mcause = cause;
        self.mtval = tval;
        if self.clic { self.mpil = self.mil; self.minhv = false; }
        let mpie = if self.mstatus & mstatus::MIE != 0 { mstatus::MPIE } else { 0 };
        self.mstatus = (self.mstatus & !(mstatus::MIE | mstatus::MPIE)) | mpie | mstatus::MPP;
        let base = self.mtvec & !3;
        self.pc = if self.mtvec & 3 == 3 {
            self.mtvec & !0x3f
        } else if self.mtvec & 3 == 1 && cause & 0x8000_0000 != 0 {
            base.wrapping_add(4 * (cause & 0x1f))
        } else {
            base
        };
        self.waiting = false;
    }

    /// `mret`: restore the interrupt-enable bit and jump back.
    pub fn mret(&mut self) {
        if self.clic { self.mil = self.mpil; }
        let mpie = self.mstatus & mstatus::MPIE != 0;
        self.mstatus = (self.mstatus & !mstatus::MIE) | if mpie { mstatus::MIE } else { 0 } | mstatus::MPIE;
        self.pc = self.mepc;
    }
}
