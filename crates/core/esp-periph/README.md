# esp-periph

Peripheral IP that Espressif chips share, written once, one module per block in [src](src):
timers, interrupt lines, GPIO, I2C, GP-SPI, SPI0/1, I2S pacing, GDMA register state, SD/MMC
host, SDIO slave, USB (DWC2, Serial/JTAG), RMT, LEDC, MCPWM, SAR ADC, RTC_CNTL, watchdogs, sleep
(PMU, REGDMA), eFuse, crypto, RNG, UART. Besides them the MMIO dispatch (`mmio.rs`, `device_set!`, with register RAM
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
- I2C on the ESP32-S3, C3, C5, C6, P4 and S31: a command list completes after its time on the
  wire (`I2c::with_bus_time`). Clock stretching, the setup and hold times and the glitch filter
  are not counted, and on the C6, C5 and P4, whose divider sits in the clock controller, it is
  taken to be 1 (what IDF sets for buses from 40 kHz up). The classic ESP32's controller still
  completes at once.
- GP-SPI with DMA_TX_ENA and no GDMA out-link to read (IDF's full-duplex reads without a transmit
  buffer): the transaction completes with zeros on MOSI and OUTFIFO_EMPTY_ERR raised;
  the TRM says a master stops instead (guess from firmware that works on the SenseCAP Watcher).
- The S3's GP-SPI: two guesses about its idle clock and its DMA, in [gpspi.rs](src/gpspi.rs).
- Watchdogs: the RTC watchdog and the timer groups' watchdogs (MWDT) bite on every SoC, the RTC
  watchdog also in its flash-boot mode (not the ESP32's); the timer groups' flash-boot mode and the
  super watchdog are not modelled: a firmware they would reset runs on.
- Sleep on the chips with a PMU (`pmu.rs`): light sleep is instant and loses no state.
- ECC: a Jacobian result has Z = 1, not silicon's; no SM2.
- USB OTG (the S3's): device mode in slave and buffer-DMA mode, host mode in scatter/gather DMA mode
  (as ESP-IDF's host stack uses it; no isochronous, split or low-speed transactions; a NAKed
  transaction waits for the next frame, HFNUM.FrRem reads 0). The transceiver's eFuse is taken
  as not burnt. While the connector belongs to the OTG controller, what firmware writes to USB
  Serial/JTAG is dropped, not left in its FIFO. Several register effects are guesses, the
  registers being undocumented (listed in [dwc2.rs](src/dwc2.rs)).
- SD cards on the SD/MMC host (ESP32-S3, ESP32-P4): commands, responses and data complete at once,
  line CRCs are not modelled (a width mismatch is a data CRC error); a command
  no card answers reports its timeout at once and CMD_DONE after the response timeout at an assumed
  400 kHz card clock.
- Analog calibrations ([regi2c.rs](src/regi2c.rs)) end at once and measure nothing. MSPI sampling
  fails only at the clocks of [mspi_eye.rs](src/mspi_eye.rs). The die is always at 25 °C.
- Not modelled on any SoC: RMT receive, PCNT, ULP, flash encryption and secure boot.

## Correctness

Evidence by [level](../../../CONTRIBUTING.md#evidence-levels); risks in
[docs/risks.md](../../../docs/risks.md):

- E4: every proof on the S3, C3, C5, C6, P4 and S31 goes through these models, and every ESP32
  proof through the register fallback (`mmio`), the watchdogs, SHA, MCPWM and the I2C core.
- E3 against Espressif's descriptions: every register a model handles, on all seven SoCs, is
  probed after reset and after writing ones and zeros (`regcheck`, the SoC crates'
  `tests/regtruth.rs`) against the SVDs of esp-pacs `dbb9d24c` joined with ESP-IDF `2ef4b3a9`'s
  access types (`scripts/regtruth.py`); the differences that stay are listed with their reasons
  in each SoC crate's `tests/regtruth.known`.
- E3: timer alarms (`timg`, `systimer`) against the TRMs' trigger tables, the RTC and timer-group
  watchdogs (`rwdt`, `mwdt`), sub-word accesses (`mmio`), and the device tests.
- E3 (robustness): the shared GDMA walk (`gdma.rs` `walk_tests`: owner bit, write-back,
  descriptor errors, restarts, memory to memory, the step budget), the SD host's IDMAC and the SDIO slave against looping,
  unwritable and huge lists (`sdmmc.rs`, `sdio_slave.rs` tests); every SoC's
  `tests/register_fuzz.rs` drives these models with random register traffic.
- E3 against published vectors: ECC (`ecc.rs`: those of ESP-IDF's on-target test) and the AES
  block modes (NIST SP 800-38A).
- E5 *(manual)*: ESP-IDF's own on-target tests (`scripts/idf-tests.py`), which pass on Espressif's
  boards, run on every SoC against these models.
- E2: `timg`, `systimer`, `rwdt`, `mwdt`, `mmio` cite TRM sections and ESP-IDF lines; register
  layouts cite ESP-IDF headers in `dwc2`, `sdmmc`.
- E1: 13 guesses in the code (DWC2 4, SDIO slave 2, SAR ADC 2, ...).
- Gaps: the dispatch tables have few tests.
