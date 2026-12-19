# "MiniSpeaker 0.96" (generic xiaozhi kit)

An unbranded ESP32-S3 mini speaker ('little purple' in its YAML's header) with a 0.96" 128x64
OLED (SH1106, I2C). Its pin map is the xiaozhi breadboard reference wiring with an SH1106, so
many sellers' kits fit it; no specific listing is confirmed.

Emulated as `--device minispeaker-0.96` ([mod.rs](mod.rs), [device.toml](device.toml)): the
SH1106 OLED, an I2S microphone and amplifier, BOOT, the volume keys, the WS2812 and the battery's
divider. Its only firmware is RealDeco's community ESPHome configuration, published as source;
[firmware.toml](firmware.toml) builds it.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; 16 MB flash, PSRAM unknown (both from the YAML only)
- Display: 0.96" 128x64 OLED (SH1106, I2C)
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |
| display | [SH1106](../../../../crates/chips/src/display/sh1106) | I2C |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |

Other parts: WS2812 (RGB LED, GPIO 48)

## Links

- sources: [RealDeco MiniSpeaker096.yaml](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/MiniSpeaker096.yaml),
  [its minispeaker096_hw.yaml](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/HW/minispeaker096_hw.yaml),
  [xiaozhi bread-compact-wifi](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/bread-compact-wifi)
  (the same pin map)

## Looks

- inputs: volume down (GPIO 39); volume up (GPIO 40)
- battery: voltage ADC on GPIO 1

## Known discrepancies

- The microphone and amplifier parts are not named (generic I2S parts, left slot).
- The battery's divider (1:2) and the module (N16R8) are guesses.
- The case's size is an estimate.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 1 of 3 modelled parts, not i2s_amp, i2s_mic ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
