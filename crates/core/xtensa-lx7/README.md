# xtensa-lx7

The Xtensa cores of the ESP32 (LX6) and ESP32-S3 (LX7): decoder, interpreter (`exec.rs`:
windows, zero-overhead loops, exceptions, FPU, MAC16), the S3's PIE (`pie.rs`, opcode tables
generated from Espressif's LLVM by `scripts/piegen.py`), the block cache (`block.rs`) and the
JIT backends: x86-64 (`jit/x64.rs`) and AArch64 (`jit/mod.rs`). How the JIT works and is
checked: [docs/jit.md](../../../docs/jit.md).

## Correctness

Evidence by [level](../../../CONTRIBUTING.md#evidence-levels):

- E5 (manual, nightly): `tests/qemu_diff.rs` steps random instruction streams through this
  interpreter and Espressif's QEMU (`-cpu esp32`, `-cpu esp32s3`), 10^6 instructions per core, comparing
  every register after every instruction and the memory written; the same streams through the
  block interpreter and the JIT. On the ESP32: the base ISA, windows and their exceptions,
  zero-overhead loops, MAC16, the FPU (round to nearest); on the S3 the same without the FPU and
  the PIE, which QEMU's GDB stub cannot reach. Each difference triaged
  ([docs/audit/oracle.md](../../../docs/audit/oracle.md)).
- E5: `tests/objdump_diff.rs` decodes the checked-in corpus (an app and the mask ROM) as binutils
  does, and (manual, nightly) 10^6 random words as `xtensa-esp32s3-elf-objdump`; `tests/operands.rs`
  against GNU as; `tests/jit_parity.rs` runs 20,000 random programs through the x86-64 JIT and
  the block interpreter, and `tests/jit_edges.rs` the cache's edge cases three ways, each CI run.
- E5 (manual): lockstep of a JIT and an interpreting machine on nine ESP32 and S3 images.
- E4: the 368 ESP32 and S3 proofs.
- E3: `semantics`, `isa_regressions`, `pricing`, `pricing_parity`, `jit_memory`, PIE tests;
  expected values hand-written from the ISA reference.
- E5 (manual): timing does not depend on the block cache: a block cut short keeps its place
  through a flush and a snapshot (`BlockCache::rebuild`); every ESP32 and S3 proof loaded from a
  snapshot at a random time ends as the straight run (`regress.py --twice snapshot`).
- E1: the PIE FFT instructions' rounding; the FPU's rounding modes, flags and NaNs; no region
  protection ([README](../../../README.md#what-is-emulated)).
- Gaps: the S3's FPU and PIE and interrupts have no oracle beyond this interpreter; the AArch64
  backend is only type-checked on x86-64 and runs in the arm64 CI job, whose parity test is still
  x86-only ([R2](../../../docs/audit/risks.md#r2)).
