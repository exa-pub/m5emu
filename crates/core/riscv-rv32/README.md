# riscv-rv32

The RISC-V cores of the C3, C5, C6, P4 and S31 (and a board's co-processor): RV32IMAFC, Zicsr,
Zcmp, atomics, Espressif's hardware loops and PIE v2/v3 (`pie_table.rs` generated from
Espressif's LLVM by `scripts/piegen.py`), the CLIC, the block cache (`block.rs`) and the x86-64
JIT (`jit/x64.rs`). Contract and checks: [docs/jit.md](../../../docs/jit.md#risc-v-c5-c6-p4).

## Known discrepancies

- RISC-V: a CSR this model does not know reads back what was written instead of raising an
  illegal-instruction exception. On the C5 and P4, `mstatus` keeps every bit written but SD (on the
  C3 and C6 only those ESP-IDF's QEMU names); `mie` keeps every bit on every core.

## Correctness

Evidence by [level](../../../CONTRIBUTING.md#evidence-levels):

- E5 (manual, nightly): `tests/qemu_diff.rs` steps random instruction streams through this
  interpreter and Espressif's QEMU (`-M esp32c3`, `-M esp32p4`), 10^6 instructions per core: RV32IMAC,
  F with every rounding mode and the flags, the trap CSRs, and the same streams through blocks
  and the JIT; a census of every CSR number. Zcmp, Zcmt, the PIE and the hardware loops cannot
  be checked there (QEMU's P4 runs C.FSDSP in Zcmp's space and has neither of the others). Each
  difference triaged ([docs/audit/oracle.md](../../../docs/audit/oracle.md)).
- E5: `tests/objdump_diff.rs` against binutils listings of the C3 and C6 ROMs and apps, and
  (manual, nightly) 10^6 random words, 32-bit and compressed, with the P4's extensions; PIE
  against objdump is manual (`RISCV_PIE`); `tests/jit_parity.rs` runs 20,000 random programs
  with blocks and with the single-step interpreter each CI run, including hardware loops, a
  device window and a store into its own block; `tests/jit_edges.rs` an interrupt between
  dispatches of linked blocks, code rewritten between dispatches and an instruction across two
  version pages.
- E5 (manual): lockstep with eager device time on the C5, P4, P4X, two co-processor pairs and
  four C3 boards.
- E4: the 112 C3, C5, C6, P4 and S31 proofs and 26 co-processor roles.
- E3: `semantics` (CLIC, Zcmp, atomics, FPU), `fpu`, `core` tests.
- E1: unknown CSRs read back what was written; the C5's and P4's `mstatus` and every core's
  `mie` keep every bit ([README](../../../README.md#what-is-emulated)).
- Gaps: no oracle for Zcmp/Zcmt, the PIE, hardware loops and interrupts besides this
  interpreter; the random parity raises no interrupt and does not compare MIE, MTVEC, the CLIC
  levels, JVT, PIE state or the other CSRs.
