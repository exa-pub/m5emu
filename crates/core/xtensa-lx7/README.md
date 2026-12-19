# xtensa-lx7

The Xtensa cores of the ESP32 (LX6) and ESP32-S3 (LX7): decoder, interpreter (`exec.rs`:
windows, zero-overhead loops, exceptions, FPU, MAC16), the S3's PIE (`pie.rs`, opcode tables
generated from Espressif's LLVM by `scripts/piegen.py`), the block cache (`block.rs`) and the
JIT backends: x86-64 (`jit/x64.rs`) and AArch64 (`jit/mod.rs`). How the JIT works and is
checked: [docs/jit.md](../../../docs/jit.md).

## Correctness

Evidence by [level](../../../docs/audit/evidence.md#levels):

- E5: `tests/objdump_diff.rs` decodes the checked-in corpus (an app and the mask ROM) as binutils
  does; `tests/operands.rs` against GNU as; `tests/jit_parity.rs` runs 20,000 random programs
  through the x86-64 JIT and the block interpreter each CI run.
- E5 (manual): lockstep of a JIT and an interpreting machine on nine ESP32 and S3 images.
- E4: the 368 ESP32 and S3 proofs.
- E3: `semantics`, `isa_regressions`, `pricing`, `pricing_parity`, `jit_memory`, PIE tests;
  expected values hand-written from the ISA reference.
- E5 (manual): timing does not depend on the block cache: a block cut short keeps its place
  through a flush and a snapshot (`BlockCache::rebuild`); every ESP32 and S3 proof loaded from a
  snapshot at a random time ends as the straight run (`regress.py --twice snapshot`).
- E1: the PIE FFT instructions' rounding ([README](../../../README.md#what-is-emulated)).
- Gaps: no oracle for instruction semantics besides this interpreter
  ([R3](../../../docs/audit/risks.md#r3)); parity is x86-only and misses L32R literals,
  interrupts and stores into code ([R10](../../../docs/audit/risks.md#r10)).
