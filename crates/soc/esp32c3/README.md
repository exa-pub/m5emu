# ESP32-C3

Espressif's single-core RISC-V SoC with Wi-Fi and BLE. This crate ([src](src)) models it, the CPU
being [riscv-rv32](../../core/riscv-rv32); the devices are in the
[catalog](../../../docs/catalog.md).

## For the model

- Single-core RISC-V, up to 160 MHz ([toolchain](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/tools/cmake/toolchain-esp32c3.cmake#L1), [Kconfig.cpu](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_system/port/soc/esp32c3/Kconfig.cpu#L11-L14), [soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c3/include/soc/soc_caps.h#L129)).
- Wi-Fi 4 + BLE ([soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c3/include/soc/soc_caps.h#L34-L40), [BLE](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c3/include/soc/soc_caps.h#L400)).
- I2S goes through GDMA ([i2s.rs](src/i2s.rs), the S3's block), and so does SPI2's MOSI data:
  xiaozhi's C3 boards need both for their codec and their panel.
- BLE: the link controller at 0x6003_1000 (`esp_soc::ble::lc`, shared with the S3) joins the
  device set at the firmware's first access to it. ESP-IDF's controller advertises, scans and
  takes connections from the world's link-layer central on it. Its ROM data image (`.data_btdm`,
  the MISC task's handler table) is placed where `_data_start_btdm_rom` points, beyond what the
  ROM ELF holds.

## Known discrepancies

- The random number register the Wi-Fi library reads (0x6003_507C) reads 0.
- Not modelled: the ADC's DMA mode, dedicated GPIO, GP-SPI slaves, HMAC and DS, memory protection,
  TWAI. An SPI transfer takes no time. A software reset of the CPU restarts the peripherals too,
  where silicon keeps them.
- The strapping pads that float (GPIO2 and GPIO8) are taken to read high.
- BLE: the controller is the S3's, with [its
  discrepancies](../esp32s3/README.md#known-discrepancies).

## Correctness

Evidence by [level](../../../CONTRIBUTING.md#evidence-levels); risks in
[docs/risks.md](../../../docs/risks.md):

- E5 (manual, nightly): ESP-IDF's on-target tests ([idf-tests.py](../../../scripts/idf-tests.py)) of
  the drivers, FreeRTOS, interrupts, watchdogs and sleep; what fails and why is in its
  [expected.toml](../../../scripts/idf-tests/expected.toml).
- E5 (manual): lockstep with eager device time on four C3 boards
  ([jit.md](../../../docs/jit.md#device-time-on-the-risc-v-buses)), the Kevin C3 among them.
- E5 (manual): every proof of this SoC repeats byte for byte, as a branch and from a snapshot
  loaded in a new process (`regress.py --twice same+branch+snapshot`), and with the determinism
  knobs (`--twice env:...`) ([CONTRIBUTING](../../../CONTRIBUTING.md#determinism));
  `crates/m5emu/tests/snapshot.rs` at three points on the Xmini-C3.
- E5 (manual, nightly): its CPU against Espressif's QEMU, 10^6 instructions (`-M esp32c3`), see
  [the QEMU oracle](../../core/xtensa-lx7/README.md#qemu-oracle).
- E4: 13 proofs ran on it (13 with console checks, 9 with a golden picture). Blocks reached through a model (proofs): APB_CTRL 13, APB_SARADC 13, EXTMEM 13, GPIO 13, INTERRUPT 13, IO_MUX 13, RTCCNTL/EFUSE 13, RTC_I2C 13, SHA 13, SPI0 13, SPI1 13, SYSTEM 13, SYSTIMER 13, TIMG0 13, TIMG1 13, UART0 13, UART1 13, USB_SERIAL_JTAG 13, 0x60033000 12, 0x60035000 12, FE 12, GDMA 12, 0x60034000 11, I2S 10, I2C0 9, LEDC 6, RMT 6, SPI2 6, AES 2, BLE_LC 1. Blocks without a model (register RAM): APB_CTRL 13, ASSIST_DEBUG 13, BB 13, FE 13, FE2 13, NRX 13, SENSITIVE 13, 0x60011000 12, UHCI0 1. Recorded by `scripts/regress.py --coverage` ([coverage](../../../docs/coverage.json)).
- E3: 51 tests (pin transport, WiFi, PWM, RTC watchdog, BLE); the register truth test
  (`tests/regtruth.rs`): 1202 registers its models handle against the esp-pacs SVD with
  ESP-IDF's access types (`src/regspec.txt`), the differences that stay in
  `tests/regtruth.known`; the RTC and timer-group watchdogs bite.
- E3 (robustness): `tests/register_fuzz.rs`, random register traffic into the peripherals; the
  GDMA walks of SPI2, AES and I2S are `esp_periph`'s (owner bit and write-back as the TRM says,
  errors instead of completions, bounded).

## Datasheets

- [Datasheet](https://www.espressif.com/sites/default/files/documentation/esp32-c3_datasheet_en.pdf)
- [Technical reference manual (register map)](https://www.espressif.com/sites/default/files/documentation/esp32-c3_technical_reference_manual_en.pdf)
- [Product page](https://www.espressif.com/en/products/socs/esp32-c3)

## Reference drivers

- [esp-idf: components/soc/esp32c3](https://github.com/espressif/esp-idf/tree/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c3) (register headers, soc_caps.h)
- [esp-rs/esp-hal: esp-metadata/devices](https://github.com/esp-rs/esp-hal/tree/c2a815462da3d8a1091ca64a7fc6fca7c4aad1a8/esp-metadata/devices) (per-chip peripheral metadata)
- [espressif/qemu: hw/riscv/esp32c3.c](https://github.com/espressif/qemu/blob/093b0c343e5457f16ead57d89cf2a75361cf3acf/hw/riscv/esp32c3.c) (a working machine model)
