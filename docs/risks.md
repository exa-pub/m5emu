# Open risks

What could make the emulator wrong without a test noticing, one line each. The numbers are stable
and code comments cite them; a risk that is closed leaves the list.

- **R2** The strongest oracles are manual: lockstep, branch, snapshot and stress tests and the QEMU
  oracle are `#[ignore]`d and run by hand or by the nightly workflow; the arm64 test job does not
  gate a release; the Xtensa JIT parity test is x86-only.
- **R3** Instruction semantics without an independent oracle, or none but a text: the CLIC, the
  P4's hardware loops, Xtensa timer, edge and NMI interrupts, unaligned and faulting PIE accesses,
  the PIE of P4 silicon before v3 and the S31's own PIE instructions. The PIE matches the TRMs'
  pseudocode (`pie_trm`), but where they are silent or contradict themselves only another
  emulator, never silicon, decided ([xtensa-lx7](../crates/core/xtensa-lx7/README.md#known-discrepancies),
  [riscv-rv32](../crates/core/riscv-rv32/README.md#known-discrepancies)).
- **R5** GDMA OUT_LINK RESTART reloads the list's head, where the TRM says it goes on from the last
  address.
- **R8** Registers without a model answer from their descriptions; the radio blocks have no
  description, and the super watchdog is not modelled.
- **R9** Floating point of the standard library is not checked across host platforms; the NAT's
  threads act on the host's network (`--record` and `--replay` hold it).
- **R10** JIT edges: code-page versions are u32 and wrap; pc 1 marks an empty slot; the RISC-V
  parity test runs without interrupts.
- **R12** Lazy device time needs every device's time to be additive; no per-device test checks it.
- **R15** The web queues are bounded only by the run loop draining them; a flushed code cache keeps
  its pages.
- **R16** The P4 and S31 crates depend on the C5 and C6 crates for shared IP; the world depends on
  `esp-periph` for crypto.
- **R17** Caches are not storage: firmware that forgets cache maintenance around DMA works here and
  fails on silicon ([emu-core](../crates/core/emu-core/README.md#known-discrepancies)).
- **R19** The NAT's TCP drops partial overlaps whole and its retransmission never backs off
  ([world](../crates/world/README.md#known-discrepancies)).
- **R20** A complaint is explained by its message, so one about a part this board does not have (an
  I2C address that does not acknowledge, a card that times out) hides the same message about a
  part wired wrongly; `python3 scripts/complaints.py --class environment` lists them.
- **R21** The wiring of about 85 devices is confirmed only by the project whose firmware proves them
  (xiaozhi's board files) and of a few by nothing but one source: `scripts/wiring_sources.py`
  counts 85 % of the wired SoC pins confirmed, 37 % by two sources.
- **R30** A board's glass (colour order, inversion, mounting) is described from what its firmware
  sets, and goldens are recorded here: firmware with a wrong setting of its own, or a glass only one
  firmware was seen on, cannot be told from a wrong description. The MIPI-DSI controllers' scan bits
  are not applied ([chips](../crates/chips/README.md#known-discrepancies)).
- **R31** Chips the [driver oracle](../tests/driver-oracle/README.md) does not cover rest on proofs that
  touch a few registers and on tests that replay a driver.
