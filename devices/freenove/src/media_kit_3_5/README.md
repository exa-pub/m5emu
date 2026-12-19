# Freenove Media Kit 3.5"

ESP32-S3 board with a 3.5" 320x480 TFT LCD display; audio: unnamed; camera: yes, sensor unnamed.

Research records: `fork-freenove-media-kit-3.5-lcd` (fit partial). Emulated as `--device freenove-media-kit-3.5` ([mod.rs](mod.rs), [device.toml](device.toml)):
the ST7796 on SPI, the PCM510x DAC, the microphones, the camera (an OV2640), the five WS2812s, the
five-way switch on its ladder, BOOT and the microSD card on the SD host (one data line). Proven
with Freenove's LVGL demo (its menu; a press on the switch moves it) and the OpenAI demo's set-up
page.

Known discrepancies: the camera's sensor (an OV2640 is modelled, as on the 1.14" kit); the DAC is
a generic I2S part; the battery is not modelled; past its set-up page the OpenAI demo needs
OpenAI's service.

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1 on Freenove CB8201 board (schematic title: N8R8; schematic note: default N8R2; store: 16 MB flash, 8 MB PSRAM), 2 cores at 240 MHz; flash size unknown, 8 MB octal PSRAM
- Display: 3.5" 320x480 TFT LCD
- Audio: unnamed; mics: 2 x I2S; duplex full, echo reference software-only
- Camera: yes, sensor unnamed

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |

Other parts: CH343 (USB-UART bridge (second USB-C; first USB-C is native USB OTG)); XC6206-2.8V / XC6206-1.2V (camera rails); WS2812B (RGB LED(s), GPIO48); WS2812B x4 (RGB LEDs on the media board); TF card holder (SD card (SDMMC 1-bit on CB8201))

## Links

- product: https://store.freenove.com/products/fnk0102
- wiki: https://github.com/Freenove/Freenove_Media_Kit_for_ESP32-S3
- schematic: https://github.com/Freenove/Freenove_Media_Kit_for_ESP32-S3/blob/main/Schematic_diagram/SCH_for_ESP32-S3.pdf
- schematic: https://github.com/Freenove/Freenove_Media_Kit_for_ESP32-S3/blob/main/Schematic_diagram/SCH_for_Media_Board_3.5inch.pdf
- pinout: https://github.com/Freenove/Freenove_Media_Kit_for_ESP32-S3/blob/main/Datasheet/ESP32-S3%20Pinout.pdf
- firmware: [Freenove xiaozhi fork board freenove-media-kit-3.5-lcd (not upstream)](https://github.com/Freenove/xiaozhi-esp32/blob/main/main/boards/freenove-media-kit-3.5-lcd)
- firmware: [Freenove Arduino tutorials and sketches (FNK0102), incl. ESP-SR and LVGL](https://github.com/Freenove/Freenove_Media_Kit_for_ESP32-S3)
- firmware: [Freenove openai-realtime-embedded port](https://github.com/Freenove/openai-realtime-embedded)
- sources: [xiaozhi-esp32: freenove-media-kit-3.5-lcd/config.h](https://github.com/Freenove/xiaozhi-esp32/blob/main/main/boards/freenove-media-kit-3.5-lcd/config.h), [xiaozhi-esp32: freenove-media-kit-3.5-lcd/freenove-media-kit-3.5-lcd.cc](https://github.com/Freenove/xiaozhi-esp32/blob/main/main/boards/freenove-media-kit-3.5-lcd/freenove-media-kit-3.5-lcd.cc), [xiaozhi-esp32: freenove-media-kit-3.5-lcd/ReadMe.md](https://github.com/Freenove/xiaozhi-esp32/blob/main/main/boards/freenove-media-kit-3.5-lcd/ReadMe.md)
- firmware: [Freenove xiaozhi fork](https://github.com/Freenove/xiaozhi-esp32/tree/main/main/boards/freenove-media-kit-3.5-lcd) (xiaozhi; fork releases carry no assets)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- 3D: [FNK0102B shell models](https://github.com/Freenove/Freenove_Media_Kit_for_ESP32-S3/tree/main/3D_Models/FNK0102B) (SolidWorks and STL)
- inputs: five-way navigation switch on one ADC pin (GPIO19); BOOT key (GPIO0); power key via touch-switch IC; RESET key
- battery: 3.7 V Li battery connector (3D model: 103450 cell)

## Confidence

low - Topology from the schematic, but every audio, display and power chip is an unlabelled generic symbol; parts are unknown (pinout resemblance only noted). xiaozhi fork drives the 480x320 panel with the ST7789 driver, which cannot natively do 320x480, so the controller is unverified. Flash size conflicts as for the 1.14-inch kit. Camera sensor unconfirmed. Freenove's ReadMe for this board is a copy of the 1.14-inch one.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 2 with a golden recorded from the emulator; they reached 4 of 5 modelled parts, not sk6812 ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
