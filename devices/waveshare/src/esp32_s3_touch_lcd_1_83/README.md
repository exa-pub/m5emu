# Waveshare ESP32-S3-Touch-LCD-1.83

ESP32-S3 board with a 1.83" 240x284 IPS LCD (ST7789P, SPI) display; audio: ES8311 + ES7210 + NS4150B.

Research records: `waveshare-esp32-s3-touch-lcd-1.83` (fit ideal). Emulated as `--device esp32-s3-touch-lcd-1.83` ([mod.rs](mod.rs), [device.toml](device.toml)). The factory firmware (`FactoryOnly_20251024`) boots to its esp-brookesia launcher, pages and opens its apps by touch, and its spectrum analyser hears the page's microphone through the ES7210; xiaozhi v2.6.0 boots to Wi-Fi configuration and plays its prompt through the ES8311 and the NS4150B. The microSD slot answers in SPI mode only: the BSP's SDMMC host is not modelled, so its card does not mount.

## Summary

- SoC: ESP32-S3R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 1.83" 240x284 IPS LCD (ST7789P, SPI); touch CST816D (Hynitron)
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| touch | [CST816](../../../../crates/chips/src/touch/cst816) | I2C |
| power | [AXP2101](../../../../crates/chips/src/power/axp2101) | I2C |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |

Other parts: XM25QH128DHIQT (16 MB SPI flash); TF card slot (SD over SPI)

## Links

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-s3-touch-lcd-1.83.htm
- wiki: https://docs.waveshare.com/ESP32-S3-Touch-LCD-1.83
- wiki: https://www.waveshare.com/wiki/ESP32-S3-Touch-LCD-1.83
- schematic: https://files.waveshare.com/wiki/ESP32-S3-Touch-LCD-1.83/ESP32-S3-Touch-LCD-1.83-schematic.pdf
- firmware: [Waveshare demos (Arduino/ESP-IDF)](https://github.com/waveshareteam/ESP32-S3-Touch-LCD-1.83)
- firmware: [ESP-IDF BSP waveshare/esp32_s3_touch_lcd_1_83](https://components.espressif.com/components/waveshare/esp32_s3_touch_lcd_1_83)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-lcd-1.83)

## Looks

- black watch-style case 37.2 x 44.2 x 19.0 mm (17.7 body), visible 29.9 x 35.3 mm; right edge: BOOT (top), USB-C (middle), PWR (bottom); back: 4 screws on 26.4 x 33.0 mm; [dimensions](https://docs.waveshare.com/ESP32-S3-Touch-LCD-1.83#dimensions)
- inputs: BOOT button (GPIO0); PWR button (AXP2101 PWRON; xiaozhi reads GPIO41); capacitive touch; IMU QMI8658 (QST)
- battery: 1.2 mm 2-pin 3.7 V Li-po header (6x25x25 mm battery recommended for the case)

## Confidence

high - Schematic read (U1 ESP32-S3R8, U3 XM25QH128DHIQT, U5 QMI8658, U6 PCF85063ATL, U9 ES8311, U12 ES7210, U13 NS4150B, UP1 AXP2101). Display 240x284 IPS, 65K colours, 300 cd/m2. Speaker on an MX1.25 header; spec not given. Mic part unlabeled.

## Known discrepancies

- Which AXP2101 outputs its factory programming starts is a guess made from the official firmware
  (ALDO1, the audio supply); an amplifier's enable is taken to be pulled low while its GPIO floats.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 2 with a golden (recorded here); they reached 6 of 9 modelled parts, not ns4150b, pcf85063a, sdcard ([coverage](../../../../docs/coverage.json)).
- E3: 5 unit tests.
- E1: 2 guesses marked in the code.
