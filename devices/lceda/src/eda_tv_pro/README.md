# LCEDA Course Example EDA-TV-Pro (EDA 课程案例)

ESP32-S3 mini-TV desk gadget from the LCEDA course examples, on a plug-in dev board, with a 1.3"
240x240 TFT LCD (ST7789, SPI) and INMP441 and MAX98357A modules.

Emulated as `--device eda-tv-pro` ([mod.rs](mod.rs), [device.toml](device.toml)), firmware in
[firmware.toml](firmware.toml): the ST7789 (CS tied low), the INMP441 and MAX98357 modules, the
WS2812, BOOT and two more keys, on 8 MB of flash. Pins from config.h; the BOM from the LCEDA
hardware page. xiaozhi's release image is laid out for 16 MB and does not fit; it is built as the
board's README in the source asks (8 MB, `partitions/v2/8m.csv`).

## Summary

- SoC: ESP32-S3, in LCKFB-ESP32S3R8N8 plug-in dev board (LCSC C20626143), 2 cores at 240 MHz;
  8 MB flash (README and module name), 8 MB octal PSRAM (the R8 in the module's name)
- Display: 1.3" 240x240 TFT LCD (ST7789, SPI)
- Audio: MAX98357AETE+T module; mics: 1 x INMP441 module; duplex full, echo reference
  software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| amp | [MAX98357A](../../../../crates/chips/src/audio/max98357a) | I2S |
| mic | [INMP441](../../../../crates/chips/src/audio/inmp441) | I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |

## Links

- product: https://wiki.lceda.cn/zh-hans/course-projects/smart-internet/tv-pro/tv-pro-introduce.html
- product: https://oshwhub.com/course-examples/esp32ai
- schematic: https://wiki.lceda.cn/zh-hans/course-projects/smart-internet/tv-pro/tv-pro-hardware.html
- xiaozhi: [board eda-tv-pro](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/lceda-course-examples/eda-tv-pro),
  [config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/lceda-course-examples/eda-tv-pro/config.h),
  [README.md](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/lceda-course-examples/eda-tv-pro/README.md)

## Looks

- 8 ohm 1 W speaker; 3D structure and case files on the [course page](https://wiki.lceda.cn/zh-hans/course-projects/smart-internet/tv-pro/tv-pro-introduce.html);
  size not published
- inputs: BOOT (GPIO 0), touch key (GPIO 40), ASR key (GPIO 21), 3 tact switches
  K2-1109DE-G4SW-04; LED on GPIO 2

## Known discrepancies

- The touch and ASR keys (GPIO 40, 21; the firmware reads neither) are drawn where they are
  guessed to be.
- The case is drawn from the course's photo, its sizes estimated.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
