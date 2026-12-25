# ESP32-C6

Espressif's single-core RISC-V SoC with Wi-Fi 6, BLE and 802.15.4, on its own boards and as the
usual Wi-Fi co-processor of ESP32-P4 boards. This crate ([src](src)) models it with its radios on
the world's air; the CPU is [riscv-rv32](../../core/riscv-rv32). The devices are in the
[catalog](../../../docs/catalog.md).

## For the model

- Also the usual Wi-Fi co-processor of ESP32-P4 boards via ESP-Hosted (SDIO, SPI or UART; [esp-hosted-mcu README](https://github.com/espressif/esp-hosted-mcu/blob/d064eadda3c4d9395d65ecc952affd87d395f68c/README.md#L124-L131)). Which bus a board uses is per board.
- Single-core RISC-V HP core, up to 160 MHz, plus an LP core ([SOC_LP_CORE_SUPPORTED](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c6/include/soc/soc_caps.h#L47)) ([toolchain](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/tools/cmake/toolchain-esp32c6.cmake#L1), [Kconfig.cpu](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_system/port/soc/esp32c6/Kconfig.cpu#L13-L16), [soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c6/include/soc/soc_caps.h#L147)).
- Wi-Fi 6 (2.4 GHz), BLE, 802.15.4 ([soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c6/include/soc/soc_caps.h#L38-L44), [Wi-Fi 6](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c6/include/soc/soc_caps.h#L520-L524)).
- The SDIO slave (`esp_periph::sdio_slave`: HINF, SLC, SLCHOST at 0x6001_6000..0x6001_8FFF, SLC0
  interrupt source 64) carries ESP-Hosted's link: as a co-processor (`--coprocessor`) the C6
  runs ESP-Hosted's slave firmware and the P4's Wi-Fi goes through it.
- Wi-Fi ([wifi.rs](src/wifi.rs)): the PHY waits on two calibration handshakes in the modem block
  (`+0x418`, `+0x810`/`+0x814`), which the C5's PHY has as well.
- BLE on the chip's own controller: the baseband at 0x600A_1000 ([ble_bb.rs](src/ble_bb.rs),
  shared with the C5) runs the schedule items the controller of ESP-IDF v5.5's `libble_app`
  builds, read off its object files; the controller's AES engine at 0x600A_9400
  ([ble_sec.rs](src/ble_sec.rs)) and the modem's LP timer at 0x600A_E000, which it sleeps by
  ([modem_lp_timer.rs](src/modem_lp_timer.rs)), were read off the controller's code too.
  `--ble` puts the packet-level controller ([ble.rs](src/ble.rs)) in place of the chip's own.
- The 802.15.4 radio is [radio.rs](src/radio.rs).

## Known discrepancies

- The strapping pads that float are taken to read low, GPIO8 high.
- BLE on the chip's own controller (the C5's too) runs on a reverse-engineered baseband model
  (`src/ble_bb.rs`), with these **guesses**: ST1 bit 3 as "item ended" and the raw status
  registers; that an item runs late rather than being skipped when its start has passed (ST0
  bit 21 is never raised) and that the next item cuts a scan window short; the AuxPtr offset
  of each primary channel from item +20 bits 23:16 (30 µs units); that a secondary channel's
  item sends the buffer after the head (AUX_ADV_IND) and answers with the one after that;
  where SN and NESN live (kept by the model per link state and access address), the MD, SN
  and NESN bits written into the sent buffer's header, the empty PDU's RSSI left in the
  cursor's buffer, link state +24 as the time of the event's first PDU from the central, and
  receive buffer +24 as the item's state machine. Not modelled: active scanning, initiating and
  the central role, encryption, LE Coded, the per-packet interrupts (ST0 bits 27, 28), DTM.
- Not modelled: the ETM, PARLIO, the CLINT's timer, the LP core, LP_IO's pads, the ADC's DMA mode,
  HMAC and DS, memory protection. An SPI transfer takes no time.
- The LP timer is taken to be the C5's block with its arm register one word further, as its
  controller writes it.
- The PHY calibrations of the C6 and C5 that wait on the modem block (`+0x418`, `+0x808..0x814`) are
  answered as done at once and their results read zero; what they measure is not documented.

## Correctness

Evidence by [level](../../../CONTRIBUTING.md#evidence-levels); risks in
[docs/risks.md](../../../docs/risks.md):

- E5 (manual, nightly): ESP-IDF's on-target tests ([idf-tests.py](../../../scripts/idf-tests.py)) of
  the drivers, FreeRTOS, interrupts, watchdogs and sleep.
- E5 (manual): lockstep as a co-processor (P4 + C6).
- E5 (manual): every proof of this SoC repeats byte for byte, as a branch and from a snapshot
  loaded in a new process (`regress.py --twice same+branch+snapshot`), and with the determinism
  knobs (`--twice env:...`) ([CONTRIBUTING](../../../CONTRIBUTING.md#determinism));
  `crates/m5emu/tests/snapshot.rs` at three points on the C6-Touch-LCD-1.54 and as the
  P4-WIFI6-Touch-LCD-4B's co-processor.
- E4: 62 proofs ran on it, 28 of them as a co-processor (61 with console checks, 53 with a golden picture). Blocks reached through a model (proofs): ASSIST_DEBUG 62, CACHE 62, GDMA 62, I2C_ANA_MST 62, INTMTX 62, INTPRI 62, IO_MUX 62, LP_AON/LP_UART/LP_I2C/LP_WDT 62, PCR 62, PMU/LP_CLKRST/EFUSE/LP_TIMER 62, SPI1 62, SYSTIMER 62, TIMG0 62, TIMG1 62, UART0 62, USB_SERIAL_JTAG 62, APB_SARADC 60, LP_IO/LP_I2C_ANA/LPPERI/LP_ANA_PERI 60, SHA 60, GPIO 59, SPI0 59, MODEM_BB 51, WIFI_MAC 49, HINF 28, SLC 28, SLCHOST 28, I2C0 27, I2S 26, SPI2 26, 0x600ad000 20, 0x600a1000 16, 0x600ae000 16, IEEE802154 16, MODEM_SYSCON 16, LEDC 10, AES 5, RMT 2. Blocks without a model (register RAM): HP_APM 62, HP_SYSTEM 62, I2C_ANA_MST 62, LP_AON/LP_UART/LP_I2C/LP_WDT 62, LP_IO/LP_I2C_ANA/LPPERI/LP_ANA_PERI 62, LP_TEE/LP_APM/OTP_DEBUG 62, MODEM_SYSCON 62, 0x600a2000 49, 0x600a7000 49, 0x600a8000 49, 0x600a5000 47, 0x600ad000 32, PMU/LP_CLKRST/EFUSE/LP_TIMER 27, 0x600a6000 5. Recorded by `scripts/regress.py --coverage` ([coverage](../../../docs/coverage.json)).
- E3: 69 tests (802.15.4 radio 17, BLE 11, pins, SPI routes, WiFi, net); the register truth test
  (`tests/regtruth.rs`): 2068 registers its models handle against the esp-pacs SVD with
  ESP-IDF's access types (`src/regspec.txt`), the differences that stay in
  `tests/regtruth.known`; the RTC and timer-group watchdogs bite.
- E3 (robustness): `tests/register_fuzz.rs`, random register traffic into the peripherals; the
  GDMA walks of SPI2, AES and I2S are `esp_periph`'s (owner bit and write-back as the TRM says,
  errors instead of completions, bounded).
- E1: 9 guesses in the code; the BLE baseband is reverse-engineered (its guesses under Known
  discrepancies).

## Datasheets

- [Datasheet](https://www.espressif.com/sites/default/files/documentation/esp32-c6_datasheet_en.pdf)
- [Technical reference manual (register map)](https://www.espressif.com/sites/default/files/documentation/esp32-c6_technical_reference_manual_en.pdf)
- [Product page](https://www.espressif.com/en/products/socs/esp32-c6)

## Reference drivers

- [esp-idf: components/soc/esp32c6](https://github.com/espressif/esp-idf/tree/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c6) (register headers, soc_caps.h)
- [esp-rs/esp-hal: esp-metadata/devices](https://github.com/esp-rs/esp-hal/tree/c2a815462da3d8a1091ca64a7fc6fca7c4aad1a8/esp-metadata/devices) (per-chip peripheral metadata)
- [espressif/qemu: hw/riscv/esp32c6.c](https://github.com/espressif/qemu/blob/093b0c343e5457f16ead57d89cf2a75361cf3acf/hw/riscv/esp32c6.c) (a working machine model)
- [espressif/esp-hosted-mcu](https://github.com/espressif/esp-hosted-mcu/blob/d064eadda3c4d9395d65ecc952affd87d395f68c/README.md)
