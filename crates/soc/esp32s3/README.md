# ESP32-S3

Espressif SoC.

## For the model

- m5emu models it in this crate ([src](src)); the M5Stack CoreS3 runs on it. The research found it on 111 of 121 good boards.
- Dual-core Xtensa (LX7 per datasheet), up to 240 MHz ([toolchain](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/tools/cmake/toolchain-esp32s3.cmake#L1), [Kconfig.cpu](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_system/port/soc/esp32s3/Kconfig.cpu#L13-L16), [soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s3/include/soc/soc_caps.h#L145)).
- Wi-Fi 4 + BLE (no Bluetooth Classic), SDMMC host ([soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s3/include/soc/soc_caps.h#L35-L62), [BLE](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s3/include/soc/soc_caps.h#L493)).
- BLE: the link controller at 0x6003_1000 is the C3's (`esp_soc::ble::lc`, the same core and the same ROM code: `r_rwip_time_get`, `r_emi_get_mem_addr_by_offset` and `em_base_reg_lut` agree byte for byte). ESP-IDF's controller runs on it: its clock, timers, advertising, scanning (the world's peers, `world ble ...`) and connections: as a peripheral (slave events, control structure format 3, with the world's link-layer central: `ble connect|discover|read` without `--ble`) and as a central (initiating, format 14, and master events, format 2, with a world peer: proof `cores3/blecent`). `--ble` with the application's ELF replaces the controller at its VHCI by the packet-level model, which connects to the world's central.
- UHCI0 (0x6001_4000), receive side only: attached to a UART (`UHCI_CONF0` UARTn_CE) it takes what that UART receives into the GDMA IN channel of peripheral 2 and ends a packet (SUC_EOF) once the line has been idle for `UART_RX_IDLE_THRHD` bit times (reset value 256) ([uhci_struct.h](https://github.com/espressif/esp-idf/blob/03be619ec6197632c9344763bcfb13c700c1e4d9/components/soc/esp32s3/register/soc/uhci_struct.h), [uart_reg.h](https://github.com/espressif/esp-idf/blob/03be619ec6197632c9344763bcfb13c700c1e4d9/components/soc/esp32s3/register/soc/uart_reg.h#L1132-L1143), [gdma_channel.h](https://github.com/espressif/esp-idf/blob/03be619ec6197632c9344763bcfb13c700c1e4d9/components/soc/esp32s3/include/soc/gdma_channel.h)); its own TX path, separators and packet header are not modelled. This is how 78/uart-uhci (the ML307's driver in xiaozhi) receives.
- WiFi MAC timers (block 0x6003_5000): the µs counter `hal_now` reads, the TSF, the TBTT interrupt and the four TSF timers (`MacPmTimers`, read off libpp's `hal_set_sta_tbtt` and `tsf_hal_*`). ESP-IDF's BLE/WiFi coexistence starts its WiFi slices on the TBTT interrupt. Guesses: the interrupt comes its early time (0x6003_5030 bits 31:16) before the TBTT; one TSF serves every TSF index; a timer fires once per arming.

## Correctness

Evidence by [level](../../../docs/audit/evidence.md#levels), phase-1 audit (2026-12-19); risks in [risks.md](../../../docs/audit/risks.md):

- E5 (manual): lockstep on UIFlow2 for the CoreS3; branch and snapshot tests on the S3-LCD-0.85 and the Dial.
- E4: 309 proofs on S3 devices (193 with console checks, 116 with only a golden picture).
- E3: 218 unit and integration tests: the bus (`src/bus/tests.rs`), GDMA (`dma_tests.rs`, registers cited), cache, machine, pins, timers.
- E1: 10 guesses in the code and 21 entries naming the S3 in the README's known discrepancies.
- E3 (WP1): the register truth test (`tests/regtruth.rs`): 2436 registers its models handle against the esp-pacs SVD with ESP-IDF's access types (`src/regspec.txt`), the differences that stay listed with their reasons in `tests/regtruth.known` ([summary](../../../docs/audit/regtruth.md)); the RTC and timer-group watchdogs bite.
- Gaps: board models in `src/board/` break the SoC-crate rule ([R16](../../../docs/audit/risks.md#r16)); caches are timing only ([R17](../../../docs/audit/risks.md#r17)).

## Datasheets

- [Datasheet](https://www.espressif.com/sites/default/files/documentation/esp32-s3_datasheet_en.pdf)
- [Technical reference manual (register map)](https://www.espressif.com/sites/default/files/documentation/esp32-s3_technical_reference_manual_en.pdf)
- [Product page](https://www.espressif.com/en/products/socs/esp32-s3)

## Reference drivers

- [esp-idf: components/soc/esp32s3](https://github.com/espressif/esp-idf/tree/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32s3) (register headers, soc_caps.h)
- [esp-rs/esp-hal: esp-metadata/devices](https://github.com/esp-rs/esp-hal/tree/c2a815462da3d8a1091ca64a7fc6fca7c4aad1a8/esp-metadata/devices) (per-chip peripheral metadata)
- [espressif/qemu: hw/xtensa/esp32s3.c](https://github.com/espressif/qemu/blob/093b0c343e5457f16ead57d89cf2a75361cf3acf/hw/xtensa/esp32s3.c) (a working machine model)

## Devices using it (121 families, 137 variants)

[espressif/esp32_s3_box](../../../devices/espressif/src/esp32_s3_box), [espressif/esp32_s3_box_3](../../../devices/espressif/src/esp32_s3_box_3), [espressif/esp32_s3_box_lite](../../../devices/espressif/src/esp32_s3_box_lite), [espressif/esp32_s3_korvo_1](../../../devices/espressif/src/esp32_s3_korvo_1), [espressif/esp32_s3_korvo_2](../../../devices/espressif/src/esp32_s3_korvo_2), [espressif/esp32_s3_lcd_ev_board](../../../devices/espressif/src/esp32_s3_lcd_ev_board), [espressif/esp_vocat](../../../devices/espressif/src/esp_vocat), [espressif/sparkbot](../../../devices/espressif/src/sparkbot), [m5stack/atom_echos3r](../../../devices/m5stack/src/atom_echos3r), [m5stack/atoms3r_cam_m12_echo_base](../../../devices/m5stack/src/atoms3r_cam_m12_echo_base), [m5stack/atoms3r_echo_base](../../../devices/m5stack/src/atoms3r_echo_base), [m5stack/atoms3r_echo_pyramid](../../../devices/m5stack/src/atoms3r_echo_pyramid), [m5stack/chain_captain](../../../devices/m5stack/src/chain_captain), [m5stack/cores3](../../../devices/m5stack/src/cores3), [m5stack/stackchan](../../../devices/m5stack/src/stackchan), [m5stack/sticks3](../../../devices/m5stack/src/sticks3), [m5stack/stopwatch](../../../devices/m5stack/src/stopwatch), [espressif/esp32_s3_eye](../../../devices/espressif/src/esp32_s3_eye), [m5stack/atoms3_echo_base](../../../devices/m5stack/src/atoms3_echo_base), [m5stack/cardputer](../../../devices/m5stack/src/cardputer), [alientek/atk_dnesp32s3](../../../devices/alientek/src/atk_dnesp32s3), [alientek/atk_dnesp32s3_box](../../../devices/alientek/src/atk_dnesp32s3_box), [alientek/atk_dnesp32s3_box0](../../../devices/alientek/src/atk_dnesp32s3_box0), [alientek/atk_dnesp32s3_box2](../../../devices/alientek/src/atk_dnesp32s3_box2), [alientek/atk_dnesp32s3_box3](../../../devices/alientek/src/atk_dnesp32s3_box3), [alientek/atk_dnesp32s3m](../../../devices/alientek/src/atk_dnesp32s3m), [assistant_core/box_1_83_2mic](../../../devices/assistant_core/src/box_1_83_2mic), [assistant_core/box_2_0_touch](../../../devices/assistant_core/src/box_2_0_touch), [chd/esp32_s3_box](../../../devices/chd/src/esp32_s3_box), [chd/esp32_s3_eye](../../../devices/chd/src/esp32_s3_eye), [cyberai/vocat](../../../devices/cyberai/src/vocat), and 90 more: see [the catalog](../../../docs/catalog.md).
