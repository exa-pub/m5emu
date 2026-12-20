# Nologo Xingzhi Cube (无名科技星智)

ESP32-S3 AI cube in three variants that differ in the display (1.54" and 0.85" TFT, 0.96" OLED).
Each is sold with or without an ML307 4G module on the same base board.

Emulated as `--device xingzhi-cube-1.54tft`, `xingzhi-cube-0.85tft` and `xingzhi-cube-0.96oled`
([mod.rs](mod.rs), [device.toml](device.toml)): the display, the INMP441 microphone and
MAX98357A amplifier on I2S, the WS2812, BOOT and volume keys, the charger's status on GPIO 38,
the ML307R on GPIO 11/12 for the 4G builds. Firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal (in-package) PSRAM. The vendor
  schematic (base board, 2025-02-08) shows a bare ESP32-S3R8 (QFN56) with an external 16 MB
  W25Q128JVSIQ; the shop lists the product as 'ESP32S3N16R8'.
- Display: 1.54" 240x240 TFT LCD (ST7789, SPI), 0.85" 128x128 TFT LCD (NV3023, SPI) or 0.96"
  128x64 OLED (SSD1306, I2C)
- Audio: MAX98357A (MAX98357AEWL+T, WLP-9); mics: 1 x INMP441; duplex full, echo reference
  software-only

## Parts

| Function | Part | Bus | Only on |
| --- | --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |  |
| amp | [MAX98357A](../../../../crates/chips/src/audio/max98357a) | I2S |  |
| mic | [INMP441](../../../../crates/chips/src/audio/inmp441) | I2S |  |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI | 1.54" TFT |
| power | [ME4055](../../../../crates/chips/src/power/me4055) | none |  |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) |  |
| sensor (alt) | [AHT30](../../../../crates/chips/src/sensor/aht30) | I2C |  |
| display | [NV3023](../../../../crates/chips/src/display/nv3023) | SPI | 0.85" TFT |
| display | [SSD1306](../../../../crates/chips/src/display/ssd1306) | I2C | 0.96" OLED |

## Links

- product: https://www.nologo.tech/product/esp32/esp32s3/esp32s3ai/esp32s3ai.html
- product: https://www.nologo.tech/product/esp32/esp32s3/esp32s3xiazohi_0.85/
- schematic: https://www.nologo.tech/assets/img/esp32/esp32s3ai/9.png
- schematic: https://ziliao.nologo.tech/%E6%97%A0%E5%90%8D%E7%A7%91%E6%8A%80Nologo%E8%B5%84%E6%96%99/ESP32%E5%BC%80%E5%8F%91%E6%9D%BF/ESP32S3%E6%98%9F%E6%99%BAAI/%E5%8E%9F%E7%90%86%E5%9B%BE
- pinout: https://www.nologo.tech/assets/img/esp32/esp32s3ai/12.png
- xiaozhi boards `xingzhi-cube-*` (Wi-Fi and ml307 builds of each):
  [nologo](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/nologo)
- [Nologo xingzhi-ai](https://github.com/NologoTech/xingzhi-ai): firmware and 3D case files; the
  factory images of [v1.6.2](https://github.com/NologoTech/xingzhi-ai/releases/tag/v1.6.2) are
  RAR5 archives (contents unchecked)
- [RealDeco ESPHome YAML for the 1.54"](https://github.com/RealDeco/xiaozhi-esphome/tree/main/devices/Xingzhi):
  names the panel ST7789V (240x240, inverted colours)

## Looks

- case: printable STL parts per variant, Wi-Fi and 4G, plus key-chain backs and robot or
  charging bases ([3DModel](https://github.com/NologoTech/xingzhi-ai/tree/main/3DModel))
- front: the screen; top: three keys (STL "顶面三个按键"; likely BOOT and volume+/-, an
  estimate); dimensions not published (a size drawing image only on the
  [product page](https://www.nologo.tech/product/esp32/esp32s3/esp32s3ai/esp32s3ai.html))
- inputs: BOOT (GPIO 0), power key (latch circuit); 1.54" and 0.96" also volume+ (GPIO 40) and
  volume- (GPIO 39)
- battery: single-cell LiPo, voltage on ADC2_CH6 (GPIO 17) through a divider

## Known discrepancies

- The ML307R's guesses ([its README](../../../../crates/chips/src/radio/ml307/README.md)).
- The board is taken to be on USB and charging (GPIO 38 high; the power latch on GPIO 21 does not
  switch it off); the battery ADC is not modelled.
- The NV3023 is a stub (RAM size from drivers); the 0.85" glass's row direction and colour order
  are inferred from xiaozhi's MADCTL settings.
- The cube's size and the keys' places are estimated (no dimensions published).
- Unverified: the speaker's rating, the battery's capacity, the LCD and OLED panel makers, the
  exact power-switch IC.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 7 proofs on 3 of 3 devices ([firmware.toml](firmware.toml)), 3 with console checks, 7 with a golden (recorded here); they reached 6 of 6 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 2 guesses marked in the code.
