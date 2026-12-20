# RaspiAudio Muse Proto

ESP32 audio prototyping board without a display: a MAX98357A amplifier with screw terminals for
an external 3 W speaker, an I2S microphone, a WS2812, a button, a microSD slot and an 18650
holder.

Emulated as `--device muse-proto` ([mod.rs](mod.rs), [device.toml](device.toml)): MAX98357A with
its mute on GPIO 21, the I2S microphone, WS2812 and the button. Firmware:
[firmware.toml](firmware.toml).

## Summary

- SoC: ESP32, in ESP32-WROVER (variant not stated), 2 cores at 240 MHz; 4 MB flash (from the
  vendor's ESPHome YAML), PSRAM unknown (WROVER modules carry 4 or 8 MB)
- Display: none
- Audio: MAX98357A; mics: 1 x I2S; duplex half, echo reference none

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32](../../../../crates/soc/esp32) |  |
| amp | [MAX98357A](../../../../crates/chips/src/audio/max98357a) | I2S |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |

Other parts: WS2812 (GPIO 22)

## Links

- product: https://raspiaudio.com/product/muse-proto/
- pinout: https://forum.raspiaudio.com/t/muse-proto-board/231
- source: [RASPIAUDIO esphomeProto](https://github.com/RASPIAUDIO/esphomeProto),
  [Muse_library (Arduino)](https://github.com/RASPIAUDIO/Muse_library),
  [ESP-NOW walkie-talkie](https://github.com/RASPIAUDIO/esp32-walkie-talkie)
- [RaspiAudio USB loader (web)](https://apps.raspiaudio.com)

## Looks

- inputs: one programmable button; battery voltage ADC (GPIO 33); SD card detect (GPIO 34)
- battery: 18650 Li-ion (not included), JST-PH 2 mm
- ports and extras: microSD (SPI), screw terminals for the speaker

## Known discrepancies

- The microphone part, 8 MB of PSRAM and the amplifier's slot are guesses.
- The microSD slot and the battery ADC are not modelled.
- The looks are estimated; the product page conflicts on Micro-USB and USB-C.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 0 with a golden (recorded here); they reached 0 of 0 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
