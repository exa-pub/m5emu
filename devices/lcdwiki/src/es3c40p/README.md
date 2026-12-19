# LCDWIKI ES3C40P 4.0" ESP32-S3 Display

ESP32-S3 board with a 4.0" 320x480 IPS LCD (ST7796S, SPI) display; audio: ES8311 + SC8002B (schematic); vendor spec page says FM8002E.

Research records: `quandong-esp32-s3-spi-4.0` (fit good). Emulated as `--device es3c40p` ([mod.rs](mod.rs), [device.toml](device.toml)): the
ST7796S, the FT6336U touch panel, the ES8311 with the SC8002B's shutdown line, the WS2812B and the
BOOT key. Proven with xiaozhi v2.6.0 (`quandong-esp32-s3-spi-4.0`): it brings up the touch panel
and boots to the Wi-Fi configuration screen.

Known discrepancies: the glass's source direction and colour filter are what xiaozhi's mirror
and BGR settings imply; the SC8002B's shutdown line is taken as the speaker's supply; the
microSD slot and the battery are not modelled; places of keys and ports are estimates.

## Summary

- SoC: ESP32-S3R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal (in-package) PSRAM. bare ESP32-S3R8 chip + external 16 MB QSPI NOR on the PCB (vendor calls it N16R8)
- Display: 4.0" 320x480 IPS LCD (ST7796S, SPI); touch FT6336U (FocalTech), I2C 0x38
- Audio: ES8311 + SC8002B (schematic); vendor spec page says FM8002E; mics: 1 x LMA2718B381-OA7; duplex full, echo reference codec-internal
- Note: Freenove 4.0 pins match LCDWIKI ES3C40P (group 3); identity inferred.

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [SC8002B](../../../../crates/chips/src/audio/sc8002b) | analog (GPIO enable) |
| amp (alt) | [FM8002E](../../../../crates/chips/src/audio/fm8002e) | analog (GPIO enable) |
| mic | [LMA2718B381-OA7](../../../../crates/chips/src/audio/lma2718b381_oa7) | analog |
| display | [ST7796](../../../../crates/chips/src/display/st7796) | SPI |
| touch | [FT6336](../../../../crates/chips/src/touch/ft6336u) | I2C |
| power | [TP4054](../../../../crates/chips/src/power/tp4054) | none |

Other parts: WS2812B (RGB status LED (IO42)); microSD slot (SDIO 4-bit TF card)

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://www.lcdwiki.com/zh/4.0inch_ESP32-S3_Display
- product: https://store.freenove.com/products/fnk0104
- wiki: https://github.com/Freenove/Freenove_ESP32_S3_Display
- wiki: https://www.lcdwiki.com/4.0inch_ESP32-S3_Display
- schematic: https://www.lcdwiki.com/res/ES3C40P/4.0inch_ESP32-S3%E6%98%BE%E7%A4%BA%E6%A8%A1%E5%9D%97%E7%A1%AC%E4%BB%B6%E5%8E%9F%E7%90%86%E5%9B%BE.pdf
- schematic: https://github.com/Freenove/Freenove_ESP32_S3_Display/blob/main/Schematic/4.0inch_ESP32-S3_Display_Schematic.pdf
- datasheet: https://www.lcdwiki.com/res/ES3C40P/ES3C40P%E4%BA%A7%E5%93%81%E8%A7%84%E6%A0%BC%E4%B9%A6_V1.0.pdf
- datasheet: https://github.com/Freenove/Freenove_ESP32_S3_Display/blob/main/Datasheet/ST7796S-Sitronix.pdf
- firmware: [xiaozhi board quandong/esp32-s3-spi-4.0](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/quandong/esp32-s3-spi-4.0)
- firmware: [LCDWiki xiaozhi example source](https://www.lcdwiki.com/res/ES3C40P/xiaozhi.zip)
- firmware: [LCDWiki quick start (Arduino / ESP-IDF demos)](https://www.lcdwiki.com/res/ES3C40P/%E5%BF%AB%E9%80%9F%E4%BD%BF%E7%94%A8_Quick_Start.zip)
- firmware: [Freenove xiaozhi fork board freenove-esp32s3-display-4.0-lcd (not upstream)](https://github.com/Freenove/xiaozhi-esp32/blob/main/main/boards/freenove-esp32s3-display-4.0-lcd)
- firmware: [Freenove Arduino tutorials (FNK0104)](https://github.com/Freenove/Freenove_ESP32_S3_Display)
- sources: [xiaozhi-esp32: freenove-esp32s3-display-4.0-lcd/config.h](https://github.com/Freenove/xiaozhi-esp32/blob/main/main/boards/freenove-esp32s3-display-4.0-lcd/config.h), [xiaozhi-esp32: freenove-esp32s3-display-4.0-lcd/freenove-esp32s3-display-4.0-lcd.cc](https://github.com/Freenove/xiaozhi-esp32/blob/main/main/boards/freenove-esp32s3-display-4.0-lcd/freenove-esp32s3-display-4.0-lcd.cc), [Freenove_ESP32_S3_Display: Datasheet](https://github.com/Freenove/Freenove_ESP32_S3_Display/tree/main/Datasheet)

## Looks

- bare module: 61 x 112 x 10.8 mm; active area 55.98 x 83.82 mm ([size PDF](https://www.lcdwiki.com/res/ES3C40P/ES3C40P_Size.pdf), [3D model](https://www.lcdwiki.com/res/ES3C40P/ES3C40P_3D.zip))
- BOOT and RESET keys; USB-C; microSD; 1.25 mm sockets: battery 2P, speaker 2P, UART 4P, GPIO 4P (2/3/14/21), I2C 4P; RGB LED IO42
- inputs: BOOT button (IO0); RESET (EN); capacitive touch
- battery: optional 3.7 V LiPo, 1.25 mm 2P connector; battery ADC divider

## Confidence

high - Vendor schematic confirms ESP32-S3R8, ES8311, SC8002B, LMA2718B381-OA7, TP4054; flash symbol is a generic 'W25X40' placeholder, the 16 MB size is from the spec page. Speaker spec and amp maker unverified.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
