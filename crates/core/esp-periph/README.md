# esp-periph

Peripheral IP that Espressif chips share, written once: the MMIO dispatch (`mmio.rs`,
`device_set!`: an unmodelled 4 KiB block falls back to register RAM that reads back what was
written), timers (`timg`, `systimer`), interrupt lines (`intmtx`), GPIO, I2C, GP-SPI, SPI0/1
(`spi_mem`), I2S pacing, GDMA register state, SD/MMC host, SDIO slave, USB (DWC2 device and host,
Serial/JTAG, a control pipe), RMT, LEDC, MCPWM, SAR ADC, RTC_CNTL, eFuse, SHA, AES, RSA, HMAC/DS,
RNG, UART. Each SoC crate maps them and walks their DMA descriptors.

## Correctness

Evidence by [level](../../../docs/audit/evidence.md#levels):

- E4: every proof on the S3, C3, C5, C6, P4 and S31 goes through these models.
- E3: 113 tests (in the modules and `tests/`: devices, GPIO release, timer and RTC regressions,
  UART/USB transmit boundaries); TRM values are rarely what they assert.
- E2: register layouts cite ESP-IDF headers in some modules (`dwc2`, `sdmmc`); `timg`,
  `systimer`, `intmtx`, `mmio`, `crypto`, `mcpwm`, `usb` cite none.
- E1: 12 guesses in the code (DWC2, GPIO level interrupts, ...).
- E3 (robustness): the shared GDMA walk (`gdma.rs` `walk_tests`: owner bit, write-back,
  descriptor errors, the step budget), the SD host's IDMAC and the SDIO slave against looping,
  unwritable and huge lists (`sdmmc.rs`, `sdio_slave.rs` tests); every SoC's
  `tests/register_fuzz.rs` drives these models with random register traffic.
- Gaps: no tests for `mmio`, `regram`, `timg`, `systimer`, `rtc_cntl`, `rng`; reset values
  and access types never checked against SVDs; timer alarms differ from the ESP32's own
  ([R7](../../../docs/audit/risks.md#r7)); OUT_LINK RESTART reloads the list's head
  ([R5](../../../docs/audit/risks.md#r5)).
