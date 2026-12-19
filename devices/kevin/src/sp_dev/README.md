# Kevin SP dev board (V3, V4)

ESP32-S3 board with a 1.69" 240x280 IPS LCD (ST7789, SPI) display; audio: ES8311 + NS4150B; camera: OV2640. 2 variants below.

Research records: `kevin-sp-dev--sp-v4-es8311`, `kevin-sp-dev--sp-v3-no-codec-i2s` (fit good, partial). Emulated as `--device kevin-sp-v4-dev` ([mod.rs](mod.rs), [device.toml](device.toml)): the SP V4
board with the ST7789 (240 x 280), the ES8311 with the NS4150B, the OV2640 on the codec's bus,
the WS2812 and BOOT. Proven with xiaozhi v2.6.0 (`kevin-sp-v4-dev`): it boots to the Wi-Fi
configuration screen and plays its prompt, the camera answers and streams frames; holding BOOT
runs the audio test. The SP V3 (no codec) is not emulated.

Known discrepancies: the CST816S touch panel of the V4 is not modelled (its pins are not in the
board code); the looks are estimates.

## Variants

### SP V4 (ES8311)

- SoC: ESP32-S3, in ESP32-S3-WROOM-1-N16R8 (vendor top config; also offered with N8, N8R2, N8R8), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 1.69" 240x280 IPS LCD (ST7789, SPI); touch CST816S (Hynitron; on V4 per vendor, not initialised by xiaozhi)
- Audio: ES8311 + NS4150B; mics: 1 x analog MEMS; duplex full, echo reference codec-internal
- Camera: OV2640

### SP V3 (no-codec I2S)

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown
- Display: 240x280 LCD (type unknown) (ST7789, SPI)
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only
- Camera: yes, sensor unnamed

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

Other parts: WS2812 (RGB status LED GPIO38); TF card slot (SPI/SDMMC storage); CH340-family USB-UART (second USB-C for flashing/console); status LED (GPIO38)

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://item.taobao.com/item.htm?id=850935502337
- wiki: https://github.com/Kevincoooool/esp-idf-docs/blob/master/docs/ESP32S3-SP-V4%E5%BC%80%E5%8F%91%E6%9D%BF%E4%BB%8B%E7%BB%8D.md
- schematic: https://github.com/Kevincoooool/esp-idf-docs/blob/master/static/HLHJbUB6BoyYPUxRmW3cB0zJnbd.png
- firmware: xiaozhi boards [sp-v4-dev](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/kevin/sp-v4-dev), [sp-v3-dev (no config.json, not in CI builds)](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/kevin/sp-v3-dev)
- firmware: [酷世DIY ESP-IDF tutorials and examples](https://github.com/Kevincoooool/esp-idf-docs)
- sources: [xiaozhi-esp32: sp-v4-dev/kevin-sp-v4_board.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/kevin/sp-v4-dev/kevin-sp-v4_board.cc), [xiaozhi-esp32: sp-v3-dev/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/kevin/sp-v3-dev/config.h), [xiaozhi-esp32: sp-v3-dev/kevin-sp-v3_board.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/kevin/sp-v3-dev/kevin-sp-v3_board.cc)

## Looks

- SP V4 (ES8311): inputs: BOOT button GPIO0; reset button; CST816S capacitive touch (hardware)
- SP V4 (ES8311): battery: 1S Li-ion connector
- SP V3 (no-codec I2S): inputs: BOOT button GPIO0

## Confidence

SP V4 (ES8311): high - Vendor doc confirms WROOM-1-N16R8 (top config), 1.69in ST7789 240x280 with CST816S, ES8311, NS4150 3 W, WS2812, TF, battery, OV2640 camera; schematic image is low-res, so charger/USB-UART/LDO part numbers are approximate. Census hint 'cellular 4G' is wrong: WifiBoard only, and ML307 pins 12/13 collide with camera pins.; SP V3 (no-codec I2S): low - Code only. SoC ESP32-S3 verified from code: it uses GPIO41/42/46/47/48 (absent on ESP32/C3) and the esp_camera comment says ESP32-S3; PSRAM present (camera frame buffers in PSRAM), sizes unknown. Camera SCCB uses I2C port 1 that this board never initialises. Census hint 'cellular 4G' is wrong: WifiBoard only (Ml307Board commented out), and the ML307 pins 12/13 collide with camera D4/PCLK.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 3 of 5 modelled parts, not cst816, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
