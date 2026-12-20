# The JIT

m5emu compiles the firmware's basic blocks to native code: the Xtensa cores (ESP32, S3) on x86-64
and AArch64, the RISC-V cores (C5, C6, P4, S31, a board's co-processor) on x86-64. `--no-jit`
interprets them. A run with the JIT gives the same instructions, registers, cycle counts and
display as one without it, in every timing mode. When the host refuses executable memory the
core interprets and m5emu logs it.

```mermaid
flowchart TD
    loop["Run loop: pc, budget"] --> find{"Entry for pc,<br/>page versions hold?"}
    find -->|no| decode["Decode block"]
    decode --> comp["Compile into CodeCache,<br/>sync_core"]
    decode -.->|"backend refuses"| interp["Block interpreter"]
    comp --> native["Native code"]
    find -->|"yes"| native
    find -.->|"yes, no code"| interp
    native -->|"linked: next block valid,<br/>nothing for the machine"| native
    native -->|"done and exit code"| loop
    interp --> loop
    write["CPU store, DMA, loader, MMU write"] -->|"bump, written, remapped"| ver[("Code-page versions")]
    ver -.->|"checked on every entry"| find
```

## Where the code is

What both ISAs share is in [emu-core](../crates/core/emu-core): the entry table, its exit codes
and the cycle contract (`blocks.rs`), the software TLB and code-page versions (`pagemap.rs`), the
x86-64 encoder and `CodeCache` (`jit_x64.rs`). The block caches and backends are `block.rs` and
`jit/` of [xtensa-lx7](../crates/core/xtensa-lx7) and [riscv-rv32](../crates/core/riscv-rv32).
Each module doc has its register plan and what it emits inline; the rest goes to the interpreter
(`exec_insn`) through a helper.

## Blocks and when they go stale

A block's entry remembers the 256-byte pages of its first and last byte and their versions; it
is valid while both hold, checked on every entry, linked ones included. So every write that can
change code moves a version: CPU stores (`bump`, inline in generated code), loaders, DMA and
flash programming (`written`), and MMU changes (`remapped`, which also forgets the TLB). A store
into the running block's own code ends the block after it, so the next instruction is fetched
again, as the interpreter fetches every one.

A block whose successor is known or computed goes straight on into its code (linking), after
the same check. Linking stops wherever the machine would act between two blocks (the budget,
an observer or stub at the target, the bus asking for the machine, an interpreted instruction,
on Xtensa a CCOMPARE match within reach), so a dispatch of linked blocks retires what one-block
dispatches would. Code reports what it retired in 16 bits: a dispatch ends at 65,535.

## Cycles, device time, interrupts

Code returns `done | exit << 16` and the core adds the cycles afterwards, so an instruction that
reads the counters starts a block that linking never enters. RISC-V counts one cycle per
instruction. On Xtensa the x86-64 backend prices control flow as the interpreter does, sends
accesses to what the bus prices (flash and PSRAM behind the cache models) through helpers, and
is compiled for one setting of `price_control`. The AArch64 backend neither prices nor links,
so under the default timing its blocks are interpreted; it also ends a block at a loop's end
even when LBEG follows, which moves cycle prices (the x86-64 backend follows the interpreter).

### Device time on the RISC-V buses

The C3, C5, C6, P4 and S31 buses deliver the time of each 64-instruction round to their devices
only when something could happen, which is exact (why: `esp_soc::devtime`);
`M5EMU_EAGER_DEVICES=1` delivers every round. After a register write the bus derives the
interrupt lines itself and ends the dispatch (`irq_dirty`) only if what a core is offered
changed or a reset was asked for.

## Cross-modifying code on x86

Code memory is one read-write-execute mapping per core (256 MiB of address space, committed as
written); a hardened kernel may refuse it. A flush resets it, new blocks are written where others
ran, and the thread may run them on another CPU than the one that wrote them. x86 runs such code
reliably only after a serializing instruction on the CPU that runs it (MFENCE is not enough), so
`CodeCache::write` ends with `sync_core`: SERIALIZE, else IRET to the next instruction, as
Linux's [`sync_core`](https://github.com/torvalds/linux/blob/v6.8/arch/x86/include/asm/sync_core.h)
does (CPUID would exit to the hypervisor).

## Correctness

The interpreter is the oracle: `--no-jit` is the first thing to try when bisecting, and
`M5EMU_INTERPRET_BLOCKS=1` keeps RISC-V blocks without native code, which tells a block bug from
a code-generation bug. Each check below compares with the interpreter; the commands are in the
module docs of the files named.

- `jit_parity.rs` and `jit_edges.rs` of both CPU crates run in CI; the
  [QEMU oracle](../crates/core/xtensa-lx7/README.md#qemu-oracle) runs its streams through blocks
  and the JIT too.
- Lockstep (`crates/m5emu/src/lockstep.rs`): after a change to a CPU core, its JIT or a bus's
  memory map, a JIT machine runs real firmware against an interpreting one (`M5EMU_LOCKSTEP`,
  with the co-processor's image as a third field). `M5EMU_LOCKSTEP_EAGER=1` makes the
  interpreting machine deliver device time every round, which checks lazy device time too.
- Stress (`crates/m5emu/tests/stress.rs`, `M5EMU_STRESS`): a run that a signal ends is a bug in
  unsafe code that may show once in many runs, so the test runs images many at a time and names
  the command line of such a run. That run prints a crash report as it dies
  (`crates/m5emu/src/crash.rs`). `M5EMU_JIT_FLUSH_EVERY=200` rewrites the code cache over and
  over by flushing the block caches every 200 builds.

Where host time goes: `cargo build --release -p m5emu --features profile`, then run with
`--profile-jit` (`crates/m5emu/src/profile.rs`).
