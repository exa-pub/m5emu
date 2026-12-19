# LCDWIKI ES3C28P 2.8" ESP32-S3 Display

ESP32-S3 board with a 2.8" 240x320 IPS LCD (ILI9341V, SPI) display; audio: ES8311 + SC8002B (schematic); vendor spec page says FM8002E.

Research records: `quandong-esp32-s3-spi-2.8` (fit ideal). Emulated as `--device es3c28p` ([mod.rs](mod.rs), [device.toml](device.toml)): the ILI9341V,
the FT6336G, the ES8311 with the SC8002B's shutdown line (low = on), the WS2812B, BOOT, and a
charged cell on GPIO 9 through the 200 kΩ / 200 kΩ divider. Proven with xiaozhi v2.6.0
(`freenove-esp32s3-display-2.8-lcd`, Freenove's name for the same module): it boots to the Wi-Fi
configuration screen and plays its prompt; BOOT starts the audio test.

Known discrepancies: the microSD slot (SDIO) and the battery's charge are not modelled (the cell
stays at 4.1 V); the touch panel's axes against the landscape glass are a guess (the board code
does not map coordinates); places of the keys and ports along the edges are estimates.

## Summary

- SoC: ESP32-S3R8, in ESP32-S3 N16R8 (per LCDWiki ES3C28P), 2 cores at 240 MHz; 16 MB flash, 8 MB octal (in-package) PSRAM. bare ESP32-S3R8 chip + external 16 MB QSPI NOR on the PCB (vendor calls it N16R8)
- Display: 2.8" 240x320 IPS LCD (ILI9341V, SPI); touch FT6336G (FocalTech), I2C 0x38, ES3C28P only; ES3N28P has no touch. Not initialised by the xiaozhi board code
- Audio: ES8311 + SC8002B (schematic); vendor spec page says FM8002E; mics: 1 x LMA2718B381-OA7; duplex full, echo reference codec-internal
- Note: Freenove 2.8 ships the LCDWIKI ES3C28P spec and schematic (group 3); "Noname 2.8" matches ES3C28P pin for pin (group 5).

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [SC8002B](../../../../crates/chips/src/audio/sc8002b) | analog (GPIO enable) |
| amp (alt) | [FM8002E](../../../../crates/chips/src/audio/fm8002e) | analog (GPIO enable) |
| mic | [LMA2718B381-OA7](../../../../crates/chips/src/audio/lma2718b381_oa7) | analog |
| display | [ILI9341](../../../../crates/chips/src/display/ili9341) | SPI |
| touch | [FT6336](../../../../crates/chips/src/touch/ft6336u) | I2C |
| power | [TP4054](../../../../crates/chips/src/power/tp4054) | none |

Other parts: WS2812B (RGB status LED (IO42)); microSD slot (SDIO 4-bit TF card); 25VQ128 (16 MB SPI NOR flash)

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://www.lcdwiki.com/zh/2.8inch_ESP32-S3_Display
- product: https://store.freenove.com/products/fnk0104
- wiki: https://github.com/Freenove/Freenove_ESP32_S3_Display
- wiki: https://www.lcdwiki.com/2.8inch_ESP32-S3_Display
- schematic: https://www.lcdwiki.com/res/ES3C28P/2.8inch_ESP32-S3%E6%98%BE%E7%A4%BA%E6%A8%A1%E5%9D%97%E7%A1%AC%E4%BB%B6%E5%8E%9F%E7%90%86%E5%9B%BE.pdf
- schematic: https://github.com/Freenove/Freenove_ESP32_S3_Display/blob/main/Schematic/2.8inch_ESP32-S3_Display_Schematic.pdf
- pinout: https://www.lcdwiki.com/res/ES3C28P/ESP32-S3%E8%8A%AF%E7%89%87IO%E8%B5%84%E6%BA%90%E5%88%86%E9%85%8D%E8%A1%A8.xlsx
- datasheet: https://www.lcdwiki.com/res/ES3C28P/ES3C28P_ES3N28P%E4%BA%A7%E5%93%81%E8%A7%84%E6%A0%BC%E4%B9%A6_V1.0.pdf
- datasheet: https://www.lcdwiki.com/res/ES3C28P/ES3C28P_ES2N28P_Specification_V1.0.pdf
- datasheet: https://www.lcdwiki.com/res/ES3C28P/QD2833-Specifications-A.pdf
- firmware: [xiaozhi board quandong/esp32-s3-spi-2.8](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/quandong/esp32-s3-spi-2.8)
- firmware: [LCDWiki xiaozhi example source](https://www.lcdwiki.com/res/ES3C28P/%E5%B0%8F%E6%99%BA%E4%BE%8B%E7%A8%8B%E6%BA%90%E7%A0%81.zip)
- firmware: [LCDWiki quick start (Arduino / MicroPython / ESP-IDF demos)](https://www.lcdwiki.com/res/ES3C28P/2.8inch_IPS_ESP32-S3_ES3C28P_ES3N28P_Quick_Start.zip)
- firmware: [TienHuyIoT xiaozhi fork es3n28p-lcd-2.8 (adds SD card)](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-es3n28p-lcd-2.8)
- firmware: [xiaozhi upstream board freenove-esp32s3-display-2.8-lcd](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/freenove-esp32s3-display-2.8-lcd)
- firmware: [Freenove Arduino tutorials and sketches (FNK0104)](https://github.com/Freenove/Freenove_ESP32_S3_Display)
- firmware: [ESPHome YAML (RealDeco, community, under development)](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/Freenove-2.8.yaml)
- firmware: [RealDeco xiaozhi-esphome Noname-2.8 hardware pack](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/HW/Noname-2.8_hw.yaml)
- firmware: [xiaozhi freenove-esp32s3-display-2.8-lcd (same pin map)](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/freenove-esp32s3-display-2.8-lcd)

## Looks

- bare module: 50.00 x 86.00 x 10.60 mm (ES3N28P without touch: 9.10 mm); active area 43.20 x 57.60 mm ([size PDF](https://www.lcdwiki.com/res/ES3C28P/ES3C28P_Size.pdf), [3D model](https://www.lcdwiki.com/res/ES3C28P/ES3C28P_3D.zip), [ES3N28P size](https://www.lcdwiki.com/res/ES3C28P/ES3N28P_Size.pdf))
- BOOT and RESET keys; USB-C; microSD; 1.25 mm sockets: battery 2P, speaker 2P, UART 4P, GPIO 4P (2/3/14/21), I2C 4P; RGB LED IO42
- inputs: BOOT button (IO0); RESET (EN); capacitive touch (ES3C28P)
- battery: optional 3.7 V LiPo, 1.25 mm 2P connector; battery ADC divider

## Confidence

high - Vendor schematic (2025-06-11) confirms ESP32-S3R8 + 25VQ128 flash, ES8311 (0x18), SC8002B amp, LMA2718B381-OA7 mic, FT6336G (0x38), TP4054. Census display hint 'ILI9341' is right (ILI9341V). Speaker spec and amp maker unverified; spec page names FM8002E.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
