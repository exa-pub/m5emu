# riscv-rv32

The RISC-V cores of the C3, C5, C6, P4 and S31 (and a board's co-processor): RV32IMAFC, Zicsr,
Zcmp, atomics, Espressif's hardware loops and PIE v2/v3 (`pie_table.rs` generated from
Espressif's LLVM by `scripts/piegen.py`), the CLIC, the block cache (`block.rs`) and the x86-64
JIT (`jit/x64.rs`). How the JIT works and is checked: [docs/jit.md](../../../docs/jit.md).

## Known discrepancies

- RISC-V: a CSR this model does not know reads back what was written instead of raising an
  illegal-instruction exception. On the C5 and P4, `mstatus` keeps every bit written but SD (on the
  C3 and C6 only those ESP-IDF's QEMU names); `mie` keeps every bit on every core.

## PIE tables

`pie_table.rs` here and in [xtensa-lx7](../xtensa-lx7) are generated from the TableGen files of
Espressif's LLVM at a pinned commit (`LLVM_COMMIT` in `scripts/piegen.py`, whose docstring says
how each field is derived):

```sh
python3 scripts/piegen.py --fetch DIR   # download the TableGen files
python3 scripts/piegen.py DIR           # write both tables
```

Moving the commit: change `LLVM_COMMIT`, regenerate, review the diff and check the decoding
against objdump (`RISCV_DIS_FILES` with `RISCV_PIE`, and `XTENSA_DIS_FILES`, of the
`objdump_diff` tests).

## Correctness

Evidence by [level](../../../CONTRIBUTING.md#evidence-levels):

- E5 (manual, nightly): the [QEMU oracle](../xtensa-lx7/README.md#qemu-oracle) against
  `-M esp32c3` and `-M esp32p4`: RV32IMAC, F with every rounding mode and the flags, the trap
  CSRs, and the same streams through blocks and the JIT; a census of every CSR number. Zcmp,
  Zcmt, the PIE and the hardware loops cannot be checked there (QEMU's P4 runs C.FSDSP in Zcmp's
  space and has neither of the others).
- E5: `tests/objdump_diff.rs` against binutils listings of the C3 and C6 ROMs and apps, and
  (manual, nightly) random words, 32-bit and compressed, with the P4's extensions; PIE against
  objdump is manual (`RISCV_PIE`); `tests/jit_parity.rs` runs 20,000 random programs with blocks
  and with the single-step interpreter each CI run, including hardware loops, a device window
  and a store into its own block; `tests/jit_edges.rs` an interrupt between dispatches of linked
  blocks, code rewritten between dispatches and an instruction across two version pages.
- E5 (manual): lockstep with eager device time on the C5, P4, P4X, two co-processor pairs and
  four C3 boards.
- E4: the C3, C5, C6, P4 and S31 proofs and the co-processor roles.
- E3: `semantics` (CLIC, Zcmp, atomics, FPU), `fpu`, `core` tests.
- E1: the [known discrepancies](#known-discrepancies).
- Gaps: no oracle for Zcmp/Zcmt, the PIE, hardware loops and interrupts besides this
  interpreter; the random parity raises no interrupt and does not compare MIE, MTVEC, the CLIC
  levels, JVT, PIE state or the other CSRs.
