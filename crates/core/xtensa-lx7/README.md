# xtensa-lx7

The Xtensa cores of the ESP32 (LX6) and ESP32-S3 (LX7): decoder, interpreter (`exec.rs`:
windows, zero-overhead loops, exceptions, FPU, MAC16), the S3's PIE (`pie.rs`, opcode tables
generated from Espressif's LLVM by `scripts/piegen.py`), the block cache (`block.rs`) and the
JIT backends: x86-64 (`jit/x64.rs`) and AArch64 (`jit/mod.rs`). How the JIT works and is
checked: [docs/jit.md](../../../docs/jit.md).

## Known discrepancies

- A CPU core leaves reset with its FPU enabled (CPENABLE = 1), on the ESP32 and the ESP32-S3. This
  is inferred from firmware built on esp-hal, which uses the FPU registers in every interrupt
  without enabling it, and from Arduino firmware that uses the FPU in global constructors before
  FreeRTOS runs (LilyGO's T-CameraPlus-S3 factory image); both run on the chip. The register's reset
  value was not read off hardware.
- ESP32-S3 PIE: the FFT instructions (`ee.fft.r2bf.s16[.st.incp]`, `ee.fft.ams.s16.*`,
  `ee.fft.vst.r32.decp`, `ee.bitrev`, `ee.ldxq.32` / `ee.stxq.32`) follow the TRM's pseudocode;
  their shifts are taken as arithmetic and their intermediate sums and products at full width before
  the result is cut to 16 bits, which the TRM leaves open.
- Xtensa FPU (ESP32, S3): arithmetic rounds to nearest-even whatever FCR's rounding mode says, and
  FSR's flags are never set; NaN results are QEMU's (the default NaN 0x7fc00000, which NaN operand
  propagates), a guess that silicon agrees. The steps of a division or square root (`div0.s`,
  `recip0.s`, `rsqrt0.s`, `sqrt0.s`, `nexp01.s`, `addexp.s`, `maddn.s`, `divn.s`) do nothing and
  `mkdadj.s`/`mksadj.s` give the exact quotient or root, as QEMU has them: the final result is the
  correctly rounded one, the intermediate registers are not silicon's.
- Xtensa memory protection: the cores' region-protection TLB is not modelled (`ritlb`, `rdtlb`,
  `pitlb`, `pdtlb` read 0; `witlb`, `wdtlb` change nothing), ATOMCTL is ignored (`s32c1i` always
  compares and swaps), and an access with no memory behind it raises LoadProhibited or
  StoreProhibited, which is what ESP-IDF's region protection gives for its illegal regions. The
  ESP32's DFP-accelerator (`f64addc`, ...) and EXPSTATE (`clrb_expstate`, ..., `rur.expstate`)
  instructions and the S3's ERACCESS register are illegal here; ESP-IDF uses none of them. A write
  of LEND whose own next address is the old or the new LEND loops by the new one (the ISA asks for
  an ISYNC there).

## QEMU oracle

After a change to an instruction's semantics or to a decoder, run the CPU crates against
Espressif's QEMU and binutils (the nightly workflow does the same; `riscv-rv32` alike):

```sh
sh scripts/qemu-oracle.sh test [DIR]    # fetch and check the pinned QEMU, write launchers, run all
M5EMU_QEMU=DIR QEMU_DIFF_INSNS=100000 cargo test --release -p xtensa-lx7 --test qemu_diff -- --ignored --nocapture
M5EMU_QEMU=DIR cargo test --release -p xtensa-lx7 --test objdump_diff fuzz -- --ignored --nocapture
```

The script pins QEMU and the ESP-IDF image whose `objdump` and `as` the tests use; QEMU runs
natively when the host has its libraries, else in that image.

- `qemu_diff` steps random streams from random state through this interpreter and QEMU's GDB
  stub (`emu_core::oracle`), compares the registers after every instruction and the memory
  written at the end, then runs each stream through blocks and the JIT, which must end where
  the interpreter did. What it leaves out is in `excluded`, with the reason.
- `fuzz` of `objdump_diff` lists random words with objdump: an instruction it decodes must
  decode here to the same mnemonic, operands and length, a word it refuses must be illegal here.
- Triage: a difference, keyed by mnemonic and kind (which side trapped and why, or which fields
  differ), fails the test unless a rule in `triage` matches it. A rule's text says whose it is
  (`ours:`, `QEMU:`, `undocumented:`, `harness:`) and its source (QEMU's file and function, the
  ISA, ESP-IDF). A crash of QEMU is a difference too.

## Correctness

Evidence by [level](../../../CONTRIBUTING.md#evidence-levels):

- E5 (manual, nightly): the [QEMU oracle](#qemu-oracle). On the ESP32: the base ISA, windows
  and their exceptions, zero-overhead loops, MAC16, the FPU (round to nearest); on the S3 the
  same without the FPU and the PIE, which QEMU's GDB stub cannot reach.
- E5: `tests/objdump_diff.rs` decodes the checked-in corpus (an app and the mask ROM) as binutils
  does; `tests/operands.rs` against GNU as;
  `tests/jit_parity.rs` runs 20,000 random programs through the x86-64 JIT and the block
  interpreter, and `tests/jit_edges.rs` the cache's edge cases three ways, each CI run.
- E5 (manual): lockstep of a JIT and an interpreting machine on nine ESP32 and S3 images;
  every ESP32 and S3 proof loaded from a snapshot at a random time ends as the straight run.
- E4: the ESP32 and S3 proofs.
- E3: `semantics`, `isa_regressions`, `pricing`, `pricing_parity`, `jit_memory`, PIE tests;
  expected values hand-written from the ISA reference.
- E1: the [known discrepancies](#known-discrepancies).
- Gaps: the S3's FPU and PIE and interrupts have no oracle beyond this interpreter; the AArch64
  backend runs only in the arm64 CI job, whose parity test is still x86-only (R2 in
  [docs/risks.md](../../../docs/risks.md)).
