# riscv-rv32

The RISC-V cores of the C3, C5, C6, P4 and S31 (and a board's co-processor): RV32IMAFC, Zicsr,
Zcmp, atomics, Espressif's hardware loops and PIE v2/v3 (`pie_table.rs` generated from
Espressif's LLVM by `scripts/piegen.py`), the CLIC, the block cache (`block.rs`) and the x86-64
JIT (`jit/x64.rs`). Contract and checks: [docs/jit.md](../../../docs/jit.md#risc-v-c5-c6-p4).

## Correctness

Evidence by [level](../../../docs/audit/evidence.md#levels):

- E5: `tests/objdump_diff.rs` against binutils listings of the C3 and C6 ROMs and apps (PIE
  against objdump is manual: `RISCV_PIE`); `tests/jit_parity.rs` runs 20,000 random programs
  with blocks and with the single-step interpreter each CI run, including hardware loops, a
  device window and a store into its own block.
- E5 (manual): lockstep with eager device time on the C5, P4, P4X, two co-processor pairs and
  four C3 boards.
- E4: the 112 C3, C5, C6, P4 and S31 proofs and 26 co-processor roles.
- E3: `semantics` (CLIC, Zcmp, atomics, FPU), `fpu`, `core` tests.
- Gaps: no oracle for semantics besides this interpreter ([R3](../../../docs/audit/risks.md#r3));
  parity never raises an interrupt and does not compare MIE, MTVEC, the CLIC levels, JVT, PIE
  state or the other CSRs.
