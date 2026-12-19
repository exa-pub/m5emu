# Freenove Media Kit 1.14"

Freenove's media kit (FNK0102): an ESP32-S3 board (CB8201) with a 1.14" LCD, a camera, audio and
a five-way switch.

Emulated as `--device freenove-media-kit-1.14` ([mod.rs](mod.rs), [device.toml](device.toml)):
the ST7789 with its select tied low, the I2S microphone and amplifier, the five-way switch on its
resistor ladder, the WS2812, BOOT and the camera. Firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1 on the CB8201 board, 2 cores at 240 MHz; 8 MB octal PSRAM;
  flash size unknown (schematic title N8R8, schematic note "default N8R2", store 16 MB)
- Display: 1.14" 135x240 TFT LCD (ST7789, SPI; the repository ships the ST7789V spec)
- Audio: unnamed; mics: 1 x I2S; speaker 4 ohm 1 W (Freenove's board ReadMe); duplex full, echo
  reference software-only
- Camera: yes, sensor unnamed

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |

Other parts: CH343 USB-UART bridge (the second USB-C; the first is native USB OTG); XC6206-2.8V
and XC6206-1.2V (camera rails); WS2812B (GPIO 48); microSD holder (SDMMC 1-bit)

## Links

- product: https://store.freenove.com/products/fnk0102
- wiki and Arduino tutorials: https://github.com/Freenove/Freenove_Media_Kit_for_ESP32-S3
- schematic: https://github.com/Freenove/Freenove_Media_Kit_for_ESP32-S3/blob/main/Schematic_diagram/SCH_for_ESP32-S3.pdf
- schematic: https://github.com/Freenove/Freenove_Media_Kit_for_ESP32-S3/blob/main/Schematic_diagram/SCH_for_Media_Board_1.14inch.pdf
- pinout: https://github.com/Freenove/Freenove_Media_Kit_for_ESP32-S3/blob/main/Datasheet/ESP32-S3%20Pinout.pdf
- Freenove's xiaozhi fork (not upstream, releases carry no assets):
  [freenove-media-kit-1.14-lcd](https://github.com/Freenove/xiaozhi-esp32/tree/main/main/boards/freenove-media-kit-1.14-lcd)
  with its [ReadMe](https://github.com/Freenove/xiaozhi-esp32/blob/main/main/boards/freenove-media-kit-1.14-lcd/ReadMe.md)
- [Freenove openai-realtime-embedded port](https://github.com/Freenove/openai-realtime-embedded)

## Looks

- 3D: [FNK0102A shell models](https://github.com/Freenove/Freenove_Media_Kit_for_ESP32-S3/tree/main/3D_Models/FNK0102A)
  (with and without battery)
- inputs: five-way switch on one ADC pin (GPIO 19, resistor ladder); BOOT (GPIO 0); power key
  through a touch-switch IC (U7); RESET
- battery: 3.7 V Li cell on a PH2.0 connector

## Known discrepancies

- The camera is taken to be an OV2640 (its sensor is not confirmed); the microphone and amplifier
  are unnamed parts on the left slot (the schematic draws them, and the PMIC, as generic
  symbols).
- Which direction each step of the ladder is (beyond Enter, left and right) is a guess.
- The microSD on the SDMMC host meets an empty slot.
- The looks are estimated from Freenove's kit picture, turned to landscape as the firmware draws.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 2 with a golden (recorded here); they reached 4 of 4 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
