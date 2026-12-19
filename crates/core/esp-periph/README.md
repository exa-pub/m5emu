# esp-periph

Peripheral IP that Espressif chips share, written once: the MMIO dispatch (`mmio.rs`,
`device_set!`: an unmodelled 4 KiB block, and an offset a modelled device does not handle, fall
back to register RAM that answers as the SoC's register description says: the reset value until
written, read-only bits at reset, write-only and reserved bits 0; byte and halfword accesses are
read-modify-writes of the word), the register truth check (`regcheck.rs`), timers (`timg`, `systimer`), interrupt lines (`intmtx`), GPIO, I2C, GP-SPI, SPI0/1
(`spi_mem`), I2S pacing, GDMA register state, SD/MMC host, SDIO slave, USB (DWC2 device and host,
Serial/JTAG, a control pipe), RMT, LEDC, MCPWM, SAR ADC, RTC_CNTL, the RTC watchdog (`rwdt`), eFuse,
SHA, AES, RSA, HMAC/DS, RNG, UART. Each SoC crate maps them and walks their DMA descriptors.

## Known discrepancies

- Registers no model handles answer from Espressif's register descriptions (the SVDs of esp-pacs
  with ESP-IDF's access types, `crates/soc/<soc>/src/regspec.txt`): their reset value until written,
  read-only bits at reset; nothing behind them acts. A byte or halfword access to a register is a
  word access, a store a read-modify-write of the word (so a byte store to a FIFO register pops a
  byte); the PMS alignment interrupt is not modelled.
- GPIO: a pin's level-triggered interrupt shows in GPIO_STATUS and PCPU_INT for as long as its level
  holds, and clearing it there has no effect meanwhile (a guess).
- I2C on the ESP32-S3, C3, C5, C6, P4 and S31: a command list completes after its time on the wire,
  9 SCL periods a byte and one for each start and stop, the period read from the SCL low, high and
  wait-high registers at the 40 MHz XTAL and CLK_CONF's divider. Clock stretching, the setup and
  hold times and the glitch filter are not counted, and on the C6, C5 and P4, whose divider sits in
  the clock controller, it is taken to be 1 (what IDF sets for buses from 40 kHz up). The classic
  ESP32's controller still completes at once.
- GP-SPI with DMA_TX_ENA and no GDMA out-link to read (IDF's full-duplex reads without a transmit
  buffer): the transaction completes with zeros on MOSI and OUTFIFO_EMPTY_ERR raised; the TRM's note
  on that bit says a master stops instead (guess from firmware that works on the SenseCAP Watcher).
- The S3's GP-SPI idle clock level reaches the pads only when CMD.UPDATE applies it (as LovyanGFX
  uses it to clock a read's dummy bit); that the level waits for UPDATE is a guess.
- ESP32-S3 GP-SPI DMA: a transaction that ends inside a GDMA descriptor leaves the rest of it to the
  next; the GDMA's FIFO prefetch is not modelled, so OUT_EOF for such a descriptor rises only when
  the next transaction reads its last byte.
- Watchdogs: the RTC watchdog and the timer groups' watchdogs (MWDT) bite on every SoC, but not in
  their flash-boot mode, and the super watchdog is not modelled: a firmware that would be reset by
  it runs on.
- USB OTG (the S3's): device mode in slave and buffer-DMA mode, host mode in scatter/gather DMA mode
  (as ESP-IDF's host stack uses it; no isochronous, split or low-speed transactions; a NAKed
  transaction waits for the next frame, HFNUM.FrRem reads 0). The incomplete-isochronous interrupts
  are never raised. The eFuse that selects the transceiver is taken as not burnt. While the
  connector belongs to the OTG controller, what firmware writes to USB Serial/JTAG is dropped rather
  than left to fill its FIFO. Guesses, the registers being undocumented: a SETUP makes EP0 NAK in
  both directions until software re-arms it, a core soft reset keeps only GUSBCFG, the FIFO size
  registers leave reset at the full 256 words, and an isochronous IN endpoint with nothing to send
  in a frame answers with a zero-length packet.
- SD cards on the SD/MMC host (ESP32-S3, ESP32-P4): commands, responses and data complete at once,
  CRCs on the lines are not modelled (a width mismatch is reported as a data CRC error); a command
  no card answers reports its timeout at once and CMD_DONE after the response timeout at an assumed
  400 kHz card clock.
- Not modelled on any SoC: RMT receive, PCNT, ULP, flash encryption and secure boot.

## Correctness

Evidence by [level](../../../CONTRIBUTING.md#evidence-levels):

- E4: every proof on the S3, C3, C5, C6, P4 and S31 goes through these models, and every ESP32
  proof through the register fallback (`mmio`), the watchdogs, SHA, MCPWM and the I2C core.
- E3 against Espressif's descriptions: every register a model handles, on all seven SoCs, is
  probed after reset and after writing ones and zeros (`regcheck`, the SoC crates'
  `tests/regtruth.rs`) against the SVDs of esp-pacs `dbb9d24c` joined with ESP-IDF `2ef4b3a9`'s
  access types (`scripts/regtruth.py`); the differences that stay are listed with their reasons
  in each crate's `tests/regtruth.known` ([summary](../../../docs/audit/regtruth.md)).
- E3: timer alarms (`timg`, `systimer`) against the TRMs' trigger tables, the RTC and timer-group
  watchdogs (`rwdt`, `mwdt`), sub-word accesses (`mmio`), besides the earlier device tests.
- E2: `timg`, `systimer`, `rwdt`, `mwdt`, `mmio` cite TRM sections and ESP-IDF lines; register
  layouts cite ESP-IDF headers in `dwc2`, `sdmmc`.
- E1: 13 guesses in the code (DWC2 4, SDIO slave 2, SAR ADC 2, ...); what a byte store does on the bus
  (E2: a read-modify-write, mechanism undocumented).
- E3 (robustness): the shared GDMA walk (`gdma.rs` `walk_tests`: owner bit, write-back,
  descriptor errors, the step budget), the SD host's IDMAC and the SDIO slave against looping,
  unwritable and huge lists (`sdmmc.rs`, `sdio_slave.rs` tests); every SoC's
  `tests/register_fuzz.rs` drives these models with random register traffic.
- Gaps: `gdma` and the dispatch tables have few tests; the watchdogs' flash-boot mode and the
  super watchdog are not modelled; OUT_LINK RESTART reloads the list's head
  ([R5](../../../docs/audit/risks.md#r5)).
