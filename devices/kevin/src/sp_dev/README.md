# Kevin SP dev board (V3, V4)

酷世DIY's ESP32-S3 development board with a 1.69" 240x280 IPS LCD (ST7789, SPI) and an OV2640
camera, in two versions: V4 with an ES8311 codec, V3 with I2S microphone and amplifier.

Emulated as `--device kevin-sp-v4-dev` ([mod.rs](mod.rs), [device.toml](device.toml)): the SP V4
with the ST7789, the ES8311 with the NS4150B, the OV2640 on the codec's bus, the WS2812 and BOOT.
Firmware: [firmware.toml](firmware.toml). The SP V3 is not emulated.

## Variants

### SP V4 (ES8311)

- SoC: ESP32-S3, in ESP32-S3-WROOM-1-N16R8 (vendor top config; also offered with N8, N8R2,
  N8R8), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 1.69" 240x280 IPS LCD (ST7789, SPI); touch CST816S (Hynitron; on V4 per vendor, not
  initialised by xiaozhi)
- Audio: ES8311 + NS4150B (3 W); mics: 1 x analog MEMS; duplex full, echo reference
  codec-internal
- Camera: OV2640

### SP V3 (no-codec I2S)

- SoC: ESP32-S3 (the code uses GPIO 41/42/46/47/48), 2 cores at 240 MHz; flash size unknown,
  PSRAM present (camera frame buffers), size unknown
- Display: 240x280 LCD (type unknown) (ST7789, SPI)
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only
- Camera: yes, sensor unnamed; its SCCB uses I2C port 1, which the board code never initialises

Both are Wi-Fi only: the ML307 pins 12/13 of xiaozhi's code collide with the camera's.

## Parts

| Function | Part | Bus | Only on |
| --- | --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S | SP V4 |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) | SP V4 |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |  |
| touch | [CST816](../../../../crates/chips/src/touch/cst816) | I2C | SP V4 |
| camera | [OV2640](../../../../crates/chips/src/camera/ov2640) | DVP | SP V4 |
| power | [TP4054](../../../../crates/chips/src/power/tp4054) | none | SP V4 |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S | SP V3 |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S | SP V3 |

Other parts: WS2812 (RGB status LED, GPIO 38); TF card slot; CH340-family USB-UART (a second
USB-C for flashing and console)

## Links

- product: https://item.taobao.com/item.htm?id=850935502337
- wiki: https://github.com/Kevincoooool/esp-idf-docs/blob/master/docs/ESP32S3-SP-V4%E5%BC%80%E5%8F%91%E6%9D%BF%E4%BB%8B%E7%BB%8D.md
- schematic: https://github.com/Kevincoooool/esp-idf-docs/blob/master/static/HLHJbUB6BoyYPUxRmW3cB0zJnbd.png
- xiaozhi boards: [sp-v4-dev](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/kevin/sp-v4-dev),
  [sp-v3-dev](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/kevin/sp-v3-dev) (no
  config.json, not in CI builds)
- [酷世DIY ESP-IDF tutorials and examples](https://github.com/Kevincoooool/esp-idf-docs)

## Looks

- inputs: BOOT (GPIO 0), reset; V4 also the CST816S touch panel
- battery: V4 has a 1S Li-ion connector

## Known discrepancies

- The CST816S touch panel of the V4 is not modelled (its pins are not in the board code).
- The looks are estimates.
- The schematic image is low-resolution: the charger, USB-UART and LDO part numbers are
  approximate.
- SP V3: known from xiaozhi's code only.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 3 of 5 modelled parts, not cst816, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
