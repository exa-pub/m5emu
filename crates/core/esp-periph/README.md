# esp-periph

Peripheral IP that Espressif chips share, written once: the MMIO dispatch (`mmio.rs`,
`device_set!`: an unmodelled 4 KiB block, and an offset a modelled device does not handle, fall
back to register RAM that answers as the SoC's register description says: the reset value until
written, read-only bits at reset, write-only and reserved bits 0; byte and halfword accesses are
read-modify-writes of the word), the register truth check (`regcheck.rs`), timers (`timg`, `systimer`), interrupt lines (`intmtx`), GPIO, I2C, GP-SPI, SPI0/1
(`spi_mem`), I2S pacing, GDMA register state, SD/MMC host, SDIO slave, USB (DWC2 device and host,
Serial/JTAG, a control pipe), RMT, LEDC, MCPWM, SAR ADC, RTC_CNTL, the RTC watchdog (`rwdt`), eFuse,
SHA, AES, RSA, HMAC/DS, RNG, UART. Each SoC crate maps them and walks their DMA descriptors.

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
