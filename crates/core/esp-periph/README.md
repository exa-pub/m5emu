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

Evidence by [level](../../../docs/audit/evidence.md#levels):

- E4: every proof on the S3, C3, C5, C6, P4 and S31 goes through these models.
- E3: 113 tests (in the modules and `tests/`: devices, GPIO release, timer and RTC regressions,
  UART/USB transmit boundaries); TRM values are rarely what they assert.
- E2: register layouts cite ESP-IDF headers in some modules (`dwc2`, `sdmmc`); `timg`,
  `systimer`, `intmtx`, `mmio`, `crypto`, `mcpwm`, `usb` cite none.
- E1: 12 guesses in the code (DWC2, GPIO level interrupts, ...).
- Gaps: no tests for `mmio`, `regram`, `gdma`, `timg`, `systimer`, `rtc_cntl`, `rng`; reset values
  and access types never checked against SVDs; timer alarms differ from the ESP32's own
  ([R7](../../../docs/audit/risks.md#r7)); SD/MMC and SDIO descriptor loops are unbounded
  ([R5](../../../docs/audit/risks.md#r5)).
