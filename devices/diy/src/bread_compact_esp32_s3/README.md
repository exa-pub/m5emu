# Bread Compact ESP32-S3 (DIY breadboard)

xiaozhi's reference breadboard wiring for an ESP32-S3 board, not a product, in three builds: an
OLED with an optional 4G modem, a 2.0" SPI LCD, and an "ESP32-S3-CAM" board with LCD and camera.
Builds vary with the parts the maker bought.

Emulated as `--device bread-compact-s3` (0.91" OLED), `bread-compact-s3-128x64` (0.96" OLED),
`bread-compact-s3-lcd` (2.0" ST7789), `bread-compact-s3cam` (ST7789 and OV2640) and
`bread-compact-s3-nt26` (the 0.91" board with an NT26K) ([device.toml](device.toml),
[Wiring](#wiring)): the display, the INMP441 and MAX98357A on I2S, the WS2812, BOOT, on
the OLED builds the touch and volume keys and an ML307R on GPIO 11/12, on the CAM build the
camera. Firmware: [firmware.toml](firmware.toml).

## Variants

### Wi-Fi + LCD + camera

- SoC: ESP32-S3, on a generic "ESP32-S3-CAM" N16R8 board (the guide names no retail SKU), 2 cores
  at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 240x320 TFT LCD (ST7789, SPI)
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only
- Camera: OV2640 (board README); the xiaozhi camera guide's example build uses OV3660

### Wi-Fi + SPI LCD

- SoC: ESP32-S3, on an ESP32-S3-DevKitC-1 with ESP32-S3-WROOM-1-N16R8 (recommended by the xiaozhi
  guide; any S3 board fits), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 240x320 TFT LCD (ST7789, SPI); size, panel maker and IPS or not are the builder's pick
- Audio: MAX98357A (8 ohm 3 W speaker in the guide); mics: 1 x INMP441; duplex full, echo
  reference software-only

### OLED (Wi-Fi, ML307/EC801E or NT26 4G)

- SoC: as the SPI LCD build
- Display: 0.91" 128x32 OLED (SSD1306, I2C)
- Audio: MAX98357A; mics: 1 x INMP441; duplex full, echo reference software-only
- Note: the 4G builds add a modem module.

## Parts

| Function | Part | Bus | Only on |
| --- | --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S | Wi-Fi + LCD + camera |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI | Wi-Fi + LCD + camera, Wi-Fi + SPI LCD |
| camera | [OV2640](../../../../crates/chips/src/camera/ov2640) | DVP | Wi-Fi + LCD + camera |
| camera (alt) | [OV3660](../../../../crates/chips/src/camera/ov3660) | DVP | Wi-Fi + LCD + camera |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S | Wi-Fi + LCD + camera |
| amp | [MAX98357A](../../../../crates/chips/src/audio/max98357a) | I2S | Wi-Fi + SPI LCD, OLED |
| mic | [INMP441](../../../../crates/chips/src/audio/inmp441) | I2S | Wi-Fi + SPI LCD, OLED |
| display | [SSD1306](../../../../crates/chips/src/display/ssd1306) | I2C | OLED |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) | OLED |
| modem (alt) | [EC801E](../../../../crates/chips/src/radio/ec801e) | UART (AT) | OLED |

## Links

- pinout: https://docs.xiaozhi.me/en/hardware/breadboard-camera.html
- pinout: https://docs.xiaozhi.me/en/hardware/breadboard-esp32-s3.html
- pinout: https://docs.xiaozhi.me/en/hardware/displays/st7789.html
- pinout: https://docs.xiaozhi.me/en/hardware/breadboard-4g.html
- xiaozhi boards: [bread-compact-wifi-s3cam](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/bread-compact-wifi-s3cam),
  [bread-compact-wifi-lcd](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/bread-compact-wifi-lcd),
  [bread-compact-wifi](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/bread-compact-wifi), [bread-compact-ml307](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/bread-compact-ml307),
  [bread-compact-nt26](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/bread-compact-nt26)
- [RealDeco ESPHome YAML](https://github.com/RealDeco/xiaozhi-esphome/tree/main/devices/Breadboard):
  the same audio pins, its own GC9A01/ILI9341 display pins

## Looks

- all builds: BOOT (GPIO 0), one WS2812-type LED (GPIO 48)
- OLED builds: touch key (GPIO 47), volume up (GPIO 40), volume down (GPIO 39), the MCP demo lamp
  (GPIO 18)

## Known discrepancies

- The CAM build's camera is taken to be an OV2640; its mic and amp parts are unnamed.
- The lamp output on GPIO 18 is not modelled.
- The guesses of the ML307R and the NT26K
  ([ML307](../../../../crates/chips/src/radio/ml307/README.md),
  [NT26](../../../../crates/chips/src/radio/nt26/README.md)).
- The breadboard layout is an estimate.

## Wiring

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 7 proofs on 5 of 5 devices ([firmware.toml](firmware.toml)), 7 with console checks, 7 with a golden (recorded here); they reached 5 of 5 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
