# The x86-64 JIT

m5emu compiles the firmware's basic blocks to native code: the Xtensa cores (ESP32, S3) on x86-64
and AArch64, the RISC-V cores (C5, C6, P4) on x86-64; `--no-jit` interprets them. A run with the
JIT gives the same instructions, registers, cycle counts and display as one without it, in every
timing mode, and the lockstep test below checks that. When the host refuses executable memory
the core interprets and m5emu logs it. The first part of this note is the Xtensa backend, the
second ([RISC-V](#risc-v-c5-c6-p4)) the RISC-V one; what both share is in `emu-core`.

## Where the code is

- [`crates/core/emu-core/src/jit_x64.rs`](../crates/core/emu-core/src/jit_x64.rs): the encoder.
  It only covers what the compilers emit. It is written from the Intel SDM, and each form is
  checked byte for byte against GNU `as`: the ignored test `external_encodings_match_gnu_as`
  regenerates `tests/fixtures/x64_expected.hex`, and `encodings_match_fixture` keeps the check
  running where no assembler is installed. The same file holds what both backends share: the
  executable memory (`CodeCache`), the inline software-TLB probe (`tlb_probe`) and write-version
  bump (`bump_version`), the block-linking lookup (`chain_lookup`) and the bus helpers of
  generated code (`bus_helpers`).
- [`crates/core/emu-core/src/blocks.rs`](../crates/core/emu-core/src/blocks.rs): the block
  table both cores use (entry layout, version check, slot hash, exit codes) and the cycle
  contract between a block cache and its generated code.
- [`crates/core/xtensa-lx7/src/jit/x64.rs`](../crates/core/xtensa-lx7/src/jit/x64.rs): the
  Xtensa backend, the `jit::native` module on `x86_64`/Linux. It has the same contract as the
  AArch64 backend in [`jit/mod.rs`](../crates/core/xtensa-lx7/src/jit/mod.rs):
  - the same block boundaries and the same exit codes (END, LEFT, TRAP, CUT, TRAP_PRE);
  - `BlockInsn.off` resume entries and the `Helpers` table of `extern "C"` functions;
  - an inline TLB probe for loads and stores, and the interpreter (`exec_insn`) for everything
    it does not emit.
- [`crates/core/xtensa-lx7/src/block.rs`](../crates/core/xtensa-lx7/src/block.rs): the wiring.
  It passes to `compile` the pricing setting, the static extras and what block linking needs
  (`Link`), builds the per-dispatch `ChainCtx`, and resumes a budget cut in whichever block the
  code stopped.

A WASM backend for the Xtensa cores (`jit/wasm*.rs` with its tests, about 10k lines, inherited
from esp32sim's browser build) compiled only for `wasm32`, which nothing in this project built or
tested; it was removed with its hooks in the block cache. The last tree that has it is
`fb11efbc` (`git show fb11efbc:crates/core/xtensa-lx7/src/jit/wasm.rs`).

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

- **Against QEMU** (`tests/qemu_diff.rs`, ignored; nightly): every random stream that the
  interpreter runs against Espressif's QEMU also runs through the block interpreter and the
  JIT, which must end where the interpreter did ([docs/audit/oracle.md](audit/oracle.md)).
- **Edge cases** (`tests/jit_edges.rs`, in CI): a store into the running block, code rewritten
  between dispatches, an instruction straddling two version pages, loops whose body writes
  LCOUNT or that run under PS.EXCM, faults in the middle of a block, a timer interrupt inside a
  chained loop, dispatches resuming inside compiled blocks; each run single-stepped, as
  interpreted blocks and compiled.

A store into the running block's own code (inline, through a helper, or by an instruction the
interpreter runs) ends the block after it, so the next instruction is fetched again as the
interpreter fetches every instruction: in the x86-64 backend when the store moved a version of
the block's pages, in the AArch64 backend when it hit the block's bytes, in the block
interpreter when the block's pages changed. Compiled code reports what it retired in 16 bits,
so a dispatch is cut at 65,535 instructions.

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

Measured ceilings for items 1 and 3 (December 2026, `--profile-jit`, 10 s of UIFlow2 2.5.5):

| | Core2 | CoreS3 |
| --- | --- | --- |
| generated code | 48.7 % | 43.5 % |
| of which exits, links and out-of-line paths / the dispatch entry | 40 % / 11 % | 48 % / 11 % |
| machine loop, `find_block` and the rest of `run_block` | 26 % | 27 % |
| interpreted instructions (`h_exec`) | 9 % | 5.5 % |
| device time (device set, I2S, board, tick budget; the S3's per-round tick) | 4.4 % | 5.7 % |

- **One budget check per block.** One more compare and branch per instruction costs 4 % on the
  Core2 factory test and 1 % on the CoreS3 (3 % on the P4 chatbot, 5 % on the 4B), which bounds
  what removing the per-instruction check could save. It needs a second body per block for
  budgets that end inside it (interpreting those tails instead costs more than it saves), so
  compilation and code size double; not worth it yet.
- **Registers in host registers.** The ALU ops themselves are a few percent of the samples in
  generated code; loads and stores (`l32i.n`, `s32i.n`, `l8ui`) about a fifth. The time is in
  exits, links and the dispatch entry, and in what surrounds each dispatch.
- **Code size.** About 1.65 KiB of host code per block on both ISAs (UIFlow2 on the Core2: 53,000
  blocks, 86 MiB in 10 s; the P4 chatbot: 39,000 blocks, 66 MiB in 3 s), most of it out-of-line
  stubs. Smaller blocks and shared stubs are more likely to pay than the two items above.
- **The multiplicative slot hash** that helped RISC-V does not help here: the Core2 compiles more
  blocks with it (68,000), the CoreS3 fewer (45,000), and neither runs faster.
- **Device time per device**: the ceiling is the 4–6 % above. The ESP32 and S3 buses cap a
  deferral (`QUIET_TICK_DEFER`, `MAX_TICK_DEFER`) because not every device names its next event,
  so the goldens depend on the caps; per-device deferral would first need each device to name
  every event that changes a register or an interrupt source, as the RISC-V buses' devices do.

On this firmware, an order of magnitude over the interpreter would mean about 1.8 ns per guest
instruction, device models included. The items above should bring it to roughly 3×.

## RISC-V (C5, C6, P4)

The RISC-V cores (`riscv-rv32`: the C3, C5 and C6, the P4's two cores, and the C5 or C6 a P4 board
carries as its co-processor) run blocks, compiled to native code on x86-64/Linux and interpreted
from the decoded arena on other hosts. `--no-jit` keeps the single-step interpreter
(`exec::run_steps`), which is the oracle; `M5EMU_INTERPRET_BLOCKS=1` keeps the blocks but
interprets them, which tells a block bug from a code-generation bug. A bus without page
versions gets the single-step interpreter.

- [`crates/core/riscv-rv32/src/block.rs`](../crates/core/riscv-rv32/src/block.rs): the block
  cache and `Core::run`. Blocks are decoded once into an arena and entered from the shared
  entry table (`emu_core::blocks`, indexed by `index_mul`: RISC-V code sits in ROM, SRAM and the
  flash window at addresses that differ only in high bits, which the Xtensa hash folds onto each
  other). A block pushed out of its slot keeps its code in a side table and comes back without
  being compiled again. A block that cannot be compiled is interpreted from the arena.
- [`crates/core/riscv-rv32/src/jit/x64.rs`](../crates/core/riscv-rv32/src/jit/x64.rs): the
  backend, on the shared encoder, TLB probe, version bump, linking lookup and bus helpers.
- [`crates/core/emu-core/src/pagemap.rs`](../crates/core/emu-core/src/pagemap.rs): the software
  TLB and code-page versions the C3, C5, C6 and P4 buses embed. Every write that can change code
  moves a version: CPU stores, loaders, DMA through `DmaMemory` and the buses' own DMA paths,
  the radios' buffers, SPI flash and PSRAM programming, the BLE controllers' flash patches and
  the C3 link controller's descriptor writes, and every MMU write (which also
  moves all versions of flash and PSRAM, since code decoded through the old mapping is gone).

What stays exactly as the interpreter has it, and how:

- **Dispatch boundaries.** `run` stops where `run_steps` stops: after a trap, after an
  instruction after which the bus asks for the machine (`Bus::block_break`), at a pc the machine
  intercepts (the boundary bloom), and when the budget is spent. A dispatch that starts while
  the bus already asks for the machine runs one instruction, as the interpreter does.
- **Interrupts.** The core's interrupt input changes only between dispatches, and what decides
  whether it is taken (`mstatus.MIE`, the CLIC level and threshold) only through CSR
  instructions, `mret` and traps, which all end blocks. The check therefore runs before each
  block; an interrupt, the wake-up from `wfi` and a fetch fault take the single-step path, and a
  core asleep with nothing to wake it spends the rest of the budget at once.
- **Blocks** end at unconditional transfers, CSR instructions, `ecall`/`ebreak`/`mret`/`wfi`,
  `fence.i`, the Zcmp returns and Zcmt jumps, and the hardware-loop setup; a taken conditional
  branch leaves a block in the middle (a side exit). At most 32 instructions, so a block spans at
  most two 256-byte version pages.
- **Cycles.** One cycle per instruction, counted as the interpreter counts them: a trapping
  instruction counts but does not retire. Compiled code adds its count when it returns
  (`emu_core::blocks`), so an instruction that reads or writes the counters (`mcycle`,
  `minstret`, `cycle`, `instret` and their halves, Espressif's `mpccr`) is a block of its own,
  interpreted, which linking never enters.
- **Hardware loops** (the P4's `esp.lp.*`): while a loop counter is non-zero, blocks run in the
  block interpreter, where `exec_insn` takes the back-edge. The instructions that arm a loop
  end blocks, and a block that ends with an interpreted instruction does not link on.
- **LR/SC and the AMOs** run in `exec_insn` (the reservation is the interpreter's).
- **Self-modifying code.** A block is valid while the versions of its pages hold, checked on
  every entry, linked ones included. A store into the block's own pages, inline or through a
  helper, leaves the block after it, so the next instruction is fetched again, as the
  interpreter fetches every instruction; so does a helper that changed them (DMA).

Register plan (all callee-saved): rbx `&Cpu`, r15 `&Bus`, rbp the TLB, r12d instructions left,
r13 the page-version counters, r14 the helper table. Guest register `n` is `[rbx + x + 4n]`;
`x0` reads as zero and writes to it are dropped.

Emitted inline: RV32I; M, with the results RISC-V defines for division by zero and overflow;
the Zba/Zbb/Zbs forms with a plain x86 equivalent (all but `cpop` and `orc.b`); `cm.mva01s` and
`cm.mvsa01`, and `cm.push`/`cm.pop`/`cm.popret(z)` when the frame lies in one mapping (a push
also in one version page; else the interpreter, which also takes a fault part-way exactly);
loads and stores through the inline TLB probe, with the bus helpers for devices and anything the
TLB does not map; every branch and jump, linked to the next block as on Xtensa. Through the
interpreter (`h_exec`): A, F, CSRs, the system instructions, Zcmt, the hardware-loop setup and
the PIE. On real firmware these are a few hundred thousand calls in a billion instructions.

The bus sees the pc of each instruction in the interpreter (`Bus::note_pc`; the C5 and C6 keep
the last one as the "saved PC" a reset reports). Helpers show it as the interpreter would, and
compiled code records the last instruction it ran at each exit (`Cpu::last_pc`), which the core
shows the bus when the code returns. Only `--debug pcs`, which counts every pc, needs `--no-jit`.

Measurements. The host is x86-64, shared with other jobs (load 8–14), so single runs vary by
5–10 %; the times are user CPU seconds of `--no-web --fast --seed 1 --no-internet` runs of the
regression suite's proofs, the same binary with and without `--no-jit` (the co-processor
follows the flag), the screens identical:

| run | `--no-jit` | JIT | gain |
| --- | --- | --- | --- |
| C5 Touch LCD 1.69, factory image, 10 s | 10.2 s | 9.1 s | 1.12× |
| P4 Function EV board, Brookesia chatbot, 3 s | 13.3 s | 9.5 s | 1.40× |
| P4X Function EV board, xiaozhi 2.6.0, 3 s | 26.1 s | 12.6 s | 2.06× |
| WTP4C5MP07S (P4 + C5 co-processor), factory image, 3 s | 30.2 s | 18.9 s | 1.60× |
| P4 WiFi6 Touch LCD 4B (P4 + C6 co-processor), factory image, 10 s | 136.6 s | 73.4 s | 1.86× |

Blocks without code (`M5EMU_INTERPRET_BLOCKS=1`, what AArch64 hosts get) take the P4X run to
16.6 s (1.57×): most of the gain over the single-step interpreter is not fetching and decoding
every instruction. The C5 board spends 10 s mostly asleep in `wfi` (85 million instructions run of 2.4 billion
counted), so its time is the devices'. Where the P4X run's time goes with the JIT
(`--profile-jit`): generated code 25 %, device reads through the helpers 32 % (nearly all one
polling loop, see the next steps), the device tick of each 64-instruction round 35 %. Before
the multiplicative slot hash and the side table of displaced blocks, the P4 chatbot compiled
107,000 blocks in 3 s (collisions of ROM, SRAM and flash code in the Xtensa hash); now 33,000.

Gates:

- **Randomized parity** (`crates/core/riscv-rv32/tests/jit_parity.rs`): random programs, half of
  the words drawn from encodings of what the backend emits (register and immediate ALU forms, M,
  Zb*, loads and stores near registers pointed into memory and into a device window that breaks
  blocks, short branches, jumps, compressed pairs), the rest random, from random registers on an
  IMAC and an IMAFC/CLIC core, sometimes with a hardware loop armed. Each runs for 12 dispatches
  of random budgets with blocks and with `--no-jit`, on a bus with and without the inline TLB;
  after every dispatch the result, the cores, the memories, the device accesses and the last pc
  shown to the bus must be identical. 20,000 programs by default; `JIT_PARITY_TRIALS=300000`
  passes. A second test stores over the next instruction of its own block.
- **Against QEMU** (`tests/qemu_diff.rs`, ignored; nightly): each random stream run against
  Espressif's QEMU also runs through `Core::run` with blocks and must end where the single-step
  interpreter did ([docs/audit/oracle.md](audit/oracle.md)). Blocks decode as the core does
  (`exec::decode_for`: the C3 refuses the later cores' Zcb, Zcmp, Zcmt and Zb* encodings).
- **Lockstep on real firmware** (`crates/m5emu/src/lockstep.rs`), as for Xtensa, with the RISC-V
  core's architectural state (pc, x and f registers, the CSRs, the counters, the hardware
  loops, the LR reservation) and an optional co-processor image as a third field.

### Device time on the RISC-V buses

The machine ends a round every 64 instructions and calls `SocBus::tick`. The C3, C5, C6 and P4
buses used to deliver that time to every device at once and have the interrupt lines
re-derived: a third of a JIT run, and as much of an interpreted one. They now collect it
(`esp_soc::devtime::DeviceTime`) and deliver it only when something could happen:

- at the next deadline their devices name after each delivery (`device_budget` in each bus):
  the timers (`Dispatch::cycles_until_deadline`), the USB Serial/JTAG start of frame, the next
  I2S frame of a running stream, the next overflow of a LEDC timer while an interrupt is enabled
  or a duty waits for it, the C3's RTC watchdog, WiFi completions and air events, board edges,
  the P4's AXI DMA and the next turn of its co-processor;
- before every register access (so registers show exact time), with the deadline derived again
  after a read and per-round delivery for the round after a write (what a write starts, a
  countdown armed or a co-processor run, need not show in the deadlines);
- before every host edit (input, board commands, loaders), and at a co-processor's next round
  after its host had a turn (`SocBus::touch_devices`);
- at every round while work is retried per round (a pending SPI or DMA transfer, GPIO changes
  for the board, a busy SDIO slave) or a device is busy in a way the bus does not predict (the
  C3's BLE link controller, a transmitting RMT, the C6's MCPWM, UART pins on the board).

Device time is additive (a delivery of a + b cycles does what one of a and one of b do) and no
deadline is late, so this is exact, not an approximation: what registers, interrupt lines,
memory and the board see at every instruction is what per-round delivery shows.
`SocBus::next_deadline`, which bounds the machine's idle skips, reads the timers as they will be
once the collected time is delivered (`Dispatch::cycles_until_deadline_after`), so idle rounds
are the same too. `M5EMU_EAGER_DEVICES=1` delivers every round; the lockstep test with
`M5EMU_LOCKSTEP_EAGER=1` runs its interpreting machine (and its co-processor) that way, which
checks lazy delivery and the JIT at once. It is identical on the C5 factory image (10 s), the
P4 chatbot and the P4X xiaozhi images, the 4B (P4 + C6) and WTP4C5MP07S (P4 + C5) pairs, and
the Kevin, Surfer, LCKFB and three Xmini C3 boards.

| run (JIT on, user CPU seconds) | per round | lazy | gain |
| --- | --- | --- | --- |
| C5 Touch LCD 1.69, factory image, 10 s | 10.6 s | 1.8 s | 6× |
| P4 Function EV board, Brookesia chatbot, 3 s | 10.0 s | 5.1 s | 2.0× |
| 4B (P4 + C6 co-processor), factory image, 10 s | 32.1 s | 12.7 s | 2.5× |
| WTP4C5MP07S (P4 + C5 co-processor), factory image, 3 s | 18.3 s | 12.3 s | 1.5× |
| Surfer C3 1.14" TFT, xiaozhi 2.6.0, 8 s | 4.6 s | 1.9 s | 2.4× |
| P4X Function EV board, xiaozhi 2.6.0, 3 s | 26.2 s | 20.1 s | 1.3× (load 12) |

The P4X image spends most of its time polling a 2D-DMA register (next steps). The C3 proofs now
run in 0.6–2.2 s of wall time for 6–8 emulated seconds.

### Interrupt lines after register writes

Every register write on these buses used to mark the interrupt lines for the machine to derive
again (`irq_dirty`), which also ends the dispatch: on the P4 chatbot a fifth of the run, most of
it in the CLIC (scanning its 48 interrupts on every derivation) and nearly all for writes that
move nothing, such as FreeRTOS raising and lowering the CLIC threshold for critical sections and
the SHA accelerator's message words. Now, with lazy device time and the lines current before the
write, the bus derives them itself after the write and keeps the mark only if the interrupt a
core is offered (`Soc::irqs`, now `presented` in each bus) changed or a reset was asked for. A
later derivation finds the same state, so this is exact. Writes to the interrupt controller's own
enable, clear, priority and threshold registers change no source; while no read or device time
has come since the last derivation (`lines_stale`) they skip it. The CLIC keeps the set of
pending and enabled interrupts and updates only the lines that moved. The lockstep test with
`M5EMU_LOCKSTEP_EAGER=1` is identical on the same images as above.

| run (JIT on, user CPU seconds, load 3–6) | before | after | gain |
| --- | --- | --- | --- |
| P4 Function EV board, Brookesia chatbot, 3 s | 4.79 s | 3.47 s | 1.38× |
| 4B (P4 + C6 co-processor), factory image, 10 s | 11.66 s | 9.01 s | 1.29× |
| WTP4C5MP07S (P4 + C5 co-processor), factory image, 3 s | 3.79 s | 3.00 s | 1.26× |
| C5 Touch LCD 1.69, factory image, 10 s | 1.64 s | 1.42 s | 1.15× |
| Surfer C3 1.14" TFT, xiaozhi 2.6.0, 8 s | 1.79 s | 1.84 s | none |
| P4X Function EV board, xiaozhi 2.6.0, 3 s | 16.6 s | 17.3 s | none (it polls) |

Next steps for RISC-V, by expected value:

1. **The P4X's 2D-DMA channels.** ESP-IDF resets each channel and waits for its RESET_AVAIL bit.
   The model sets it for OUT channels 0–2 and IN channels 0–2 (`dsi.rs`), but the v3 silicon has
   a fourth OUT channel (`DMA2D_OUT_STATE_CH3_REG`, 0x5008_8324, `hw_ver3/soc/dma2d_reg.h`), on
   which the xiaozhi image spins at 0x4ff3f576: 97 million device reads in 3 emulated seconds.
2. **Rounds when one P4 core is idle** (the virtual-quantum path): with lazy device time, rounds
   of 1024 instead of 64 instructions for every core save 15 % on the P4 chatbot, an upper
   bound for what one-core batching could save; not worth its deferral guard yet.
3. **Generated code**: guest registers in host registers within a block, one budget check per
   block, direct jumps between linked blocks with static targets. Generated code is a quarter of
   the P4 chatbot's run; see the Xtensa ceilings above, which hold here too.
4. **An AArch64 backend** (the blocks are interpreted there now).

## Risks

- **RWX memory.** Code memory is mapped read-write-execute (`MAP_NORESERVE`, 256 MiB of address
  space per core, committed as written, unmapped on drop). Hardened kernels may refuse this; the
  core then runs without code. W^X with `mprotect` is the fix.
- **Code written over code.** A flush resets the code cache, and new blocks are written where
  others ran before; the thread may also have moved to another CPU since it last ran there.
  x86 runs such cross-modifying code reliably only after a serializing instruction on the CPU
  that runs it, so `CodeCache::write` ends with `sync_core`: SERIALIZE where the CPU has it,
  else IRET to the next instruction, as Linux's `sync_core` does
  ([sync_core.h](https://github.com/torvalds/linux/blob/v6.8/arch/x86/include/asm/sync_core.h);
  CPUID would exit to the hypervisor). Without it, a firmware that restarts all the time
  sometimes ran the old bytes on a loaded KVM guest (SIGSEGV or SIGILL in generated code, about
  one run in fifteen of 16 at a time); MFENCE did not help. `M5EMU_JIT_FLUSH_EVERY=N` flushes
  the block caches every N builds, on both ISAs: at 200 every such run without the fix died
  within seconds, and the parity test `jit_agrees_while_its_code_cache_is_written_over_again_and_again`
  flushes after every few builds.
- **Writes to the running block.** A store that rewrites a later instruction of its own block
  takes effect at the next block entry. The interpreter behaves the same way, and silicon needs
  `isync`.
- **Address 1.** The block cache uses pc 1 as its empty-slot marker. A jump to address 1 then
  runs a phantom block in both the interpreter and the JIT, instead of raising a fetch
  exception. This predates the JIT. The parity test avoids it.
