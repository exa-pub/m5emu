# Bread Compact ESP32-S3 (DIY breadboard)

ESP32-S3 board with a 240x320 TFT LCD (ST7789, SPI) display; audio: unnamed; camera: OV2640 (board README); the xiaozhi camera guide's example build uses OV3660. 3 variants below.

Research records: `diy-bread-compact-s3--wi-fi-lcd-camera`, `diy-bread-compact-s3--wi-fi-spi-lcd`, `diy-bread-compact-s3--oled-wi-fi-ml307-ec801e-or-nt26-4g` (fit good, partial). Emulated as `--device bread-compact-s3` (0.91" OLED), `bread-compact-s3-128x64` (0.96" OLED),
`bread-compact-s3-lcd` (2.0" ST7789) and `bread-compact-s3cam` (ST7789 and OV2640) ([mod.rs](mod.rs),
[device.toml](device.toml)): the display, the INMP441 and MAX98357A on I2S, the WS2812, BOOT, on
the OLED builds the touch and volume keys, on the CAM build the camera. Proven with the xiaozhi
v2.6.0 Wi-Fi builds of each (`bread-compact-wifi`, `-wifi-128x64`, `-wifi-lcd`, `-wifi-s3cam`):
each boots to the Wi-Fi configuration screen and plays its prompt, the CAM build finds its camera
and streams frames; BOOT starts the audio test. The OLED boards carry an ML307R on GPIO 11/12: both ML307
builds find it, register and make their OTA check through the module's HTTP client. The NT26
build runs on `--device bread-compact-s3-nt26`, the 0.91" board with an NT26K instead: it
starts the module's data device, gets its address by DHCP over the framed UART and makes its OTA
check through it.

Known discrepancies: the CAM build's camera is taken to be an OV2640; the lamp output on GPIO 18
is not modelled; the guesses of the ML307R and the NT26K ([ML307](../../../../crates/chips/src/radio/ml307/README.md), [NT26](../../../../crates/chips/src/radio/nt26/README.md));
the breadboard layout is an estimate.

## Variants

### Wi-Fi + LCD + camera

- SoC: ESP32-S3, in generic "ESP32-S3-CAM" N16R8 board (guide names no retail SKU), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 240x320 TFT LCD (ST7789, SPI)
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only
- Camera: OV2640 (board README); the xiaozhi camera guide's example build uses OV3660

### Wi-Fi + SPI LCD

- SoC: ESP32-S3, in ESP32-S3-DevKitC-1 with ESP32-S3-WROOM-1-N16R8 (as recommended by the xiaozhi guide; any S3 board fits), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 240x320 TFT LCD (ST7789, SPI)
- Audio: MAX98357A; mics: 1 x INMP441; duplex full, echo reference software-only

### OLED (Wi-Fi, ML307/EC801E or NT26 4G)

- SoC: ESP32-S3, in ESP32-S3-DevKitC-1 with ESP32-S3-WROOM-1-N16R8 (as recommended by the xiaozhi guide; any S3 board fits), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 0.91" 128x32 OLED (SSD1306, I2C)
- Audio: MAX98357A; mics: 1 x INMP441; duplex full, echo reference software-only
- Note: Breadboard reference wiring; the 4G builds add a modem module.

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

- firmware images to test with: [firmware.toml](firmware.toml)
- pinout: https://docs.xiaozhi.me/en/hardware/breadboard-camera.html
- pinout: https://docs.xiaozhi.me/en/hardware/breadboard-esp32-s3.html
- pinout: https://docs.xiaozhi.me/en/hardware/displays/st7789.html
- pinout: https://docs.xiaozhi.me/en/hardware/breadboard-4g.html
- firmware: xiaozhi boards [bread-compact-wifi-s3cam](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/bread-compact-wifi-s3cam), [bread-compact-wifi-lcd](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/bread-compact-wifi-lcd), [bread-compact-wifi (+ -128x64 build)](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/bread-compact-wifi), [bread-compact-ml307 (+ -128x64 build)](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/bread-compact-ml307), [bread-compact-nt26](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/bread-compact-nt26)
- firmware: [ESPHome YAML (RealDeco breadboard; same audio pins, own GC9A01/ILI9341 display pins)](https://github.com/RealDeco/xiaozhi-esphome/tree/main/devices/Breadboard)

## Looks

- Wi-Fi + LCD + camera: inputs: BOOT button GPIO0; SingleLed GPIO48
- Wi-Fi + SPI LCD: inputs: BOOT button GPIO0; SingleLed (one WS2812-type LED) GPIO48
- OLED (Wi-Fi, ML307/EC801E or NT26 4G): inputs: BOOT button GPIO0; touch button GPIO47; volume up GPIO40; volume down GPIO39; SingleLed (one WS2812-type LED) GPIO48; MCP demo lamp GPIO18

## Confidence

Wi-Fi + LCD + camera: medium - Reference wiring on a generic ESP32-S3-CAM board, not a product. Pins from code; N16R8 from the camera guide; camera DVP D0-D7 GPIO11,9,8,10,12,18,17,16, XCLK 15 (20 MHz), PCLK 13, VSYNC 6, HREF 7, SCCB 5/4. Mic and amp parts unnamed.; Wi-Fi + SPI LCD: medium - Reference wiring, not a product. Pins and drivers verified from board code; parts (DevKitC-1 N16R8, INMP441, MAX98357A, 8 ohm 3 W speaker, SSD1306 0.91") from the official xiaozhi breadboard guide; actual builds vary by what the maker bought. The LCD module (size, panel maker, IPS or not) is whatever the builder picks.; OLED (Wi-Fi, ML307/EC801E or NT26 4G): high - Reference wiring, not a product. This is the canonical xiaozhi breadboard: pins from code match the official guide's BOM and wiring ...

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 7 proofs on 5 of 5 devices ([firmware.toml](firmware.toml)), 7 with console checks, 7 with a golden recorded from the emulator; they reached 5 of 5 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
