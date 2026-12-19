# Freenove Media Kit 1.14"

ESP32-S3 board with a 1.14" 135x240 TFT LCD (ST7789 (xiaozhi fork uses the ST7789 driver; repo ships ST7789V spec), SPI) display; audio: unnamed; camera: yes, sensor unnamed.

Research records: `fork-freenove-media-kit-1.14-lcd` (fit good). Emulated as `--device
freenove-media-kit-1.14` ([mod.rs](mod.rs), [device.toml](device.toml)): the ST7789 with its select
tied low, the I2S microphone and amplifier, the five-way switch on its resistor ladder, the WS2812,
BOOT and the camera. Proven with Freenove's LVGL demo (`Upload_LVGL_Bin/1.14inch`, run as
`0x0:bootloader.bin 0x8000:partitions.bin 0xe000:boot_app0.bin 0x10000:lvgl.bin`): it draws its
app carousel and the switch moves it.

Known discrepancies: the camera is taken to be an OV2640 and the microphone and amplifier unnamed
parts on the left slot; which direction each step of the ladder is (beyond Enter, left and right)
is a guess; the microSD on the SDMMC host meets an empty slot; the looks are estimated from
Freenove's kit picture, turned to landscape as the firmware draws.

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1 on Freenove CB8201 board (schematic title: N8R8; schematic note: default N8R2; store: 16 MB flash, 8 MB PSRAM), 2 cores at 240 MHz; flash size unknown, 8 MB octal PSRAM
- Display: 1.14" 135x240 TFT LCD (ST7789 (xiaozhi fork uses the ST7789 driver; repo ships ST7789V spec), SPI)
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only
- Camera: yes, sensor unnamed

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |

Other parts: CH343 (USB-UART bridge (second USB-C; first USB-C is native USB OTG)); XC6206-2.8V / XC6206-1.2V (camera rails); WS2812B (RGB LED(s), GPIO48); TF card holder (SD card (SDMMC 1-bit on CB8201))

## Links

- product: https://store.freenove.com/products/fnk0102
- wiki: https://github.com/Freenove/Freenove_Media_Kit_for_ESP32-S3
- schematic: https://github.com/Freenove/Freenove_Media_Kit_for_ESP32-S3/blob/main/Schematic_diagram/SCH_for_ESP32-S3.pdf
- schematic: https://github.com/Freenove/Freenove_Media_Kit_for_ESP32-S3/blob/main/Schematic_diagram/SCH_for_Media_Board_1.14inch.pdf
- pinout: https://github.com/Freenove/Freenove_Media_Kit_for_ESP32-S3/blob/main/Datasheet/ESP32-S3%20Pinout.pdf
- firmware: [Freenove xiaozhi fork board freenove-media-kit-1.14-lcd (not upstream)](https://github.com/Freenove/xiaozhi-esp32/blob/main/main/boards/freenove-media-kit-1.14-lcd)
- firmware: [Freenove Arduino tutorials and sketches (FNK0102), incl. ESP-SR and LVGL](https://github.com/Freenove/Freenove_Media_Kit_for_ESP32-S3)
- firmware: [Freenove openai-realtime-embedded port](https://github.com/Freenove/openai-realtime-embedded)
- sources: [xiaozhi-esp32: freenove-media-kit-1.14-lcd/config.h](https://github.com/Freenove/xiaozhi-esp32/blob/main/main/boards/freenove-media-kit-1.14-lcd/config.h), [xiaozhi-esp32: freenove-media-kit-1.14-lcd/freenove-media-kit-1.14-lcd.cc](https://github.com/Freenove/xiaozhi-esp32/blob/main/main/boards/freenove-media-kit-1.14-lcd/freenove-media-kit-1.14-lcd.cc), [xiaozhi-esp32: freenove-media-kit-1.14-lcd/ReadMe.md](https://github.com/Freenove/xiaozhi-esp32/blob/main/main/boards/freenove-media-kit-1.14-lcd/ReadMe.md)
- firmware: [Freenove xiaozhi fork](https://github.com/Freenove/xiaozhi-esp32/tree/main/main/boards/freenove-media-kit-1.14-lcd) (xiaozhi; fork releases carry no assets)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- 3D: [FNK0102A shell models](https://github.com/Freenove/Freenove_Media_Kit_for_ESP32-S3/tree/main/3D_Models/FNK0102A) (SolidWorks and STL; with and without battery)
- inputs: five-way navigation switch on one ADC pin (GPIO19, resistor ladder); BOOT key (GPIO0); power key via touch-switch IC (U7); RESET key
- battery: 3.7 V Li battery on PH2.0 connector (FNK0102A shell variants with and without battery)

## Confidence

medium - Topology from Freenove schematics and board code. Mic, amp and PMIC are unlabelled generic symbols in the schematic: parts unknown. Flash size conflicts (schematic N8R8 = 8 MB vs store 16 MB); PSRAM 8 MB agreed. Camera sensor not confirmed. Speaker 4 ohm 1 W from Freenove's board ReadMe.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 2 with a golden recorded from the emulator; they reached 4 of 4 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
