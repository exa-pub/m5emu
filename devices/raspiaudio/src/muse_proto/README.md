# RaspiAudio Muse Proto

ESP32 board without a display; audio: MAX98357A.

Research records: `raspiaudio-muse-proto` (fit poor). Emulated as `--device muse-proto`
([mod.rs](mod.rs), [device.toml](device.toml)): MAX98357A with its mute on GPIO 21, the I2S
microphone, WS2812 and the button. Proven with RaspiAudio's ESPHome image `proto_microWW.bin`: it
starts micro wake word on the microphone, unmutes the amplifier and plays its WAV prompt, and
drives the LED.

Pressing the button stops and restarts wake-word detection and pulses the LED. (It used to end
in a LoadProhibited panic in `rmt_tx_mark_eof`: the RMT model kept TX_START set, so the driver's
pointer reset restarted the old data and its TX_END cleared the transaction being encoded.)

Known discrepancies: the microphone part, 8 MB of PSRAM and the amplifier's slot are guesses; the microSD slot and the
battery ADC are not modelled; the looks are estimated.

## Summary

- SoC: ESP32, in ESP32-WROVER (variant not stated), 2 cores at 240 MHz; 4 MB flash, PSRAM unknown
- Display: none
- Audio: MAX98357A; mics: 1 x I2S; duplex half, echo reference none

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32](../../../../crates/soc/esp32) |  |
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

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 0 with a golden recorded from the emulator; they reached 0 of 0 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
