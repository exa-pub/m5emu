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
- [`crates/core/xtensa-lx7/src/block.rs`](../crates/core/xtensa-lx7/src/block.rs): the wiring.
  It passes to `compile` the pricing setting, the static extras and what block linking needs
  (`Link`), builds the per-dispatch `ChainCtx`, and resumes a budget cut in whichever block the
  code stopped.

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

**Block linking.** A block whose exit has a known successor (fall-through, taken branch, `j`,
`call`) or a computed one (`ret`, `retw`, `jx`, `callx`, a loop back-edge) goes straight on into
that block's compiled code instead of returning to the machine. The successor is found inline in
the entry table, and its chain entry checks that it is still the build the table names and that
its page versions still hold. Linking stops wherever the machine would act between two blocks:
- the budget is spent;
- an observer wants each block;
- a stub or probe is at the target;
- a helper reported that the bus needs the machine (`Bus::chain_allowed`: an interrupt line may
  have changed, a reset is pending);
- the block ended with an interpreted instruction (it may have changed interrupt state);
- under approximate timing, the cycles the machine will charge after the dispatch
  (`timing_extra` and `Bus::timing_penalty_view`) would reach a CCOMPARE match. Up to that match
  the next block may still run.

So a dispatch of linked blocks retires exactly what a sequence of one-block dispatches would.

## Cycles: why the default timing mode needed work

m5emu's default timing (`realistic`) sets `price_control`. Before this, `block.rs` interpreted
every block while that flag was on, even on AArch64, because native code did not charge cycles.
The x86-64 backend charges them the way the interpreter does (`jit::PRICES`):

- **Static extras.** The code adds each instruction's `static_extras` (load-use, FP readiness)
  when the instruction completes. As in the interpreter, a trapping instruction pays nothing.
- **Taken branches and calls.** Static targets add `control_price` plus the precomputed
  `BlockInsn.straddle` in their exit stub. Dynamic targets (`jx`, `ret`, `retw`, `callx`) call
  `h_straddle` for the alignment cycle.
- **Fallbacks.** `h_exec` prices its instruction the way `run_decoded_once` does
  (`control_taken`, `control_price`, `straddles`).
- **The flash/PSRAM cache model.** `Bus::priced_sources` names the `TlbEntry::src` values whose
  CPU accesses the bus prices. The inline probe takes the helper path for those, so every
  access to flash and PSRAM reaches `crates/soc/esp32/src/cache.rs` on the ESP32 and
  `price_cached_data` (the DCache model) on the S3. On the ESP32 the one exception is a hit in
  the most recent way of its two-way tag array (`Bus::mru_tags`), which costs nothing and
  changes only the hit counter and the PSRAM dirty bit; the code takes that inline. A bus that
  does not answer gets no inline memory accesses while pricing is on.
- **The S3's instruction cache.** Before every instruction in the S3's flash-mapped code
  (`0x4200_0000..0x4400_0000`) the code repeats the memo test of `Cpu::touch_fetch_lines`
  inline (the last 16-byte unit fetched and the shared cache's version, through
  `Cpu::fetch_version_addr`) and calls `h_fetch` when it fails or the instruction straddles two
  units, so misses, hits, LRU order and cycles are those of the interpreter
  (`compiled_fetch_pricing_matches_the_interpreter` in `tests/pricing_parity.rs`).
- **Changing `price_control`.** Code is compiled for one setting of `price_control`; the cache
  is flushed when it changes.

## Measurements

The host is x86-64. Every run is pinned to one core with `taskset` while other agents share the
machine (load 2–7), so single runs vary by about 5 %. The workload is
`--device core2 --no-web --fast --seconds 10` on the Core2 v1.3 factory firmware, and runs
alternate between binaries.

| build | realistic | ideal |
| --- | --- | --- |
| interpreter (`--no-jit`) | 8.4–8.7 s (53 Minsn/s) | 7.4–7.8 s (70 Minsn/s) |
| JIT with the AArch64 op set | 6.1 s (1.37×) | 5.6 s (1.31×) |
| plus calls, `entry`/`retw` and FPU moves inline | 5.5 s (1.51×) | 5.1 s (1.44×) |
| plus block linking | 4.75 s | 4.17 s |
| plus cheaper device time (GPIO interrupt masks, I2S rates, SPI2/SPI3 registers) and inline flash/PSRAM cache hits | 3.7–4.0 s (2.2×) | 3.9–4.0 s (1.95×) |
| plus `l32r` literals resolved while compiling (about 4 %) | 3.7–3.85 s | |
| plus I2S and WiFi device time at their own deadlines instead of a 256-cycle cadence | **3.24–3.32 s user (2.4×)** | **3.26–3.30 s user (2.1×)** |

