# Open risks

What could make the emulator wrong without a test noticing, one line each. The numbers are stable
and code comments cite them; a risk that is closed leaves the list, and its number is not used again.

- **R2** The strongest oracles are manual: lockstep, branch, snapshot and stress tests and the QEMU
  oracle are `#[ignore]`d and run by hand or by the nightly workflow; the arm64 test job does not
  gate a release; the Xtensa JIT parity test is x86-only.
- **R3** Instruction semantics, by the strongest check each has. Nothing was compared with silicon.
  - Against QEMU: the base ISAs, both FPUs with rounding and flags, Zb*, Zcb, Zcmp, Zcmt,
    software interrupts.
  - Against the TRMs' pseudocode: every PIE instruction they describe. Where they are silent or
    contradict themselves, Espressif's libraries or its emulator decided, and the
    READMEs of [xtensa-lx7](../crates/core/xtensa-lx7/README.md#known-discrepancies) and
    [riscv-rv32](../crates/core/riscv-rv32/README.md#known-discrepancies) list the guesses.
  - Against esp-nn's and esp-dsp's C (`scripts/simd-libs.sh`): what their assembly uses, about two
    thirds of the S3's PIE and a quarter of the P4's, `esp.lp.setup` alone of the hardware loops,
    and P4 silicon before v3 as far as esp-nn goes.
  - Against ESP-IDF's on-target tests (`scripts/idf-tests.py`): the RISC-V chips' interrupt
    controllers, as FreeRTOS, shared and nested interrupts and the watchdogs use them.
  - Without any: the other hardware-loop instructions beyond their encoding, Xtensa
    timer, edge and NMI interrupts, PIE accesses that fault.
- **R8** Registers without a model answer from their descriptions; the radio blocks have no
  description, and the super watchdog is not modelled.
- **R9** Floating point of the standard library is not checked across host platforms; the NAT's
  threads act on the host's network (`--record` and `--replay` hold it).
- **R10** JIT edges: code-page versions are u32 and wrap; pc 1 marks an empty slot; the RISC-V
  parity test runs without interrupts.
- **R12** Lazy device time needs every deadline to be early enough. That a device's time is additive
  and none acts late is checked by random register writes (`crates/soc/tests/register_fuzz.rs`; for
  boards `crates/m5emu/src/board_props.rs`). What needs a driver or radio shows only in the
  nightly's eager lockstep, on one image per SoC. Active DMA of the ESP32 and S3 moves in steps
  of up to 512 cycles.
- **R15** Text messages of a page queue without bound until the run loop drains them (uploads are
  bounded); a flushed code cache keeps its pages.
- **R16** The P4 and S31 crates depend on the C5 and C6 crates for shared IP; the world depends on
  `esp-periph` for crypto.
- **R17** Caches are not storage: firmware that forgets cache maintenance around DMA works here and
  fails on silicon ([emu-core](../crates/core/emu-core/README.md#known-discrepancies)).
- **R21** The wiring of about 85 devices is confirmed only by the project whose firmware proves them
  (xiaozhi's board files) and of a few by nothing but one source: `scripts/wiring_sources.py`
  counts 85 % of the wired SoC pins confirmed, 37 % by two sources.
- **R30** A board's glass (colour order, inversion, mounting) is described from what its firmware
  sets, and goldens are recorded here: firmware with a wrong setting of its own, or a glass only one
  firmware was seen on, cannot be told from a wrong description. The MIPI-DSI controllers' scan bits
  are not applied ([chips](../crates/chips/README.md#known-discrepancies)).
- **R31** Chips the [driver oracle](../tests/driver-oracle/README.md) does not cover rest on proofs that
  touch a few registers and on tests that replay a driver.
- **R32** ESP-IDF's on-target tests (`scripts/idf-tests.py`) cover one chip at a time: those for two
  boards are not run, nor is the radio tested. What fails is in `scripts/idf-tests/expected.toml`;
  on the ESP32 and S3, TWAI, touch, the ULPs, SPI slaves and the ADC's DMA have no model.
- **R37** An SPI transfer takes no time except by DMA on the S3, so a driver sees it end too early:
  firmware with a race of its own may hang or crash here and not on a chip. The factory firmware of
  the ESP32-S3-Touch-AMOLED-1.32 hangs with the default timing; a real board's is not known to.
- **R33** A complaint is explained by its message, so one about a part this board does not have (an
  I2C address that does not acknowledge, a card that times out) hides the same message about a
  part wired wrongly; `python3 scripts/complaints.py --class environment` lists them.
- **R34** An interrupt the firmware misses shifts what depends on counting them: the picture of a
  board with an RGB panel and bounce buffers depends on when a flash write falls, here as on
  hardware, but how long the emulated flash keeps interrupts off is not measured.
- **R35** Memory protection (the RISC-V chips' PMP and PMA) is not modelled: a firmware that a fault
  would stop runs on.
- **R36** Does GPIO_IN read 0 on an S3 pad with FUN_IE off? ESP-IDF's `gpio.h` says so and the model
  does it on every chip, but then the release of xiaozhi for the Zectrix Note 4 hangs on every unit at
  start-up. One of ESP-IDF's on-target tests fails without it here (`GPIO_mode_test`), yet would also
  pass on a chip whose floating pad reads low, so it does not decide; users read 0 from
  [output-only pads of an S2 and a C3](https://github.com/espressif/arduino-esp32/issues/5552).
  A reading on any S3 settles it: `gpio_reset_pin(18)`, then `gpio_get_level(18)`.
