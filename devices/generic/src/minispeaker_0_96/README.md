# "MiniSpeaker 0.96" (generic xiaozhi kit)

ESP32-S3 board with a 0.96" 128x64 OLED (SH1106, I2C) display; audio: unnamed.

Research records: `generic-minispeaker-0.96` (fit partial). Emulated as `--device minispeaker-0.96` ([mod.rs](mod.rs), [device.toml](device.toml)): the
SH1106 OLED, an I2S microphone and amplifier, BOOT, the volume keys, the WS2812 and the battery's
divider. Its only firmware is RealDeco's community ESPHome configuration, published as source;
proven with ESPHome's build of it at a pinned commit (`scripts/esphome/build.sh` with ESPHome
2026.11.3, the release of that commit's month; the `build` entry in [firmware.toml](firmware.toml)):
it joins the M5EMU access point and draws its eyes.

Known discrepancies: the microphone and amplifier parts are not named (generic I2S parts, left
slot); the battery's divider (1:2) and the module (N16R8) are guesses; the case's size is an
estimate.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; 16 MB flash, PSRAM unknown
- Display: 0.96" 128x64 OLED (SH1106, I2C)
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |
| display | [SH1106](../../../../crates/chips/src/display/sh1106) | I2C |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |

Other parts: WS2812 (RGB LED GPIO48)

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- firmware: [RealDeco xiaozhi-esphome MiniSpeaker096](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/MiniSpeaker096.yaml)
- firmware: [xiaozhi bread-compact-wifi (same pin map)](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/bread-compact-wifi)
- sources: [xiaozhi-esphome: HW/minispeaker096_hw.yaml](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/HW/minispeaker096_hw.yaml)

## Looks (from the research only)

- inputs: Volume down GPIO39; Volume up GPIO40
- battery: battery voltage ADC GPIO1

## Confidence

low - Unbranded mini speaker ('little purple' in the YAML header). The pin map is the xiaozhi breadboard reference wiring with an SH1106 OLED, so many sellers' kits fit it; no specific listing confirmed. Flash/PSRAM from the YAML only.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 1 of 3 modelled parts, not i2s_amp, i2s_mic ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
