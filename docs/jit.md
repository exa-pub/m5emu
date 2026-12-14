# An x86-64 JIT for the CPU cores

Status: design and baseline. Nothing here has been implemented yet. The code it refers to is
esp32sim at [`2f9443a`](https://github.com/joakimeriksson/esp32sim-dev/tree/2f9443a90a8cfbd81764af7fdabcbd8d33eaf283),
which this repository is absorbing into its own tree. Once that is done, the paths below are
relative to the in-tree copies of `xtensa-lx7`, `emu-core` and `riscv-rv32`.

## Why

The host is x86-64. The upstream JIT emits AArch64 only, so every run here goes through the block
interpreter. Many simulations share an 8-core machine, so host CPU per emulated second is the
number that matters.

## Baseline (x86-64, release build, `taskset` to one core)

| workload (`--device core2`, 10 emulated s, `--fast`) | timing | wall | guest instructions | Minsn/s |
| --- | --- | --- | --- | --- |
| Core2 v1.3 factory firmware | realistic (default) | 7.54–7.99 s (7 runs) | 460,286,267 | 58–61 |
| Core2 v1.3 factory firmware | ideal | 7.03–7.07 s (4 runs) | 540,021,105 | 76–77 |
| UIFlow2 2.5.5 Core2 | realistic | 7.59–7.72 s (3 runs) | 417.6–419.3 M | 54–55 |
| UIFlow2 2.5.5 Core2 | ideal | 6.64–6.65 s (3 runs) | 453,704,969 | 68 |
| Core2 factory test v2.2 (mostly idle) | realistic | 3.09 s | 139,517,782 | 45 |

Paced to real time (no `--fast`), the factory firmware takes 8.3–8.4 s of host CPU for 10
emulated seconds: 84 % of one core for a single board. UIFlow2 fell behind real time (12.05 s
wall for 10 s).

Noise: ideal timing repeats to within 0.6 %. Realistic timing spreads by up to 6 % between runs
while other agents use the machine. UIFlow2's instruction count also changes from run to run in
realistic mode, because the WiFi and NAT path reads the host clock. Only compare runs of one
binary and one workload against each other, interleaved, with the instruction count checked.

## Where the time goes

Measurement method: `perf` is not available here (`perf_event_paranoid` is 4, and running it as
root was refused), so a scratch harness sampled the run with `pprof-rs` (SIGPROF at 1 kHz), for
8 emulated seconds after a 2-second warm-up. Fat LTO inlines most of the hot path, so
attribution to individual functions is coarse. The totals are reliable:

| share of host time (factory firmware, realistic) | |
| --- | --- |
| block interpreter: per-instruction loop, `exec_insn` and the memory accesses it makes | ~73 % |
| machine dispatch between blocks: `step_blocks`, `finish_step`, `refresh_irq` and the interrupt-source scan | ~15 % |
| device ticks (`flush_ticks`, timers, I2S, RMT, SPI/panel) | ~9 % |

Instruction census, weighted by execution count and taken from a `BLOCK` observer:

- Factory firmware: 460.7 M instructions in 108.3 M dispatches, **4.25 instructions per
  dispatch**. Top ops: `add.n` 7.5 %, `l32i.n` 6.9 %, `slli` 6.0 %, `memw` 5.9 %, `addi.n` 5.5 %,
  `l32r` 5.0 %, `s32i.n` 4.7 %, `extui` 3.8 %, `j` 3.7 %. Together, ALU, shift, move, load,
  store and branch ops are ~80 % of all instructions. `entry`, `retw`, `call8` and `callx8` are
  6 %. FPU ops (the sound FFT) are 7 %, and RSR/WSR 1.4 %.
- UIFlow2: 417.7 M instructions in 114.5 M dispatches, **3.65 per dispatch**. Calls, `entry`
  and returns are 10.5 %, and RSR/WSR 3.4 %.

What follows from this:

1. Blocks are short, so per-dispatch cost limits any JIT that returns to the machine after every
   block. Upstream measured the same on AArch64 (29 % of time between blocks with the JIT on; see
   [speed-plan.md](https://github.com/joakimeriksson/esp32sim-dev/blob/2f9443a90a8cfbd81764af7fdabcbd8d33eaf283/docs/speed-plan.md)).
   Upstream got 1.23–1.46× from its JIT without block chaining. Expect the same here at first.
   Block chaining and inlined `call`/`entry`/`retw` are the steps after that.
2. **The default timing mode disables native code.** `run_decoded_once` in
   [`block.rs`](https://github.com/joakimeriksson/esp32sim-dev/blob/2f9443a90a8cfbd81764af7fdabcbd8d33eaf283/xtensa-lx7/src/block.rs)
   interprets every block when `price_control` is set (`observed_timing`). m5emu sets that flag
   unless `--timing ideal`. Even on an AArch64 Mac, m5emu therefore runs interpreted by default.
   A JIT is only useful here if compiled code charges the same cycles the interpreter does.
3. Cheaper wins that do not need a JIT, to measure separately:
   - the per-dispatch interrupt-line refresh (`Peripherals::lines_dirty` scans every source);
   - `TimerGroup::irq_sources`, which shows up in the device ticks;
   - the machine's per-block bookkeeping in `step_blocks`.

   Each of these is a few percent. None is a 2×.

## How the JIT plugs in

Upstream code that matters for the design:

- [`block.rs`](https://github.com/joakimeriksson/esp32sim-dev/blob/2f9443a90a8cfbd81764af7fdabcbd8d33eaf283/xtensa-lx7/src/block.rs):
  block discovery (`ends_block`, `must_start_block`, at most 32 instructions, the stub/probe
  bloom), the 128 K-entry cache, and validation by the write versions of the at most two
  256-byte pages a block spans. It also holds resume-after-cut, the CCOMPARE bound
  (`timer_limit`) and `retire` (instruction count, CCOUNT, the exit codes).
- [`jit/mod.rs`](https://github.com/joakimeriksson/esp32sim-dev/blob/2f9443a90a8cfbd81764af7fdabcbd8d33eaf283/xtensa-lx7/src/jit/mod.rs):
  the AArch64 backend, selected as `mod native` by `cfg`. Its contract:
  - `compile(cache, &mut [BlockInsn], pc0, fast) -> Option<offset>` fills each `BlockInsn.off`,
    which is the resume entry point.
  - `run(code, cpu, bus, helpers, limit, entry, fast_mem) -> done | exit << 16`, with the exit
    codes END, LEFT, TRAP, CUT and TRAP_PRE.
  - A `Helpers` table of `extern "C"` functions, generic over the bus: read and write by width,
    `exec` (one instruction through `exec_insn`), `raise_mem`, the window-overflow check, and
    PIE.
  - ALU, shift, move, compare and every branch are emitted inline. Loads and stores probe the
    bus's TLB inline (`Bus::fast_mem`) and call a helper on a miss.
  - Guest register `n` lives at `ar[(windowbase*4 + n) & 63]`, with the window base cached per
    block and reloaded after a helper. The overflow pre-check is emitted once per frame size
    per block.
  - The zero-overhead loop is tested after every fall-through instruction, and `block_break`
    after every bus access.
- [`emu-core/src/jit_a64.rs`](https://github.com/joakimeriksson/esp32sim-dev/blob/2f9443a90a8cfbd81764af7fdabcbd8d33eaf283/emu-core/src/jit_a64.rs):
  the AArch64 encoder. [`emu-core/src/bus.rs`](https://github.com/joakimeriksson/esp32sim-dev/blob/2f9443a90a8cfbd81764af7fdabcbd8d33eaf283/emu-core/src/bus.rs):
  `TlbEntry` (a 32-byte C layout), `FastMem` and the page-version hooks.
- Cycle accounting: the core charges control flow through `timing_extra`. That is the sum of
  `static_extras` (the load-use cycle and FP result readiness, computed per block), plus
  `control_price` (taken branch, `j`, call and return +2, `jx` and `callx` +5, loop setup +4,
  divide +3/+4), plus one cycle when a taken transfer lands on an instruction that straddles a
  fetch word, plus 6 for taking an exception or interrupt. The machine collects this after every
  dispatch, together with `Bus::take_timing_penalty`. That penalty is the flash/PSRAM cache model in
  [`crates/esp32/src/cache.rs`](../crates/esp32/src/cache.rs), which prices every CPU load or
  store that the bus resolves to flash or PSRAM.

### Where the backend goes

The CPU crates are becoming ours, so the backend goes where the AArch64 one already is:

- `emu-core/src/jit_x64.rs`: an x86-64 encoder beside `jit_a64.rs`. It covers mov, ALU,
  shifts, `imul`, `movzx`/`movsx`, `lea`, `setcc`/`cmovcc`, `lzcnt`/`bsr`, jumps and calls with
  label fixups, and push/pop. It is written from the Intel SDM and checked against
  `objdump`/GNU `as` in a unit test, as `jit_a64.rs` is checked against clang.
- `xtensa-lx7/src/jit/x64.rs`: the x86-64 `mod native`. It has the same contract as the AArch64
  backend (compile, run, `Helpers`, exit codes, `BlockInsn.off`), so `block.rs` needs only its
  `cfg` widened (`code_short` and the module selection).
  - Executable memory comes from `mmap` RWX on Linux. A later W^X variant would use
    `mprotect`.
  - Register plan (SysV callee-saved, so helpers can be called freely): rbx = `&Cpu`,
    r12d = instructions left, r13d = `windowbase*4`, r14d = `lend − pc0`, r15 = `&Bus`,
    rbp = TLB base. The `Helpers` pointer and the page-version pointer sit in the frame.
- `--jit` on the m5emu command line calls `Core::set_jit(true)`. It stays off by default until
  the differential test has run clean across the firmware set.

Options that were weighed before the absorption, and why they lose now:

- A wrapper `Core` in our own crate, using only the public API of `xtensa-lx7`. `exec_insn`,
  `check_overflow`, `static_extras` and `control_price` are crate-private, so the wrapper would
  have to fall back to `exec::step` and reimplement block discovery, resume and the cycle model
  next to the originals. That gives two copies of the timing model, plus subtle interplay with
  the interpreter's private resume state.
- A visibility-only patch to a vendored `xtensa-lx7`. It is small, but it still duplicates
  `block.rs`.
- A fork. It is the same code with no way to land it here.

### Cycles in compiled code (needed for the default mode)

`observed_timing` is replaced by "the backend prices". It is true for the x86-64 backend, and
for AArch64 once that backend emits the same prices.

- `decode_block` already computes `extras[k]` before `compile`. Pass the slice to `compile`.
  The generated code adds the prefix sum of the instructions it retired to `cpu.timing_extra`
  at each exit. A trapping instruction pays nothing, as in the interpreter.
- A taken branch or `j` adds `control_price(op, true)` plus `BlockInsn.straddle`, both
  compile-time constants, in its exit stub.
- `h_exec` (the interpreter fallback) prices its instruction the way `run_decoded_once` does,
  using the same functions, so the two cannot drift. A trap adds the +6 in `run_block`, which
  already happens.
- The flash/PSRAM cache model needs every such access to reach the bus. `TlbEntry` gains a
  `priced` flag, set by `tlb_fill` while the cache model is on. The inline probe takes the
  helper path for priced entries, so internal SRAM and ROM stay inline.
- `icache_fill` (the experimental fetch-line model) keeps the interpreter for now.

## Slices

1. **x86-64 backend, interpreter parity.** The encoder, the backend with the AArch64 op set,
   priced exits and the `priced` TLB flag. `--jit` stays opt-in.
   - Correctness: per-op randomized tests (one-instruction blocks against `exec_insn` on a
     `FlatRam`, with the full `Cpu` compared). Then a lockstep test that runs a JIT machine and
     an interpreter machine on real firmware in chunks of 1 M instructions and compares every
     core register, `insn_count`, CCOUNT, `timing_extra`, bus cycles and the display.
     Firmware and ROM are found through environment variables, and the test is `#[ignore]`d
     when they are absent.
   - Expected: 1.2–1.5×.
2. **Inline `call*`/`entry`/`retw`/`ret`** (6–10 % of instructions, and every function start).
   Also `rsr`/`wsr` of the registers that are exact anywhere in a block (`exact_rsr`), and the
   FP ops the factory firmware's FFT uses (SSE scalar, with Xtensa rounding and NaN rules checked
   by the randomized tests).
3. **Block chaining.** Jump from one compiled block straight into the next when no check is due.
   - The checks to fold into generated code: the budget, the CCOMPARE bound, a pending
     interrupt, `block_break` and the stub/probe bloom.
   - The penalty the machine takes after each dispatch must then be taken inside the chain.
     Expected to be the largest single step, because blocks average 3.7–4.3 instructions.
4. **Register caching** within a block (the windowed registers in host registers, spilled
   around helpers).

## RISC-V (C3, C6, C5, P4)

`riscv-rv32` has a plain interpreter: no block cache, no JIT. The path:

1. Move the ISA-neutral half of `block.rs` into `emu-core`: the entry table, page-version
   validation, resume-after-cut, the timer bound and the code-cache ownership. Do this together
   with the executable-memory allocator and the TLB-probe emitter, which are already ISA-neutral.
2. Give `riscv-rv32` blocks first, and measure: the interpreter-only gain was 1.24–1.42× on
   Xtensa.
3. Then a RISC-V emitter on the same x86-64 encoder and exit protocol. RV32IMC maps onto x86-64
   more directly than Xtensa does: no register windows, no zero-overhead loops, and `x0` is a
   constant.

## Open risks

- Exactness is the bar. `--jit` must give the same instruction count, registers and display
  as the interpreter, in both timing modes. The lockstep test is what keeps that true; build it
  before the speed work.
- RWX pages on Linux are allowed by default, but hardened kernels and some containers forbid
  them. The backend must fall back to the interpreter when `mmap` fails, and later use W^X.
- Upstream measured the dispatch share at about 30 % with the AArch64 JIT on. Without chaining,
  this backend will plateau at a similar level.
- Two caches, per core, each up to 256 MiB of reserved address space. Committed memory stays
  small, but 190 boards × parallel runs should be checked against the 15 GB machine.
