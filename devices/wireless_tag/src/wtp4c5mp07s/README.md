# Wireless-Tag WTP4C5MP07S (ESP32-P4 7")

ESP32-P4 board with a 7.0" 1024x600 LCD (type unknown) (EK79007, MIPI-DSI) display; audio: ES8311 + NS4150B.

Research records: `fork-wireless-tag-wtp4c5mp07s` (fit good). Emulated as `--device wtp4c5mp07s` ([mod.rs](mod.rs), [device.toml](device.toml)): the P4 (v1.x), the EK79007 on MIPI-DSI, the GT911 and ES8311, and the ESP32-C5 co-processor on SDIO running the vendor's slave image given with `--coprocessor`. The factory image shows its home screen; Settings → Wi-Fi scans through the C5, and after the passphrase is typed the C5 joins the emulated access point and the P4 gets its address over ESP-Hosted. The touch panel reports both axes reversed against the glass (the vendor image mirrors them back).

## Summary

- SoC: ESP32-P4, in Wireless-Tag WT0132P4-A1 core board (N16R32 or N16R32X per README; schematic symbol reads WT0132P4-A1-N16R16), 2 cores at ? MHz; 16 MB flash, 32 MB hex, AP Memory (boot log: 256 Mbit) PSRAM; Wi-Fi co-processor ESP32-C5 (co-processor)
- Display: 7.0" 1024x600 LCD (type unknown) (EK79007, MIPI-DSI); touch GT911 (Goodix)
- Audio: ES8311 + NS4150B; mics: 1 x GMI4013S2C40DB; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-P4](../../../../crates/soc/esp32p4) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [GMI4013S2C40DB](../../../../crates/chips/src/audio/gmi4013s2c40db) | analog |
| display | [EK79007](../../../../crates/chips/src/display/ek79007) | MIPI-DSI |
| touch | [GT911](../../../../crates/chips/src/touch/gt911) | I2C |
| radio | [ESP32-C5 (co-processor)](../../../../crates/soc/esp32c5) | SDIO (ESP-Hosted) |

Other parts: IP101GRI (Ethernet PHY); CP2102N (USB-UART); SIT3088 (RS-485 transceiver); TPS2051C (USB host power switch)

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://en.wireless-tag.com/product-item-66.html
- product: https://shop.wireless-tag.com/products/7inch-lcd-touch-screen-1024x600-mipi-smart-displays-wtp4c5mp07s-esp32-lcd-board-used-with-esp32-p4-and-esp32-c5-dev-board
- schematic: https://github.com/wireless-tag-com/WT99P4C5-S1/blob/master/docs/WT99P4C5-S1-1V1.pdf
- firmware: [Wireless-Tag WT99P4C5-S1 example project (ESP-Brookesia phone UI, BSP)](https://github.com/wireless-tag-com/WT99P4C5-S1)
- firmware: [xiaozhi fork 104gogo board wireless-tag-wtp4c5mp07s](https://github.com/104gogo/xiaozhi-esp32/tree/main/main/boards/wireless-tag-wtp4c5mp07s)
- sources: [xiaozhi-esp32: wireless-tag-wtp4c5mp07s/README.md](https://github.com/104gogo/xiaozhi-esp32/blob/main/main/boards/wireless-tag-wtp4c5mp07s/README.md), [xiaozhi-esp32: fork-wireless-tag-wtp4c5mp07s/)](https://github.com/104gogo/xiaozhi-esp32/blob/main/main/boards/wireless-tag-wtp4c5mp07s/wireless-tag-wtp4c5mp07s.cc), [WT99P4C5-S1: README.md](https://github.com/wireless-tag-com/WT99P4C5-S1/blob/master/README.md), [github.com](https://github.com/esp-arduino-libs/ESP32_Display_Panel/pull/244), [xiaozhi-esp32: codecs/es8311_audio_codec.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/audio/codecs/es8311_audio_codec.cc)

## Looks

- 7" 1024x600 MIPI touch display board; spec sheet with drawing: [WTP4C5MP07S V1.pdf](https://img03.71360.com/w3/77q677/20250929/9cc75013e0ffa4cd305119a363cb940d.pdf?dl=1&dlf=WTP4C5MP07S%28ZX7D00C1060M002A%29+V1.pdf) (from the [product page](https://en.wireless-tag.com/product-item-66.html)); board renders in [docs/](https://github.com/wireless-tag-com/WT99P4C5-S1/tree/master/docs)
- inputs: P4 reset button; BOOT button (GPIO35); capacitive touch

## Confidence

high - Vendor schematic (WT99P4C5-S1 v1.1, 2025-03-27) read directly; board code from the fork. Unverified: mic maker, NS4150B watts (speaker 3 W from README), panel type (IPS?) and glass maker, P4 clock, price. Module PSRAM: schematic symbol says N16R16 but README/boot log say 32 MB variants.

## Known discrepancies

- The touch panel is taken to report both axes reversed against the glass, which the vendor image
  corrects.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 2 with a golden (recorded here); they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
