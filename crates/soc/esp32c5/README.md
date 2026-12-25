# ESP32-C5

Espressif's single-core RISC-V SoC with dual-band Wi-Fi 6, BLE and 802.15.4. This crate
([src](src)) models it with Wi-Fi and BLE on the world's air, but without 802.15.4; the CPU is
[riscv-rv32](../../core/riscv-rv32). The devices are in the [catalog](../../../docs/catalog.md).

## For the model

- Also a Wi-Fi co-processor of ESP32-P4 boards via ESP-Hosted (SDIO, SPI or UART; [esp-hosted-mcu README](https://github.com/espressif/esp-hosted-mcu/blob/d064eadda3c4d9395d65ecc952affd87d395f68c/README.md#L109-L131)). Which bus a board uses is per board.
- Single-core RISC-V, up to 240 MHz (160 MHz with flash encryption, silicon errata) ([toolchain](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/tools/cmake/toolchain-esp32c5.cmake#L1), [Kconfig.cpu](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_system/port/soc/esp32c5/Kconfig.cpu#L1-L24), [soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c5/include/soc/soc_caps.h#L163)).
- Dual-band (2.4 + 5 GHz) Wi-Fi 6, BLE, 802.15.4 ([soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c5/include/soc/soc_caps.h#L44-L99), [Wi-Fi 6 / 5G](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c5/include/soc/soc_caps.h#L621-L627)).
- The core (RV32IMAC) takes its interrupts from a CLIC, as the C5 has no PLIC/INTPRI; the C6's
  IP is reused where the registers are the C6's (compared header by header); PSRAM sits behind
  the same 512-entry MMU as the flash (`ext_mem_defs.h`).
- Mask ROM: `esp32c5_rev100_rom.elf` (wafer v1.x, the production silicon; `rev0` is the
  engineering sample) from [esp-rom-elfs 20260528](https://github.com/espressif/esp-rom-elfs/releases/tag/20260528).
  The second-stage bootloader is at flash offset 0x2000.
- As a co-processor it runs the C6's SDIO slave (`esp_periph::sdio_slave`) at the same addresses
  (HINF, SLC, SLCHOST at 0x6001_6000..0x6001_8FFF; SLC0 is interrupt source 69).
- Wi-Fi: the MAC is the C6's model with the C5's receive header, transmit result and channel
  register ([wifi.rs](src/wifi.rs)); the PHY's calibration handshakes in MODEM0 are read off
  the PHY library's polling loops ([modem.rs](src/modem.rs)).
- BLE: ESP-IDF's controller runs on the C6's baseband model ([bt.rs](src/bt.rs)): the same
  `libble_app` functions drive the same registers and structures on both chips.

## Known discrepancies

- The strapping register reads 0x18 (SPI boot); the value is a guess from the ROM's decoding.
- `PCR_SYSCLK_FREQ_QUERY_0` reads SPLL 480 MHz and FOSC 20 MHz; the register header's defaults
  differ and are probably not what silicon reports.
- An edge-triggered CLIC interrupt stays pending until software clears it; whether the C5's
  CLIC clears it on hardware vectoring is not documented.
- The WiFi MAC is taken to be the C6's (same `hal_init` handshake), except where the C5's
  library was read (listed in [wifi.rs](src/wifi.rs)).
- The PHY's calibrations end with no signal, and the channel switch reports done at once.
- BLE: the controller runs on the C6's baseband model, with the C6's guesses (see the
  [C6's README](../esp32c6/README.md#known-discrepancies)). The controller's microsecond clock and
  the modem LP timer it sleeps by are read off the controller's polling loops; their units (1 µs,
  100 kHz) and how the LP timer reports an edge or a target are guesses.
- Not modelled: TWAI FD, the ETM, PARLIO, the CLINT's timer, the LP core, LP_IO, the ADC's DMA
  mode, memory protection, PCNT step events, 802.15.4 and the timing model (one cycle per instruction at 240
  MHz, flash and PSRAM as fast as SRAM).

## Correctness

Evidence by [level](../../../CONTRIBUTING.md#evidence-levels); risks in
[docs/risks.md](../../../docs/risks.md):

- E5 (manual): ESP-IDF's on-target tests ([idf-tests.py](../../../scripts/idf-tests.py)) of
  the drivers, FreeRTOS, interrupts, watchdogs and sleep.
- E5 (manual): lockstep with eager device time on the factory image and the WTP4C5MP07S pair.
- E5 (manual): every proof of this SoC repeats byte for byte, as a branch and from a snapshot
  loaded in a new process (`regress.py --twice same+branch+snapshot`), and with the determinism
  knobs (`--twice env:...`) ([CONTRIBUTING](../../../CONTRIBUTING.md#determinism));
  `crates/m5emu/tests/snapshot.rs` at three points on the C5-Touch-LCD-1.69.
- E4: 20 proofs ran on it, 2 of them as a co-processor (20 with console checks, 11 with a golden picture). Blocks reached through a model (proofs): APB_SARADC 20, BUS_MONITOR 20, CACHE 20, GPIO/GPIO_EXT 20, INTMTX 20, INTPRI 20, IO_MUX 20, LP_AON/LP_UART/LP_I2C/LP_WDT 20, LP_I2C_ANA_MST/LPPERI/LP_ANA 20, LP_IO_MUX/LP_GPIO/EFUSE/OTP_DEBUG 20, MODEM_PWR1 20, PCR 20, PMU/LP_CLKRST/LP_TIMER 20, SHA 20, SPIMEM0 20, SPIMEM1 20, SYSTIMER 20, TIMG0 20, TIMG1 20, UART0 20, USB_SERIAL_JTAG 20, MODEM0 17, AHB_DMA 15, I2C 11, I2S 10, SPI2 10, MODEM_PWR0 5, AES 4, LEDC 4, HINF 2, RMT 2, SLC 2, SLCHOST 2. Blocks without a model (register RAM): HP_APM 20, HP_SYSTEM 20, HUK/LP_TEE/LP_APM 20, KEYMNG 20, LP_I2C_ANA_MST/LPPERI/LP_ANA 20, MODEM0 20, MODEM_PWR1 20, TEE 20, MODEM_PWR0 12, PMU/LP_CLKRST/LP_TIMER 12, CPU_APM 11, LP_AON/LP_UART/LP_I2C/LP_WDT 11, LP_IO_MUX/LP_GPIO/EFUSE/OTP_DEBUG 11. Recorded by `scripts/regress.py --coverage` ([coverage](../../../docs/coverage.json)).
- E3: 6 tests: the CLIC and the AHB/AXI DMA, which the P4 and S31 reuse, are tested by ESP-IDF's tests above.
  The register truth test (`tests/regtruth.rs`): 1778 registers its models handle against the
  esp-pacs SVD with ESP-IDF's access types (`src/regspec.txt`), the differences that stay in
  `tests/regtruth.known`; the RTC and timer-group watchdogs bite.
- E3 (robustness): `tests/register_fuzz.rs`; a link RESTART goes on where the channel stopped,
  as the GDMA's (`periph.rs` test); the DMA walks are `esp_periph`'s.
- E1: 8 guesses in the code; the entries under Known discrepancies.

## Datasheets

- [Datasheet](https://www.espressif.com/sites/default/files/documentation/esp32-c5_datasheet_en.pdf)
- [Technical reference manual (register map)](https://www.espressif.com/sites/default/files/documentation/esp32-c5_technical_reference_manual_en.pdf)
- [Product page](https://www.espressif.com/en/products/socs/esp32-c5)

## Reference drivers

- [esp-idf: components/soc/esp32c5](https://github.com/espressif/esp-idf/tree/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c5) (register headers, soc_caps.h)
- [esp-rs/esp-hal: esp-metadata/devices](https://github.com/esp-rs/esp-hal/tree/c2a815462da3d8a1091ca64a7fc6fca7c4aad1a8/esp-metadata/devices) (per-chip peripheral metadata)
- [espressif/qemu: hw/riscv/esp32c5.c](https://github.com/espressif/qemu/blob/093b0c343e5457f16ead57d89cf2a75361cf3acf/hw/riscv/esp32c5.c) (a working machine model)
- [espressif/esp-hosted-mcu](https://github.com/espressif/esp-hosted-mcu/blob/d064eadda3c4d9395d65ecc952affd87d395f68c/README.md)
