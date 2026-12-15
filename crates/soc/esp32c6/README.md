# ESP32-C6

Espressif SoC.

Also listed in the research as: ESP32-C6 (co-processor) (radio co-processor).

## For the model

- Also the usual Wi-Fi co-processor of ESP32-P4 boards via ESP-Hosted (SDIO, SPI or UART; [esp-hosted-mcu README](https://github.com/espressif/esp-hosted-mcu/blob/d064eadda3c4d9395d65ecc952affd87d395f68c/README.md#L124-L131)). Which bus a board uses is per board.
- Single-core RISC-V HP core, up to 160 MHz, plus an LP core ([SOC_LP_CORE_SUPPORTED](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c6/include/soc/soc_caps.h#L47)) ([toolchain](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/tools/cmake/toolchain-esp32c6.cmake#L1), [Kconfig.cpu](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_system/port/soc/esp32c6/Kconfig.cpu#L13-L16), [soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c6/include/soc/soc_caps.h#L147)).
- Wi-Fi 6 (2.4 GHz), BLE, 802.15.4 ([soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c6/include/soc/soc_caps.h#L38-L44), [Wi-Fi 6](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c6/include/soc/soc_caps.h#L520-L524)).
- m5emu models it in this crate ([src](src)), including the SDIO slave (`esp_periph::sdio_slave`: HINF, SLC, SLCHOST at 0x6001_6000..0x6001_8FFF, SLC0 interrupt source 64): as a co-processor it runs ESP-Hosted's slave firmware on the Waveshare ESP32-P4-WIFI6-Touch-LCD-4B (`--coprocessor`), and Wi-Fi runs through it end to end: the P4's factory UI scans, connects and gets an address by DHCP. That image's PHY (344, ESP-IDF v5.5.5) waits on two calibration handshakes in the modem block (`+0x418`, `+0x810`/`+0x814`, `src/wifi.rs`) that the C5's PHY has as well; both answer done at once (a guess). Its BLE controller initialises on the modem as it is: ESP-IDF v5.5's `bleprph` example (NimBLE) gets through controller init and enable, host sync and its first advertising set; the one block the host needed was the controller's AES engine at 0x600A_9400 (`src/ble_sec.rs`, read off `r_ble_hw_encrypt_block`). Nothing goes on the air. The MSPI clock divider (`PCR_MSPI_CLK_CONF`) reads its reset value 3 when no bootloader set it. As the main SoC it runs the Waveshare ESP32-C6-LCD-1.69's factory test and xiaozhi: SPI2 reaches the board phase by phase (`spi_exchange`), I2S0 moves frames through the GDMA (`src/i2s.rs`, the S3's model with its dividers mirrored in from PCR), and the temperature sensor reads about 25 °C.

## Datasheets

- [Datasheet](https://www.espressif.com/sites/default/files/documentation/esp32-c6_datasheet_en.pdf)
- [Technical reference manual (register map)](https://www.espressif.com/sites/default/files/documentation/esp32-c6_technical_reference_manual_en.pdf)
- [Product page](https://www.espressif.com/en/products/socs/esp32-c6)

## Reference drivers

- [esp-idf: components/soc/esp32c6](https://github.com/espressif/esp-idf/tree/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32c6) (register headers, soc_caps.h)
- [esp-rs/esp-hal: esp-metadata/devices](https://github.com/esp-rs/esp-hal/tree/c2a815462da3d8a1091ca64a7fc6fca7c4aad1a8/esp-metadata/devices) (per-chip peripheral metadata)
- [espressif/qemu: hw/riscv/esp32c6.c](https://github.com/espressif/qemu/blob/093b0c343e5457f16ead57d89cf2a75361cf3acf/hw/riscv/esp32c6.c) (a working machine model)
- [espressif/esp-hosted-mcu](https://github.com/espressif/esp-hosted-mcu/blob/d064eadda3c4d9395d65ecc952affd87d395f68c/README.md)

## Devices using it (20 families, 21 variants)

[espressif/esp32_p4_function_ev_board](../../../devices/espressif/src/esp32_p4_function_ev_board), [m5stack/corep4x](../../../devices/m5stack/src/corep4x), [m5stack/tab5](../../../devices/m5stack/src/tab5), [guition/jc1060p470](../../../devices/guition/src/jc1060p470), [micimike/nest_mini_drop_in](../../../devices/micimike/src/nest_mini_drop_in), [waveshare/esp32_c6_epaper_1_54](../../../devices/waveshare/src/esp32_c6_epaper_1_54), [waveshare/esp32_c6_lcd_0_85](../../../devices/waveshare/src/esp32_c6_lcd_0_85), [waveshare/esp32_c6_lcd_1_69](../../../devices/waveshare/src/esp32_c6_lcd_1_69), [waveshare/esp32_c6_touch_amoled_1_32](../../../devices/waveshare/src/esp32_c6_touch_amoled_1_32), [waveshare/esp32_c6_touch_amoled_1_43](../../../devices/waveshare/src/esp32_c6_touch_amoled_1_43), [waveshare/esp32_c6_touch_amoled_1_8](../../../devices/waveshare/src/esp32_c6_touch_amoled_1_8), [waveshare/esp32_c6_touch_amoled_2_06](../../../devices/waveshare/src/esp32_c6_touch_amoled_2_06), [waveshare/esp32_c6_touch_amoled_2_16](../../../devices/waveshare/src/esp32_c6_touch_amoled_2_16), [waveshare/esp32_c6_touch_lcd_1_54](../../../devices/waveshare/src/esp32_c6_touch_lcd_1_54), [waveshare/esp32_c6_touch_lcd_1_83](../../../devices/waveshare/src/esp32_c6_touch_lcd_1_83), [waveshare/esp32_c6_touch_lcd_2_8](../../../devices/waveshare/src/esp32_c6_touch_lcd_2_8), [waveshare/esp32_p4_86_panel](../../../devices/waveshare/src/esp32_p4_86_panel), [waveshare/esp32_p4_nano](../../../devices/waveshare/src/esp32_p4_nano), [waveshare/esp32_p4_wifi6_touch_lcd](../../../devices/waveshare/src/esp32_p4_wifi6_touch_lcd), [waveshare/esp32_p4_wifi6_touch_lcd_3_5](../../../devices/waveshare/src/esp32_p4_wifi6_touch_lcd_3_5)
