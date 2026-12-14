# The x86-64 JIT

m5emu compiles the firmware's basic blocks to native code on x86-64 (this backend) and AArch64;
`--no-jit` interprets them. A run with the JIT gives the same instructions, registers, cycle
counts and display as one without it, in both timing modes, and the lockstep test below checks
that. When the host refuses executable memory the core interprets and m5emu logs it.

## Where the code is

- [`crates/core/emu-core/src/jit_x64.rs`](../crates/core/emu-core/src/jit_x64.rs): the encoder.
  It only covers what the compilers emit. It is written from the Intel SDM, and each form is
  checked byte for byte against GNU `as`: the ignored test `external_encodings_match_gnu_as`
  regenerates `tests/fixtures/x64_expected.hex`, and `encodings_match_fixture` keeps the check
  running where no assembler is installed.
- [`crates/core/xtensa-lx7/src/jit/x64.rs`](../crates/core/xtensa-lx7/src/jit/x64.rs): the
  backend, the `jit::native` module on `x86_64`/Linux. It has the same contract as the AArch64
  backend in [`jit/mod.rs`](../crates/core/xtensa-lx7/src/jit/mod.rs):
  - the same block boundaries and the same exit codes (END, LEFT, TRAP, CUT, TRAP_PRE);
  - `BlockInsn.off` resume entries and the `Helpers` table of `extern "C"` functions;
  - an inline TLB probe for loads and stores, and the interpreter (`exec_insn`) for everything
    it does not emit.
- [`crates/core/xtensa-lx7/src/block.rs`](../crates/core/xtensa-lx7/src/block.rs): unchanged
  apart from the wiring. It passes the pricing setting into `compile` and accounts the static
  extras in `retire`.

Register plan (all callee-saved, so helpers can be called anywhere):

| register | holds |
| --- | --- |
| rbx | `&Cpu` |
| r15 | `&Bus` |
| rbp | the TLB |
| r12d | instructions left |
| r13d | `windowbase*4` |
| r14d | `lend − pc0` |

The frame holds the helper table, the page-version counters and the budget. Guest register `n`
is `ar[(r13d + n) & 63]`.

Emitted inline:
- ALU, shift, move, compare, multiply, `nsau`, `sext`, `extui`, SAR;
- every branch, `j`, `jx`, `ret`, `call*`/`callx*`, `entry` and `retw`;
- loads and stores (8/16/32 bit, `l32r`);
- `lsi`/`ssi`, `wfr`/`rfr`/`mov.s`, and `add.s`/`sub.s`/`mul.s`. These use SSE, which is what
  Rust's `f32` arithmetic compiles to on x86-64, so the results are bit-identical.

Through the interpreter: the rare paths (a disabled coprocessor, `woe` clear, a window underflow,
an illegal `retw`), special registers, MAC16, divide, `madd.s` (fused), and the rest of the FPU.

## Cycles: why the default timing mode needed work

m5emu's default timing (`realistic`) sets `price_control`. Before this, `block.rs` interpreted
every block while that flag was on, even on AArch64, because native code did not charge cycles.
The x86-64 backend charges them the way the interpreter does (`jit::PRICES`):

- **Static extras.** `retire` adds the `static_extras` (load-use, FP readiness) of every
  instruction that completed. As in the interpreter, a trapping instruction pays nothing.
- **Taken branches and calls.** Static targets add `control_price` plus the precomputed
  `BlockInsn.straddle` in their exit stub. Dynamic targets (`jx`, `ret`, `retw`, `callx`) call
  `h_straddle` for the alignment cycle.
- **Fallbacks.** `h_exec` prices its instruction the way `run_decoded_once` does
  (`control_taken`, `control_price`, `straddles`).
- **The flash/PSRAM cache model.** `Bus::priced_sources` names the `TlbEntry::src` values whose
  CPU accesses the bus prices. The inline probe takes the helper path for those, so every
  access to flash and PSRAM reaches `crates/soc/esp32/src/cache.rs` on the ESP32 and
  `price_cached_data` (the DCache model) on the S3. A bus that does not answer gets no inline
  memory accesses while pricing is on.
- **The S3's instruction cache.** Before every instruction in the S3's flash-mapped code
  (`0x4200_0000..0x4400_0000`) the code repeats the memo test of `Cpu::touch_fetch_lines`
  inline (the last 16-byte unit fetched and the shared cache's version, through
  `Cpu::fetch_version_addr`) and calls `h_fetch` when it fails or the instruction straddles two
  units, so misses, hits, LRU order and cycles are those of the interpreter
  (`compiled_fetch_pricing_matches_the_interpreter` in `tests/pricing_parity.rs`).
- **Changing `price_control`.** Code is compiled for one setting of `price_control`; the cache
  is flushed when it changes.

## Measurements

The host is x86-64. Every run is pinned to one core with `taskset`, while other agents share
the machine. The workload is `--device core2 --no-web --fast --seconds 10` on the Core2 v1.3
factory firmware. Runs alternate between binaries, and the instruction counts are identical
with and without the JIT.

| build | realistic (460,286,267 insns) | ideal (540,021,105 insns) |
| --- | --- | --- |
| interpreter | 8.36 s, 8.42 s (55 Minsn/s) | 7.40 s, 7.35 s (73 Minsn/s) |
| JIT, AArch64 op set | 6.12 s, 6.16 s (1.37×) | 5.62 s, 5.65 s (1.31×) |
| JIT, plus calls, `entry`/`retw` and FPU moves inline | 5.61 s, 5.47 s (**1.51×**) | 5.03 s, 5.20 s (**1.44×**) |

