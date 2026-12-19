# RaspiAudio Muse Radio

ESP32-S3 internet radio and Home Assistant voice speaker with a 320x240 TFT LCD (ST7789V, SPI),
an ES8388 codec, two microphones, two clickable rotary encoders, keys, an IR receiver with a
remote, an SD slot and a headphone jack. No schematic is published.

Emulated as `--device muse-radio` ([mod.rs](mod.rs), [device.toml](device.toml); codec, display
and pins from the vendor's ESPHome YAML): the ST7789V, the ES8388 (the speaker on its second
output, as the image routes it with the jack out), the DAC mute, the two encoders, the mute and
Assist keys and the key ladder. Firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; 8 MB flash, 8 MB octal PSRAM
- Display: 320x240 TFT LCD (ST7789V, SPI)
- Audio: ES8388; mics: 2 x unnamed; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8388](../../../../crates/chips/src/audio/es8388) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |

## Links

- product: https://raspiaudio.com/product/muse-radio/
- documentation: https://forum.raspiaudio.com/t/muse-radio-installation-documentation/1091
- source: [RASPIAUDIO esphomeRadio](https://github.com/RASPIAUDIO/esphomeRadio) (Assist, Music
  Assistant, AEC), [Muse_library (Arduino)](https://github.com/RASPIAUDIO/Muse_library)
- [RaspiAudio USB loader (web)](https://apps.raspiaudio.com)

## Looks

- inputs: two clickable rotary encoders; three keys; IR remote receiver
- battery: 2 x 18650, 4000 mAh ("to confirm" on the vendor page)
- ports: SD slot, stereo headphone jack

## Known discrepancies

- The IR receiver and the battery are not modelled.
- The ladder's resting voltage (3.3 V) is a guess.
- Unknown: the module part, the display's size and panel maker, the amplifier, the microphones'
  part and type, the charger IC.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 1 with a golden (recorded here); they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
