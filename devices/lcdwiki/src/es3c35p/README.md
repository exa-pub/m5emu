# LCDWIKI ES3C35P 3.5" ESP32-S3 Display

ESP32-S3 board with a 3.5" 320x480 IPS LCD (ST77922, QSPI) display; audio: ES8311 + SC8002B (schematic); vendor spec page says FM8002E.

Research records: `lcdwiki-es3c35p` (fit good). Emulated as `--device es3c35p` ([mod.rs](mod.rs), [device.toml](device.toml)): the ST77922 on
quad SPI and its touch side on I2C (both new models, from esp_lcd_st77922 and xiaozhi's board
code), the ES8311 with the SC8002B, the WS2812 and BOOT. Proven with xiaozhi v2.6.0's LCDWIKI build
(Wi-Fi setup screen; BOOT starts the audio test).

Known discrepancies: the ST77922's COLMOD 01h is taken to select 16 bits per pixel (LCDWIKI's
initialisation writes it and sends RGB565); the Quandong build drives the panel inverted, so on
this glass its picture shows inverted (it is for Quandong's own 3.5" board); the battery divider
and the microSD card are not modelled.

## Summary

- SoC: ESP32-S3R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal (in-package) PSRAM. bare ESP32-S3R8 chip + external 16 MB QSPI NOR on the PCB (vendor calls it N16R8)
- Display: 3.5" 320x480 IPS LCD (ST77922, QSPI); touch ST77922 integrated touch (TDDI), I2C 0x55
- Audio: ES8311 + SC8002B (schematic); vendor spec page says FM8002E; mics: 1 x LMA2718B381-OA7; duplex full, echo reference codec-internal
- Note: Two xiaozhi folders (lcdwiki-es3c35p, quandong/esp32-s3-qspi-3.5) differ in firmware only (group 4). Freenove FNK0104 3.5" matches the LCDWIKI pins and parts; identity inferred, not stated (group 3).

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [SC8002B](../../../../crates/chips/src/audio/sc8002b) | analog (GPIO enable) |
| amp (alt) | [FM8002E](../../../../crates/chips/src/audio/fm8002e) | analog (GPIO enable) |
| mic | [LMA2718B381-OA7](../../../../crates/chips/src/audio/lma2718b381_oa7) | analog |
| display | [ST77922](../../../../crates/chips/src/display/st77922) | QSPI |
| touch | [ST77922 (integrated touch)](../../../../crates/chips/src/display/st77922) |  |
| power | [TP4054](../../../../crates/chips/src/power/tp4054) | none |

Other parts: WS2812B (RGB status LED (IO40)); microSD slot (SDIO 4-bit TF card)

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://www.lcdwiki.com/zh/3.5inch_ESP32-S3_Display
- product: https://store.freenove.com/products/fnk0104
- wiki: https://github.com/Freenove/Freenove_ESP32_S3_Display
- wiki: https://www.lcdwiki.com/3.5inch_ESP32-S3_Display
- schematic: https://www.lcdwiki.com/res/ES3C35P/ESP32-S3%E5%8E%9F%E7%90%86%E5%9B%BE.pdf
- schematic: https://github.com/Freenove/Freenove_ESP32_S3_Display/blob/main/Schematic/3.5inch_ESP32-S3_Display_Schematic.pdf
- pinout: https://www.lcdwiki.com/res/ES3C35P/ESP32-S3_IO%E8%B5%84%E6%BA%90%E5%88%86%E9%85%8D%E8%A1%A8.xlsx
- datasheet: https://www.lcdwiki.com/res/ES3C35P/3.5inch_IPS_ESP32-S3%E4%BA%A7%E5%93%81%E8%A7%84%E6%A0%BC%E4%B9%A6_V1.0.pdf
- datasheet: https://github.com/Freenove/Freenove_ESP32_S3_Display/blob/main/Datasheet/ST77922_SPEC_V1.2.pdf
- firmware: xiaozhi boards [lcdwiki-es3c35p](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/lcdwiki-es3c35p), [esp32-s3-qspi-3.5](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/quandong/esp32-s3-qspi-3.5)
- firmware: [LCDWiki demo package (Arduino / ESP-IDF / LVGL, ST77922 driver)](https://www.lcdwiki.com/zh/3.5inch_ESP32-S3_Display)
- firmware: [Freenove xiaozhi fork board freenove-esp32s3-display-3.5-lcd (not upstream)](https://github.com/Freenove/xiaozhi-esp32/blob/main/main/boards/freenove-esp32s3-display-3.5-lcd)
- firmware: [Freenove Arduino tutorials (FNK0104)](https://github.com/Freenove/Freenove_ESP32_S3_Display)
- sources: [xiaozhi-esp32: freenove-esp32s3-display-3.5-lcd/config.h](https://github.com/Freenove/xiaozhi-esp32/blob/main/main/boards/freenove-esp32s3-display-3.5-lcd/config.h), [xiaozhi-esp32: freenove-esp32s3-display-3.5-lcd/freenove-esp32s3-display-3.5-lcd.cc](https://github.com/Freenove/xiaozhi-esp32/blob/main/main/boards/freenove-esp32s3-display-3.5-lcd/freenove-esp32s3-display-3.5-lcd.cc), [Freenove_ESP32_S3_Display: Datasheet](https://github.com/Freenove/Freenove_ESP32_S3_Display/tree/main/Datasheet)
- firmware: [LCDWiki ES3C35P quick-start demos](https://www.lcdwiki.com/res/ES3C35P/3.5inch_IPS_ESP32-S3_ES3C35P_Quick_Start.zip) (demo; zip of Arduino/ESP-IDF/LVGL demos (ST77922 driver), not downloaded; listed on https://www.lcdwiki.com/3.5inch_ESP32-S3_Display)

## Looks

- bare module: 54.50 x 101.50 x 10.50 mm; active area 48.96 x 73.44 mm, window 49.96 x 74.44 mm ([size PDF](https://www.lcdwiki.com/res/ES3C35P/3.5inch_ESP32-S3_touch_Size.pdf))
- BOOT and RESET keys; USB-C; microSD; 1.25 mm sockets: battery 2P, speaker, UART 4P, GPIO 4P (45/46); RGB LED IO40
- inputs: BOOT button (IO0); RESET (EN); capacitive touch (full lamination)
- battery: optional 3.7 V LiPo, 1.25 mm 2P connector; battery ADC divider

## Confidence

high - Vendor schematic (dated 2026-01-30) confirms ESP32-S3R8, ES8311, SC8002B, LMA2718B381 mic, TP4054. Speaker impedance/power and amp maker unverified; the vendor spec page names FM8002E instead of SC8002B (same 8002-class mono AB amp). Same hardware as the other ES3C35P folder. Firmware differences vs quandong/esp32-s3-qspi-3.5: DISPLAY_INVERT_COLOR false (other: true), slightly different ST77922 vendor init values (VCOM/gamma), drives WS2812 LED on IO40 and adds an MCP reconfigure-WiFi tool. Pins, codec, touch identical.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 2 with a golden recorded from the emulator; they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
