# Freenove Media Kit 3.5"

ESP32-S3 media kit (FNK0102) with a 3.5" display and a camera; the Freenove CB8201 board carries
the module.

Emulated as `--device freenove-media-kit-3.5` ([mod.rs](mod.rs), [device.toml](device.toml)),
firmware in [firmware.toml](firmware.toml): the ST7796 on SPI, the PCM510x DAC, the
microphones, the camera (an OV2640), the five WS2812s, the five-way switch on its ladder, BOOT
and the microSD card on the SD host (one data line).

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1 on Freenove CB8201 board (schematic title: N8R8; schematic
  note: default N8R2; store: 16 MB flash, 8 MB PSRAM), 2 cores at 240 MHz; flash size unknown,
  8 MB octal PSRAM
- Display: 3.5" 320x480 TFT LCD
- Audio: unnamed; mics: 2 x I2S; duplex full, echo reference software-only
- Camera: yes, sensor unnamed

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |

Other parts: CH343 (USB-UART bridge on the second USB-C; the first is native USB OTG);
XC6206-2.8V / XC6206-1.2V (camera rails); WS2812B (GPIO 48) and four more on the media board; TF
card holder (SDMMC 1-bit on CB8201)

## Links

- product: https://store.freenove.com/products/fnk0102
- wiki, Arduino tutorials and sketches (incl. ESP-SR and LVGL): https://github.com/Freenove/Freenove_Media_Kit_for_ESP32-S3
- schematic: https://github.com/Freenove/Freenove_Media_Kit_for_ESP32-S3/blob/main/Schematic_diagram/SCH_for_ESP32-S3.pdf
- schematic: https://github.com/Freenove/Freenove_Media_Kit_for_ESP32-S3/blob/main/Schematic_diagram/SCH_for_Media_Board_3.5inch.pdf
- pinout: https://github.com/Freenove/Freenove_Media_Kit_for_ESP32-S3/blob/main/Datasheet/ESP32-S3%20Pinout.pdf
- [Freenove xiaozhi fork, board freenove-media-kit-3.5-lcd](https://github.com/Freenove/xiaozhi-esp32/tree/main/main/boards/freenove-media-kit-3.5-lcd)
  (not upstream; its releases carry no assets):
  [config.h](https://github.com/Freenove/xiaozhi-esp32/blob/main/main/boards/freenove-media-kit-3.5-lcd/config.h),
  [board.cc](https://github.com/Freenove/xiaozhi-esp32/blob/main/main/boards/freenove-media-kit-3.5-lcd/freenove-media-kit-3.5-lcd.cc),
  [ReadMe.md](https://github.com/Freenove/xiaozhi-esp32/blob/main/main/boards/freenove-media-kit-3.5-lcd/ReadMe.md)
  (a copy of the 1.14" kit's)
- [Freenove openai-realtime-embedded port](https://github.com/Freenove/openai-realtime-embedded)

## Looks

- 3D: [FNK0102B shell models](https://github.com/Freenove/Freenove_Media_Kit_for_ESP32-S3/tree/main/3D_Models/FNK0102B) (SolidWorks and STL)
- inputs: five-way switch on one ADC pin (GPIO 19); BOOT (GPIO 0); power key through a
  touch-switch IC; RESET
- battery: 3.7 V Li battery connector (3D model: 103450 cell)

## Known discrepancies

- The camera's sensor is unconfirmed: an OV2640 is modelled, as on the 1.14" kit.
- The DAC is a generic I2S part: every audio, display and power chip in the schematic is an
  unlabelled generic symbol.
- The panel's controller is unverified: the xiaozhi fork drives the 480x320 panel with the ST7789
  driver, which cannot natively do 320x480.
- The flash size conflicts, as for the 1.14" kit.
- The battery is not modelled.
- Past its set-up page the OpenAI demo needs OpenAI's service.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 2 with a golden (recorded here); they reached 4 of 5 modelled parts, not sk6812 ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
