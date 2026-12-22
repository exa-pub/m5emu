# esp-periph

Peripheral IP that Espressif chips share, written once, one module per block in [src](src), and
the signals between them and the pads (`fabric.rs`).
Besides them the MMIO dispatch (`mmio.rs`, `device_set!`, with register RAM
for what no model handles) and the register truth check (`regcheck.rs`). Each SoC crate maps
the blocks and walks their DMA descriptors.

## Known discrepancies

- Registers no model handles answer from Espressif's register descriptions (the SVDs of esp-pacs
  with ESP-IDF's access types, `crates/soc/<soc>/src/regspec.txt`): their reset value until
  written, read-only bits at reset, write-only and reserved bits 0; nothing behind them acts. A
  byte or halfword access to a register is a word access, a store a read-modify-write of the word
  (so a byte store to a FIFO register pops a byte); the PMS alignment interrupt is not modelled.
- GPIO: a pin's level-triggered interrupt shows in GPIO_STATUS and PCPU_INT for as long as its level
  holds, and clearing it there has no effect meanwhile (a guess).
- GPIO: SPI2's IO4 to IO7 (signals 106 to 109 of the
  [ESP32-S3](https://github.com/espressif/esp-idf/blob/v5.5.1/components/soc/esp32s3/include/soc/gpio_sig_map.h),
  58 to 61 of the P4) never drive their pads. That SPI2 enables them only while it moves data on
  eight lines is inferred: xiaozhi for Waveshare's AMOLED boards routes IO7 to GPIO 0, its BOOT key.
- I2C on the ESP32-S3, C3, C5, C6, P4 and S31: a command list completes after its time on the
  wire (`I2c::with_bus_time`). Clock stretching, the setup and hold times and the glitch filter
  are not counted, and on the C6, C5 and P4, whose divider sits in the clock controller, it is
  taken to be 1 (what IDF sets for buses from 40 kHz up). The classic ESP32's controller still
  completes at once.
- GP-SPI with DMA_TX_ENA and no GDMA out-link to read : the transaction completes with zeros on MOSI and OUTFIFO_EMPTY_ERR raised;
  the TRM says a master stops instead (guess from firmware that works on the SenseCAP Watcher).
- The S3's GP-SPI: two guesses about its idle clock and its DMA, in [gpspi.rs](src/gpspi.rs).
- Watchdogs: the RTC watchdog and the timer groups' watchdogs (MWDT) bite on every SoC, the RTC
  watchdog also in its flash-boot mode; the timer groups' flash-boot mode and the
  super watchdog are not modelled: a firmware they would reset runs on.
- WiFi MAC timers (`mac_time.rs`, S3, C3, C5, C6 and S31), guesses: the TBTT interrupt comes its early
  time before the TBTT; one TSF serves every TSF index; a timer fires once per arming.
- Sleep on the chips with a PMU (`pmu.rs`): light sleep is instant and loses no state.
- ECC: a Jacobian result has Z = 1, not silicon's; no SM2.
- USB OTG (the S3's): device mode in slave and buffer-DMA mode, host mode in scatter/gather DMA mode
  (no isochronous, split or low-speed transactions; a NAKed
  transaction waits for the next frame, HFNUM.FrRem reads 0). The transceiver's eFuse is taken
  as not burnt. While the connector belongs to the OTG controller, what firmware writes to USB
  Serial/JTAG is dropped, not left in its FIFO. Several register effects are guesses, the
  registers being undocumented (listed in [dwc2.rs](src/dwc2.rs)).
- SD cards on the SD/MMC host (ESP32-S3, ESP32-P4): commands, responses and data complete at once,
  line CRCs are not modelled (a width mismatch is a data CRC error); a command
  no card answers reports its timeout at once and CMD_DONE after the response timeout at an assumed
  400 kHz card clock.
- Pads: only LEDC, MCPWM, RMT and the I2S clocks (not MCLK) reach them.
- Analog calibrations ([regi2c.rs](src/regi2c.rs)) end at once and measure nothing. MSPI sampling
  fails only at the clocks of [mspi_eye.rs](src/mspi_eye.rs). The die is always at 25 °C.
- Not modelled on any SoC: ULP, flash encryption and secure boot.

## Correctness

Evidence by [level](../../../CONTRIBUTING.md#evidence-levels); risks in
[docs/risks.md](../../../docs/risks.md):

- E5 (nightly): ESP-IDF's on-target tests, which pass on real chips (`scripts/idf-tests.py`), on
  every SoC; `scripts/idf-tests/expected.toml` has the known failures.
- E4: every proof on the S3, C3, C5, C6, P4 and S31 goes through these models, and every ESP32
  proof through the register fallback (`mmio`), the watchdogs, SHA, MCPWM and the I2C core.
- E3 against Espressif's descriptions: every register a model handles, on all seven SoCs, is
  probed after reset and after writing ones and zeros (`regcheck`, the SoC crates'
  `tests/regtruth.rs`) against the SVDs of esp-pacs `dbb9d24c` joined with ESP-IDF `2ef4b3a9`'s
  access types (`scripts/regtruth.py`); what differs is listed with its reasons
  in each SoC crate's `tests/regtruth.known`.
- E3: timer alarms (`timg`, `systimer`) against the TRMs' trigger tables, the RTC and timer-group
  watchdogs (`rwdt`, `mwdt`), sub-word accesses (`mmio`), and the device tests.
- E3 (robustness): the shared GDMA walk (`gdma.rs` `walk_tests`: owner bit, write-back,
  descriptor errors, restarts, memory to memory, the step budget), the SD host's IDMAC and the SDIO
  slave against broken lists; every SoC's
  `tests/register_fuzz.rs` drives these models with random register traffic.
- E3 against published vectors: ECC (`ecc.rs`: those of ESP-IDF's on-target test) and the AES
  block modes (NIST SP 800-38A).
- E2: `timg`, `systimer`, `rwdt`, `mwdt`, `mmio` cite TRM sections and ESP-IDF lines; register
  layouts cite ESP-IDF headers in `dwc2`, `sdmmc`.
- E1: 13 guesses in the code (DWC2 4, SDIO slave 2, SAR ADC 2, ...).
- Gaps: the dispatch tables have few tests.
