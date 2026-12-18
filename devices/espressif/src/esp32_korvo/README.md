# ESP32-Korvo v1.1

ESP32 board without a display; audio: ES8311 + ES7210 + NS4150.

Research records: `espressif-esp32-korvo` (fit good). Not emulated: its only image of firmware, ESP-Skainet's default firmware of 2020
([firmware.toml](firmware.toml), ESP-IDF v3.2 built to log nothing past the bootloader, reacting
only to a spoken Chinese wake word), gives nothing to check — and in m5emu its core 0 stays in a
ROM delay loop right after the bootloader, with I2S never started (not investigated further).
The board's pins are known (ESP-Skainet's `esp32_korvo_v1_1_board.h`: I2C SDA 19, SCL 32; I2S0
to the ES8311 on 22/25/13, I2S1 from the ES7210 on 26/27/36, MCLK 0; PA 12; microSD 23/5/21/18);
its sub-board is the ESP32-S3-Korvo-1's, which m5emu runs.

## Summary

- SoC: ESP32 (ESP32-D0WD-V3), in ESP32-WROVER-E (16 MB flash, 8 MB PSRAM), 2 cores at 240 MHz; 16 MB flash, 8 MB quad PSRAM
- Display: none
- Audio: ES8311 + ES7210 + NS4150; mics: 3 x MSM381A3729H9BPC; duplex full, echo reference board-loopback

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32](../../../../crates/soc/esp32) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [MSM381A3729H9BPC](../../../../crates/chips/src/audio/msm381a3729h9bpc) | analog |
| power | [AP5056](../../../../crates/chips/src/power/ap5056) | none |

Other parts: CP2102N (USB-UART bridge); microSD slot (storage); PJ-393-A (earphone jack (PA muted on plug-in))

## Links

- product: https://github.com/espressif/esp-skainet/blob/master/docs/en/hw-reference/esp32/user-guide-esp32-korvo-v1.1.md
- schematic: https://dl.espressif.com/dl/schematics/ESP32-KORVO_V1.1_schematics.pdf
- schematic: https://dl.espressif.com/dl/schematics/ESP32-KORVO-MIC_V1.1_schematics.pdf
- firmware: [ESP-Skainet default firmware](https://github.com/espressif/esp-skainet/blob/master/tools/default_firmware/esp32_korvo_v1_1_fw_v0_1_20200323.bin)
- firmware: [ESP-Skainet](https://github.com/espressif/esp-skainet)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: button: 6 function buttons (PLAY, SET, VOL-, VOL+, MODE, REC) on an ADC ladder (BT_ARRAY_ADC), plus Reset and Boot; other: WS2812C (Worldsemi) - 12 addressable RGB LEDs on mic sub-board
- battery: optional Li-ion via battery port

## Confidence

high - Parts from user guide and schematics. Mic sub-board has 5 MSM381A3729H9BPC footprints (3 populated by default per guide; a 2-mic 55 mm option) and an MSM261D4030H1AP PDM footprint (not populated). PSRAM type 'quad' follows from WROVER-E. Charger maker not identified. No price found.
