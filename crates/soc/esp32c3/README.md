# ESP32-C3

Espressif SoC.

## For the model

- Single-core RISC-V, up to 160 MHz ([toolchain](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/tools/cmake/toolchain-esp32c3.cmake#L1), [Kconfig.cpu](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_system/port/soc/esp32c3/Kconfig.cpu#L11-L14), [soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c3/include/soc/soc_caps.h#L129)).
- Wi-Fi 4 + BLE ([soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c3/include/soc/soc_caps.h#L34-L40), [BLE](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c3/include/soc/soc_caps.h#L400)).
- m5emu models it in this crate ([src](src)); among the peripherals, I2S through GDMA
  ([i2s.rs](src/i2s.rs), the S3's block) and SPI2 with its MOSI data through GDMA, which xiaozhi's
  C3 boards need for their codec and their panel.
- BLE: the link controller at 0x6003_1000 (`esp_soc::ble::lc`, shared with the S3) joins the
  device set at the firmware's first access to it. ESP-IDF's controller advertises, scans and
  takes connections from the world's link-layer central on it (proof: `esp-hi/bleprph`). Its
  ROM data image (`.data_btdm`, the MISC task's handler table) is placed where
  `_data_start_btdm_rom` points, beyond what the ROM ELF holds.

## Known discrepancies

- BLE: the controller is the S3's, with [its
  discrepancies](../esp32s3/README.md#known-discrepancies).

## Correctness

Evidence by [level](../../../CONTRIBUTING.md#evidence-levels), after the audit (December 2026); risks in [risks.md](../../../docs/audit/risks.md):

- E5 (manual): lockstep with eager device time on four C3 boards ([jit.md](../../../docs/jit.md#device-time-on-the-risc-v-buses)), the Kevin C3 among them (WP2).
- E5 (manual): every proof of this SoC repeated byte for byte, again, as a branch and from a snapshot saved at a random time and loaded in a new process (`regress.py --twice same+branch+snapshot`, WP3); the exact knobs on its share of 24 proofs on all seven SoCs (`--twice env:...`) ([CONTRIBUTING](../../../CONTRIBUTING.md#determinism)); `crates/m5emu/tests/snapshot.rs` at three points on the Xmini-C3.
- E5 (manual, nightly): its CPU against Espressif's QEMU, 10^6 instructions (`-M esp32c3`), see [riscv-rv32](../../core/riscv-rv32/README.md#correctness) and [oracle.md](../../../docs/audit/oracle.md).
- E4: 12 proofs ran on it (12 with console checks, 9 with a golden picture). Blocks reached through a model (proofs): APB_CTRL 12, APB_SARADC 12, EXTMEM 12, GPIO 12, INTERRUPT 12, IO_MUX 12, RTCCNTL/EFUSE 12, RTC_I2C 12, SHA 12, SPI0 12, SPI1 12, SYSTEM 12, SYSTIMER 12, TIMG0 12, TIMG1 12, UART0 12, UART1 12, USB_SERIAL_JTAG 12, 0x60033000 11, 0x60035000 11, FE 11, GDMA 11, 0x60034000 10, I2S 10, I2C0 9, LEDC 6, RMT 6, SPI2 6, AES 1, BLE_LC 1. Blocks without a model (register RAM): APB_CTRL 12, ASSIST_DEBUG 12, BB 12, FE 12, FE2 12, NRX 12, SENSITIVE 12, 0x60011000 11, UHCI0 1. Recorded by `scripts/regress.py --coverage` ([coverage](../../../docs/coverage.json)).
- E3: 51 tests (pin transport, WiFi, PWM, RTC watchdog, BLE).
- E3 (WP1): the register truth test (`tests/regtruth.rs`): 1202 registers its models handle against the esp-pacs SVD with ESP-IDF's access types (`src/regspec.txt`), the differences that stay listed with their reasons in `tests/regtruth.known` ([summary](../../../docs/audit/regtruth.md)); the RTC and timer-group watchdogs bite.
- E3 (robustness): `tests/register_fuzz.rs`, random register traffic into the peripherals; the GDMA walks of SPI2, AES and I2S are `esp_periph`'s (owner bit and write-back as the TRM says, errors instead of completions, bounded).

## Datasheets

- [Datasheet](https://www.espressif.com/sites/default/files/documentation/esp32-c3_datasheet_en.pdf)
- [Technical reference manual (register map)](https://www.espressif.com/sites/default/files/documentation/esp32-c3_technical_reference_manual_en.pdf)
- [Product page](https://www.espressif.com/en/products/socs/esp32-c3)

## Reference drivers

- [esp-idf: components/soc/esp32c3](https://github.com/espressif/esp-idf/tree/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c3) (register headers, soc_caps.h)
- [esp-rs/esp-hal: esp-metadata/devices](https://github.com/esp-rs/esp-hal/tree/c2a815462da3d8a1091ca64a7fc6fca7c4aad1a8/esp-metadata/devices) (per-chip peripheral metadata)
- [espressif/qemu: hw/riscv/esp32c3.c](https://github.com/espressif/qemu/blob/093b0c343e5457f16ead57d89cf2a75361cf3acf/hw/riscv/esp32c3.c) (a working machine model)

## Devices using it (7 families, 10 variants)

[espressif/esp_hi](../../../devices/espressif/src/esp_hi), [folotoy/ai_passport](../../../devices/folotoy/src/ai_passport), [generic/surfer_c3_1_14_tft](../../../devices/generic/src/surfer_c3_1_14_tft), [kevin/kevin_c3](../../../devices/kevin/src/kevin_c3), [lckfb/szpi_esp32_c3](../../../devices/lckfb/src/szpi_esp32_c3), [magiclick/magiclick_c3](../../../devices/magiclick/src/magiclick_c3), [xmini/xmini_c3](../../../devices/xmini/src/xmini_c3)
