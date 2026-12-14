# RaspiAudio Muse Proto

ESP32 board without a display; audio: MAX98357A.

Research records: `raspiaudio-muse-proto` (fit poor). Not emulated yet.

## Summary

- SoC: ESP32, in ESP32-WROVER (variant not stated), 2 cores at 240 MHz; 4 MB flash, PSRAM unknown
- Display: none
- Audio: MAX98357A; mics: 1 x I2S; duplex half, echo reference none

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32](../../../../crates/chips/src/soc/esp32) |  |
| amp | [MAX98357A](../../../../crates/chips/src/audio/max98357a) | I2S |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |

Other parts: WS2812 (RGB LED (GPIO22))

## Links

- product: https://raspiaudio.com/product/muse-proto/
- pinout: https://forum.raspiaudio.com/t/muse-proto-board/231
- firmware: [RASPIAUDIO esphomeProto](https://github.com/RASPIAUDIO/esphomeProto)
- firmware: [RaspiAudio USB loader (web)](https://apps.raspiaudio.com)
- firmware: [Muse_library (Arduino)](https://github.com/RASPIAUDIO/Muse_library)
- firmware: [ESP-NOW walkie-talkie](https://github.com/RASPIAUDIO/esp32-walkie-talkie)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: 1 programmable button; battery voltage ADC (GPIO33); SD card detect (GPIO34)
- battery: 18650 Li-ion (not included), JST-PH 2 mm
- ports and extras: microSD (SPI), screw terminals for external 3 W speaker

## Confidence

medium - PSRAM size not stated (WROVER modules carry 4 or 8 MB); flash 4 MB from the vendor ESPHome YAML. Mic part unknown. Product page conflicts on Micro-USB vs USB-C.
