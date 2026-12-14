# ESP32-P4

Espressif SoC.

## For the model

- Wi-Fi comes from an ESP32-C6/C5 co-processor through ESP-Hosted ([esp-hosted-mcu README](https://github.com/espressif/esp-hosted-mcu/blob/d064eadda3c4d9395d65ecc952affd87d395f68c/README.md#L124-L131)).
- Dual-core RISC-V with FPU, 400 MHz (360 MHz on silicon before v3) ([toolchain](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/tools/cmake/toolchain-esp32p4.cmake#L1), [Kconfig.cpu](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_system/port/soc/esp32p4/Kconfig.cpu#L1-L16), [soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32p4/include/soc/soc_caps.h#L183-L191)).
- No radio (soc_caps.h has no SOC_WIFI_SUPPORTED / SOC_BT_SUPPORTED); MIPI-DSI, SDMMC host ([soc_caps.h](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32p4/include/soc/soc_caps.h#L44-L105)).
- m5emu: not modelled.

## Datasheets

- [Datasheet](https://www.espressif.com/sites/default/files/documentation/esp32-p4_datasheet_en.pdf)
- [Technical reference manual (register map)](https://www.espressif.com/sites/default/files/documentation/esp32-p4_technical_reference_manual_en.pdf)
- [Product page](https://www.espressif.com/en/products/socs/esp32-p4)

## Reference drivers

- [esp-idf: components/soc/esp32p4](https://github.com/espressif/esp-idf/tree/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/soc/esp32p4) (register headers, soc_caps.h)
- [esp-rs/esp-hal: esp-metadata/devices](https://github.com/esp-rs/esp-hal/tree/c2a815462da3d8a1091ca64a7fc6fca7c4aad1a8/esp-metadata/devices) (per-chip peripheral metadata)
- [espressif/qemu: hw/riscv/esp32p4.c](https://github.com/espressif/qemu/blob/093b0c343e5457f16ead57d89cf2a75361cf3acf/hw/riscv/esp32p4.c) (a working machine model)
- [espressif/esp-hosted-mcu](https://github.com/espressif/esp-hosted-mcu/blob/d064eadda3c4d9395d65ecc952affd87d395f68c/README.md)

## Devices using it (11 families, 11 variants)

[espressif/esp32_p4_function_ev_board](../../../../../devices/espressif/src/esp32_p4_function_ev_board), [m5stack/corep4x](../../../../../devices/m5stack/src/corep4x), [m5stack/tab5](../../../../../devices/m5stack/src/tab5), [guition/jc1060p470](../../../../../devices/guition/src/jc1060p470), [waveshare/esp32_p4_86_panel](../../../../../devices/waveshare/src/esp32_p4_86_panel), [waveshare/esp32_p4_nano](../../../../../devices/waveshare/src/esp32_p4_nano), [waveshare/esp32_p4_wifi6_touch_lcd](../../../../../devices/waveshare/src/esp32_p4_wifi6_touch_lcd), [waveshare/esp32_p4_wifi6_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_p4_wifi6_touch_lcd_3_5), [wireless_tag/wtp4c5mp07s](../../../../../devices/wireless_tag/src/wtp4c5mp07s), [guition/jc4880p443](../../../../../devices/guition/src/jc4880p443), [lilygo/t_display_p4](../../../../../devices/lilygo/src/t_display_p4)
