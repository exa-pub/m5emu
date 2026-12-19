# LCDWIKI ES3C35P 3.5" ESP32-S3 Display

ESP32-S3 display module with a 3.5" 320x480 IPS LCD (ST77922, QSPI, integrated touch); audio:
ES8311 + SC8002B. The Freenove FNK0104 3.5" matches its pins and parts (identity inferred, not
stated). Two xiaozhi boards run on it, `lcdwiki-es3c35p` and `quandong/esp32-s3-qspi-3.5`; the
second drives the colours inverted, uses other ST77922 init values (VCOM, gamma) and leaves the
WS2812 alone.

Emulated as `--device es3c35p` ([mod.rs](mod.rs), [device.toml](device.toml)): the ST77922 on
quad SPI and its touch side on I2C (from esp_lcd_st77922 and xiaozhi's board code), the ES8311
with the SC8002B, the WS2812 and BOOT. Firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal (in-package) PSRAM; a bare
  ESP32-S3R8 with external 16 MB QSPI NOR (the vendor calls it N16R8)
- Display: 3.5" 320x480 IPS LCD (ST77922, QSPI); touch ST77922 integrated touch (TDDI), I2C 0x55
- Audio: ES8311 + SC8002B (schematic); vendor spec page says FM8002E; mics: 1 x LMA2718B381-OA7;
  duplex full, echo reference codec-internal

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

Other parts: WS2812B (IO40); microSD slot (SDIO 4-bit)

## Links

- product: https://www.lcdwiki.com/zh/3.5inch_ESP32-S3_Display
- product: https://store.freenove.com/products/fnk0104
- wiki: https://www.lcdwiki.com/3.5inch_ESP32-S3_Display
- Freenove: https://github.com/Freenove/Freenove_ESP32_S3_Display
- schematic: https://www.lcdwiki.com/res/ES3C35P/ESP32-S3%E5%8E%9F%E7%90%86%E5%9B%BE.pdf
- schematic: https://github.com/Freenove/Freenove_ESP32_S3_Display/blob/main/Schematic/3.5inch_ESP32-S3_Display_Schematic.pdf
- pinout: https://www.lcdwiki.com/res/ES3C35P/ESP32-S3_IO%E8%B5%84%E6%BA%90%E5%88%86%E9%85%8D%E8%A1%A8.xlsx
- datasheet: https://www.lcdwiki.com/res/ES3C35P/3.5inch_IPS_ESP32-S3%E4%BA%A7%E5%93%81%E8%A7%84%E6%A0%BC%E4%B9%A6_V1.0.pdf
- datasheet: https://github.com/Freenove/Freenove_ESP32_S3_Display/blob/main/Datasheet/ST77922_SPEC_V1.2.pdf
- xiaozhi boards:
  [lcdwiki-es3c35p](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/lcdwiki-es3c35p),
  [esp32-s3-qspi-3.5](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/quandong/esp32-s3-qspi-3.5),
  Freenove's fork
  [freenove-esp32s3-display-3.5-lcd](https://github.com/Freenove/xiaozhi-esp32/blob/main/main/boards/freenove-esp32s3-display-3.5-lcd)
- [LCDWiki quick-start demos](https://www.lcdwiki.com/res/ES3C35P/3.5inch_IPS_ESP32-S3_ES3C35P_Quick_Start.zip)
  (Arduino, ESP-IDF and LVGL, ST77922 driver)

## Looks

- bare module: 54.50 x 101.50 x 10.50 mm; active area 48.96 x 73.44 mm, window 49.96 x 74.44 mm
  ([size PDF](https://www.lcdwiki.com/res/ES3C35P/3.5inch_ESP32-S3_touch_Size.pdf))
- BOOT (IO0) and RESET (EN) keys; USB-C; microSD; 1.25 mm sockets: battery 2P, speaker, UART 4P,
  GPIO 4P (45/46); capacitive touch (full lamination)
- battery: optional 3.7 V LiPo, 1.25 mm 2P connector; battery ADC divider

## Known discrepancies

- The ST77922's COLMOD 01h is taken to select 16 bits per pixel (LCDWIKI's initialisation writes
  it and sends RGB565).
- The Quandong build drives the panel inverted, so on this glass its picture shows inverted (it
  is for Quandong's own 3.5" board).
- The battery divider and the microSD card are not modelled.
- Unverified: the speaker's impedance and power and the amplifier's maker (the spec page names
  FM8002E instead of SC8002B, the same 8002-class mono AB amplifier).

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 2 with a golden (recorded here); they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
