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

## Correctness

Evidence by [level](../../../docs/audit/evidence.md#levels), phase-1 audit (2026-12-19); risks in [risks.md](../../../docs/audit/risks.md):

- E5 (manual): lockstep with eager device time on three Xmini C3 boards, Kevin, Surfer and LCKFB ([jit.md](../../../docs/jit.md#device-time-on-the-risc-v-buses)); branch test on the Xmini-C3.
- E4: 12 proofs (all with console checks).
- E3: 41 tests (pin transport, WiFi, PWM, RTC watchdog, BLE).
- E3 (WP1): the register truth test (`tests/regtruth.rs`): 1202 registers its models handle against the esp-pacs SVD with ESP-IDF's access types (`src/regspec.txt`), the differences that stay listed with their reasons in `tests/regtruth.known` ([summary](../../../docs/audit/regtruth.md)); the RTC and timer-group watchdogs bite.
- Gaps: GDMA walker without owner checks ([R5](../../../docs/audit/risks.md#r5)).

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