UIFlow2 2.5.5 on the Core2 (`--no-wifi`) and paced to real time:

| run | interpreter (`--no-jit`) | JIT | gain |
| --- | --- | --- | --- |
| UIFlow2, realistic, `--fast` | 7.29 s, 7.26 s | 5.02 s, 5.09 s | 1.44× |
| UIFlow2, ideal, `--fast` | 6.15 s, 6.21 s | 4.41 s, 4.31 s | 1.42× |
| factory firmware paced to real time: host CPU per 10 emulated s | 8.55 s | 4.48 s | 1.91× |

On a quieter machine an hour earlier the interpreter took 7.54–7.99 s realistic and 7.03–7.07 s
ideal. Compare the rows of the table with each other, not with those runs.

What was measured and is not in the tree:

- **Block chaining inside `run_block`** (several blocks per dispatch while the machine has
  nothing to do between them). It chained 91 % of the dispatches and changed nothing measurable
  (±2 %, which is noise), so it was taken out. What the machine does between dispatches is
  cheap. The remaining cost lies elsewhere:
  - per scheduling round (64 instructions): `idle_budget`, `after_round` and the device ticks
    are about a fifth of the time;
  - in the generated code, where every guest register access is an indexed memory access;
  - in the helpers: slow-path loads and stores of flash and PSRAM, and the interpreter
    fallbacks.
- **Quantum 256 instead of 64** for the approximate timing: 10–12 % faster with and without the
  JIT (7.64 s interpreted, 5.32 s with the JIT). It is a change to the timing model (it moves
  instruction counts), so it is not the JIT's to make.

## Correctness

- **Randomized parity** (`crates/core/xtensa-lx7/tests/jit_parity.rs`): random programs from
  any decodable word, half of them drawn from sampled encodings of every op the backend emits.
  The registers are random, including infinities and NaNs in the FP registers, and so are the
  window, loop and coprocessor state. Each program runs with and without pricing, and through
  both the inline TLB path and the helpers. After every dispatch the compiled and the
  interpreted core and their memories must be identical. 20,000 trials run by default;
  `JIT_PARITY_TRIALS=300000` passes.
- **Lockstep on real firmware** (`crates/m5emu/src/lockstep.rs`, ignored by default; the machines are built as m5emu builds them). Two
  machines, one compiling and one interpreting, are compared every million instructions: every
  register of both cores, CCOUNT, the instruction count, `timing_extra` and bus cycles, and the
  display at the end. Both modes run for 10 emulated seconds each. The machines get the same
  RTC time and the same WDEV seed (`Wdev::seeded`), so the random number generator cannot make
  them differ.

  ```sh
  M5EMU_ROM=$PWD/rom M5EMU_LOCKSTEP=core2-v1.3:$PWD/fw.bin,fire:$PWD/fire.bin \
      cargo test --release -p m5emu --bin m5emu lockstep -- --ignored --nocapture
  ```

  It passes for the Core2 v1.3 factory firmware, Core2 factory test 2.2, UIFlow2 2.5.5 Core2,
  UIFlow1 1.15.5 Fire, the Basic factory test, the M5GO factory image, and the StickC and
  StickC Plus factory tests.

Found on the way: the zero-overhead loop ends a block in the AArch64 backend even when LBEG
is the next instruction anyway, while the interpreter carries on. That changes block boundaries
and therefore cycle prices. The x86-64 backend follows the interpreter.

## Next steps, by expected value

1. **Keep guest registers in host registers** within a block, written back at exits and around
   helpers. Today every access is a `lea`/`and`/load chain through memory.
2. **The per-round machine work** (`idle_budget`, `next_deadline`, device ticks), which is
   outside the JIT and costs as much as the JIT saved.
3. **Inline the flash/PSRAM cache probe**: a hit costs nothing, so the line lookup of
   `ExtCache` can be generated code and only a miss calls the bus. `l32r` from flash is 5 % of
   all instructions.
4. **The rest of the FPU** (`madd.s` needs FMA or a helper), RSR/WSR of the registers that are
   exact anywhere in a block, and `quou`/`remu`.
5. **The same pricing in the AArch64 backend**, so macOS hosts run compiled in the default mode
   too.

## RISC-V (C3, C6, C5, P4)

`riscv-rv32` has a plain interpreter: no block cache, no JIT. The way there:

1. Move the ISA-neutral half of `block.rs` into `emu-core`: the entry table, page-version
   validation, resume after a cut, the CCOMPARE/timer bound, and code-cache ownership.
2. Give the RISC-V core blocks.
3. Write an emitter on `jit_x64.rs` with the same exit protocol and helper table. RV32IMC is a
   closer fit than Xtensa: no windows, no zero-overhead loops, and `x0` is a constant.

## Risks

- **RWX memory.** Code memory is mapped read-write-execute (`MAP_NORESERVE`, 256 MiB of address
  space per core, committed as written, unmapped on drop). Hardened kernels may refuse this; the
  core then runs without code. W^X with `mprotect` is the fix.
- **Writes to the running block.** A store that rewrites a later instruction of its own block
  takes effect at the next block entry. The interpreter behaves the same way, and silicon needs
  `isync`.
- **Address 1.** The block cache uses pc 1 as its empty-slot marker. A jump to address 1 then
  runs a phantom block in both the interpreter and the JIT, instead of raising a fetch
  exception. This predates the JIT. The parity test avoids it.
