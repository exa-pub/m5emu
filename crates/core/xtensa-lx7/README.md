# xtensa-lx7

The Xtensa cores of the ESP32 (LX6) and ESP32-S3 (LX7): decoder, interpreter (`exec.rs`:
windows, zero-overhead loops, exceptions, FPU, MAC16), the S3's PIE (`pie.rs`, opcode tables
generated from Espressif's LLVM by `scripts/piegen.py`), the block cache (`block.rs`) and the
JIT backends: x86-64 (`jit/x64.rs`) and AArch64 (`jit/mod.rs`). How the JIT works and is
checked: [docs/jit.md](../../../docs/jit.md).

## Known discrepancies

- After a reset a core's FPU is enabled (CPENABLE = 1, inferred from firmware that runs on the
  chips: `reset_core` in the SoC crates) and its other registers are as at power-on. Silicon is
  known to clear CCOUNT (ESP32, S3) and THREADPTR (S3); for the rest it is a guess (`Cpu::reset`).
- ESP32-S3 PIE, where the TRM is silent: the butterflies' sums are cut to 16 bits before a product
  or shift, a `.qup` form shifts the registers from before its load, a fused store stores its
  register from before the result (as Espressif's emulator does, which its release notes say
  matches the chip); vector shifts take five bits of SAR. FFT widths outside 3..=10 and an
  undocumented operand of `ee.srs.accx` stop the machine; `ee.srcmb` ignores its own, a guess. GPIO_OUT drives no pin
  and `ee.get_gpio_in` reads 0; that the GPIO instructions run while CPENABLE has the PIE off is a
  guess (`pie::exec`).
- Xtensa FPU: NaN results are QEMU's, a guess that silicon agrees. As in QEMU the steps of a
  division or square root (`div0.s`, `nexp01.s`, `divn.s`, ...) do nothing and `mkdadj.s` and
  `mksadj.s` give the exact result, so intermediate registers are not silicon's. The seeds of
  `recip0.s` and `rsqrt0.s` are a guess in their last bit, which the Newton steps after them hide.
- Xtensa memory protection: the region-protection TLB is not modelled (its reads give 0), ATOMCTL
  is ignored (`s32c1i` always compares and swaps), and an access with no memory behind it raises
  LoadProhibited or StoreProhibited, as ESP-IDF's region protection has it for illegal regions.
- Illegal here: the ESP32's DFP accelerator and EXPSTATE instructions and the S3's ERACCESS
  register; ESP-IDF uses none of them. A write of LEND whose own next address is the old or the
  new LEND loops by the new one (the ISA asks for an ISYNC there).

## QEMU oracle

After a change to an instruction's semantics or to a decoder, run the CPU crates against
Espressif's QEMU and binutils (the nightly workflow does the same; `riscv-rv32` alike):

```sh
sh scripts/qemu-oracle.sh test [DIR]    # fetch and check the pinned QEMU, write launchers, run all
```

- `qemu_cases` runs batches of single instructions from random state as one guest program on
  `-M esp32s3` (the GDB stub shows neither its FPU nor its Q registers): the FPU, the 117 PIE
  instructions QEMU has right (`QEMU_DEPARTS`), and software interrupts of two levels.
- `qemu_diff` steps random streams through this interpreter and QEMU's GDB stub, comparing the
  registers after every instruction and the memory at the end; blocks and the JIT must end where
  the interpreter did. `excluded` says what it leaves out and why.
- `fuzz` of `objdump_diff` lists random words with objdump: both must decode or refuse them alike.

## PIE from the TRM

`scripts/pietrm.py` parses the "Operation" pseudocode of the TRM's PIE chapters and runs it on
random states; `tests/pie_trm.rs` here and in [riscv-rv32](../riscv-rv32) must leave the same
state for every instruction. Its docstring says how to get the TRM's text and regenerate the
fixtures; its `fix` functions list the misprints and open points, each with what decided it.

## Correctness

Evidence by [level](../../../CONTRIBUTING.md#evidence-levels):

- E5 (manual, nightly): the [QEMU oracle](#qemu-oracle): the base ISA, windows and their
  exceptions, zero-overhead loops, MAC16, the FPU with its rounding modes and flags, and
  software interrupts (EPC, EPS, PS, EXCCAUSE), through the interpreter, blocks and the JIT.
- E5: `tests/pie_trm.rs`: all 219 PIE instructions the S3's TRM describes, against [its
  pseudocode](#pie-from-the-trm).
- E5: `tests/objdump_diff.rs` decodes the checked-in corpus (an app and the mask ROM) as binutils
  does; `tests/operands.rs` against GNU as;
  `tests/jit_parity.rs` runs 20,000 random programs through the x86-64 JIT and the block
  interpreter, and `tests/jit_edges.rs` the cache's edge cases three ways, each CI run.
- E5 (manual, nightly): `scripts/simd-libs.sh`: the tests of Espressif's esp-nn and esp-dsp, each
  kernel's assembly against its C, with tasks that preempt each other, JIT and `--no-jit`.
- E5 (manual): lockstep of a JIT and an interpreting machine on nine ESP32 and S3 images;
  every ESP32 and S3 proof loaded from a snapshot at a random time ends as the straight run.
- E4: the ESP32 and S3 proofs.
- E3: `semantics`, `isa_regressions`, `pricing`, `pricing_parity`, `jit_memory`, PIE tests;
  expected values hand-written from the ISA reference.
- E1: the [known discrepancies](#known-discrepancies).
- Gaps: nothing was compared with silicon. Timer, edge and NMI interrupts, WAITI's wake-up and
  unaligned PIE accesses that fault have no oracle; the AArch64 backend runs only in the arm64 CI
  job, instruction by instruction (`jit_single`) but in no random program, which `jit_parity`
  has on x86-64 only (R2 in [docs/risks.md](../../../docs/risks.md)).
