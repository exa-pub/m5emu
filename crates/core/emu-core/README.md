# emu-core

What every SoC is built on: the `Bus` and `Core` traits, the clock tree, the software TLB and
code-page versions (`pagemap.rs`), the block table both CPUs use (`blocks.rs`), their
single-precision arithmetic with IEEE rounding modes and flags (`softfp.rs`), and the JIT
infrastructure (`jit_x64.rs`: encoder, executable code cache, inline TLB probe, version bump,
block linking; `jit_a64.rs` for AArch64). The contracts are in [docs/jit.md](../../../docs/jit.md):
a block is valid while the versions of its pages hold, so every write that can change code must
move them (CPU stores `bump`, DMA and loaders `written`, MMU changes `remapped`).

## Known discrepancies

- Caches are not modelled as storage: a store reaches memory at once, so DMA sees CPU writes without
  a cache write-back and the CPU sees DMA writes without an invalidation. Firmware that forgets
  `esp_cache_msync` around DMA on PSRAM (S3, C5, P4, S31) or on the P4's internal memory works here
  and shows stale data on silicon.

## Correctness

Evidence by [level](../../../CONTRIBUTING.md#evidence-levels):

- E5: `encodings_match_fixture` checks every x86-64 form byte for byte against GNU `as`
  (`tests/fixtures/x64_expected.hex`; regenerating it is the ignored `external_encodings_match_gnu_as`);
  the version contract is exercised by both CPUs' `jit_parity` tests, the Xtensa
  `jit_edges` (a store into the running block, code rewritten between dispatches, an instruction
  across two version pages) and (manual) lockstep.
- E5 (manual, nightly): `softfp.rs` against QEMU through both CPUs (`qemu_fp` of
  [riscv-rv32](../riscv-rv32), `qemu_cases` of [xtensa-lx7](../xtensa-lx7)).
- E5 (manual): `crates/m5emu/tests/stress.rs` for cross-modifying code in the code cache.
- E3: the clock, the bus, the page map (stores move their pages; a write past a source's end
  moves none, by property tests), the x86 code cache (code written over code that ran).
  `oracle.rs` (feature `oracle`) is test support: the GDB remote-protocol client of the CPU
  crates' QEMU tests.
- Gaps: the AArch64 encoder test compiles only on aarch64 (the arm64 CI job runs it); page
  versions are u32 and wrap; pc 1 is the empty-slot marker, so a jump to address 1 runs a
  phantom block instead of faulting (R10 in [docs/risks.md](../../../docs/risks.md)).