On the CoreS3 (UIFlow2 2.5.5, realistic), linking compiled blocks while the S3's cache model is
on took 10 emulated seconds from 17.1–19.6 s to 13.4–15.2 s, with the same instruction count.

UIFlow2 2.5.5 on the Core2 (`--no-wifi`) and paced to real time, at the third row:

| run | interpreter (`--no-jit`) | JIT | gain |
| --- | --- | --- | --- |
| UIFlow2, realistic, `--fast` | 7.29 s, 7.26 s | 5.02 s, 5.09 s | 1.44× |
| UIFlow2, ideal, `--fast` | 6.15 s, 6.21 s | 4.41 s, 4.31 s | 1.42× |
| factory firmware paced to real time: host CPU per 10 emulated s | 8.55 s | 4.48 s | 1.91× |

Where the time of a JIT run goes now (realistic timing, factory firmware). The method:
- each section of the run loop stores a phase id that a sampling thread on the same core reads;
- SIGPROF samples of the instruction pointer are mapped onto each compiled block's layout;
- pprof alone puts time in generated code on the Rust line after the call.

| | share |
| --- | --- |
| generated code (of which the link tail and linked entries about 12 % of the run, loads and stores about 15 %, the dispatch prologue 3 %) | 49 % |
| machine loop per round and per dispatch | 11.5 % |
| `find_block` and the rest of `run_block` | 9 % |
| device time on register access: device set 6 %, I2S 2.4 %, board/GPIO/RMT 3 %, tick budget 2.3 % | 14 % |
| `h_write` (device registers, mostly SPI `CMD` and the other devices) | 7.5 % |
| `h_exec` (interpreted instructions) | 5.7 % |

Tried and not kept:
- **Block chaining in Rust**, several blocks per `run_block` call: 91 % of dispatches chained,
  and nothing changed beyond noise. The machine's work between dispatches is cheap.
- **Per-exit link slots** (no hash lookup).
- **Patched direct jumps** between linked blocks, which also avoid the shared indirect jump.
  Neither changed anything measurable. A slot can outlive the build of its target, which the
  linked entry must then check against the entry table.
- **Quantum 256 instead of 64** for the approximate timing: 10–12 % faster with and without the
  JIT. It changes the timing model (it moves instruction counts), so it is not the JIT's to make.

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

  A chip reset reboots both machines as m5emu does, and re-seeds them. The test passes for the
  Core2 v1.3 factory firmware, Core2 factory test 2.2, UIFlow2 2.5.5 Core2, UIFlow1 1.15.5 Fire,
  the Basic factory test, the M5GO factory image, the StickC and StickC Plus factory tests, and
  UIFlow2 2.5.5 on the CoreS3 (ESP32-S3).

Found on the way: the zero-overhead loop ends a block in the AArch64 backend even when LBEG
is the next instruction anyway, while the interpreter carries on. That changes block boundaries
and therefore cycle prices. The x86-64 backend follows the interpreter.

## Next steps, by expected value

1. **Device time.** Devices should advance only when one of their registers is touched or at
   their own deadline, not all of them at every register access. The SPI change showed the
   pattern: millions of accesses need no time at all. I2S and the air now have deadlines; the
   device set's tick (timers, UART, LEDC) is the next 5 %.
2. **Rounds when one core is idle.** The virtual-quantum path (one budget across several
   rounds, bit-identical by construction) also for approximate timing. The ESP32 bus has no
   deferral guard yet (only the S3's has), and the JIT helpers would need one too.
3. **Generated code.** Guest registers in host registers within a block. Addressing AR through
   the window base without the `& 63` would save two instructions per register access, but 12 %
   of block runs on the factory firmware touch a register past the wrap, so it needs a second
   variant of those blocks.
4. **The rest of the FPU** (`madd.s` needs FMA or a helper), RSR/WSR of the registers that are
   exact anywhere in a block, and `quou`/`remu`.
5. **The same pricing and linking in the AArch64 backend.**

On this firmware, an order of magnitude over the interpreter would mean about 1.8 ns per guest
instruction, device models included. The items above should bring it to roughly 3×.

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
